//! Runs every ```` ```console ```` block in `docs/**/*.md` against the built binaries.
//!
//! The docs own nothing about command output: each page's console blocks are executed
//! in order, in one fresh empty directory per page, with [`trycmd`]. A block whose
//! output no longer matches the binary fails the build. Use `[..]` for values that
//! change from run to run (dates, versions). Blocks fenced as `bash`, `yaml` and so on
//! are illustrative and not executed; only `console` blocks are.

use std::path::{Path, PathBuf};

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("read docs dir")
        .map(|e| e.expect("dir entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
}

#[test]
fn docs_console_examples_match_the_binary() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let mut pages = Vec::new();
    markdown_files(&docs, &mut pages);

    // trycmd only sandboxes a `.md` case (fresh writable temp dir, steps run in order)
    // when a sibling `<name>.out/` exists, so stage each page next to an empty one
    // instead of committing fixture directories into docs/.
    let staging = tempfile::tempdir().expect("staging dir");
    // The binaries read ADR_* config, ADRKEEP_INVOKED_AS and CI from the environment;
    // drop any inherited values so the examples show the documented defaults. This test
    // binary holds this one test, so no other thread reads the environment meanwhile.
    for (key, _) in std::env::vars_os() {
        let key_str = key.to_string_lossy();
        if key_str.starts_with("ADR_") || key_str.starts_with("ADRKEEP_") || key_str == "CI" {
            std::env::remove_var(&key);
        }
    }
    let cases = trycmd::TestCases::new();
    cases
        .register_bin("adrkeep", trycmd::cargo::cargo_bin!("adrkeep"))
        .register_bin("pyadr", trycmd::cargo::cargo_bin!("pyadr"))
        .register_bin("git-adr", trycmd::cargo::cargo_bin!("git-adr"))
        .env("NO_COLOR", "1");
    let mut staged = 0;
    for page in pages {
        let text = std::fs::read_to_string(&page).expect("read page");
        if !text.contains("```console") {
            continue;
        }
        let rel = page.strip_prefix(&docs).expect("page under docs/");
        let name = rel.to_string_lossy().replace(['/', '\\'], "__");
        let case = staging.path().join(&name);
        std::fs::write(&case, text).expect("stage page");
        let out_dir = case.with_extension("out");
        std::fs::create_dir(&out_dir).expect("create .out");
        std::fs::write(out_dir.join(".keep"), "").expect("create .keep");
        cases.case(&case);
        staged += 1;
    }
    assert!(staged > 0, "no ```console blocks found under docs/");
}
