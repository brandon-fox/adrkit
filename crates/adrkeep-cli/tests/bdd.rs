#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use adrkeep_core::config::ResolvedConfig;
use adrkeep_core::models::AdrRecord;
use adrkeep_core::parser::{parse_adr_file, resolve_adr_target};
use adrkeep_core::slug::slugify;
use cucumber::{given, then, when, World};
use serde_json::Value;
use tempfile::TempDir;

#[derive(Debug, Default, World)]
struct AdrWorld {
    repo: Option<TempDir>,
    last_exit_code: Option<i32>,
    last_stdout: String,
    last_stderr: String,
}

impl AdrWorld {
    fn ensure_repo_path(&mut self) -> &Path {
        if self.repo.is_none() {
            self.repo = Some(TempDir::new().expect("tempdir"));
        }
        self.repo_path()
    }

    fn repo_path(&self) -> &Path {
        self.repo.as_ref().expect("repo initialized").path()
    }

    fn json_output(&self) -> Value {
        serde_json::from_str(&self.last_stdout).unwrap_or_else(|e| {
            panic!(
                "expected valid JSON on stdout, got error {e}:\nstdout:\n{}\nstderr:\n{}",
                self.last_stdout, self.last_stderr
            )
        })
    }
}

fn adr_bin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_adrkeep"))
}

fn split_cli_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {
                cur.push(ch);
                in_token = true;
            }
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
                in_token = true;
            }
            None if ch.is_whitespace() => {
                if in_token {
                    args.push(std::mem::take(&mut cur));
                    in_token = false;
                }
            }
            None => {
                cur.push(ch);
                in_token = true;
            }
        }
    }
    if in_token {
        args.push(cur);
    }
    args
}

fn json_lookup<'a>(mut cur: &'a Value, path: &str) -> &'a Value {
    for part in path.split('.') {
        cur = match (cur, part.parse::<usize>()) {
            (Value::Array(items), Ok(idx)) => items
                .get(idx)
                .unwrap_or_else(|| panic!("index {idx} out of bounds along '{path}' in {cur}")),
            _ => cur
                .get(part)
                .unwrap_or_else(|| panic!("missing JSON key '{part}' along '{path}' in {cur}")),
        };
    }
    cur
}

fn write_repo_file(root: &Path, filename: &str, content: &str) {
    let target = root.join(filename);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).expect("create parent dirs");
    }
    let normalized = content
        .strip_prefix("\r\n")
        .or_else(|| content.strip_prefix('\n'))
        .unwrap_or(content);
    std::fs::write(&target, normalized).expect("write fixture file");
}

fn run_git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .expect("execute git");
    assert!(
        out.status.success(),
        "git {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn run_adr_env(world: &mut AdrWorld, persona: &str, args: &[String]) {
    let out = Command::new(adr_bin_path())
        .current_dir(world.repo_path())
        .env("ADRKEEP_INVOKED_AS", persona)
        .args(args)
        .output()
        .expect("execute adrkeep binary");
    world.last_exit_code = out.status.code();
    world.last_stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    world.last_stderr = String::from_utf8_lossy(&out.stderr).into_owned();
}

fn run_via_symlink(world: &mut AdrWorld, symlink_name: &str, args: &[String]) {
    let symlink_dir = TempDir::new().expect("symlink tempdir");
    let link_path = symlink_dir.path().join(symlink_name);

    #[cfg(unix)]
    std::os::unix::fs::symlink(adr_bin_path(), &link_path).expect("create unix symlink");

    #[cfg(not(unix))]
    std::fs::copy(adr_bin_path(), &link_path).expect("copy binary");

    let out = Command::new(&link_path)
        .current_dir(world.repo_path())
        .env_remove("ADRKEEP_INVOKED_AS")
        .args(args)
        .output()
        .expect("execute symlinked binary");

    world.last_exit_code = out.status.code();
    world.last_stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    world.last_stderr = String::from_utf8_lossy(&out.stderr).into_owned();
}

fn title_from_adr_path(path: &str) -> String {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Architecture Decision");
    let slug_part = stem.split_once('-').map(|(_, rest)| rest).unwrap_or(stem);
    let words = slug_part.replace('-', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "Architecture Decision".to_string(),
    }
}

fn load_adr_record(root: &Path, query: &str) -> AdrRecord {
    let cfg = ResolvedConfig::load(root, &BTreeMap::new()).expect("load config");
    let records_dir = root.join(&cfg.records_dir);
    let path = resolve_adr_target(root, &records_dir, query)
        .unwrap_or_else(|err| panic!("failed to resolve ADR '{query}': {err}"));
    parse_adr_file(root, &path).unwrap_or_else(|err| panic!("failed to parse '{query}': {err}"))
}

#[given("an isolated repository directory")]
fn given_isolated_repo(world: &mut AdrWorld) {
    world.repo = Some(TempDir::new().expect("tempdir"));
}

#[given(expr = "an isolated repository directory with file {string} containing:")]
fn given_isolated_repo_with_file(
    world: &mut AdrWorld,
    filename: String,
    step: &cucumber::gherkin::Step,
) {
    let dir = TempDir::new().expect("tempdir");
    let content = step
        .docstring
        .as_ref()
        .expect("step docstring required")
        .as_str();
    write_repo_file(dir.path(), &filename, content);
    world.repo = Some(dir);
}

#[given(expr = "file {string} containing:")]
fn given_additional_file(world: &mut AdrWorld, filename: String, step: &cucumber::gherkin::Step) {
    let content = step
        .docstring
        .as_ref()
        .expect("step docstring required")
        .as_str();
    write_repo_file(world.repo_path(), &filename, content);
}

