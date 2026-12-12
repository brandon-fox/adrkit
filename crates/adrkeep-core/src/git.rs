//! Hardened wrapper around the system `git` CLI (`ADR-0001`).
//!
//! By invoking `git` directly via `std::process::Command` (with `shell = false`
//! and explicit `--` path delimiters) instead of linking `libgit2-sys` or
//! `GitPython`, `adrkeep` avoids native C CVEs, OpenSSL build complexity, and
//! cross-compilation issues while honoring user/repo git configuration.

use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

/// Errors raised when validating git refs or running `git` subprocesses.
#[derive(Debug, Error)]
pub enum GitError {
    /// Failed to spawn the `git` executable (e.g. `git` missing from `PATH`).
    #[error("failed to execute git command: {0}")]
    Spawn(#[from] std::io::Error),
    /// The `git` subprocess exited with a non-zero status code.
    #[error("git command `{command}` failed: {stderr}")]
    CommandFailed { command: String, stderr: String },
    /// A ref or branch name failed [`validate_git_ref`] safety checks.
    #[error("unsafe git ref or branch name rejected: '{name}'")]
    UnsafeRef { name: String },
}

/// Validates a git ref or branch name before passing it to `git`.
///
/// Rejects leading `-` (prevents CLI flag/option injection such as
/// `--upload-pack=...`), path/reflog traversal sequences (`..`, `@{`, `//`),
/// `.lock` suffixes, control characters, whitespace, and git metacharacters.
pub fn validate_git_ref(name: &str) -> Result<(), GitError> {
    let bad = name.is_empty()
        || name == "@"
        || name.starts_with('-')
        || name.starts_with('/')
        || name.ends_with('/')
        || name.ends_with('.')
        || name.contains("..")
        || name.contains("@{")
        || name.contains("//")
        || name
            .split('/')
            .any(|seg| seg.is_empty() || seg.starts_with('.') || seg.ends_with(".lock"))
        || name.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        });
    if bad {
        return Err(GitError::UnsafeRef {
            name: name.to_string(),
        });
    }
    Ok(())
}

/// Minimal `git` CLI client bound to a repository working directory.
#[derive(Debug, Clone)]
pub struct GitClient {
    workdir: PathBuf,
}

impl GitClient {
    /// Creates a [`GitClient`] rooted at `workdir`.
    pub fn new(workdir: impl Into<PathBuf>) -> Self {
        Self {
            workdir: workdir.into(),
        }
    }

