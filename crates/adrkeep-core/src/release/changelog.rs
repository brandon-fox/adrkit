use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::changes::ChangeFragment;
use super::semver::SemVer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeCategory {
    Added,
    Changed,
    Deprecated,
    Removed,
    Fixed,
    Security,
}

impl ChangeCategory {
    pub const ALL: [Self; 6] = [
        Self::Added,
        Self::Changed,
        Self::Deprecated,
        Self::Removed,
        Self::Fixed,
        Self::Security,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "added" => Some(Self::Added),
            "changed" => Some(Self::Changed),
            "deprecated" => Some(Self::Deprecated),
            "removed" => Some(Self::Removed),
            "fixed" => Some(Self::Fixed),
            "security" => Some(Self::Security),
            _ => None,
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Changed => "Changed",
            Self::Deprecated => "Deprecated",
            Self::Removed => "Removed",
            Self::Fixed => "Fixed",
            Self::Security => "Security",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Deprecated => "deprecated",
            Self::Removed => "removed",
            Self::Fixed => "fixed",
            Self::Security => "security",
        }
    }
}

impl fmt::Display for ChangeCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreleasedCounts {
    pub added: usize,
    pub changed: usize,
    pub deprecated: usize,
    pub removed: usize,
    pub fixed: usize,
    pub security: usize,
    pub total: usize,
}

