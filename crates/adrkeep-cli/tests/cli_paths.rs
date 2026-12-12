#![forbid(unsafe_code)]
//! Exit codes and output for the supported and experimental CLI commands (ADR-0008) in text
//! mode, JSON mode, and their error paths. Deferred features (SARIF, migrate, fleet, extra
//! archetypes) are deliberately not exercised here.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_adrkeep")
}

/// Fixed identity, and no signing so contributors with `commit.gpgsign` need no key.
fn git_env(cmd: &mut Command) -> &mut Command {
    cmd.env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", "commit.gpgsign")
        .env("GIT_CONFIG_VALUE_0", "false")
        .env("GIT_CONFIG_KEY_1", "tag.gpgsign")
        .env("GIT_CONFIG_VALUE_1", "false")
}

fn git(root: &Path, args: &[&str]) {
    let out = git_env(Command::new("git").args(args).current_dir(root))
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn run_as(root: &Path, persona: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.arg("--repo-root")
        .arg(root)
        .args(args)
        .current_dir(root)
        .env("ADRKEEP_NON_INTERACTIVE", "1")
        .env_remove("EDITOR")
        .env_remove("VISUAL");
    for (k, _) in std::env::vars() {
        if k.starts_with("ADR_") || k == "ADRKEEP_INVOKED_AS" {
            cmd.env_remove(k);
        }
    }
    git_env(&mut cmd);
    if let Some(p) = persona {
        cmd.env("ADRKEEP_INVOKED_AS", p);
    }
    cmd.output().expect("adrkeep runs")
}

/// Runs `adrkeep` and asserts the exit code; returns stdout + stderr.
fn expect(root: &Path, args: &[&str], code: i32) -> String {
    expect_as(root, None, args, code)
}

fn expect_as(root: &Path, persona: Option<&str>, args: &[&str], code: i32) -> String {
    let out = run_as(root, persona, args);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        out.status.code(),
        Some(code),
        "adrkeep {args:?} ({persona:?}):\n{text}"
    );
    text
}