    fn run_args<I, S>(&self, args: I) -> Result<String, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let argv: Vec<std::ffi::OsString> =
            args.into_iter().map(|s| s.as_ref().to_owned()).collect();
        let output = Command::new("git")
            .current_dir(&self.workdir)
            .env_remove("ADRKEEP_INVOKED_AS")
            .args(&argv)
            .output()?;
        if !output.status.success() {
            let command = argv
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(GitError::CommandFailed { command, stderr });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Returns `true` when `workdir` is inside an active git work tree.
    pub fn is_inside_work_tree(&self) -> bool {
        self.run_args(["rev-parse", "--is-inside-work-tree"])
            .map(|out| out == "true")
            .unwrap_or(false)
    }

    /// Returns `true` if `rev` is a safe ref name that resolves in git.
    pub fn rev_exists(&self, rev: &str) -> bool {
        validate_git_ref(rev).is_ok()
            && self
                .run_args(["rev-parse", "--verify", "--quiet", rev])
                .is_ok()
    }

    pub fn has_commits(&self) -> bool {
        self.run_args(["rev-parse", "--verify", "--quiet", "HEAD"])
            .is_ok()
    }

    /// Initializes a new git repository and points `HEAD` to `refs/heads/<initial_branch>`.
    pub fn init(&self, initial_branch: &str) -> Result<(), GitError> {
        validate_git_ref(initial_branch)?;
        self.run_args(["init"])?;
        // Use `symbolic-ref` after `init` so older git releases lacking `-b` behave identically.
        let head_ref = format!("refs/heads/{initial_branch}");
        self.run_args(["symbolic-ref", "HEAD", &head_ref])?;
        Ok(())
    }

    /// Returns the abbreviated current branch name (`HEAD`).
    pub fn current_branch(&self) -> Result<String, GitError> {
        self.run_args(["rev-parse", "--abbrev-ref", "HEAD"])
    }

    /// Creates and checks out `branch`, optionally rooted at `base` when that ref exists.
    pub fn checkout_new_branch(&self, branch: &str, base: Option<&str>) -> Result<(), GitError> {
        validate_git_ref(branch)?;
        if let Some(base_rev) = base {
            validate_git_ref(base_rev)?;
            if self.rev_exists(base_rev) {
                self.run_args(["checkout", "-b", branch, base_rev])?;
                return Ok(());
            }
            if self.has_commits() {
                return Err(GitError::CommandFailed {
                    command: format!("git checkout -b {branch} {base_rev}"),
                    stderr: format!("base branch or revision '{base_rev}' does not exist"),
                });
            }
        }
        self.run_args(["checkout", "-b", branch])?;
        Ok(())
    }

    /// Stages added, modified, and removed ADR paths with `git add -A -- <paths...>`.
    ///
    /// `-A` ensures renames (such as promoting `XXXX-<slug>.md` to `NNNN-<slug>.md`)
    /// stage both the deletion and the new file in a single invocation, separated by `--`
    /// so filenames starting with `-` cannot be interpreted as flags.
    pub fn stage_paths(&self, paths: &[&Path]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args: Vec<std::ffi::OsString> = vec!["add".into(), "-A".into(), "--".into()];
        for path in paths {
            let rel = path.strip_prefix(&self.workdir).unwrap_or(path);
            args.push(rel.as_os_str().to_owned());
        }
        self.run_args(args)?;
        Ok(())
    }

    /// Commits currently staged changes with `message` and returns the short commit SHA.
    pub fn commit(&self, message: &str) -> Result<String, GitError> {
        self.run_args(["commit", "-m", message])?;
        self.run_args(["rev-parse", "--short", "HEAD"])
    }

    /// Collect repository-relative paths changed since `base_rev` (via three-dot diff against HEAD)
    /// combined with staged, unstaged, and untracked non-ignored working-tree changes.
    pub fn diff_changed_paths(&self, base_rev: &str) -> Result<Vec<String>, GitError> {
        validate_git_ref(base_rev)?;
        self.run_args(["rev-parse", "--verify", base_rev])?;

        let mut paths = std::collections::BTreeSet::new();
        let collect = |raw: &str, out: &mut std::collections::BTreeSet<String>| {
            for line in raw.lines() {
                let normalized = line.trim().replace('\\', "/");
                if !normalized.is_empty() {
                    out.insert(normalized);
                }
            }
        };

        if self.rev_exists("HEAD") {
            // Prefer merge-base three-dot diff; fall back to two-point diff when unrelated/shallow.
            let range = format!("{base_rev}...HEAD");
            let committed = match self.run_args(["diff", "--name-only", &range]) {
                Ok(out) => out,
                Err(_) => self.run_args(["diff", "--name-only", base_rev, "HEAD"])?,
            };
            collect(&committed, &mut paths);

            let worktree = self.run_args(["diff", "--name-only", "HEAD"])?;
            collect(&worktree, &mut paths);
        } else {
            let worktree = self.run_args(["diff", "--name-only", base_rev])?;
            collect(&worktree, &mut paths);
        }

        // Include untracked non-ignored files so newly created source files get scoped ADR context.
        let untracked = self.run_args(["ls-files", "--others", "--exclude-standard"])?;
        collect(&untracked, &mut paths);

        Ok(paths.into_iter().collect())
    }

    pub fn is_worktree_clean(&self) -> Result<bool, GitError> {
        let out = self.run_args(["status", "--porcelain"])?;
        Ok(out.trim().is_empty())
    }

    pub fn head_commit_sha(&self) -> Result<String, GitError> {
        self.run_args(["rev-parse", "HEAD"])
    }

    pub fn tag_commit_sha(&self, tag: &str) -> Result<Option<String>, GitError> {
        validate_git_ref(tag)?;
        let peeled = format!("refs/tags/{tag}^{{commit}}");
        match self.run_args(["rev-parse", "--verify", "--quiet", &peeled]) {
            Ok(sha) if !sha.trim().is_empty() => Ok(Some(sha)),
            Ok(_) | Err(GitError::CommandFailed { .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn list_version_tags(&self) -> Result<Vec<String>, GitError> {
        let out = self.run_args(["tag", "--list", "v[0-9]*"])?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect())
    }

    pub fn commit_messages_since(&self, since_tag: Option<&str>) -> Result<Vec<String>, GitError> {
        if !self.rev_exists("HEAD") {
            return Ok(Vec::new());
        }
        let range = match since_tag {
            Some(tag) => {
                validate_git_ref(tag)?;
                format!("refs/tags/{tag}..HEAD")
            }
            None => "HEAD".to_string(),
        };
        let output = Command::new("git")
            .current_dir(&self.workdir)
            .args(["log", "--format=%B%x1e", &range])
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(GitError::CommandFailed {
                command: format!("git log --format=%B%x1e {range}"),
                stderr,
            });
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        Ok(raw
            .split('\x1e')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(ToString::to_string)
            .collect())
    }

    pub fn is_ancestor(&self, ancestor_ref: &str, descendant_ref: &str) -> Result<bool, GitError> {
        validate_git_ref(ancestor_ref)?;
        validate_git_ref(descendant_ref)?;
        let output = Command::new("git")
            .current_dir(&self.workdir)
            .args(["merge-base", "--is-ancestor", ancestor_ref, descendant_ref])
            .output()?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(GitError::CommandFailed {
                command: format!("merge-base --is-ancestor {ancestor_ref} {descendant_ref}"),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            }),
        }
    }

    pub fn create_annotated_tag(&self, tag: &str, message: &str) -> Result<(), GitError> {
        validate_git_ref(tag)?;
        self.run_args(["tag", "-a", tag, "-m", message])?;
        Ok(())
    }

    pub fn is_reachable_from_release_branch(&self) -> bool {
        let Ok(out) = self.run_args([
            "for-each-ref",
            "--contains",
            "HEAD",
            "--format=%(refname:short)",
            "refs/heads/release",
            "refs/remotes/origin/release",
        ]) else {
            return false;
        };
        out.lines().any(|l| !l.trim().is_empty())
    }
}

#[cfg(test)]
mod diff_tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn diff_changed_paths_tracks_branch_commits_and_untracked_files() {
        let dir = TempDir::new().expect("tempdir");
        let git = GitClient::new(dir.path());
        git.init("main").expect("git init");
        git.run_args(["config", "user.name", "Test User"])
            .expect("user");
        git.run_args(["config", "user.email", "test@example.com"])
            .expect("email");
        git.run_args(["config", "commit.gpgsign", "false"])
            .expect("gpgsign");

        fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        fs::write(dir.path().join("src/base.rs"), "pub fn base() {}\n").expect("write");
        git.stage_paths(&[Path::new("src/base.rs")]).expect("stage");
        git.commit("initial main commit").expect("commit");

        git.checkout_new_branch("feat/diff-test", Some("main"))
            .expect("branch");
        fs::write(dir.path().join("src/committed.rs"), "pub fn c() {}\n").expect("write");
        git.stage_paths(&[Path::new("src/committed.rs")])
            .expect("stage2");
        git.commit("branch commit").expect("commit2");

        fs::write(dir.path().join("src/untracked.rs"), "pub fn u() {}\n").expect("write3");

        let changed = git.diff_changed_paths("main").expect("diff_changed_paths");
        assert!(changed.contains(&"src/committed.rs".to_string()));
        assert!(changed.contains(&"src/untracked.rs".to_string()));
        assert!(!changed.contains(&"src/base.rs".to_string()));

        assert!(git.diff_changed_paths("bad..ref").is_err());
        assert!(git.diff_changed_paths("nonexistent-branch").is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn validate_git_ref_rejects_option_injection_and_traversal() {
        for bad in [
            "",
            "@",
            "-f",
            "--upload-pack=evil",
            "feat..main",
            "feat/@{1}",
            "feat branch",
            "feat.lock",
            "feat.lock/sub",
            ".hidden",
            "feat/.hidden",
        ] {
            assert!(validate_git_ref(bad).is_err(), "expected '{bad}' to fail");
        }
        assert!(validate_git_ref("adr/propose-use-chacha20").is_ok());
    }

    #[test]
    fn git_client_init_branch_stage_and_commit_roundtrip() {
        let dir = TempDir::new().expect("tempdir");
        let git = GitClient::new(dir.path());
        git.init("main").expect("git init");
        assert!(git.is_inside_work_tree());

        git.run_args(["config", "user.name", "ADR Test"])
            .expect("name");
        git.run_args(["config", "user.email", "adr@example.com"])
            .expect("email");
        git.run_args(["config", "commit.gpgsign", "false"])
            .expect("gpgsign");
        git.run_args(["commit", "--allow-empty", "-m", "init"])
            .expect("empty commit");

        let missing_err = git
            .checkout_new_branch("adr/missing-base", Some("does-not-exist"))
            .expect_err("missing base_rev should fail on non-unborn repo");
        assert!(matches!(missing_err, GitError::CommandFailed { .. }));

        let unsafe_err = git
            .checkout_new_branch("adr/unsafe-base", Some("--upload-pack=evil"))
            .expect_err("unsafe base_rev should fail");
        assert!(matches!(unsafe_err, GitError::UnsafeRef { .. }));

        git.checkout_new_branch("adr/propose-test", Some("main"))
            .expect("checkout branch");
        assert_eq!(git.current_branch().expect("branch"), "adr/propose-test");

        let adr_file = dir.path().join("docs/adr/XXXX-test.md");
        fs::create_dir_all(adr_file.parent().unwrap()).expect("mkdir");
        fs::write(&adr_file, "# Test\n").expect("write");

        git.stage_paths(&[adr_file.as_path()]).expect("stage");
        let sha = git.commit("docs(adr): propose XXXX-test").expect("commit");
        assert!(!sha.is_empty());
    }

    #[test]
    fn git_client_tags_cleanliness_and_commit_logs() {
        let dir = TempDir::new().expect("tempdir");
        let git = GitClient::new(dir.path());
        git.init("main").expect("git init");
        git.run_args(["config", "user.name", "Release Tester"])
            .expect("name");
        git.run_args(["config", "user.email", "rel@example.com"])
            .expect("email");
        git.run_args(["config", "commit.gpgsign", "false"])
            .expect("gpgsign");

        fs::write(dir.path().join("README.md"), "# Init\n").expect("write");
        git.stage_paths(&[Path::new("README.md")]).expect("stage");
        git.commit("chore: initial").expect("commit");
        assert!(git.is_worktree_clean().expect("clean"));

        git.create_annotated_tag("v0.1.0", "Release v0.1.0")
            .expect("tag");
        let head = git.head_commit_sha().expect("head");
        assert_eq!(
            git.tag_commit_sha("v0.1.0").expect("tag sha"),
            Some(head.clone())
        );
        assert_eq!(git.tag_commit_sha("v9.9.9").expect("missing tag"), None);
        assert_eq!(
            git.list_version_tags().expect("list tags"),
            vec!["v0.1.0".to_string()]
        );

        fs::write(dir.path().join("README.md"), "# Updated\n").expect("dirty");
        assert!(!git.is_worktree_clean().expect("dirty"));
        git.stage_paths(&[Path::new("README.md")]).expect("stage2");
        git.commit("feat: add release checks\n\nBREAKING CHANGE: strict mode")
            .expect("commit2");

        let msgs = git
            .commit_messages_since(Some("v0.1.0"))
            .expect("commit logs");
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("BREAKING CHANGE: strict mode"));
        assert!(git.is_ancestor("v0.1.0", "HEAD").expect("ancestor"));
    }
}