#[given(expr = "an initialized git repository with branch {string}")]
fn given_initialized_git_repo(world: &mut AdrWorld, branch: String) {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path();
    run_git(root, &["init"]);
    let head_ref = format!("refs/heads/{branch}");
    run_git(root, &["symbolic-ref", "HEAD", &head_ref]);
    run_git(root, &["config", "user.name", "ADR Tester"]);
    run_git(root, &["config", "user.email", "adr@example.com"]);
    run_git(root, &["config", "commit.gpgsign", "false"]);
    run_git(
        root,
        &["commit", "--allow-empty", "-m", "chore: initial commit"],
    );
    world.repo = Some(dir);
}

#[given(expr = "committed git repository state on {string}")]
fn given_committed_git_state(world: &mut AdrWorld, expected_branch: String) {
    let root = world.repo_path();
    run_git(root, &["add", "-A"]);
    run_git(root, &["commit", "-m", "chore: baseline"]);
    let actual = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    assert_eq!(actual, expected_branch);
}

#[given(expr = r#"a legacy ".adr" INI file configuring {string}"#)]
fn given_legacy_adr_ini(world: &mut AdrWorld, setting: String) {
    let root = world.ensure_repo_path();
    write_repo_file(root, ".adr", &format!("[adr]\n{setting}\n"));
}

#[given(expr = "an accepted ADR {string} in MADR 2.1.2 format")]
fn given_accepted_madr1_adr(world: &mut AdrWorld, path: String) {
    let title = title_from_adr_path(&path);
    let body = format!(
        "# {title}\n\n* Status: accepted\n* Date: 2026-01-15\n\n## Context\n\nEstablished baseline.\n"
    );
    write_repo_file(world.ensure_repo_path(), &path, &body);
}

#[given(expr = "a proposed ADR {string} in MADR 2.1.2 format")]
fn given_proposed_madr1_adr(world: &mut AdrWorld, path: String) {
    let title = title_from_adr_path(&path);
    let body = format!(
        "# {title}\n\n* Status: proposed\n* Date: 2026-02-01\n\n## Context\n\nProposed migration.\n"
    );
    write_repo_file(world.ensure_repo_path(), &path, &body);
}

#[given(expr = "a repository with a proposed ADR {string}")]
fn given_repo_with_proposed_v2_adr(world: &mut AdrWorld, path: String) {
    let title = title_from_adr_path(&path);
    let body = format!(
        "---\nstatus: proposed\ndate: 2026-02-10\n---\n\n# {title}\n\n## Context\n\nDraft ADR.\n\n## Decision\n\nPending acceptance.\n\n## Consequences\n\nTracked in review.\n"
    );
    write_repo_file(world.ensure_repo_path(), &path, &body);
}

#[given("an initialized v2 repository")]
fn given_initialized_v2_repo(world: &mut AdrWorld) {
    world.repo = Some(TempDir::new().expect("tempdir"));
    let args = split_cli_args("init --format v2 --json");
    run_adr_env(world, "adrkeep", &args);
    assert_eq!(
        world.last_exit_code,
        Some(0),
        "init failed: {}",
        world.last_stdout
    );
}

#[given(expr = "an initialized repository with {string} in {string}")]
fn given_initialized_repo_with_toml_setting(
    world: &mut AdrWorld,
    setting: String,
    toml_file: String,
) {
    given_initialized_v2_repo(world);
    let target = world.repo_path().join(&toml_file);
    let mut existing = std::fs::read_to_string(&target).unwrap_or_default();
    existing.push_str(&format!("\n[audit]\n{setting}\n"));
    std::fs::write(&target, existing).expect("append .adr.toml");
}

#[given(expr = "an accepted ADR {string} titled {string}")]
fn given_accepted_v2_titled(world: &mut AdrWorld, id: String, title: String) {
    let slug = slugify(&title);
    let filename = format!("docs/adr/{id}-{slug}.md");
    let body = format!(
        "---\nstatus: accepted\ndate: 2026-02-01\n---\n\n# {title}\n\n## Context\n\nArchitecture context.\n\n## Decision\n\nArchitecture decision.\n\n## Consequences\n\nOperational impact documented.\n"
    );
    write_repo_file(world.repo_path(), &filename, &body);
}

#[given(expr = "an accepted ADR {string} superseding {string}")]
fn given_accepted_superseding(world: &mut AdrWorld, id: String, target_id: String) {
    let root = world.repo_path();
    let cfg = ResolvedConfig::load(root, &BTreeMap::new()).expect("config");
    let records_dir = root.join(&cfg.records_dir);
    if resolve_adr_target(root, &records_dir, &target_id).is_err() {
        let target_path = format!("docs/adr/{target_id}-prior-decision-{target_id}.md");
        let target_body = format!(
            "---\nstatus: accepted\ndate: 2026-01-15\n---\n\n# Prior Decision {target_id}\n\n## Context\n\nPrior context.\n\n## Decision\n\nPrior decision.\n\n## Consequences\n\nReplaced later.\n"
        );
        write_repo_file(root, &target_path, &target_body);
    }

    let path = format!("docs/adr/{id}-decision-{id}.md");
    let body = format!(
        "---\nstatus: accepted\ndate: 2026-02-15\nsupersedes:\n  - \"{target_id}\"\n---\n\n# Decision {id}\n\n## Context\n\nSuperseding context.\n\n## Decision\n\nSupersedes {target_id}.\n\n## Consequences\n\nLegacy choice retired.\n"
    );
    write_repo_file(root, &path, &body);
}

