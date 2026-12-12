//! Deterministic `index.md` generator (`adr index` / `pyadr toc`).
//!
//! Groups records across all five lifecycle states (`Accepted`, `Proposed`,
//! `Superseded`, `Deprecated`, `Rejected`)—fixing upstream `pyadr` issues with
//! `proposed` drafts—and optionally embeds a Mermaid supersession lineage graph.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::models::{AdrRecord, AdrStatus};
use crate::parser::{discover_adr_files, parse_adr_file};

use super::{atomic_write_rel, LifecycleError};

fn index_group_sections() -> &'static [(AdrStatus, &'static str, bool)] {
    &[
        (AdrStatus::Accepted, "Accepted Records", true),
        (AdrStatus::Proposed, "Proposed Records", false),
        (AdrStatus::Superseded, "Superseded Records", false),
        (AdrStatus::Deprecated, "Deprecated Records", false),
        (AdrStatus::Rejected, "Rejected Records", false),
    ]
}

fn sanitize_mermaid_label(title: &str) -> String {
    title.replace('"', "'").replace('\n', " ")
}

fn append_mermaid_graph(out: &mut String, sorted: &[&AdrRecord]) {
    out.push_str("```mermaid\nflowchart LR\n");
    for rec in sorted {
        let id = rec.numeric_id.as_deref().unwrap_or(&rec.slug);
        let node = format!("ADR_{}", id.replace('-', "_"));
        let label = sanitize_mermaid_label(&rec.title);
        let _ = writeln!(out, "  {node}[\"{id}: {label}\"]");
    }
    for rec in sorted {
        let Some(ref succ_id) = rec.numeric_id else {
            continue;
        };
        let succ_node = format!("ADR_{succ_id}");
        for old_id in &rec.frontmatter.supersedes {
            let _ = writeln!(out, "  {succ_node} -->|supersedes| ADR_{old_id}");
        }
    }
    out.push_str("```\n\n");
}

fn format_record_bullet(rec: &AdrRecord) -> String {
    let prefix = rec.numeric_id.as_deref().unwrap_or("XXXX");
    let filename = Path::new(&rec.file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&rec.file_path);

    let mut suffix = rec.frontmatter.date.clone();
    if let Some(ref sup) = rec.frontmatter.superseded_by {
        let _ = write!(&mut suffix, ", superseded by {sup}");
    }
    if let Some(ref reason) = rec.frontmatter.deprecation_reason {
        if !reason.trim().is_empty() {
            let _ = write!(&mut suffix, ", reason: {}", reason.trim());
        }
    }
    format!("- [{prefix} - {}]({filename}) ({suffix})", rec.title)
}

/// Renders Markdown index content sorted deterministically by numeric ID (`XXXX` drafts last).
pub fn render_index_markdown(records: &[AdrRecord], include_mermaid: bool) -> String {
    let mut sorted: Vec<&AdrRecord> = records.iter().collect();
    sorted.sort_by(|a, b| {
        let key_a = (
            a.numeric_id.as_deref().unwrap_or("XXXX"),
            a.slug.as_str(),
            a.file_path.as_str(),
        );
        let key_b = (
            b.numeric_id.as_deref().unwrap_or("XXXX"),
            b.slug.as_str(),
            b.file_path.as_str(),
        );
        key_a.cmp(&key_b)
    });

    let mut out = String::from("# Architecture Decision Records\n\n");
    if include_mermaid && !sorted.is_empty() {
        append_mermaid_graph(&mut out, &sorted);
    }

    for &(status, heading, always_emit) in index_group_sections() {
        let items: Vec<&AdrRecord> = sorted
            .iter()
            .copied()
            .filter(|r| r.frontmatter.status == status)
            .collect();
        if items.is_empty() && !always_emit {
            continue;
        }
        let _ = writeln!(&mut out, "## {heading}\n");
        if items.is_empty() {
            out.push_str("- _None._\n\n");
        } else {
            for rec in items {
                let _ = writeln!(&mut out, "{}", format_record_bullet(rec));
            }
            out.push('\n');
        }
    }

    // Each section ends with a blank separator line; the file itself ends with exactly one newline.
    out.truncate(out.trim_end_matches('\n').len());
    out.push('\n');
    out
}

