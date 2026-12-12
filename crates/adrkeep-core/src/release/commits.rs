//! Read-only Conventional Commit analysis used to recommend the next SemVer bump.
//!
//! release-please owns the actual release PR, `CHANGELOG.md`, tags, and publishing; this
//! module only mirrors its bump rules so gates can verify intent without mutating anything.

use serde::{Deserialize, Serialize};

use super::semver::{breaking_bump_for, BumpLevel, SemVer};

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
    pub conventional: bool,
    pub bump: BumpLevel,
}

pub fn classify_commit(current: &SemVer, message: &str) -> ParsedCommit {
    let mut lines = message.lines();
    let subject = lines.next().unwrap_or("").trim().to_string();
    let body = lines.collect::<Vec<_>>().join("\n");
    let has_breaking_footer =
        body.contains("BREAKING CHANGE:") || body.contains("BREAKING-CHANGE:");

    let Some((header_left, _)) = subject.split_once(':') else {
        let bump = if has_breaking_footer {
            breaking_bump_for(current)
        } else {
            BumpLevel::None
        };
        return ParsedCommit {
            subject,
            conventional: false,
            bump,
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
    let conventional = !commit_type.is_empty()
        && commit_type
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '-');
    let breaking = bang || has_breaking_footer;
    let base_bump = match commit_type.as_str() {
        "feat" if current.major == 0 => BumpLevel::Patch,
        "feat" => BumpLevel::Minor,
        "fix" | "perf" | "revert" => BumpLevel::Patch,
        _ => BumpLevel::None,
    };
    let bump = if breaking {
        base_bump.max(breaking_bump_for(current))
    } else {
        base_bump
    };
    ParsedCommit {
        subject,
        conventional,
        bump,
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

/// Returns the subjects of commits that are not Conventional Commits (merge commits ignored).
pub fn non_conventional_subjects(current: &SemVer, messages: &[String]) -> Vec<String> {
    messages
        .iter()
        .map(|m| classify_commit(current, m))
        .filter(|p| !p.conventional && !p.subject.starts_with("Merge "))
        .map(|p| p.subject)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conventional_commit_bump_rules_match_release_please_pre_major() {
        let v01 = SemVer::parse("0.1.0").unwrap();
        let v10 = SemVer::parse("1.0.0").unwrap();
        let msgs = vec![
            "chore: update formatting".to_string(),
            "fix(parser): handle empty file".to_string(),
            "feat: add gates".to_string(),
        ];
        let s = analyze_commits(&v01, &msgs, Some("v0.1.0".into()));
        assert_eq!(s.recommended_bump, BumpLevel::Patch);
        assert_eq!(s.releasable_commits, 2);
        assert_eq!(
            analyze_commits(&v10, &msgs, None).recommended_bump,
            BumpLevel::Minor
        );

        let breaking = vec!["feat!: drop adr binary".to_string()];
        assert_eq!(
            analyze_commits(&v01, &breaking, None).recommended_bump,
            BumpLevel::Minor
        );
        assert_eq!(
            analyze_commits(&v10, &breaking, None).recommended_bump,
            BumpLevel::Major
        );
        let footer = vec!["fix: x\n\nBREAKING CHANGE: y".to_string()];
        assert_eq!(
            analyze_commits(&v10, &footer, None).recommended_bump,
            BumpLevel::Major
        );
    }

    #[test]
    fn detects_non_conventional_subjects() {
        let v = SemVer::parse("0.1.0").unwrap();
        let msgs = vec![
            "Merge pull request #1".to_string(),
            "docs: fix links".to_string(),
            "Fixed stuff".to_string(),
        ];
        assert_eq!(non_conventional_subjects(&v, &msgs), vec!["Fixed stuff"]);
    }
}