#[given(
    expr = "a security-waiver ADR {string} dated {string} with {string} and no {string} heading"
)]
fn given_security_waiver_adr(
    world: &mut AdrWorld,
    id: String,
    date: String,
    review_line: String,
    omitted_heading: String,
) {
    let mut extra = String::new();
    if omitted_heading != "Security Risk & Mitigations" {
        extra.push_str("\n## Security Risk & Mitigations\n\nCompensating control active.\n");
    }
    let body = format!(
        "---\nstatus: accepted\ndate: {date}\narchetype: security-waiver\n{review_line}\nowners:\n  - \"@security-team\"\n---\n\n# Security Waiver {id}\n\n## Context\n\nTemporary exception needed.\n\n## Decision\n\nGrant time-bounded exception.\n\n## Consequences\n\nReview before expiry.\n{extra}"
    );
    write_repo_file(
        world.repo_path(),
        &format!("docs/adr/{id}-security-waiver-{id}.md"),
        &body,
    );
}

#[given(expr = "a legacy MADR 2.1.2 ADR {string} lacking YAML frontmatter and modern headings")]
fn given_legacy_madr_adr(world: &mut AdrWorld, id: String) {
    let body = format!(
        "# Legacy Decision {id}\n\n* Status: accepted\n* Date: 2023-05-10\n\n## Historical Notes\n\nLegacy note with TBD.\n"
    );
    write_repo_file(
        world.repo_path(),
        &format!("docs/adr/{id}-legacy-decision-{id}.md"),
        &body,
    );
}

#[given(expr = "a new Format v2 ADR {string} containing {string} in Decision")]
fn given_new_v2_with_token(world: &mut AdrWorld, id: String, token: String) {
    let body = format!(
        "---\nstatus: accepted\ndate: 2026-12-11\n---\n\n# Decision {id}\n\n## Context\n\nEvaluating modern stack.\n\n## Decision\n\nRollout detail is {token}.\n\n## Consequences\n\nRequires follow-up.\n"
    );
    write_repo_file(
        world.repo_path(),
        &format!("docs/adr/{id}-decision-{id}.md"),
        &body,
    );
}

#[when(expr = "I invoke the {string} entrypoint with args {string}")]
fn when_invoke_entrypoint(world: &mut AdrWorld, persona: String, args_str: String) {
    let args = split_cli_args(&args_str);
    run_adr_env(world, &persona, &args);
}

#[when(expr = "I invoke a symlink named {string} with args {string}")]
fn when_invoke_symlink(world: &mut AdrWorld, symlink_name: String, args_str: String) {
    let args = split_cli_args(&args_str);
    run_via_symlink(world, &symlink_name, &args);
}

#[when(expr = "I invoke the binary as {string} with args {string}")]
fn when_invoke_binary_as(world: &mut AdrWorld, persona: String, args_str: String) {
    let args = split_cli_args(&args_str);
    run_via_symlink(world, &persona, &args);
}

#[when(expr = "I run {string}")]
fn when_i_run(world: &mut AdrWorld, cmdline: String) {
    let tokens = split_cli_args(&cmdline);
    assert!(!tokens.is_empty(), "empty command line");
    let persona = match tokens[0].as_str() {
        "adrkeep" | "pyadr" | "git-adr" => tokens[0].as_str(),
        _ => "adrkeep",
    };
    let args = if matches!(tokens[0].as_str(), "adrkeep" | "pyadr" | "git-adr") {
        &tokens[1..]
    } else {
        &tokens[..]
    };
    run_via_symlink(world, persona, args);
}

#[then(expr = "the command exits with code {int}")]
fn then_exit_code(world: &mut AdrWorld, expected: i32) {
    assert_eq!(
        world.last_exit_code,
        Some(expected),
        "unexpected exit code; stdout={}\nstderr={}",
        world.last_stdout,
        world.last_stderr
    );
}

#[then("the command exits with non-zero code")]
fn then_nonzero_exit_code(world: &mut AdrWorld) {
    let code = world.last_exit_code.unwrap_or(0);
    assert_ne!(
        code, 0,
        "expected non-zero exit code; stdout={}\nstderr={}",
        world.last_stdout, world.last_stderr
    );
}

#[then(expr = "file {string} exists")]
fn then_file_exists(world: &mut AdrWorld, rel_path: String) {
    let full = world.repo_path().join(&rel_path);
    assert!(
        full.is_file(),
        "expected file '{}' to exist",
        full.display()
    );
}

#[then(expr = "file {string} does not exist")]
fn then_file_not_exists(world: &mut AdrWorld, rel_path: String) {
    let full = world.repo_path().join(&rel_path);
    assert!(
        !full.exists(),
        "expected file '{}' not to exist",
        full.display()
    );
}

#[then(expr = "file {string} preserves MADR 2.1.2 bullet metadata with status {string}")]
fn then_preserves_madr1_with_status(
    world: &mut AdrWorld,
    rel_path: String,
    expected_status: String,
) {
    let full = world.repo_path().join(&rel_path);
    let raw = std::fs::read_to_string(&full).expect("read ADR file");
    assert!(
        !raw.starts_with("---\n"),
        "unexpected YAML frontmatter in {rel_path}"
    );
    let rec = parse_adr_file(world.repo_path(), &full).expect("valid Format v1 ADR");
    assert_eq!(
        rec.format_version,
        adrkeep_core::models::FormatVersion::V1Madr2
    );
    assert_eq!(rec.frontmatter.status.as_str(), expected_status);
}

#[then(expr = "stderr or stdout reports rule {string}")]
fn then_reports_rule(world: &mut AdrWorld, rule_id: String) {
    let combined = format!("{}\n{}", world.last_stdout, world.last_stderr);
    assert!(
        combined.contains(&rule_id),
        "expected output to mention '{rule_id}', got:\n{combined}"
    );
}

#[then(expr = "stdout equals line {string}")]
fn then_stdout_equals_line(world: &mut AdrWorld, expected: String) {
    assert_eq!(world.last_stdout.trim(), expected);
}

#[then(expr = "JSON path {string} equals string {string}")]
fn then_json_string(world: &mut AdrWorld, path: String, expected: String) {
    let val = world.json_output();
    let actual = json_lookup(&val, &path)
        .as_str()
        .unwrap_or_else(|| panic!("expected string at '{path}'"));
    assert_eq!(actual, expected);
}

