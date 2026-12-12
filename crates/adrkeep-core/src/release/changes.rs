use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::parser::frontmatter_v2::{has_frontmatter_prefix, split_frontmatter};
use crate::parser::writer::atomic_write_str;
use crate::slug::slugify;

use super::changelog::{find_placeholders, ChangeCategory};
use super::semver::{breaking_bump_for, BumpLevel, SemVer};

pub const CHANGES_DIR: &str = ".changes";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeFragmentSummary {
    pub id: String,
    pub file_path: String,
    pub category: ChangeCategory,
    pub bump: BumpLevel,
    pub adrs: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeFragment {
    pub id: String,
    pub file_path: String,
    pub category: ChangeCategory,
    pub bump: BumpLevel,
    pub adrs: Vec<String>,
    pub summary: String,
    pub line_start: usize,
}

impl ChangeFragment {
    pub fn to_summary(&self) -> ChangeFragmentSummary {
        ChangeFragmentSummary {
            id: self.id.clone(),
            file_path: self.file_path.clone(),
            category: self.category,
            bump: self.bump,
            adrs: self.adrs.clone(),
            summary: self.summary.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentParseError {
    pub file_path: String,
    pub line_start: usize,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct FragmentFrontmatter {
    category: String,
    #[serde(default)]
    bump: Option<String>,
    #[serde(default)]
    adrs: Vec<String>,
}

pub fn load_change_fragments(repo_root: &Path) -> (Vec<ChangeFragment>, Vec<FragmentParseError>) {
    let dir = repo_root.join(CHANGES_DIR);
    if !dir.is_dir() {
        return (Vec::new(), Vec::new());
    }

    let mut paths = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(err) => {
            return (
                Vec::new(),
                vec![FragmentParseError {
                    file_path: CHANGES_DIR.to_string(),
                    line_start: 1,
                    message: format!("Failed to read .changes directory: {err}"),
                }],
            )
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.eq_ignore_ascii_case("README.md") || !name.ends_with(".md")
        {
            continue;
        }
        paths.push(path);
    }
    paths.sort();

    let mut fragments = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let rel = format!(
            "{CHANGES_DIR}/{}",
            path.file_name().and_then(|s| s.to_str()).unwrap_or("")
        );
        match fs::read_to_string(&path) {
            Ok(raw) => match parse_fragment(&rel, &raw) {
                Ok(frag) => fragments.push(frag),
                Err(err) => errors.push(err),
            },
            Err(err) => errors.push(FragmentParseError {
                file_path: rel,
                line_start: 1,
                message: format!("Failed to read fragment file: {err}"),
            }),
        }
    }

    (fragments, errors)
}

pub fn parse_fragment(rel_path: &str, raw: &str) -> Result<ChangeFragment, FragmentParseError> {
    if !has_frontmatter_prefix(raw) {
        return Err(FragmentParseError {
            file_path: rel_path.to_string(),
            line_start: 1,
            message: "Change fragment must begin with YAML frontmatter (`---`).".to_string(),
        });
    }

    let split = split_frontmatter(raw, rel_path).map_err(|err| FragmentParseError {
        file_path: rel_path.to_string(),
        line_start: 1,
        message: err.to_string(),
    })?;

    let fm: FragmentFrontmatter =
        serde_yaml::from_str(split.yaml_slice).map_err(|err| FragmentParseError {
            file_path: rel_path.to_string(),
            line_start: split.yaml_start_line,
            message: format!("Invalid change fragment YAML frontmatter: {err}"),
        })?;

    let category = ChangeCategory::parse(&fm.category).ok_or_else(|| FragmentParseError {
        file_path: rel_path.to_string(),
        line_start: split.yaml_start_line,
        message: format!(
            "Invalid fragment category '{}' (expected added, changed, deprecated, removed, fixed, or security).",
            fm.category
        ),
    })?;

    let bump = match fm.bump {
        Some(ref b) => BumpLevel::parse_cut_bump(b).ok_or_else(|| FragmentParseError {
            file_path: rel_path.to_string(),
            line_start: split.yaml_start_line,
            message: format!(
                "Invalid fragment bump '{}' (expected patch, minor, or major).",
                b
            ),
        })?,
        None => match category {
            ChangeCategory::Added => BumpLevel::Minor,
            _ => BumpLevel::Patch,
        },
    };

    for adr_id in &fm.adrs {
        if adr_id.len() != 4 || !adr_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FragmentParseError {
                file_path: rel_path.to_string(),
                line_start: split.yaml_start_line,
                message: format!(
                    "Invalid ADR reference '{adr_id}' in fragment frontmatter (expected 4-digit ID like '0004')."
                ),
            });
        }
    }

    let summary = split.body.trim().to_string();
    if summary.is_empty() {
        return Err(FragmentParseError {
            file_path: rel_path.to_string(),
            line_start: split.body_line_offset,
            message: "Change fragment summary body cannot be empty.".to_string(),
        });
    }

    let placeholders = find_placeholders(&summary);
    if let Some(issue) = placeholders.first() {
        return Err(FragmentParseError {
            file_path: rel_path.to_string(),
            line_start: split.body_line_offset + issue.line_number.saturating_sub(1),
            message: format!(
                "Unfilled placeholder '{}' found in change fragment summary.",
                issue.token
            ),
        });
    }

    let id = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("change")
        .to_string();

    Ok(ChangeFragment {
        id,
        file_path: rel_path.to_string(),
        category,
        bump,
        adrs: fm.adrs,
        summary,
        line_start: split.body_line_offset,
    })
}

pub fn add_change_fragment(
    repo_root: &Path,
    category: ChangeCategory,
    bump: Option<BumpLevel>,
    adrs: &[String],
    summary: &str,
    explicit_slug: Option<&str>,
) -> Result<ChangeFragment, String> {
    let trimmed_summary = summary.trim();
    if trimmed_summary.is_empty() {
        return Err("Change fragment summary cannot be empty.".to_string());
    }
    let placeholders = find_placeholders(trimmed_summary);
    if let Some(issue) = placeholders.first() {
        return Err(format!(
            "Change fragment summary contains unfilled placeholder '{}'.",
            issue.token
        ));
    }

    let mut normalized_adrs = Vec::new();
    for raw_id in adrs {
        let stripped = raw_id
            .trim()
            .trim_start_matches("ADR-")
            .trim_start_matches("adr-");
        let parsed = stripped
            .parse::<u32>()
            .map_err(|_| format!("Invalid ADR ID '{raw_id}' (expected numeric ID like 0004)."))?;
        let formatted = format!("{parsed:04}");
        if !normalized_adrs.contains(&formatted) {
            normalized_adrs.push(formatted);
        }
    }

    let chosen_bump = bump.unwrap_or(match category {
        ChangeCategory::Added => BumpLevel::Minor,
        _ => BumpLevel::Patch,
    });
    if chosen_bump == BumpLevel::None {
        return Err("Fragment bump must be patch, minor, or major.".to_string());
    }

    let base_slug = match explicit_slug {
        Some(s) => {
            let clean = slugify(s);
            if clean.is_empty() {
                return Err("Provided --slug resolves to an empty slug.".to_string());
            }
            clean
        }
        None => {
            let full = slugify(trimmed_summary);
            if full.is_empty() {
                "change".to_string()
            } else if full.len() > 64 {
                full[..64].trim_end_matches('-').to_string()
            } else {
                full
            }
        }
    };

    let changes_dir = repo_root.join(CHANGES_DIR);
    fs::create_dir_all(&changes_dir)
        .map_err(|e| format!("Failed to create {}: {e}", changes_dir.display()))?;

    let mut candidate_slug = base_slug.clone();
    if explicit_slug.is_some() {
        let p = changes_dir.join(format!("{candidate_slug}.md"));
        if p.exists() {
            return Err(format!(
                "Change fragment '{CHANGES_DIR}/{candidate_slug}.md' already exists."
            ));
        }
    } else {
        let mut suffix = 2usize;
        while changes_dir.join(format!("{candidate_slug}.md")).exists() {
            candidate_slug = format!("{base_slug}-{suffix}");
            suffix += 1;
        }
    }

    let mut content = format!(
        "---\ncategory: {}\nbump: {}\n",
        category.as_str(),
        chosen_bump.as_str()
    );
    if !normalized_adrs.is_empty() {
        content.push_str("adrs:\n");
        for id in &normalized_adrs {
            content.push_str(&format!("  - \"{id}\"\n"));
        }
    }
    content.push_str("---\n\n");
    content.push_str(trimmed_summary);
    content.push('\n');

    let rel = format!("{CHANGES_DIR}/{candidate_slug}.md");
    let full_path = repo_root.join(&rel);
    atomic_write_str(&full_path, &content).map_err(|e| format!("Failed to write {rel}: {e}"))?;

    parse_fragment(&rel, &content).map_err(|e| e.message)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitAnalysisSummary {
    pub since_ref: Option<String>,
    pub total_commits: usize,
    pub releasable_commits: usize,
    pub recommended_bump: BumpLevel,
    pub subjects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommit {
    pub subject: String,
    pub category: Option<ChangeCategory>,
    pub bump: BumpLevel,
    pub description: String,
}

pub fn classify_commit(current: &SemVer, message: &str) -> ParsedCommit {
    let mut lines = message.lines();
    let subject = lines.next().unwrap_or("").trim().to_string();
    let body = lines.collect::<Vec<_>>().join("\n");
    let has_breaking_footer =
        body.contains("BREAKING CHANGE:") || body.contains("BREAKING-CHANGE:");

    let Some((header_left, desc_raw)) = subject.split_once(':') else {
        let bump = if has_breaking_footer {
            breaking_bump_for(current)
        } else {
            BumpLevel::None
        };
        return ParsedCommit {
            subject: subject.clone(),
            category: has_breaking_footer.then_some(ChangeCategory::Changed),
            bump,
            description: subject,
        };
    };

    let (header_core, bang) = match header_left.trim().strip_suffix('!') {
        Some(prefix) => (prefix.trim(), true),
        None => (header_left.trim(), false),
    };
    let commit_type = header_core
        .split('(')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let description = desc_raw.trim().to_string();
    let breaking = bang || has_breaking_footer;

    let (category, base_bump) = match commit_type.as_str() {
        "feat" => (Some(ChangeCategory::Added), BumpLevel::Minor),
        "fix" | "revert" => (Some(ChangeCategory::Fixed), BumpLevel::Patch),
        "perf" => (Some(ChangeCategory::Changed), BumpLevel::Patch),
        "security" | "sec" => (Some(ChangeCategory::Security), BumpLevel::Patch),
        "deprecate" => (Some(ChangeCategory::Deprecated), BumpLevel::Patch),
        _ => (breaking.then_some(ChangeCategory::Changed), BumpLevel::None),
    };

    let bump = if breaking {
        base_bump.max(breaking_bump_for(current))
    } else {
        base_bump
    };

    ParsedCommit {
        subject,
        category,
        bump,
        description,
    }
}

pub fn analyze_commits(
    current: &SemVer,
    messages: &[String],
    since_ref: Option<String>,
) -> CommitAnalysisSummary {
    let mut releasable_commits = 0usize;
    let mut recommended_bump = BumpLevel::None;
    let mut subjects = Vec::new();

    for msg in messages {
        let parsed = classify_commit(current, msg);
        if parsed.bump > BumpLevel::None {
            releasable_commits += 1;
            recommended_bump = recommended_bump.max(parsed.bump);
            subjects.push(parsed.subject);
        }
    }

    CommitAnalysisSummary {
        since_ref,
        total_commits: messages.len(),
        releasable_commits,
        recommended_bump,
        subjects,
    }
}

pub fn commits_to_changelog_entries(
    current: &SemVer,
    messages: &[String],
) -> Vec<(ChangeCategory, String)> {
    let mut out = Vec::new();
    for msg in messages {
        let parsed = classify_commit(current, msg);
        if parsed.bump > BumpLevel::None {
            if let Some(cat) = parsed.category {
                let text = if parsed.description.is_empty() {
                    parsed.subject
                } else {
                    parsed.description
                };
                out.push((cat, text));
            }
        }
    }
    out
}

pub fn is_release_impacting_path(rel: &str) -> bool {
    let norm = rel.trim().trim_start_matches("./").replace('\\', "/");
    norm.starts_with("crates/")
        || norm.starts_with("schemas/")
        || norm == "Cargo.toml"
        || norm == "Cargo.lock"
        || norm == "pyproject.toml"
        || norm == ".pre-commit-hooks.yaml"
}

pub fn is_change_entry_path(rel: &str) -> bool {
    let norm = rel.trim().trim_start_matches("./").replace('\\', "/");
    if norm == "CHANGELOG.md" {
        return true;
    }
    if let Some(rest) = norm.strip_prefix(".changes/") {
        return !rest.is_empty()
            && !rest.starts_with('.')
            && !rest.eq_ignore_ascii_case("README.md")
            && rest.ends_with(".md");
    }
    false
}

pub fn check_pr_change_entry(changed_paths: &[String]) -> Result<bool, String> {
    let impacting: Vec<&str> = changed_paths
        .iter()
        .map(String::as_str)
        .filter(|p| is_release_impacting_path(p))
        .collect();
    if impacting.is_empty() {
        return Ok(false);
    }
    let has_entry = changed_paths.iter().any(|p| is_change_entry_path(p));
    if has_entry {
        Ok(true)
    } else {
        Err(format!(
            "Release-impacting file(s) modified ({}) without a `.changes/<slug>.md` fragment or `CHANGELOG.md` update.",
            impacting.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn add_and_load_change_fragments_roundtrip() {
        let dir = TempDir::new().expect("tempdir");
        let created = add_change_fragment(
            dir.path(),
            ChangeCategory::Added,
            Some(BumpLevel::Minor),
            &["4".to_string()],
            "Add release cut verification.",
            None,
        )
        .expect("add fragment");
        assert_eq!(
            created.file_path,
            ".changes/add-release-cut-verification.md"
        );
        assert_eq!(created.adrs, vec!["0004"]);

        let (frags, errs) = load_change_fragments(dir.path());
        assert!(errs.is_empty());
        assert_eq!(frags.len(), 1);
        assert_eq!(frags[0].category, ChangeCategory::Added);
        assert_eq!(frags[0].bump, BumpLevel::Minor);
    }

    #[test]
    fn conventional_commit_and_pr_change_entry_classification() {
        let v01 = SemVer::parse("0.1.0").unwrap();
        let v10 = SemVer::parse("1.0.0").unwrap();
        let msgs = vec![
            "chore: update formatting".to_string(),
            "docs: clarify readme".to_string(),
            "fix(parser): handle empty yaml".to_string(),
        ];
        let summary = analyze_commits(&v01, &msgs, Some("v0.1.0".to_string()));
        assert_eq!(summary.total_commits, 3);
        assert_eq!(summary.releasable_commits, 1);
        assert_eq!(summary.recommended_bump, BumpLevel::Patch);

        let breaking = vec!["feat!: drop legacy mode".to_string()];
        assert_eq!(
            analyze_commits(&v01, &breaking, None).recommended_bump,
            BumpLevel::Minor
        );
        assert_eq!(
            analyze_commits(&v10, &breaking, None).recommended_bump,
            BumpLevel::Major
        );

        assert!(check_pr_change_entry(&["crates/adrkeep-core/src/lib.rs".to_string()]).is_err());
        assert!(check_pr_change_entry(&[
            "crates/adrkeep-core/src/lib.rs".to_string(),
            ".changes/fix-lib.md".to_string(),
        ])
        .is_ok());
    }
}