/// Initializes git on `main` (idempotent) and commits everything with `message`.
fn commit_all(root: &Path, message: &str) {
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn v2_repo() -> TempDir {
    let dir = TempDir::new().expect("tempdir");
    expect(dir.path(), &["init", "--format", "v2"], 0);
    dir
}

#[test]
fn lifecycle_in_text_mode() {
    let dir = v2_repo();
    let r = dir.path();
    expect(
        r,
        &["propose", "Use Postgres", "--owner", "@db", "--tag", "data"],
        0,
    );
    expect(r, &["accept"], 0);
    expect(r, &["propose", "Use SQLite"], 0);
    expect(r, &["reject", "XXXX-use-sqlite"], 0);
    expect(r, &["propose", "Use CockroachDB"], 0);
    expect(
        r,
        &["supersede", "1", "XXXX-use-cockroachdb", "--accept"],
        0,
    );
    expect(r, &["propose", "Use Redis"], 0);
    expect(r, &["accept", "XXXX-use-redis"], 0);
    expect(r, &["deprecate", "4", "--reason", "No longer needed"], 0);
    let idx = expect(r, &["index", "--mermaid"], 0);
    assert!(idx.contains("index"), "{idx}");
    expect(r, &["sync"], 0);

    let list = expect(r, &["list"], 0);
    assert!(list.contains("Use Postgres"), "{list}");
    let filtered = expect(r, &["list", "--status", "rejected"], 0);
    assert!(
        filtered.contains("Use SQLite") && !filtered.contains("Use Redis"),
        "{filtered}"
    );
    expect(r, &["list", "--status", "bogus"], 2);
    expect(r, &["list", "--status", "bogus", "--json"], 2);
    expect(r, &["inspect", "1"], 0);
    expect(r, &["inspect", "9999"], 2);

    let audit = expect(r, &["audit"], 0);
    assert!(!audit.is_empty());
    expect(r, &["audit", "--format", "github"], 0);
    expect(r, &["audit", "--format", "json"], 0);
    expect(r, &["audit", "--compat-pyadr"], 0);
    expect(r, &["audit", "--format", "bogus"], 2);
    expect(r, &["pre-merge-checks"], 0);

    let ctx = expect(r, &["context", "src/main.rs"], 0);
    assert!(ctx.contains("ADR Context"), "{ctx}");
    expect(r, &["context", "--json"], 0);
}

#[test]
fn context_markdown_lists_scoped_decisions_and_guardrails() {
    let dir = v2_repo();
    let r = dir.path();
    expect(
        r,
        &[
            "propose",
            "Use Postgres",
            "--affects",
            "src/db/**",
            "--no-branch",
        ],
        0,
    );
    expect(r, &["accept"], 0);
    expect(
        r,
        &[
            "propose",
            "Use CockroachDB",
            "--affects",
            "src/db/**",
            "--no-branch",
        ],
        0,
    );
    expect(
        r,
        &["supersede", "1", "XXXX-use-cockroachdb", "--accept"],
        0,
    );

    let ctx = expect(r, &["context", "src/db/pool.rs"], 0);
    assert!(ctx.contains("# ADR Context"), "{ctx}");
    assert!(ctx.contains("Queried paths: src/db/pool.rs"), "{ctx}");
    assert!(ctx.contains("## Active Decisions (1)"), "{ctx}");
    assert!(ctx.contains("Use CockroachDB"), "{ctx}");
    assert!(ctx.contains("## Do Not Follow Guardrails (1)"), "{ctx}");
    assert!(ctx.contains("[superseded]"), "{ctx}");

    let unrelated = expect(r, &["context", "docs/readme.md"], 0);
    assert!(unrelated.contains("- _None matched._"), "{unrelated}");
    assert!(!unrelated.contains("Do Not Follow"), "{unrelated}");
}

#[test]
fn context_markdown_truncates_within_the_token_budget() {
    let dir = v2_repo();
    let r = dir.path();
    for engine in [
        "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel",
    ] {
        let title = format!("Use {engine} storage engine for the payments ledger");
        expect(
            r,
            &["propose", &title, "--affects", "src/**", "--no-branch"],
            0,
        );
        expect(r, &["accept"], 0);
    }

    let roomy = expect(r, &["context", "src/x.rs", "--token-budget", "2000"], 0);
    assert!(!roomy.contains("[truncated]"), "{roomy}");

    let tiny = expect(r, &["context", "src/x.rs", "--token-budget", "100"], 0);
    let header = tiny.lines().next().expect("header");
    assert!(header.ends_with("[truncated]"), "{tiny}");
    let used: usize = header
        .split("(~")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no token estimate in {header}"));
    assert!(used <= 100, "estimate {used} exceeds budget: {tiny}");
}

#[test]
fn context_diff_reports_its_base_and_rejects_unknown_refs() {
    let dir = v2_repo();
    let r = dir.path();
    commit_all(r, "chore: seed");
    fs::create_dir_all(r.join("src")).expect("mkdir");
    fs::write(r.join("src/lib.rs"), "// change\n").expect("write");

    let ctx = expect(r, &["context", "--diff", "main"], 0);
    assert!(ctx.contains("Diff base: main"), "{ctx}");
    assert!(ctx.contains("src/lib.rs"), "{ctx}");
    expect(r, &["context", "--diff", "no-such-ref"], 2);
}

#[test]
fn lifecycle_error_paths() {
    let dir = v2_repo();
    let r = dir.path();
    expect(r, &["accept"], 2);
    expect(r, &["accept", "--json"], 2);
    expect(r, &["deprecate", "42"], 2);
    expect(r, &["supersede", "1", "2"], 2);
    expect(r, &["propose", "!!!", "--branch"], 2);
    let bad_json = r.join("draft.json");
    fs::write(&bad_json, "{not json").expect("w");
    expect(
        r,
        &[
            "propose",
            "From JSON",
            "--from-json",
            bad_json.to_str().expect("utf8"),
        ],
        2,
    );
    expect(r, &["propose", "Missing", "--from-json", "nope.json"], 2);
    fs::write(
        &bad_json,
        r#"{"context":"C","decision":"D","owners":["@a"]}"#,
    )
    .expect("w");
    expect(
        r,
        &[
            "propose",
            "From JSON",
            "--from-json",
            bad_json.to_str().expect("utf8"),
            "--decider",
            "me",
            "--affects",
            "src/**",
            "--review-after",
            "2099-01-01",
        ],
        0,
    );
    // Git workflow flags need a git repository.
    expect(r, &["propose", "Needs git", "--commit"], 2);
    expect(r, &["accept", "--stage"], 2);
    expect(r, &["commit", "propose"], 2);
}

#[test]
fn git_workflow_branch_stage_commit() {
    let dir = v2_repo();
    let r = dir.path();
    git(r, &["init", "-q", "-b", "main"]);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-q", "-m", "chore: init"]);
    let out = expect(r, &["propose", "Adopt Rust", "--branch", "--commit"], 0);
    assert!(!out.is_empty());
    expect(r, &["accept", "--stage", "--commit"], 0);
    expect(r, &["propose", "Adopt Go", "--stage"], 0);
    expect(
        r,
        &[
            "commit",
            "propose",
            "docs/adr",
            "--message",
            "docs(adr): propose go",
        ],
        0,
    );
    expect(r, &["context", "--diff", "main"], 0);
    expect(r, &["context", "--diff", "HEAD~1"], 2);
}

#[test]
fn git_adr_persona_initializes_git_and_branches() {
    let dir = TempDir::new().expect("tempdir");
    let r = dir.path();
    expect_as(r, Some("git-adr"), &["init"], 0);
    assert!(r.join(".git").exists());
    expect_as(
        r,
        Some("git-adr"),
        &["propose", "Persona Draft", "--no-branch", "--no-stage"],
        0,
    );
    expect_as(r, Some("git-adr"), &["pre-merge-checks"], 1);
}

#[test]
fn config_command_paths() {
    let dir = v2_repo();
    let r = dir.path();
    let list = expect(r, &["config"], 0);
    assert!(
        list.contains("records_dir") || list.contains("docs/adr"),
        "{list}"
    );
    expect(r, &["config", "--json"], 0);
    assert_eq!(
        expect(r, &["config", "get", "base_branch"], 0).trim(),
        "main"
    );
    expect(r, &["config", "get", "base_branch", "--json"], 0);
    expect(r, &["config", "get"], 2);
    expect(r, &["config", "get", "nope"], 2);
    expect(r, &["config", "set", "base_branch"], 2);
    expect(r, &["config", "set", "max_proposed_age_days", "0"], 2);
    expect(r, &["config", "set", "base_branch", "trunk"], 0);
    expect(r, &["config", "set", "base_branch", "trunk", "--json"], 0);
    expect(r, &["config", "list", "extra"], 2);
    expect(r, &["config", "frobnicate"], 2);
    expect(r, &["--records-dir", "../outside", "list"], 2);
    expect(r, &["--records-dir", "../outside", "list", "--json"], 2);

    let py = TempDir::new().expect("tempdir");
    let p = py.path();
    expect_as(p, Some("pyadr"), &["init"], 0);
    expect_as(p, Some("pyadr"), &["config", "records_dir"], 0);
    expect_as(p, Some("pyadr"), &["config", "records_dir", "doc/adr"], 0);
    assert!(fs::read_to_string(p.join(".adr"))
        .expect("ini")
        .contains("records-dir = doc/adr"));
    expect_as(p, Some("pyadr"), &["config", "default_archetype", "x"], 2);
}

#[test]
fn helper_templates_capabilities_schema() {
    let dir = v2_repo();
    let r = dir.path();
    assert_eq!(
        expect(r, &["helper", "title-slug", "Hello World"], 0).trim(),
        "hello-world"
    );
    assert_eq!(
        expect(r, &["helper", "title-lowercase", "Hello"], 0).trim(),
        "hello"
    );
    expect(r, &["helper", "nope", "x"], 2);
    expect(r, &["helper"], 2);
    expect(r, &["templates", "list"], 0);
    expect(r, &["templates", "show", "default"], 0);
    expect(r, &["templates", "show", "default", "--json"], 0);
    expect(r, &["templates", "show", "no-such"], 2);
    expect(r, &["templates", "show", "no-such", "--json"], 2);
    let caps = expect(r, &["capabilities"], 0);
    assert!(caps.contains("adrkeep"), "{caps}");
    expect(r, &["schema", "frontmatter"], 0);
    expect(r, &["schema", "frontmatter", "--json"], 0);
    expect(r, &["schema", "nope"], 2);
}

#[test]
fn audit_failures_exit_one() {
    let dir = v2_repo();
    let r = dir.path();
    expect(r, &["propose", "Draft"], 0);
    fs::write(r.join("docs/adr/0001-broken.md"), "no frontmatter\n").expect("w");
    expect(r, &["audit"], 1);
    expect(r, &["audit", "--format", "github"], 1);
    expect(r, &["audit", "--json"], 1);
    expect(r, &["list"], 1);
    expect(r, &["list", "--json"], 1);
    fs::remove_file(r.join("docs/adr/0001-broken.md")).expect("rm");
    expect(r, &["audit", "--pre-merge"], 1);
    expect(r, &["audit", "--deny-warnings"], 0);
}

#[test]
fn empty_records_dir_messages() {
    let dir = TempDir::new().expect("tempdir");
    let r = dir.path();
    let out = expect(r, &["list"], 0);
    assert!(out.contains("No matching ADR records"), "{out}");
    expect(r, &["context"], 0);
}

#[test]
fn release_commands_text_json_github() {
    let dir = v2_repo();
    let r = dir.path();
    fs::write(
        r.join("Cargo.toml"),
        "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.1.0\"\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n",
    )
    .expect("w");
    git(r, &["init", "-q", "-b", "main"]);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-q", "-m", "feat: start"]);
    let text = expect(r, &["release", "gates"], 1);
    assert!(text.contains("FAIL") && text.contains("hint:"), "{text}");
    let gh = expect(r, &["release", "gates", "--format", "github"], 1);
    assert!(gh.contains("::error"), "{gh}");
    expect(r, &["release", "gates", "--format", "json"], 1);
    expect(r, &["release", "gates", "--mode", "nope"], 2);
    expect(r, &["release", "gates", "--format", "nope"], 2);
    expect(
        r,
        &[
            "release", "gates", "--mode", "pre-cut", "--target", "minor", "--no-git",
        ],
        1,
    );
    let status = expect(r, &["release", "status"], 1);
    assert!(status.contains("commits:"), "{status}");
    expect(r, &["release", "status", "--json", "--no-git"], 1);
    expect(
        r,
        &[
            "release",
            "status",
            "--since-tag",
            "v9.9.9",
            "--require-conventional",
        ],
        1,
    );
}