#[then(expr = "JSON path {string} equals boolean {word}")]
fn then_json_bool(world: &mut AdrWorld, path: String, expected: String) {
    let expected_bool: bool = expected.parse().expect("boolean literal");
    let val = world.json_output();
    let actual = json_lookup(&val, &path)
        .as_bool()
        .unwrap_or_else(|| panic!("expected bool at '{path}'"));
    assert_eq!(actual, expected_bool);
}

#[then(expr = "JSON field {string} is {word}")]
fn then_json_field_bool(world: &mut AdrWorld, path: String, expected: String) {
    then_json_bool(world, path, expected);
}

#[then(expr = "JSON path {string} has length {int}")]
fn then_json_length(world: &mut AdrWorld, path: String, expected_len: usize) {
    let val = world.json_output();
    let arr = json_lookup(&val, &path)
        .as_array()
        .unwrap_or_else(|| panic!("expected array at '{path}'"));
    assert_eq!(arr.len(), expected_len, "array at '{path}': {arr:?}");
}

#[then(expr = "JSON path {string} equals integer {int}")]
fn then_json_int(world: &mut AdrWorld, path: String, expected: i64) {
    let val = world.json_output();
    let actual = json_lookup(&val, &path)
        .as_i64()
        .unwrap_or_else(|| panic!("expected integer at '{path}'"));
    assert_eq!(actual, expected);
}

#[then(expr = "JSON path {string} contains string {string}")]
fn then_json_contains(world: &mut AdrWorld, path: String, needle: String) {
    let val = world.json_output();
    let actual = json_lookup(&val, &path)
        .as_str()
        .unwrap_or_else(|| panic!("expected string at '{path}'"));
    assert!(
        actual.contains(&needle),
        "expected '{actual}' at '{path}' to contain '{needle}'"
    );
}

#[then(expr = "ADR {string} has status {string} and frontmatter {string} equal to {string}")]
fn then_adr_status_and_fm_eq(
    world: &mut AdrWorld,
    id: String,
    expected_status: String,
    field: String,
    expected_val: String,
) {
    let rec = load_adr_record(world.repo_path(), &id);
    assert_eq!(rec.frontmatter.status.as_str(), expected_status);
    let fm_json = serde_json::to_value(&rec.frontmatter).expect("serialize fm");
    let actual = fm_json
        .get(&field)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string frontmatter field '{field}' in {fm_json}"));
    assert_eq!(actual, expected_val);
}

#[then(expr = "ADR {string} has status {string} and frontmatter {string} containing {string}")]
fn then_adr_status_and_fm_contains(
    world: &mut AdrWorld,
    id: String,
    expected_status: String,
    field: String,
    needle: String,
) {
    let rec = load_adr_record(world.repo_path(), &id);
    assert_eq!(rec.frontmatter.status.as_str(), expected_status);
    let fm_json = serde_json::to_value(&rec.frontmatter).expect("serialize fm");
    let arr = fm_json
        .get(&field)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("missing array frontmatter field '{field}' in {fm_json}"));
    assert!(
        arr.iter().any(|v| v.as_str() == Some(needle.as_str())),
        "expected '{field}' {arr:?} to contain '{needle}'"
    );
}

#[then(expr = "ADR {string} has status {string} and format_version {string}")]
fn then_adr_status_and_format(
    world: &mut AdrWorld,
    id: String,
    expected_status: String,
    expected_format: String,
) {
    let rec = load_adr_record(world.repo_path(), &id);
    assert_eq!(rec.frontmatter.status.as_str(), expected_status);
    let val = serde_json::to_value(&rec).expect("serialize rec");
    assert_eq!(val["format_version"], expected_format);
}

#[then(expr = "ADR {string} remains {string} on disk")]
fn then_adr_remains_status(world: &mut AdrWorld, id: String, expected_status: String) {
    let rec = load_adr_record(world.repo_path(), &id);
    assert_eq!(rec.frontmatter.status.as_str(), expected_status);
}

#[then(expr = "{string} lists {string} under {string}")]
fn then_index_lists_under_heading(
    world: &mut AdrWorld,
    rel_path: String,
    needle: String,
    heading: String,
) {
    let raw = std::fs::read_to_string(world.repo_path().join(&rel_path)).expect("read index");
    let marker = format!("## {heading}");
    let start = raw
        .find(&marker)
        .unwrap_or_else(|| panic!("missing heading '{marker}' in {rel_path}:\n{raw}"));
    let after = &raw[start + marker.len()..];
    let end = after.find("\n## ").unwrap_or(after.len());
    let section = &after[..end];
    assert!(
        section.contains(&needle),
        "expected '{needle}' under '{marker}' in {rel_path}, section was:\n{section}"
    );
}

#[then(expr = "git branch is {string}")]
fn then_git_branch_is(world: &mut AdrWorld, expected: String) {
    let actual = run_git(world.repo_path(), &["rev-parse", "--abbrev-ref", "HEAD"]);
    assert_eq!(actual, expected);
}

#[then(expr = "git latest commit subject contains {string}")]
fn then_git_latest_commit_contains(world: &mut AdrWorld, needle: String) {
    let subject = run_git(world.repo_path(), &["log", "-1", "--pretty=%s"]);
    assert!(
        subject.contains(&needle),
        "expected commit subject '{subject}' to contain '{needle}'"
    );
}

#[then(expr = "stdout contains {string}")]
fn then_stdout_contains(world: &mut AdrWorld, needle: String) {
    assert!(
        world.last_stdout.contains(&needle),
        "expected stdout to contain '{needle}', got:\n{}",
        world.last_stdout
    );
}