impl UnreleasedCounts {
    pub fn from_entries(entries: &[ChangelogEntry]) -> Self {
        let mut counts = Self {
            added: 0,
            changed: 0,
            deprecated: 0,
            removed: 0,
            fixed: 0,
            security: 0,
            total: entries.len(),
        };
        for entry in entries {
            match entry.category {
                ChangeCategory::Added => counts.added += 1,
                ChangeCategory::Changed => counts.changed += 1,
                ChangeCategory::Deprecated => counts.deprecated += 1,
                ChangeCategory::Removed => counts.removed += 1,
                ChangeCategory::Fixed => counts.fixed += 1,
                ChangeCategory::Security => counts.security += 1,
            }
        }
        counts
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub category: ChangeCategory,
    pub text: String,
    pub line_number: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogRelease {
    pub version: SemVer,
    pub version_raw: String,
    pub date: String,
    pub heading_line: usize,
    pub entries: Vec<ChangelogEntry>,
    pub raw_body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderIssue {
    pub line_number: usize,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogDoc {
    pub header_preamble: String,
    pub has_title: bool,
    pub has_unreleased: bool,
    pub unreleased_line: Option<usize>,
    pub unreleased_entries: Vec<ChangelogEntry>,
    pub releases: Vec<ChangelogRelease>,
    pub link_defs: BTreeMap<String, String>,
    pub link_order: Vec<String>,
    pub errors: Vec<(usize, String)>,
    pub placeholders: Vec<PlaceholderIssue>,
}

impl ChangelogDoc {
    pub fn latest_version(&self) -> Option<&SemVer> {
        self.releases.iter().map(|r| &r.version).max()
    }

    pub fn find_release(&self, version: &SemVer) -> Option<&ChangelogRelease> {
        self.releases.iter().find(|r| &r.version == version)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SectionState {
    Preamble,
    Unreleased,
    Release(usize),
    InvalidSection,
}

pub fn find_placeholders(text: &str) -> Vec<PlaceholderIssue> {
    let mut issues = Vec::new();
    let mut in_fence = false;
    for (idx, line) in text.lines().enumerate() {
        let line_num = idx + 1;
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for tok in ["TBD", "TODO", "FIXME"] {
            if line
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| w == tok)
            {
                issues.push(PlaceholderIssue {
                    line_number: line_num,
                    token: tok.to_string(),
                });
            }
        }
        if line.contains("YYYY-MM-DD") {
            issues.push(PlaceholderIssue {
                line_number: line_num,
                token: "YYYY-MM-DD".to_string(),
            });
        }
    }
    issues
}

fn parse_link_def(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let close = trimmed.find("]:")?;
    let label = trimmed[1..close].trim();
    let url = trimmed[close + 2..].trim();
    if label.is_empty()
        || url.is_empty()
        || (!url.starts_with("http://") && !url.starts_with("https://"))
    {
        return None;
    }
    Some((label.to_string(), url.to_string()))
}

fn parse_release_heading(heading_rest: &str) -> Result<(SemVer, String, String), String> {
    let rest = heading_rest.trim();
    let (ver_part, date_part) = rest.split_once(" - ").ok_or_else(|| {
        format!("release heading '## {rest}' must use Keep a Changelog format '## [X.Y.Z] - YYYY-MM-DD'")
    })?;
    let ver_str = ver_part
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or_else(|| ver_part.trim());
    let semver = SemVer::parse(ver_str)?;

    let date_token = date_part.split_whitespace().next().unwrap_or("").trim();
    NaiveDate::parse_from_str(date_token, "%Y-%m-%d").map_err(|_| {
        format!("invalid release calendar date '{date_token}' (expected YYYY-MM-DD)")
    })?;

    Ok((semver, ver_str.to_string(), date_token.to_string()))
}

pub fn parse_changelog(raw: &str) -> ChangelogDoc {
    let mut preamble_lines = Vec::new();
    let mut has_title = false;
    let mut has_unreleased = false;
    let mut unreleased_line = None;
    let mut unreleased_entries = Vec::new();
    let mut releases: Vec<ChangelogRelease> = Vec::new();
    let mut seen_versions: BTreeSet<String> = BTreeSet::new();
    let mut link_defs = BTreeMap::new();
    let mut link_order = Vec::new();
    let mut errors = Vec::new();

    let mut state = SectionState::Preamble;
    let mut current_category: Option<ChangeCategory> = None;
    let mut release_bodies: Vec<Vec<String>> = Vec::new();
    let mut in_fence = false;

    for (idx, raw_line) in raw.lines().enumerate() {
        let line_num = idx + 1;
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            match state {
                SectionState::Preamble => preamble_lines.push(raw_line.to_string()),
                SectionState::Release(ri) => release_bodies[ri].push(raw_line.to_string()),
                _ => {}
            }
            continue;
        }

        if !in_fence {
            if let Some((label, url)) = parse_link_def(raw_line) {
                if !link_defs.contains_key(&label) {
                    link_order.push(label.clone());
                }
                link_defs.insert(label, url);
                continue;
            }

            if raw_line.starts_with("# ") && state == SectionState::Preamble {
                if raw_line.trim().eq_ignore_ascii_case("# changelog") {
                    has_title = true;
                }
                preamble_lines.push(raw_line.to_string());
                continue;
            }

            if let Some(h2_rest) = raw_line.strip_prefix("## ") {
                current_category = None;
                let h2_norm = h2_rest.trim();
                let unwrapped = h2_norm
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .unwrap_or(h2_norm);
                if unwrapped.eq_ignore_ascii_case("unreleased") {
                    if has_unreleased {
                        errors.push((
                            line_num,
                            "Duplicate `## [Unreleased]` heading in CHANGELOG.md.".to_string(),
                        ));
                    }
                    has_unreleased = true;
                    unreleased_line = Some(line_num);
                    state = SectionState::Unreleased;
                } else {
                    match parse_release_heading(h2_rest) {
                        Ok((version, version_raw, date)) => {
                            if !seen_versions.insert(version.to_string()) {
                                errors.push((
                                    line_num,
                                    format!(
                                        "Duplicate release heading '[{version}]' in CHANGELOG.md."
                                    ),
                                ));
                            }
                            let idx_rel = releases.len();
                            releases.push(ChangelogRelease {
                                version,
                                version_raw,
                                date,
                                heading_line: line_num,
                                entries: Vec::new(),
                                raw_body: String::new(),
                            });
                            release_bodies.push(Vec::new());
                            state = SectionState::Release(idx_rel);
                        }
                        Err(msg) => {
                            errors.push((line_num, msg));
                            state = SectionState::InvalidSection;
                        }
                    }
                }
                continue;
            }
        }

        match state {
            SectionState::Preamble => {
                preamble_lines.push(raw_line.to_string());
            }
            SectionState::InvalidSection => {}
            SectionState::Unreleased | SectionState::Release(_) => {
                if let SectionState::Release(ri) = state {
                    release_bodies[ri].push(raw_line.to_string());
                }
                if !in_fence {
                    if let Some(h3_rest) = raw_line.strip_prefix("### ") {
                        match ChangeCategory::parse(h3_rest) {
                            Some(cat) => current_category = Some(cat),
                            None => {
                                current_category = None;
                                errors.push((
                                    line_num,
                                    format!(
                                        "Invalid Keep a Changelog category '### {}' (expected Added, Changed, Deprecated, Removed, Fixed, or Security).",
                                        h3_rest.trim()
                                    ),
                                ));
                            }
                        }
                        continue;
                    }

                    let bullet_text = raw_line
                        .strip_prefix("- ")
                        .or_else(|| raw_line.strip_prefix("* "));
                    if let Some(text) = bullet_text {
                        if let Some(cat) = current_category {
                            let target = match state {
                                SectionState::Unreleased => &mut unreleased_entries,
                                SectionState::Release(ri) => &mut releases[ri].entries,
                                _ => unreachable!(),
                            };
                            target.push(ChangelogEntry {
                                category: cat,
                                text: text.trim().to_string(),
                                line_number: line_num,
                            });
                        } else {
                            errors.push((
                                line_num,
                                "Changelog list item appears before any `### <Category>` heading."
                                    .to_string(),
                            ));
                        }
                    } else if raw_line.starts_with("  ") && !raw_line.trim().is_empty() {
                        let target = match state {
                            SectionState::Unreleased => &mut unreleased_entries,
                            SectionState::Release(ri) => &mut releases[ri].entries,
                            _ => unreachable!(),
                        };
                        if let Some(last) = target.last_mut() {
                            last.text.push(' ');
                            last.text.push_str(raw_line.trim());
                        }
                    }
                }
            }
        }
    }

    if !has_title {
        errors.push((
            1,
            "CHANGELOG.md must contain a `# Changelog` heading.".to_string(),
        ));
    }
    if !has_unreleased {
        errors.push((
            1,
            "CHANGELOG.md must contain a `## [Unreleased]` heading.".to_string(),
        ));
    }

    for (ri, lines) in release_bodies.into_iter().enumerate() {
        let joined = lines.join("\n");
        releases[ri].raw_body = joined.trim().to_string();
    }

    let placeholders = find_placeholders(raw);

    ChangelogDoc {
        header_preamble: preamble_lines.join("\n").trim_end().to_string(),
        has_title,
        has_unreleased,
        unreleased_line,
        unreleased_entries,
        releases,
        link_defs,
        link_order,
        errors,
        placeholders,
    }
}

pub fn format_fragment_bullet(frag: &ChangeFragment) -> String {
    let summary_norm = frag
        .summary
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if frag.adrs.is_empty() || summary_norm.contains("(ADR-") {
        summary_norm
    } else {
        let refs = frag
            .adrs
            .iter()
            .map(|id| format!("ADR-{id}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{summary_norm} ({refs})")
    }
}

pub fn promote_unreleased_to_version(
    doc: &ChangelogDoc,
    target_version: &SemVer,
    release_date: &str,
    fragments: &[ChangeFragment],
    extra_entries: &[(ChangeCategory, String)],
    repo_url: Option<&str>,
) -> String {
    let mut grouped: BTreeMap<ChangeCategory, Vec<String>> = BTreeMap::new();
    for entry in &doc.unreleased_entries {
        let list = grouped.entry(entry.category).or_default();
        if !list.contains(&entry.text) {
            list.push(entry.text.clone());
        }
    }
    for frag in fragments {
        let bullet = format_fragment_bullet(frag);
        let list = grouped.entry(frag.category).or_default();
        if !list.contains(&bullet) {
            list.push(bullet);
        }
    }
    for (cat, text) in extra_entries {
        let norm = text.trim().to_string();
        if !norm.is_empty() {
            let list = grouped.entry(*cat).or_default();
            if !list.contains(&norm) {
                list.push(norm);
            }
        }
    }

    let mut out = String::new();
    if doc.header_preamble.trim().is_empty() {
        out.push_str("# Changelog\n\nAll notable changes to this project are documented in this file.\n\nThe format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),\nand this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).");
    } else {
        out.push_str(doc.header_preamble.trim_end());
    }
    out.push_str("\n\n## [Unreleased]\n\n");

    let target_str = target_version.to_string();
    out.push_str(&format!("## [{target_str}] - {release_date}\n"));
    for cat in ChangeCategory::ALL {
        if let Some(items) = grouped.get(&cat) {
            if !items.is_empty() {
                out.push_str(&format!("\n### {}\n\n", cat.heading()));
                for item in items {
                    out.push_str(&format!("- {item}\n"));
                }
            }
        }
    }

    for rel in &doc.releases {
        out.push_str(&format!("\n## [{}] - {}\n", rel.version_raw, rel.date));
        if !rel.raw_body.trim().is_empty() {
            out.push('\n');
            out.push_str(rel.raw_body.trim());
            out.push('\n');
        }
    }

    let inferred_repo = repo_url
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| infer_repo_url_from_links(&doc.link_defs));

    if let Some(base_url) = inferred_repo {
        out.push('\n');
        out.push_str(&format!(
            "[Unreleased]: {base_url}/compare/v{target_str}...HEAD\n"
        ));
        if let Some(prev) = doc.releases.first() {
            out.push_str(&format!(
                "[{target_str}]: {base_url}/compare/v{}...v{target_str}\n",
                prev.version
            ));
        } else {
            out.push_str(&format!(
                "[{target_str}]: {base_url}/releases/tag/v{target_str}\n"
            ));
        }
        for label in &doc.link_order {
            if label.eq_ignore_ascii_case("unreleased") || label == &target_str {
                continue;
            }
            if let Some(url) = doc.link_defs.get(label) {
                out.push_str(&format!("[{label}]: {url}\n"));
            }
        }
    } else if !doc.link_order.is_empty() {
        out.push('\n');
        for label in &doc.link_order {
            if let Some(url) = doc.link_defs.get(label) {
                out.push_str(&format!("[{label}]: {url}\n"));
            }
        }
    }

    out
}

fn infer_repo_url_from_links(links: &BTreeMap<String, String>) -> Option<String> {
    for url in links.values() {
        if let Some((prefix, _)) = url.split_once("/compare/") {
            return Some(prefix.to_string());
        }
        if let Some((prefix, _)) = url.split_once("/releases/tag/") {
            return Some(prefix.to_string());
        }
    }
    None
}

pub fn extract_release_notes(doc: &ChangelogDoc, version: &SemVer) -> Option<String> {
    let rel = doc.find_release(version)?;
    let mut out = format!("## [{}] - {}\n", rel.version_raw, rel.date);
    if !rel.raw_body.trim().is_empty() {
        out.push('\n');
        out.push_str(rel.raw_body.trim());
        out.push('\n');
    }
    if let Some(link) = doc.link_defs.get(&rel.version_raw) {
        out.push_str(&format!("\nFull Changelog: {link}\n"));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parse_and_promote_changelog_roundtrip() {
        let initial = "\
# Changelog

All notable changes are documented here.

## [Unreleased]

### Fixed

- Existing unreleased bugfix.

## [0.1.0] - 2026-12-10

### Added

- Initial baseline.

[Unreleased]: https://github.com/brandon-fox/adrkeep/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/brandon-fox/adrkeep/releases/tag/v0.1.0
";
        let doc = parse_changelog(initial);
        assert!(doc.errors.is_empty(), "{:?}", doc.errors);
        assert!(doc.placeholders.is_empty());
        assert_eq!(doc.unreleased_entries.len(), 1);
        assert_eq!(doc.releases.len(), 1);

        let frags = vec![ChangeFragment {
            id: "feat".to_string(),
            file_path: ".changes/feat.md".to_string(),
            category: ChangeCategory::Added,
            bump: super::super::semver::BumpLevel::Minor,
            adrs: vec!["0004".to_string()],
            summary: "Add release gates.".to_string(),
            line_start: 1,
        }];
        let target = SemVer::parse("0.2.0").unwrap();
        let promoted = promote_unreleased_to_version(
            &doc,
            &target,
            "2026-12-12",
            &frags,
            &[],
            Some("https://github.com/brandon-fox/adrkeep"),
        );

        let reparsed = parse_changelog(&promoted);
        assert!(reparsed.errors.is_empty(), "{:?}", reparsed.errors);
        assert!(reparsed.unreleased_entries.is_empty());
        assert_eq!(reparsed.releases.len(), 2);
        assert_eq!(reparsed.releases[0].version.to_string(), "0.2.0");
        assert_eq!(reparsed.releases[0].entries.len(), 2);

        let notes = extract_release_notes(&reparsed, &target).expect("notes");
        assert!(notes.contains("Add release gates. (ADR-0004)"));
        assert!(notes.contains("Existing unreleased bugfix."));
        assert!(notes.contains("compare/v0.1.0...v0.2.0"));
    }

    #[test]
    fn detects_placeholders_and_invalid_dates_outside_fences() {
        let bad = "\
# Changelog

## [Unreleased]

```markdown
TBD inside code fence is ignored
```

### Added

- TODO: finish writing notes.

## [0.1.0] - 2026-02-30

### InvalidCategory

- Bad heading.
";
        let doc = parse_changelog(bad);
        assert!(!doc.errors.is_empty());
        assert_eq!(doc.placeholders.len(), 1);
        assert_eq!(doc.placeholders[0].token, "TODO");
    }

    proptest! {
        #[test]
        fn prop_promoted_changelog_always_reparses_cleanly(
            minor in 1u64..50,
            patch in 0u64..50,
            summary in "[A-Za-z][A-Za-z0-9 ,.-]{4,40}"
        ) {
            let base = "\
# Changelog

## [Unreleased]

## [0.1.0] - 2026-12-10

### Added

- Initial baseline.
";
            let doc = parse_changelog(base);
            let target = SemVer { major: 0, minor: minor + 1, patch, pre: Vec::new(), build: None };
            let frag = ChangeFragment {
                id: "item".to_string(),
                file_path: ".changes/item.md".to_string(),
                category: ChangeCategory::Added,
                bump: super::super::semver::BumpLevel::Minor,
                adrs: Vec::new(),
                summary,
                line_start: 1,
            };
            let rendered = promote_unreleased_to_version(&doc, &target, "2026-12-15", &[frag], &[], Some("https://github.com/brandon-fox/adrkeep"));
            let reparsed = parse_changelog(&rendered);
            prop_assert!(reparsed.errors.is_empty(), "errors: {:?}", reparsed.errors);
            prop_assert_eq!(reparsed.releases.len(), 2);
            prop_assert_eq!(reparsed.releases[0].version.clone(), target);
        }
    }
}
