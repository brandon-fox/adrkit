//! Scenario tests for the read-only release gates (REL001-REL010) against real git repos.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

use super::gates::{GateOptions, ReleaseGateMode};
use super::*;
use crate::lifecycle::init_repo;
use crate::models::FormatVersion;

const CARGO: &str = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.1.0\"\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n";
const LOCK: &str = "version = 3\n\n[[package]]\nname = \"adrkeep-core\"\nversion = \"0.1.0\"\n";
const PYPROJECT: &str = "[project]\nname = \"adrkeep\"\nversion = \"0.1.0\"\ndependencies = []\n\n[tool.maturin]\nbindings = \"bin\"\n";
const RP_CONFIG: &str = r#"{"packages":{".":{"package-name":"adrkeep","extra-files":[{"type":"toml","path":"Cargo.toml","jsonpath":"$.workspace.package.version"},{"type":"toml","path":"pyproject.toml","jsonpath":"$.project.version"},{"type":"toml","path":"Cargo.lock","jsonpath":"$.package[0].version"}]}}}"#;

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        // Contributors with signing enabled must not need a key for fixture commits.
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", "commit.gpgsign")
        .env("GIT_CONFIG_VALUE_0", "false")
        .env("GIT_CONFIG_KEY_1", "tag.gpgsign")
        .env("GIT_CONFIG_VALUE_1", "false")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit(root: &Path, msg: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", msg]);
}

/// A consistent repo at 0.1.0 with an ADR index, committed on `main`.
fn repo() -> (TempDir, ResolvedConfig) {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path();
    fs::write(root.join("Cargo.toml"), CARGO).expect("w");
    fs::write(root.join("Cargo.lock"), LOCK).expect("w");
    fs::write(root.join("pyproject.toml"), PYPROJECT).expect("w");
    fs::write(root.join("release-please-config.json"), RP_CONFIG).expect("w");
    fs::write(
        root.join(".release-please-manifest.json"),
        r#"{".": "0.1.0"}"#,
    )
    .expect("w");
    let cfg = ResolvedConfig::load(root, &BTreeMap::new()).expect("cfg");
    init_repo(root, &cfg, FormatVersion::V2Frontmatter, false).expect("init");
    git(root, &["init", "-q", "-b", "main"]);
    commit(root, "chore: initial");
    (dir, cfg)
}

fn run(root: &Path, cfg: &ResolvedConfig, opts: GateOptions) -> ReleaseReport {
    check_release_gates(root, cfg, &opts)
}

fn gate<'a>(r: &'a ReleaseReport, id: &str) -> &'a gates::GateCheckResult {
    r.gates
        .iter()
        .find(|g| g.gate_id == id)
        .unwrap_or_else(|| panic!("{id} missing: {r:#?}"))
}

fn mode(m: ReleaseGateMode) -> GateOptions {
    GateOptions {
        mode: Some(m),
        ..GateOptions::default()
    }
}

#[test]
fn mode_parse_accepts_aliases() {
    for (raw, want) in [
        ("ci", ReleaseGateMode::Ci),
        ("Pre-Cut", ReleaseGateMode::PreCut),
        ("pre_cut", ReleaseGateMode::PreCut),
        ("precut", ReleaseGateMode::PreCut),
        ("verify-cut", ReleaseGateMode::VerifyCut),
        ("verify_cut", ReleaseGateMode::VerifyCut),
        ("verifycut", ReleaseGateMode::VerifyCut),
        (" tag ", ReleaseGateMode::Tag),
    ] {
        assert_eq!(ReleaseGateMode::parse(raw), Some(want), "{raw}");
    }
    assert_eq!(ReleaseGateMode::parse("nope"), None);
}

#[test]
fn clean_repo_passes_ci_and_status() {
    let (dir, cfg) = repo();
    let r = run(dir.path(), &cfg, mode(ReleaseGateMode::Ci));
    assert!(r.ready, "{r:#?}");
    let s = release_status(dir.path(), &cfg, None, true, false);
    assert!(s.ready, "{s:#?}");
    assert!(gate(&s, "REL008").passed);
}