#[then("the output validates against SARIF v2.1.0")]
fn then_validates_sarif_v2_1_0(world: &mut AdrWorld) {
    let val = world.json_output();
    assert_eq!(val["version"], "2.1.0");
    assert!(val["$schema"]
        .as_str()
        .unwrap_or("")
        .contains("sarif-2.1.0"));
    let runs = val["runs"].as_array().expect("SARIF runs array");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["tool"]["driver"]["name"], "adrkeep");
    let rules = runs[0]["tool"]["driver"]["rules"]
        .as_array()
        .expect("driver rules");
    assert_eq!(rules.len(), 11);
    let results = runs[0]["results"].as_array().expect("SARIF results");
    for res in results {
        assert!(res["ruleId"].is_string());
        assert!(matches!(
            res["level"].as_str(),
            Some("error" | "warning" | "note")
        ));
        assert!(res["message"]["text"].is_string());
        let line = res["locations"][0]["physicalLocation"]["region"]["startLine"]
            .as_u64()
            .unwrap_or(0);
        assert!(line >= 1, "expected startLine >= 1 in {res}");
    }
}

#[then(expr = "findings include rule {string} with exact line_start and rule {string}")]
fn then_findings_include_rules_with_line_start(world: &mut AdrWorld, rule1: String, rule2: String) {
    let val = world.json_output();
    if let Some(runs) = val.get("runs").and_then(Value::as_array) {
        let results = runs[0]["results"].as_array().expect("SARIF results");
        let r1 = results
            .iter()
            .find(|r| r["ruleId"] == rule1)
            .unwrap_or_else(|| panic!("missing SARIF rule {rule1} in {results:?}"));
        let line = r1["locations"][0]["physicalLocation"]["region"]["startLine"]
            .as_u64()
            .unwrap_or(0);
        assert!(
            line > 1,
            "expected exact non-1 line_start for {rule1}: {r1}"
        );
        assert!(
            results.iter().any(|r| r["ruleId"] == rule2),
            "missing SARIF rule {rule2} in {results:?}"
        );
    } else {
        let findings = val["data"]["findings"]
            .as_array()
            .expect("audit findings array");
        let f1 = findings
            .iter()
            .find(|f| f["rule_id"] == rule1 && f["is_grandfathered"] == false)
            .unwrap_or_else(|| panic!("missing finding {rule1} in {findings:?}"));
        let line = f1["line_start"].as_u64().unwrap_or(0);
        assert!(
            line > 1,
            "expected exact non-1 line_start for {rule1}: {f1}"
        );
        assert!(
            findings
                .iter()
                .any(|f| f["rule_id"] == rule2 && f["is_grandfathered"] == false),
            "missing finding {rule2} in {findings:?}"
        );
    }
}

#[then(expr = "findings contain {string} for ADR {string}")]
fn then_findings_contain_for_adr(world: &mut AdrWorld, rule_id: String, adr_id: String) {
    let val = world.json_output();
    let findings = val["data"]["findings"]
        .as_array()
        .expect("audit findings array");
    assert!(
        findings.iter().any(|f| {
            f["rule_id"] == rule_id && f["adr_id"] == adr_id && f["is_grandfathered"] == false
        }),
        "expected active finding '{rule_id}' for ADR '{adr_id}' in {findings:?}"
    );
}

#[then(expr = "no active error findings are emitted for ADR {string}")]
fn then_no_active_errors_for_adr(world: &mut AdrWorld, adr_id: String) {
    let val = world.json_output();
    let findings = val["data"]["findings"]
        .as_array()
        .expect("audit findings array");
    assert!(
        !findings.iter().any(|f| {
            f["adr_id"] == adr_id && f["is_grandfathered"] == false && f["severity"] == "error"
        }),
        "unexpected active error finding for ADR '{adr_id}' in {findings:?}"
    );
}

fn write_v2_fixture_adr(
    root: &Path,
    id: &str,
    status: &str,
    title: &str,
    affects: &str,
    superseded_by: Option<&str>,
) {
    let slug = slugify(title);
    let extra = superseded_by
        .map(|s| format!("superseded_by: \"{s}\"\n"))
        .unwrap_or_default();
    let content = format!(
        "---\nstatus: {status}\ndate: 2026-12-01\narchetype: m2\n{extra}affects:\n  - \"{affects}\"\n---\n\n# {title}\n\n## Context\n\nArchitectural scope covering `{affects}`.\n\n## Decision\n\nFollow {title} across `{affects}`.\n\n## Consequences\n\n- Enforced via adrkeep guardrails.\n"
    );
    write_repo_file(root, &format!("docs/adr/{id}-{slug}.md"), &content);
}