/// Discovers, parses, and atomically writes `<records_dir>/index.md`.
pub fn write_index_file(
    repo_root: &Path,
    records_dir: &Path,
    include_mermaid: bool,
) -> Result<String, LifecycleError> {
    let paths = discover_adr_files(records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut records = Vec::with_capacity(paths.len());
    for path in paths {
        records.push(parse_adr_file(repo_root, &path)?);
    }
    let rendered = render_index_markdown(&records, include_mermaid);
    let index_path = records_dir.join("index.md");
    atomic_write_rel(repo_root, &index_path, &rendered)
}

/// Re-renders `<records_dir>/index.md` after lifecycle edits if it already exists,
/// preserving whether the repository opted into a Mermaid lineage diagram.
pub fn refresh_existing_index_if_present(
    repo_root: &Path,
    records_dir: &Path,
) -> Result<Option<String>, LifecycleError> {
    let index_path = records_dir.join("index.md");
    if !index_path.is_file() {
        return Ok(None);
    }
    let include_mermaid = fs::read_to_string(&index_path)
        .map(|s| s.contains("```mermaid"))
        .unwrap_or(false);
    let rel = write_index_file(repo_root, records_dir, include_mermaid)?;
    Ok(Some(rel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AdrFrontmatter, FormatVersion};

    fn make_rec(
        id: Option<&str>,
        status: AdrStatus,
        title: &str,
        sup_by: Option<&str>,
    ) -> AdrRecord {
        let slug = crate::slug::slugify(title);
        let prefix = id.unwrap_or("XXXX");
        AdrRecord {
            adr_uid: format!("docs/adr/{prefix}-{slug}.md"),
            numeric_id: id.map(ToString::to_string),
            is_draft_xxxx: id.is_none(),
            slug: slug.clone(),
            file_path: format!("docs/adr/{prefix}-{slug}.md"),
            format_version: FormatVersion::V2Frontmatter,
            title: title.to_string(),
            frontmatter: AdrFrontmatter {
                status,
                date: "2026-02-01".to_string(),
                archetype: "default".to_string(),
                owners: Vec::new(),
                deciders: Vec::new(),
                tags: Vec::new(),
                affects: Vec::new(),
                review_after: None,
                supersedes: if id == Some("0002") {
                    vec!["0001".to_string()]
                } else {
                    Vec::new()
                },
                superseded_by: sup_by.map(ToString::to_string),
                relates_to: Vec::new(),
                deprecation_reason: None,
            },
            sections: Vec::new(),
            links: Vec::new(),
            content_sha256: "0".repeat(64),
        }
    }

    #[test]
    fn renders_all_status_groups_and_mermaid_lineage() {
        let recs = vec![
            make_rec(
                Some("0001"),
                AdrStatus::Superseded,
                "Old Retry",
                Some("0002"),
            ),
            make_rec(Some("0002"), AdrStatus::Accepted, "Async Backoff", None),
            make_rec(None, AdrStatus::Proposed, "New Draft", None),
        ];
        let md = render_index_markdown(&recs, true);
        assert!(md.contains("```mermaid"));
        assert!(md.contains("ADR_0002 -->|supersedes| ADR_0001"));
        assert!(md.contains("## Accepted Records"));
        assert!(md.contains("## Proposed Records"));
        assert!(md.contains("## Superseded Records"));
        assert!(md.contains("[0001 - Old Retry]"));
    }

    #[test]
    fn ends_with_exactly_one_newline() {
        let recs = vec![make_rec(Some("0001"), AdrStatus::Accepted, "Only", None)];
        for include_mermaid in [false, true] {
            let md = render_index_markdown(&recs, include_mermaid);
            assert!(md.ends_with('\n') && !md.ends_with("\n\n"), "{md:?}");
        }
        let empty = render_index_markdown(&[], false);
        assert!(empty.ends_with("- _None._\n") && !empty.ends_with("\n\n"));
    }
}