#[test]
fn pre_cut_target_validation() {
    let (dir, cfg) = repo();
    let root = dir.path();
    git(root, &["tag", "v0.1.0"]);
    commit(root, "feat!: thing");
    let with = |t: &str| GateOptions {
        mode: Some(ReleaseGateMode::PreCut),
        target_version: Some(t.to_string()),
        ..GateOptions::default()
    };
    // Invalid spec, not monotonic, not PEP 440, below required bump, then a valid target.
    assert!(!gate(&run(root, &cfg, with("garbage")), "REL004").passed);
    assert!(!gate(&run(root, &cfg, with("0.1.0")), "REL004").passed);
    assert!(!gate(&run(root, &cfg, with("0.2.0-weird.1")), "REL004").passed);
    assert!(!gate(&run(root, &cfg, with("0.1.1")), "REL004").passed);
    let ok = run(root, &cfg, with("minor"));
    assert!(gate(&ok, "REL004").passed, "{ok:#?}");
    assert!(gate(&ok, "REL010").passed);
    // Without an explicit target the recommended bump is used.
    let auto = run(root, &cfg, mode(ReleaseGateMode::PreCut));
    assert_eq!(auto.target_version.as_deref(), Some("0.2.0"));
    // An existing tag at the target collides.
    git(root, &["tag", "v0.2.0"]);
    let collide = run(root, &cfg, with("0.2.0"));
    assert!(!gate(&collide, "REL004").passed);
    assert!(!gate(&collide, "REL010").passed);
}

#[test]
fn pre_cut_without_changes_and_allow_empty() {
    let (dir, cfg) = repo();
    let root = dir.path();
    git(root, &["tag", "v0.1.0"]);
    let r = run(root, &cfg, mode(ReleaseGateMode::PreCut));
    assert!(!gate(&r, "REL003").passed);
    assert!(gate(&r, "REL004").passed, "no target, no bump");
    let r = run(
        root,
        &cfg,
        GateOptions {
            mode: Some(ReleaseGateMode::PreCut),
            allow_empty: true,
            since_tag: Some("v0.1.0".into()),
            ..GateOptions::default()
        },
    );
    assert!(gate(&r, "REL003").passed);
}

#[test]
fn pre_cut_bad_since_tag_fails_history_gates() {
    let (dir, cfg) = repo();
    let r = run(
        dir.path(),
        &cfg,
        GateOptions {
            mode: Some(ReleaseGateMode::PreCut),
            since_tag: Some("v9.9.9".into()),
            require_conventional: true,
            ..GateOptions::default()
        },
    );
    assert!(!gate(&r, "REL003").passed);
    assert!(!gate(&r, "REL008").passed);
}

#[test]
fn no_manifest_version_fails_relative_target_and_monotonicity() {
    let (dir, cfg) = repo();
    let root = dir.path();
    fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = []\n").expect("w");
    let r = run(
        root,
        &cfg,
        GateOptions {
            mode: Some(ReleaseGateMode::PreCut),
            target_version: Some("minor".into()),
            no_git: true,
            ..GateOptions::default()
        },
    );
    assert!(!gate(&r, "REL001").passed);
    assert!(!gate(&r, "REL004").passed);
    assert!(!gate(&r, "REL007").passed, "unsafe forbid lint missing");
    assert_eq!(
        gate(&r, "REL009").severity,
        crate::models::AuditSeverity::Info
    );
    let r = run(
        root,
        &cfg,
        GateOptions {
            mode: Some(ReleaseGateMode::PreCut),
            target_version: Some("1.0.0".into()),
            no_git: true,
            ..GateOptions::default()
        },
    );
    assert_eq!(r.target_version.as_deref(), Some("1.0.0"));
    let r = run(
        root,
        &cfg,
        GateOptions {
            no_git: true,
            ..mode(ReleaseGateMode::Tag)
        },
    );
    assert!(!gate(&r, "REL004").passed);
}

#[test]
fn verify_cut_and_tag_modes() {
    let (dir, cfg) = repo();
    let root = dir.path();
    git(root, &["tag", "v0.1.0"]);
    let r = run(root, &cfg, mode(ReleaseGateMode::VerifyCut));
    assert!(r.ready, "{r:#?}");
    let tagged = |t: &str, m: ReleaseGateMode| GateOptions {
        mode: Some(m),
        verify_tag: Some(t.to_string()),
        ..GateOptions::default()
    };
    assert!(
        gate(
            &run(root, &cfg, tagged("v0.1.0", ReleaseGateMode::Tag)),
            "REL010"
        )
        .passed
    );
    for bad in ["not-a-version", "v0.9.0"] {
        assert!(
            !gate(
                &run(root, &cfg, tagged(bad, ReleaseGateMode::VerifyCut)),
                "REL010"
            )
            .passed,
            "{bad}"
        );
    }
    // A matching version whose tag is missing, then a tag that is not at HEAD.
    fs::write(root.join("Cargo.toml"), CARGO.replace("0.1.0", "0.1.1")).expect("w");
    fs::write(root.join("Cargo.lock"), LOCK.replace("0.1.0", "0.1.1")).expect("w");
    fs::write(
        root.join("pyproject.toml"),
        PYPROJECT.replace("0.1.0", "0.1.1"),
    )
    .expect("w");
    fs::write(
        root.join(".release-please-manifest.json"),
        r#"{".": "0.1.1"}"#,
    )
    .expect("w");
    commit(root, "fix: bump");
    assert!(
        !gate(
            &run(root, &cfg, tagged("v0.1.1", ReleaseGateMode::VerifyCut)),
            "REL010"
        )
        .passed
    );
    git(root, &["tag", "v0.1.1", "HEAD~1"]);
    let r = run(root, &cfg, tagged("v0.1.1", ReleaseGateMode::VerifyCut));
    assert!(!gate(&r, "REL010").passed, "tag is not at HEAD");
    // A breaking change since the previous release needs at least a minor bump on 0.x.
    git(root, &["tag", "-d", "v0.1.1"]);
    commit(root, "feat!: new thing");
    let r = run(root, &cfg, mode(ReleaseGateMode::VerifyCut));
    assert!(!gate(&r, "REL004").passed, "{r:#?}");
}