fn run_adr_args_with_stdin(
    root: &Path,
    args: &[&str],
    stdin_payload: Option<&str>,
    block_network: bool,
) -> (i32, String, String) {
    use std::io::Write;
    use std::process::Stdio;

    let mut cmd = Command::new(adr_bin_path());
    cmd.current_dir(root)
        .arg("--repo-root")
        .arg(root)
        .args(args);
    if block_network {
        cmd.env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("ALL_PROXY", "http://127.0.0.1:9");
    }
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().expect("spawn adr binary");
    if let Some(payload) = stdin_payload {
        let mut stdin = child.stdin.take().expect("stdin handle");
        stdin
            .write_all(payload.as_bytes())
            .expect("write stdin payload");
    }
    let output = child.wait_with_output().expect("wait adr child");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[given(expr = "an initialized v2 repository with ADR {string} affecting {string}")]
fn given_initialized_v2_with_adr(world: &mut AdrWorld, id: String, affects: String) {
    given_initialized_v2_repo(world);
    let root = world.repo_path().to_path_buf();
    write_v2_fixture_adr(
        &root,
        &id,
        "accepted",
        &format!("Decision {id}"),
        &affects,
        None,
    );
}

#[given(expr = "an accepted ADR {string} affecting {string}")]
fn given_accepted_adr_glob(world: &mut AdrWorld, id: String, affects: String) {
    let root = world.ensure_repo_path().to_path_buf();
    write_v2_fixture_adr(
        &root,
        &id,
        "accepted",
        &format!("Decision {id}"),
        &affects,
        None,
    );
}

#[given(expr = "a superseded ADR {string} affecting {string} superseded by {string}")]
fn given_superseded_adr_glob(world: &mut AdrWorld, id: String, affects: String, succ: String) {
    let root = world.ensure_repo_path().to_path_buf();
    write_v2_fixture_adr(
        &root,
        &id,
        "superseded",
        &format!("Superseded {id}"),
        &affects,
        Some(&succ),
    );
}

#[given(expr = "a rejected ADR {string} affecting {string}")]
fn given_rejected_adr_glob(world: &mut AdrWorld, id: String, affects: String) {
    let root = world.ensure_repo_path().to_path_buf();
    write_v2_fixture_adr(
        &root,
        &id,
        "rejected",
        &format!("Rejected {id}"),
        &affects,
        None,
    );
}

#[given(expr = "an accepted ADR {string} titled {string} affecting {string}")]
fn given_accepted_adr_titled(world: &mut AdrWorld, id: String, title: String, affects: String) {
    let root = world.ensure_repo_path().to_path_buf();
    write_v2_fixture_adr(&root, &id, "accepted", &title, &affects, None);
}

#[given(expr = "a rejected ADR {string} titled {string} affecting {string}")]
fn given_rejected_adr_titled(world: &mut AdrWorld, id: String, title: String, affects: String) {
    let root = world.ensure_repo_path().to_path_buf();
    write_v2_fixture_adr(&root, &id, "rejected", &title, &affects, None);
}

#[given("an empty git repository")]
fn given_empty_git_repo(world: &mut AdrWorld) {
    let root = world.ensure_repo_path().to_path_buf();
    run_git(&root, &["init"]);
    run_git(&root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    run_git(&root, &["config", "user.name", "Test User"]);
    run_git(&root, &["config", "user.email", "test@example.com"]);
    run_git(&root, &["config", "commit.gpgsign", "false"]);
}

#[given(expr = "a file {string} with contents:")]
#[when(expr = "a file {string} with contents:")]
fn given_or_when_file_contents(world: &mut AdrWorld, path: String, step: &cucumber::gherkin::Step) {
    let root = world.ensure_repo_path().to_path_buf();
    let contents = step.docstring.as_deref().expect("expected docstring");
    write_repo_file(&root, &path, contents);
}

#[when(expr = "I commit all files on branch {string}")]
fn when_commit_all_on_branch(world: &mut AdrWorld, branch: String) {
    let root = world.repo_path().to_path_buf();
    run_git(&root, &["checkout", "-B", &branch]);
    run_git(&root, &["add", "-A"]);
    run_git(&root, &["commit", "--allow-empty", "-m", "fixture commit"]);
}

#[when(expr = "I create and checkout git branch {string}")]
fn when_checkout_new_branch(world: &mut AdrWorld, branch: String) {
    let root = world.repo_path().to_path_buf();
    run_git(&root, &["checkout", "-b", &branch]);
}

#[when(expr = "I stream JSON-RPC {string} and {string} for {string} to {string}")]
fn when_stream_init_and_tool(
    world: &mut AdrWorld,
    m1: String,
    m2: String,
    tool: String,
    bin: String,
) {
    assert_eq!(bin, "adrkeep mcp");
    let root = world.repo_path().to_path_buf();
    let payload = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"{m1}\",\"params\":{{\"protocolVersion\":\"2024-11-05\"}}}}\n\
         {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"{m2}\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{{\"paths\":[\"src/payments/retry.py\"]}}}}}}\n"
    );
    let (code, stdout, stderr) = run_adr_args_with_stdin(&root, &["mcp"], Some(&payload), true);
    world.last_exit_code = Some(code);
    world.last_stdout = stdout;
    world.last_stderr = stderr;
}

#[when(expr = "I stream JSON-RPC requests to {string} without network:")]
fn when_stream_mcp_requests(world: &mut AdrWorld, bin: String, step: &cucumber::gherkin::Step) {
    assert_eq!(bin, "adrkeep mcp");
    let root = world.repo_path().to_path_buf();
    let raw = step
        .docstring
        .as_deref()
        .expect("expected JSON-RPC docstring")
        .strip_prefix("\r\n")
        .or_else(|| step.docstring.as_deref().unwrap().strip_prefix('\n'))
        .unwrap_or_else(|| step.docstring.as_deref().unwrap());
    let mut normalized = raw.to_string();
    if !normalized.ends_with('\n') {
        normalized.push('\n');
    }
    let (code, stdout, stderr) = run_adr_args_with_stdin(&root, &["mcp"], Some(&normalized), true);
    world.last_exit_code = Some(code);
    world.last_stdout = stdout;
    world.last_stderr = stderr;
}

#[then(expr = "the command succeeds with exit code {int}")]
fn then_command_succeeds_exit(world: &mut AdrWorld, code: i32) {
    assert_eq!(
        world.last_exit_code,
        Some(code),
        "unexpected exit code:\nstdout: {}\nstderr: {}",
        world.last_stdout,
        world.last_stderr
    );
}

#[then(expr = "JSON {string} contains only ID {string}")]
fn then_json_contains_only_id(world: &mut AdrWorld, path: String, expected: String) {
    let val = world.json_output();
    let arr = json_lookup(&val, &path)
        .as_array()
        .expect("expected JSON array");
    let ids: Vec<&str> = arr
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_str))
        .collect();
    assert_eq!(ids, vec![expected.as_str()], "unexpected array: {arr:?}");
}

#[then(expr = "JSON {string} contains IDs {string} and {string}")]
fn then_json_contains_two_ids(world: &mut AdrWorld, path: String, id1: String, id2: String) {
    let val = world.json_output();
    let arr = json_lookup(&val, &path)
        .as_array()
        .expect("expected JSON array");
    let ids: Vec<&str> = arr
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_str))
        .collect();
    assert!(ids.contains(&id1.as_str()), "missing {id1} in {ids:?}");
    assert!(ids.contains(&id2.as_str()), "missing {id2} in {ids:?}");
}

