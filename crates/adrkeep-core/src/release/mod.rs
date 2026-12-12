pub mod changelog;
pub mod changes;
pub mod gates;
pub mod manifests;
pub mod semver;

use std::fs;
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::config::ResolvedConfig;
use crate::git::GitClient;
use crate::parser::writer::atomic_write_str;

use changelog::{
    extract_release_notes, parse_changelog, promote_unreleased_to_version, ChangeCategory,
    UnreleasedCounts,
};
use changes::{
    add_change_fragment, analyze_commits, commits_to_changelog_entries, load_change_fragments,
    ChangeFragmentSummary, CommitAnalysisSummary,
};
use gates::{evaluate_context, GateCheckResult, GateOptions, ReleaseGateMode};
use manifests::{
    render_updated_cargo_lock, render_updated_cargo_toml, render_updated_pyproject_toml,
    ManifestSnapshot,
};
use semver::{BumpLevel, SemVer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseAction {
    ChangelogAdd,
    ChangelogStatus,
    ChangelogNotes,
    ReleaseGates,
    ReleaseCut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseReport {
    pub action: ReleaseAction,
    pub mode: Option<ReleaseGateMode>,
    pub ready: bool,
    pub current_version: Option<String>,
    pub target_version: Option<String>,
    pub latest_tag: Option<String>,
    pub recommended_bump: BumpLevel,
    pub dry_run: bool,
    pub pending_fragments: Vec<ChangeFragmentSummary>,
    pub unreleased_counts: Option<UnreleasedCounts>,
    pub commit_summary: Option<CommitAnalysisSummary>,
    pub release_notes: Option<String>,
    pub affected_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub git_commit: Option<String>,
    pub git_tag: Option<String>,
    pub gates: Vec<GateCheckResult>,
}

#[derive(Debug, Clone, Default)]
pub struct CutOptions {
    pub target_spec: String,
    pub release_date: Option<String>,
    pub from_commits: bool,
    pub allow_empty: bool,
    pub allow_dirty: bool,
    pub allow_branch: bool,
    pub no_git: bool,
    pub dry_run: bool,
    pub commit: bool,
    pub tag: bool,
}

pub fn add_changelog_entry(
    repo_root: &Path,
    category: ChangeCategory,
    bump: Option<BumpLevel>,
    adrs: &[String],
    summary: &str,
    slug: Option<&str>,
) -> Result<ReleaseReport, String> {
    let manifest = ManifestSnapshot::load(repo_root);
    let frag = add_change_fragment(repo_root, category, bump, adrs, summary, slug)?;
    let (all_frags, _) = load_change_fragments(repo_root);
    let max_bump = all_frags
        .iter()
        .map(|f| f.bump)
        .max()
        .unwrap_or(BumpLevel::None);

    Ok(ReleaseReport {
        action: ReleaseAction::ChangelogAdd,
        mode: None,
        ready: true,
        current_version: manifest.cargo_raw_version,
        target_version: None,
        latest_tag: None,
        recommended_bump: max_bump,
        dry_run: false,
        pending_fragments: all_frags.iter().map(|f| f.to_summary()).collect(),
        unreleased_counts: None,
        commit_summary: None,
        release_notes: None,
        affected_files: vec![frag.file_path],
        removed_files: Vec::new(),
        git_commit: None,
        git_tag: None,
        gates: Vec::new(),
    })
}

pub fn changelog_status(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    diff_base: Option<&str>,
    require_entry: bool,
    since_tag: Option<&str>,
    no_git: bool,
) -> ReleaseReport {
    let opts = GateOptions {
        mode: Some(ReleaseGateMode::Ci),
        target_version: None,
        verify_tag: None,
        from_commits: true,
        allow_empty: false,
        allow_dirty: true,
        allow_branch: true,
        no_git,
        require_change_entry: require_entry,
        diff_base: diff_base.map(ToString::to_string),
    };
    let mut ctx = evaluate_context(repo_root, cfg, &opts);

    if let Some(explicit_tag) = since_tag {
        let git = GitClient::new(repo_root);
        if !no_git && git.is_inside_work_tree() {
            if let Ok(msgs) = git.commit_messages_since(Some(explicit_tag)) {
                ctx.latest_tag = Some(explicit_tag.to_string());
                ctx.commit_summary = ctx
                    .current_version
                    .as_ref()
                    .map(|cur| analyze_commits(cur, &msgs, Some(explicit_tag.to_string())));
                let frag_bump = ctx
                    .fragments
                    .iter()
                    .map(|f| f.bump)
                    .max()
                    .unwrap_or(BumpLevel::None);
                let c_bump = ctx
                    .commit_summary
                    .as_ref()
                    .map(|c| c.recommended_bump)
                    .unwrap_or(BumpLevel::None);
                ctx.recommended_bump = frag_bump.max(c_bump);
            }
        }
    }

    let gates = gates::filter_changelog_status_gates(ctx.gates);
    let unreleased_counts = ctx
        .changelog
        .as_ref()
        .map(|doc| UnreleasedCounts::from_entries(&doc.unreleased_entries));
    let ready = gates.iter().all(|g| g.passed);

    ReleaseReport {
        action: ReleaseAction::ChangelogStatus,
        mode: Some(ctx.mode),
        ready,
        current_version: ctx.current_version.map(|v| v.to_string()),
        target_version: None,
        latest_tag: ctx.latest_tag,
        recommended_bump: ctx.recommended_bump,
        dry_run: false,
        pending_fragments: ctx.fragments.iter().map(|f| f.to_summary()).collect(),
        unreleased_counts,
        commit_summary: ctx.commit_summary,
        release_notes: None,
        affected_files: Vec::new(),
        removed_files: Vec::new(),
        git_commit: None,
        git_tag: None,
        gates,
    }
}

pub fn changelog_notes(repo_root: &Path, version: Option<&str>) -> Result<ReleaseReport, String> {
    let manifest = ManifestSnapshot::load(repo_root);
    let changelog_raw = fs::read_to_string(repo_root.join("CHANGELOG.md"))
        .map_err(|e| format!("Failed to read CHANGELOG.md: {e}"))?;
    let doc = parse_changelog(&changelog_raw);
    if !doc.errors.is_empty() {
        return Err(format!(
            "CHANGELOG.md has parse errors (line {}): {}",
            doc.errors[0].0, doc.errors[0].1
        ));
    }

    let target_ver = match version {
        Some(v) => {
            let clean = v.trim().strip_prefix('v').unwrap_or(v.trim());
            SemVer::parse(clean)?
        }
        None => manifest.cargo_version.clone().ok_or_else(|| {
            "Could not infer version from Cargo.toml; pass `--version X.Y.Z`.".to_string()
        })?,
    };

    let notes = extract_release_notes(&doc, &target_ver).ok_or_else(|| {
        format!("No release notes section found for version '{target_ver}' in CHANGELOG.md.")
    })?;

    Ok(ReleaseReport {
        action: ReleaseAction::ChangelogNotes,
        mode: None,
        ready: true,
        current_version: manifest.cargo_raw_version,
        target_version: Some(target_ver.to_string()),
        latest_tag: None,
        recommended_bump: BumpLevel::None,
        dry_run: false,
        pending_fragments: Vec::new(),
        unreleased_counts: Some(UnreleasedCounts::from_entries(&doc.unreleased_entries)),
        commit_summary: None,
        release_notes: Some(notes),
        affected_files: Vec::new(),
        removed_files: Vec::new(),
        git_commit: None,
        git_tag: None,
        gates: Vec::new(),
    })
}

pub fn check_release_gates(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    opts: &GateOptions,
) -> ReleaseReport {
    let ctx = evaluate_context(repo_root, cfg, opts);
    let ready = ctx.gates.iter().all(|g| g.passed);
    let unreleased_counts = ctx
        .changelog
        .as_ref()
        .map(|doc| UnreleasedCounts::from_entries(&doc.unreleased_entries));

    ReleaseReport {
        action: ReleaseAction::ReleaseGates,
        mode: Some(ctx.mode),
        ready,
        current_version: ctx.current_version.map(|v| v.to_string()),
        target_version: ctx.target_version.map(|v| v.to_string()),
        latest_tag: ctx.latest_tag,
        recommended_bump: ctx.recommended_bump,
        dry_run: false,
        pending_fragments: ctx.fragments.iter().map(|f| f.to_summary()).collect(),
        unreleased_counts,
        commit_summary: ctx.commit_summary,
        release_notes: None,
        affected_files: Vec::new(),
        removed_files: Vec::new(),
        git_commit: None,
        git_tag: None,
        gates: ctx.gates,
    }
}

pub fn cut_release(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    opts: &CutOptions,
) -> Result<ReleaseReport, String> {
    let release_date = match opts.release_date.as_deref() {
        Some(raw) => {
            NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
                .map_err(|_| format!("Invalid release date '{raw}'; expected YYYY-MM-DD."))?;
            raw.trim().to_string()
        }
        None => chrono::Local::now()
            .date_naive()
            .format("%Y-%m-%d")
            .to_string(),
    };

    let gate_opts = GateOptions {
        mode: Some(ReleaseGateMode::PreCut),
        target_version: Some(opts.target_spec.clone()),
        verify_tag: None,
        from_commits: opts.from_commits,
        allow_empty: opts.allow_empty,
        allow_dirty: opts.allow_dirty,
        allow_branch: opts.allow_branch,
        no_git: opts.no_git,
        require_change_entry: false,
        diff_base: None,
    };

    let ctx = evaluate_context(repo_root, cfg, &gate_opts);
    let all_passed = ctx.gates.iter().all(|g| g.passed);
    let unreleased_counts = ctx
        .changelog
        .as_ref()
        .map(|doc| UnreleasedCounts::from_entries(&doc.unreleased_entries));

    if !all_passed {
        return Ok(ReleaseReport {
            action: ReleaseAction::ReleaseCut,
            mode: Some(ReleaseGateMode::PreCut),
            ready: false,
            current_version: ctx.current_version.map(|v| v.to_string()),
            target_version: ctx.target_version.map(|v| v.to_string()),
            latest_tag: ctx.latest_tag,
            recommended_bump: ctx.recommended_bump,
            dry_run: opts.dry_run,
            pending_fragments: ctx.fragments.iter().map(|f| f.to_summary()).collect(),
            unreleased_counts,
            commit_summary: ctx.commit_summary,
            release_notes: None,
            affected_files: Vec::new(),
            removed_files: Vec::new(),
            git_commit: None,
            git_tag: None,
            gates: ctx.gates,
        });
    }

    let current_ver = ctx
        .current_version
        .as_ref()
        .ok_or_else(|| "Cargo.toml version missing.".to_string())?;
    let target_ver = ctx
        .target_version
        .as_ref()
        .ok_or_else(|| "Target version failed to resolve.".to_string())?;
    let doc = ctx
        .changelog
        .as_ref()
        .ok_or_else(|| "CHANGELOG.md missing.".to_string())?;

    let extra_entries = if opts.from_commits {
        commits_to_changelog_entries(current_ver, &ctx.commit_messages)
    } else {
        Vec::new()
    };

    let next_changelog = promote_unreleased_to_version(
        doc,
        target_ver,
        &release_date,
        &ctx.fragments,
        &extra_entries,
        ctx.manifest.cargo_repo_url.as_deref(),
    );
    let reparsed_next = parse_changelog(&next_changelog);
    let release_notes = extract_release_notes(&reparsed_next, target_ver);

    let cargo_raw = fs::read_to_string(repo_root.join("Cargo.toml"))
        .map_err(|e| format!("Failed to read Cargo.toml: {e}"))?;
    let lock_raw = fs::read_to_string(repo_root.join("Cargo.lock"))
        .map_err(|e| format!("Failed to read Cargo.lock: {e}"))?;
    let py_raw = fs::read_to_string(repo_root.join("pyproject.toml"))
        .map_err(|e| format!("Failed to read pyproject.toml: {e}"))?;

    let next_cargo = render_updated_cargo_toml(&cargo_raw, target_ver)?;
    let next_lock = render_updated_cargo_lock(&lock_raw, target_ver)?;
    let next_py = render_updated_pyproject_toml(&py_raw, target_ver)?;

    let affected_files = vec![
        "CHANGELOG.md".to_string(),
        "Cargo.toml".to_string(),
        "Cargo.lock".to_string(),
        "pyproject.toml".to_string(),
    ];
    let removed_files: Vec<String> = ctx.fragments.iter().map(|f| f.file_path.clone()).collect();

    if opts.dry_run {
        return Ok(ReleaseReport {
            action: ReleaseAction::ReleaseCut,
            mode: Some(ReleaseGateMode::PreCut),
            ready: true,
            current_version: Some(current_ver.to_string()),
            target_version: Some(target_ver.to_string()),
            latest_tag: ctx.latest_tag,
            recommended_bump: ctx.recommended_bump,
            dry_run: true,
            pending_fragments: ctx.fragments.iter().map(|f| f.to_summary()).collect(),
            unreleased_counts,
            commit_summary: ctx.commit_summary,
            release_notes,
            affected_files,
            removed_files,
            git_commit: None,
            git_tag: None,
            gates: ctx.gates,
        });
    }

    atomic_write_str(&repo_root.join("CHANGELOG.md"), &next_changelog)
        .map_err(|e| format!("Failed to write CHANGELOG.md: {e}"))?;
    atomic_write_str(&repo_root.join("Cargo.toml"), &next_cargo)
        .map_err(|e| format!("Failed to write Cargo.toml: {e}"))?;
    atomic_write_str(&repo_root.join("Cargo.lock"), &next_lock)
        .map_err(|e| format!("Failed to write Cargo.lock: {e}"))?;
    atomic_write_str(&repo_root.join("pyproject.toml"), &next_py)
        .map_err(|e| format!("Failed to write pyproject.toml: {e}"))?;

    for rem in &removed_files {
        let p = repo_root.join(rem);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| format!("Failed to remove '{rem}': {e}"))?;
        }
    }

    let mut git_commit = None;
    let mut git_tag = None;
    if !opts.no_git && (opts.commit || opts.tag) {
        let git = GitClient::new(repo_root);
        let mut stage_refs: Vec<std::path::PathBuf> = affected_files
            .iter()
            .map(std::path::PathBuf::from)
            .collect();
        stage_refs.extend(removed_files.iter().map(std::path::PathBuf::from));
        let path_slices: Vec<&Path> = stage_refs.iter().map(|p| p.as_path()).collect();
        git.stage_paths(&path_slices)
            .map_err(|e| format!("Failed to stage release cut files: {e}"))?;

        if opts.commit {
            let msg = format!("chore(release): cut v{target_ver}");
            let sha = git
                .commit(&msg)
                .map_err(|e| format!("Failed to commit release cut: {e}"))?;
            git_commit = Some(sha);
        }
        if opts.tag {
            let tag_name = format!("v{target_ver}");
            git.create_annotated_tag(&tag_name, &format!("Release {tag_name}"))
                .map_err(|e| format!("Failed to create tag '{tag_name}': {e}"))?;
            git_tag = Some(tag_name);
        }
    }

    Ok(ReleaseReport {
        action: ReleaseAction::ReleaseCut,
        mode: Some(ReleaseGateMode::PreCut),
        ready: true,
        current_version: Some(current_ver.to_string()),
        target_version: Some(target_ver.to_string()),
        latest_tag: ctx.latest_tag,
        recommended_bump: ctx.recommended_bump,
        dry_run: false,
        pending_fragments: Vec::new(),
        unreleased_counts: Some(UnreleasedCounts {
            added: 0,
            changed: 0,
            deprecated: 0,
            removed: 0,
            fixed: 0,
            security: 0,
            total: 0,
        }),
        commit_summary: ctx.commit_summary,
        release_notes,
        affected_files,
        removed_files,
        git_commit,
        git_tag,
        gates: ctx.gates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::init_repo;
    use crate::models::FormatVersion;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn setup_release_repo() -> (TempDir, ResolvedConfig) {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        let git = GitClient::new(root);
        git.init("main").expect("git init");
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/adrkeep-core\"]\nresolver = \"2\"\n\n[workspace.package]\nversion = \"0.1.0\"\nrepository = \"https://github.com/brandon-fox/adrkeep\"\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
        )
        .unwrap();
        fs::write(
            root.join("Cargo.lock"),
            "version = 3\n\n[[package]]\nname = \"adrkeep-core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            root.join("pyproject.toml"),
            "[project]\nname = \"adrkeep\"\nversion = \"0.1.0\"\ndependencies = []\n\n[tool.maturin]\nbindings = \"bin\"\n",
        )
        .unwrap();
        fs::write(
            root.join("CHANGELOG.md"),
            "# Changelog\n\n## [Unreleased]\n\n## [0.1.0] - 2026-12-10\n\n### Added\n\n- Initial release.\n",
        )
        .unwrap();

        let cfg = ResolvedConfig::load(root, &BTreeMap::new()).expect("cfg");
        init_repo(root, &cfg, FormatVersion::V2Frontmatter, true).expect("init");
        (dir, cfg)
    }

    #[test]
    fn unit_release_gates_and_dry_run_do_not_mutate_disk() {
        let (dir, cfg) = setup_release_repo();
        let root = dir.path();

        let gate_report = check_release_gates(
            root,
            &cfg,
            &GateOptions {
                mode: Some(ReleaseGateMode::VerifyCut),
                no_git: true,
                ..Default::default()
            },
        );
        assert!(gate_report.ready, "gates: {:?}", gate_report.gates);

        add_changelog_entry(
            root,
            ChangeCategory::Added,
            Some(BumpLevel::Minor),
            &["0000".to_string()],
            "Add release cut preview.",
            None,
        )
        .expect("add entry");

        let dry = cut_release(
            root,
            &cfg,
            &CutOptions {
                target_spec: "minor".to_string(),
                release_date: Some("2026-12-12".to_string()),
                no_git: true,
                dry_run: true,
                ..Default::default()
            },
        )
        .expect("dry cut");
        assert!(dry.ready);
        assert!(dry.dry_run);
        assert_eq!(dry.target_version.as_deref(), Some("0.2.0"));
        assert!(fs::read_to_string(root.join("Cargo.toml"))
            .unwrap()
            .contains("0.1.0"));
    }
}
