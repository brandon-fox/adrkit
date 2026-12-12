#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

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
    PathBuf::from(env!("CARGO_BIN_EXE_adr"))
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

#[when(expr = "I invoke the {string} entrypoint with args {string}")]
fn when_invoke_entrypoint(world: &mut AdrWorld, persona: String, args_str: String) {
    let args: Vec<&str> = args_str.split_whitespace().collect();
    let out = Command::new(adr_bin_path())
        .current_dir(world.repo_path())
        .env("ADRKIT_INVOKED_AS", persona)
        .args(args)
        .output()
        .expect("execute adr binary");

    world.last_exit_code = out.status.code();
    world.last_stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    world.last_stderr = String::from_utf8_lossy(&out.stderr).into_owned();
}

#[when(expr = "I invoke a symlink named {string} with args {string}")]
fn when_invoke_symlink(world: &mut AdrWorld, symlink_name: String, args_str: String) {
    let symlink_dir = TempDir::new().expect("symlink tempdir");
    let link_path = symlink_dir.path().join(&symlink_name);

    #[cfg(unix)]
    std::os::unix::fs::symlink(adr_bin_path(), &link_path).expect("create unix symlink");

    #[cfg(not(unix))]
    std::fs::copy(adr_bin_path(), &link_path).expect("copy binary");

    let args: Vec<&str> = args_str.split_whitespace().collect();
    let out = Command::new(&link_path)
        .current_dir(world.repo_path())
        .env_remove("ADRKIT_INVOKED_AS")
        .args(args)
        .output()
        .expect("execute symlinked binary");

    world.last_exit_code = out.status.code();
    world.last_stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    world.last_stderr = String::from_utf8_lossy(&out.stderr).into_owned();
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

#[tokio::main]
async fn main() {
    let features_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/features");
    AdrWorld::cucumber()
        .filter_run_and_exit(&features_dir, |feature, _rule, scenario| {
            let has_tag = |tag: &str| {
                feature.tags.iter().any(|t| t == tag) || scenario.tags.iter().any(|t| t == tag)
            };
            has_tag("m0") || has_tag("m1")
        })
        .await;
}