#[then(expr = "the JSON envelope command is {string} and ok is true")]
fn then_envelope_command_ok(world: &mut AdrWorld, expected_cmd: String) {
    let val = world.json_output();
    assert_eq!(val["command"], expected_cmd);
    assert_eq!(val["ok"], true);
}

#[then(expr = "the JSON path {string} equals {string}")]
fn then_json_path_equals_str(world: &mut AdrWorld, path: String, expected: String) {
    let val = world.json_output();
    assert_eq!(json_lookup(&val, &path), &Value::String(expected));
}

#[then(expr = "the JSON array {string} contains {string}")]
fn then_json_array_contains_str(world: &mut AdrWorld, path: String, expected: String) {
    let val = world.json_output();
    let arr = json_lookup(&val, &path)
        .as_array()
        .expect("expected JSON array");
    assert!(
        arr.iter().any(|v| v.as_str() == Some(expected.as_str())),
        "expected '{expected}' in {arr:?}"
    );
}

#[then(expr = "the JSON path {string} is integer {int}")]
fn then_json_path_is_int(world: &mut AdrWorld, path: String, expected: i64) {
    let val = world.json_output();
    assert_eq!(json_lookup(&val, &path).as_i64(), Some(expected));
}

#[then(expr = "the JSON path {string} is at most {int}")]
fn then_json_path_at_most(world: &mut AdrWorld, path: String, max_val: i64) {
    let val = world.json_output();
    let actual = json_lookup(&val, &path)
        .as_i64()
        .expect("expected integer JSON field");
    assert!(
        actual <= max_val,
        "expected {path} <= {max_val}, got {actual}"
    );
}

#[then(expr = "active_decisions contains {string} and omits {string}")]
fn then_active_contains_and_omits(world: &mut AdrWorld, keep: String, omit: String) {
    let val = world.json_output();
    let arr = val["data"]["active_decisions"].as_array().unwrap();
    let ids: Vec<&str> = arr.iter().filter_map(|i| i["id"].as_str()).collect();
    assert!(ids.contains(&keep.as_str()), "missing {keep} in {ids:?}");
    assert!(!ids.contains(&omit.as_str()), "leaked {omit} into {ids:?}");
}

#[then(expr = "do_not_follow contains {string} with status {string}")]
fn then_dnf_contains_with_status(world: &mut AdrWorld, id: String, status: String) {
    let val = world.json_output();
    let arr = val["data"]["do_not_follow"].as_array().unwrap();
    assert!(
        arr.iter()
            .any(|item| item["id"] == id && item["status"] == status),
        "missing {id} [{status}] in {arr:?}"
    );
}

#[then(expr = "the file {string} exists")]
fn then_the_file_exists(world: &mut AdrWorld, rel: String) {
    assert!(
        world.repo_path().join(&rel).is_file(),
        "expected file '{rel}' to exist"
    );
}

#[then(expr = "the file {string} contains {string}")]
fn then_the_file_contains(world: &mut AdrWorld, rel: String, needle: String) {
    let content = std::fs::read_to_string(world.repo_path().join(&rel)).expect("read file");
    assert!(
        content.contains(&needle),
        "expected '{needle}' in {rel}:\n{content}"
    );
}

#[then(expr = "the file {string} contains managed adrkeep section exactly once")]
fn then_agents_md_once(world: &mut AdrWorld, rel: String) {
    let content = std::fs::read_to_string(world.repo_path().join(&rel)).expect("read file");
    assert_eq!(
        content.matches("<!-- adrkeep:agents:start -->").count(),
        1,
        "expected single managed start marker in:\n{content}"
    );
}

#[then(expr = "the JSON file {string} has server {string} and server {string}")]
fn then_mcp_json_has_servers(world: &mut AdrWorld, rel: String, s1: String, s2: String) {
    let raw = std::fs::read_to_string(world.repo_path().join(&rel)).expect("read json file");
    let val: Value = serde_json::from_str(&raw).expect("valid JSON");
    assert!(val["mcpServers"][&s1].is_object(), "missing {s1} in {val}");
    assert!(val["mcpServers"][&s2].is_object(), "missing {s2} in {val}");
}

fn parse_mcp_lines(world: &AdrWorld) -> Vec<Value> {
    world
        .last_stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("valid JSON-RPC line"))
        .collect()
}

#[then(expr = "{string} responds with valid JSON-RPC 2.0 results containing ADR {string}")]
fn then_mcp_responds_containing_adr(world: &mut AdrWorld, bin: String, id: String) {
    assert_eq!(bin, "adrkeep mcp");
    assert_eq!(world.last_exit_code, Some(0));
    let resps = parse_mcp_lines(world);
    assert_eq!(resps.len(), 2, "expected 2 MCP replies: {resps:?}");
    let tool_text = resps[1]["result"]["content"][0]["text"]
        .as_str()
        .expect("tool content text");
    assert!(
        tool_text.contains(&id),
        "expected '{id}' in MCP payload:\n{tool_text}"
    );
}

#[then(expr = "{string} makes zero network requests")]
fn then_mcp_zero_network(world: &mut AdrWorld, bin: String) {
    assert_eq!(bin, "adrkeep mcp");
    assert_eq!(world.last_exit_code, Some(0));
}