#[test]
fn tag_reachability_requires_base_or_release_branch() {
    let (dir, cfg) = repo();
    let root = dir.path();
    git(root, &["checkout", "-q", "-b", "topic"]);
    commit(root, "fix: on topic");
    git(root, &["tag", "v0.1.0"]);
    let opts = GateOptions {
        mode: Some(ReleaseGateMode::Tag),
        verify_tag: Some("v0.1.0".into()),
        allow_branch: true,
        ..GateOptions::default()
    };
    assert!(!gate(&run(root, &cfg, opts.clone()), "REL010").passed);
    git(root, &["branch", "-q", "-m", "main", "old-main"]);
    assert!(!gate(&run(root, &cfg, opts), "REL010").passed);
}

#[test]
fn hygiene_dirty_tree_wrong_branch_and_non_git() {
    let (dir, cfg) = repo();
    let root = dir.path();
    fs::write(root.join("scratch.txt"), "x").expect("w");
    git(root, &["checkout", "-q", "-b", "topic"]);
    let r = run(root, &cfg, mode(ReleaseGateMode::PreCut));
    let rel009 = gate(&r, "REL009");
    assert!(!rel009.passed);
    assert!(rel009.message.contains("uncommitted") && rel009.message.contains("topic"));

    let plain = TempDir::new().expect("tempdir");
    let cfg2 = ResolvedConfig::load(plain.path(), &BTreeMap::new()).expect("cfg");
    let r = run(
        plain.path(),
        &cfg2,
        GateOptions {
            require_conventional: true,
            ..mode(ReleaseGateMode::PreCut)
        },
    );
    assert!(!gate(&r, "REL009").passed);
    assert!(!gate(&r, "REL008").passed);
    assert!(!gate(&r, "REL006").passed, "index missing");
}

#[test]
fn conventional_commit_check_and_governance_failures() {
    let (dir, cfg) = repo();
    let root = dir.path();
    git(root, &["tag", "v0.1.0"]);
    commit(root, "wip stuff");
    let r = release_status(root, &cfg, None, true, false);
    assert!(!gate(&r, "REL008").passed);

    // A stale index and an invalid ADR fail REL005/REL006.
    let adr = root.join(&cfg.records_dir);
    fs::write(adr.join("0001-broken.md"), "no frontmatter here\n").expect("w");
    let r = run(
        root,
        &cfg,
        GateOptions {
            no_git: true,
            ..mode(ReleaseGateMode::Ci)
        },
    );
    assert!(!gate(&r, "REL005").passed);
    assert!(!gate(&r, "REL006").passed);
    fs::remove_file(adr.join("0001-broken.md")).expect("rm");
    fs::write(adr.join("index.md"), "stale\n").expect("w");
    let r = run(
        root,
        &cfg,
        GateOptions {
            no_git: true,
            ..mode(ReleaseGateMode::Ci)
        },
    );
    assert!(!gate(&r, "REL006").passed);
}

#[test]
fn supply_chain_violations_are_reported() {
    let (dir, cfg) = repo();
    let root = dir.path();
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = \"adrkeep\"\nversion = \"0.1.0\"\ndependencies = [\"x\"]\n\n[tool.maturin]\nbindings = \"pyo3\"\n",
    )
    .expect("w");
    fs::write(
        root.join("Cargo.lock"),
        format!("{LOCK}\n[[package]]\nname = \"openssl-sys\"\nversion = \"0.9.0\"\n"),
    )
    .expect("w");
    let r = run(
        root,
        &cfg,
        GateOptions {
            no_git: true,
            ..mode(ReleaseGateMode::Ci)
        },
    );
    let rel007 = gate(&r, "REL007");
    assert!(!rel007.passed);
    assert!(rel007.message.contains("dependencies") && rel007.message.contains("bindings"));
}