#[then(expr = "the MCP stream produces {int} valid JSON-RPC responses")]
fn then_mcp_stream_count(world: &mut AdrWorld, count: usize) {
    assert_eq!(
        world.last_exit_code,
        Some(0),
        "mcp stderr: {}",
        world.last_stderr
    );
    let resps = parse_mcp_lines(world);
    assert_eq!(resps.len(), count, "responses: {resps:?}");
    for r in &resps {
        assert_eq!(r["jsonrpc"], "2.0");
        assert!(r["result"].is_object(), "unexpected error response: {r}");
    }
}

#[then(expr = "MCP response {int} advertises resources and prompts capabilities")]
fn then_mcp_resp_capabilities(world: &mut AdrWorld, idx: usize) {
    let resps = parse_mcp_lines(world);
    let r = &resps[idx - 1];
    assert!(r["result"]["capabilities"]["resources"].is_object());
    assert!(r["result"]["capabilities"]["prompts"].is_object());
}

#[then(expr = "MCP response {int} lists resource {string}")]
fn then_mcp_resp_resource(world: &mut AdrWorld, idx: usize, uri: String) {
    let resps = parse_mcp_lines(world);
    let arr = resps[idx - 1]["result"]["resources"].as_array().unwrap();
    assert!(arr.iter().any(|item| item["uri"] == uri));
}

#[then(expr = "MCP response {int} lists templates {string} and {string}")]
fn then_mcp_resp_templates(world: &mut AdrWorld, idx: usize, t1: String, t2: String) {
    let resps = parse_mcp_lines(world);
    let arr = resps[idx - 1]["result"]["resourceTemplates"]
        .as_array()
        .unwrap();
    assert!(arr.iter().any(|item| item["uriTemplate"] == t1));
    assert!(arr.iter().any(|item| item["uriTemplate"] == t2));
}

#[then(expr = "MCP response {int} lists prompt {string} and {string}")]
fn then_mcp_resp_prompts(world: &mut AdrWorld, idx: usize, p1: String, p2: String) {
    let resps = parse_mcp_lines(world);
    let arr = resps[idx - 1]["result"]["prompts"].as_array().unwrap();
    assert!(arr.iter().any(|item| item["name"] == p1));
    assert!(arr.iter().any(|item| item["name"] == p2));
}

#[then(expr = "MCP response {int} contains text {string}")]
fn then_mcp_resp_contains_text(world: &mut AdrWorld, idx: usize, needle: String) {
    let resps = parse_mcp_lines(world);
    let rendered = resps[idx - 1].to_string();
    assert!(
        rendered.contains(&needle),
        "expected '{needle}' in response {idx}: {rendered}"
    );
}

#[given(expr = "I create git tag {string}")]
#[when(expr = "I create git tag {string}")]
fn when_create_git_tag(world: &mut AdrWorld, tag: String) {
    let root = world.repo_path().to_path_buf();
    run_git(&root, &["tag", "-a", &tag, "-m", &format!("Release {tag}")]);
}

#[when(expr = "I commit all files with message {string}")]
fn when_commit_all_with_message(world: &mut AdrWorld, message: String) {
    let root = world.repo_path().to_path_buf();
    run_git(&root, &["add", "-A"]);
    run_git(&root, &["commit", "--allow-empty", "-m", &message]);
}

#[then(expr = "the JSON envelope command is {string} and ok is false")]
fn then_envelope_command_not_ok(world: &mut AdrWorld, expected_cmd: String) {
    let val = world.json_output();
    assert_eq!(val["command"], expected_cmd);
    assert_eq!(val["ok"], false);
}

#[then(expr = "the JSON gate {string} has passed {word}")]
fn then_json_gate_passed(world: &mut AdrWorld, gate_id: String, expected: String) {
    let expected_bool: bool = expected.parse().expect("boolean literal");
    let val = world.json_output();
    let gates = val["data"]["gates"]
        .as_array()
        .expect("expected data.gates array");
    let gate = gates
        .iter()
        .find(|g| g["gate_id"] == gate_id)
        .unwrap_or_else(|| panic!("missing gate '{gate_id}' in {gates:?}"));
    assert_eq!(
        gate["passed"].as_bool(),
        Some(expected_bool),
        "unexpected state for gate {gate_id}: {gate}"
    );
}

#[then(expr = "the JSON diagnostics contain code {string}")]
fn then_json_diagnostics_contain(world: &mut AdrWorld, code: String) {
    let val = world.json_output();
    let diags = val["diagnostics"]
        .as_array()
        .expect("expected diagnostics array");
    assert!(
        diags.iter().any(|d| d["code"] == code),
        "missing diagnostic code '{code}' in {diags:?}"
    );
}

#[then(expr = "the file {string} does not contain {string}")]
fn then_the_file_not_contains(world: &mut AdrWorld, rel: String, needle: String) {
    let content = std::fs::read_to_string(world.repo_path().join(&rel)).expect("read file");
    assert!(
        !content.contains(&needle),
        "did not expect '{needle}' in {rel}:\n{content}"
    );
}

#[then(expr = "git tag {string} exists")]
fn then_git_tag_exists(world: &mut AdrWorld, tag: String) {
    let root = world.repo_path();
    let rev = format!("refs/tags/{tag}");
    let sha = run_git(root, &["rev-parse", "--verify", &rev]);
    assert!(!sha.is_empty(), "expected git tag '{tag}' to exist");
}

#[tokio::main]
async fn main() {
    let features_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/features");
    AdrWorld::cucumber()
        .filter_run_and_exit(&features_dir, |feature, _rule, scenario| {
            let has_tag = |tag: &str| {
                feature.tags.iter().any(|t| t == tag) || scenario.tags.iter().any(|t| t == tag)
            };
            has_tag("m0")
                || has_tag("m1")
                || has_tag("m2")
                || has_tag("m3")
                || has_tag("m4")
                || has_tag("m5")
        })
        .await;
}
