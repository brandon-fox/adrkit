use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::semver::SemVer;

const WORKSPACE_CRATES: [&str; 3] = ["adrkeep-core", "adrkeep-mcp", "adrkeep-cli"];
const BANNED_SYS_CRATES: [&str; 2] = ["libgit2-sys", "openssl-sys"];

#[derive(Debug, Clone)]
pub struct ManifestSnapshot {
    pub cargo_version: Option<SemVer>,
    pub cargo_raw_version: Option<String>,
    pub cargo_has_unsafe_forbid: bool,
    pub cargo_repo_url: Option<String>,
    pub cargo_dep_mismatches: Vec<String>,
    pub cargo_lock_present: bool,
    pub cargo_lock_versions: BTreeMap<String, String>,
    pub cargo_lock_banned_crates: Vec<String>,
    pub pyproject_present: bool,
    pub pyproject_version: Option<String>,
    pub pyproject_zero_deps: bool,
    pub pyproject_maturin_bin: bool,
    pub errors: Vec<(String, String)>,
}

impl ManifestSnapshot {
    pub fn load(repo_root: &Path) -> Self {
        let mut errors = Vec::new();
        let mut cargo_version = None;
        let mut cargo_raw_version = None;
        let mut cargo_has_unsafe_forbid = false;
        let mut cargo_repo_url = None;
        let mut cargo_dep_mismatches = Vec::new();

        let cargo_path = repo_root.join("Cargo.toml");
        if cargo_path.is_file() {
            match fs::read_to_string(&cargo_path) {
                Ok(raw) => match toml::from_str::<toml::Value>(&raw) {
                    Ok(doc) => {
                        let ver_str = doc
                            .get("workspace")
                            .and_then(|w| w.get("package"))
                            .and_then(|p| p.get("version"))
                            .and_then(toml::Value::as_str)
                            .or_else(|| {
                                doc.get("package")
                                    .and_then(|p| p.get("version"))
                                    .and_then(toml::Value::as_str)
                            });
                        if let Some(v) = ver_str {
                            cargo_raw_version = Some(v.to_string());
                            match SemVer::parse(v) {
                                Ok(sv) => cargo_version = Some(sv),
                                Err(e) => errors.push(("Cargo.toml".to_string(), e)),
                            }
                        } else {
                            errors.push((
                                "Cargo.toml".to_string(),
                                "Missing [workspace.package].version or [package].version."
                                    .to_string(),
                            ));
                        }

                        cargo_repo_url = doc
                            .get("workspace")
                            .and_then(|w| w.get("package"))
                            .and_then(|p| p.get("repository"))
                            .and_then(toml::Value::as_str)
                            .or_else(|| {
                                doc.get("package")
                                    .and_then(|p| p.get("repository"))
                                    .and_then(toml::Value::as_str)
                            })
                            .map(ToString::to_string);

                        cargo_has_unsafe_forbid = doc
                            .get("workspace")
                            .and_then(|w| w.get("lints"))
                            .and_then(|l| l.get("rust"))
                            .and_then(|r| r.get("unsafe_code"))
                            .and_then(toml::Value::as_str)
                            == Some("forbid")
                            || doc
                                .get("lints")
                                .and_then(|l| l.get("rust"))
                                .and_then(|r| r.get("unsafe_code"))
                                .and_then(toml::Value::as_str)
                                == Some("forbid");

                        if let Some(expected) = cargo_raw_version.as_deref() {
                            if let Some(deps) = doc
                                .get("workspace")
                                .and_then(|w| w.get("dependencies"))
                                .and_then(toml::Value::as_table)
                            {
                                for crate_name in WORKSPACE_CRATES {
                                    if let Some(dep_val) = deps.get(crate_name) {
                                        let dep_ver =
                                            dep_val.get("version").and_then(toml::Value::as_str);
                                        if let Some(dv) = dep_ver {
                                            if dv != expected {
                                                cargo_dep_mismatches.push(format!(
                                                    "[workspace.dependencies].{crate_name} version '{dv}' != '{expected}'"
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => errors.push((
                        "Cargo.toml".to_string(),
                        format!("Invalid TOML in Cargo.toml: {err}"),
                    )),
                },
                Err(err) => errors.push((
                    "Cargo.toml".to_string(),
                    format!("Failed to read Cargo.toml: {err}"),
                )),
            }
        } else {
            errors.push((
                "Cargo.toml".to_string(),
                "Cargo.toml is missing at repository root.".to_string(),
            ));
        }

        let mut cargo_lock_present = false;
        let mut cargo_lock_versions = BTreeMap::new();
        let mut cargo_lock_banned_crates = Vec::new();
        let lock_path = repo_root.join("Cargo.lock");
        if lock_path.is_file() {
            cargo_lock_present = true;
            match fs::read_to_string(&lock_path) {
                Ok(raw) => match toml::from_str::<toml::Value>(&raw) {
                    Ok(doc) => {
                        if let Some(pkgs) = doc.get("package").and_then(toml::Value::as_array) {
                            for pkg in pkgs {
                                let name =
                                    pkg.get("name").and_then(toml::Value::as_str).unwrap_or("");
                                let ver = pkg
                                    .get("version")
                                    .and_then(toml::Value::as_str)
                                    .unwrap_or("");
                                if WORKSPACE_CRATES.contains(&name) {
                                    cargo_lock_versions.insert(name.to_string(), ver.to_string());
                                }
                                if BANNED_SYS_CRATES.contains(&name)
                                    && !cargo_lock_banned_crates.contains(&name.to_string())
                                {
                                    cargo_lock_banned_crates.push(name.to_string());
                                }
                            }
                        }
                    }
                    Err(err) => errors.push((
                        "Cargo.lock".to_string(),
                        format!("Invalid TOML in Cargo.lock: {err}"),
                    )),
                },
                Err(err) => errors.push((
                    "Cargo.lock".to_string(),
                    format!("Failed to read Cargo.lock: {err}"),
                )),
            }
        } else {
            errors.push((
                "Cargo.lock".to_string(),
                "Cargo.lock is missing at repository root.".to_string(),
            ));
        }

        let mut pyproject_present = false;
        let mut pyproject_version = None;
        let mut pyproject_zero_deps = false;
        let mut pyproject_maturin_bin = false;
        let py_path = repo_root.join("pyproject.toml");
        if py_path.is_file() {
            pyproject_present = true;
            match fs::read_to_string(&py_path) {
                Ok(raw) => match toml::from_str::<toml::Value>(&raw) {
                    Ok(doc) => {
                        pyproject_version = doc
                            .get("project")
                            .and_then(|p| p.get("version"))
                            .and_then(toml::Value::as_str)
                            .map(ToString::to_string);
                        if pyproject_version.is_none() {
                            errors.push((
                                "pyproject.toml".to_string(),
                                "Missing [project].version in pyproject.toml.".to_string(),
                            ));
                        }
                        pyproject_zero_deps = doc
                            .get("project")
                            .and_then(|p| p.get("dependencies"))
                            .and_then(toml::Value::as_array)
                            .is_some_and(Vec::is_empty);
                        pyproject_maturin_bin = doc
                            .get("tool")
                            .and_then(|t| t.get("maturin"))
                            .and_then(|m| m.get("bindings"))
                            .and_then(toml::Value::as_str)
                            == Some("bin");
                    }
                    Err(err) => errors.push((
                        "pyproject.toml".to_string(),
                        format!("Invalid TOML in pyproject.toml: {err}"),
                    )),
                },
                Err(err) => errors.push((
                    "pyproject.toml".to_string(),
                    format!("Failed to read pyproject.toml: {err}"),
                )),
            }
        } else {
            errors.push((
                "pyproject.toml".to_string(),
                "pyproject.toml is missing at repository root.".to_string(),
            ));
        }

        Self {
            cargo_version,
            cargo_raw_version,
            cargo_has_unsafe_forbid,
            cargo_repo_url,
            cargo_dep_mismatches,
            cargo_lock_present,
            cargo_lock_versions,
            cargo_lock_banned_crates,
            pyproject_present,
            pyproject_version,
            pyproject_zero_deps,
            pyproject_maturin_bin,
            errors,
        }
    }

    pub fn parity_issues(&self) -> Vec<(String, String)> {
        let mut issues = self.errors.clone();
        for mismatch in &self.cargo_dep_mismatches {
            issues.push(("Cargo.toml".to_string(), mismatch.clone()));
        }
        if let Some(ref sv) = self.cargo_version {
            let cargo_str = sv.to_string();
            for (pkg, lock_ver) in &self.cargo_lock_versions {
                if lock_ver != &cargo_str {
                    issues.push((
                        "Cargo.lock".to_string(),
                        format!("Cargo.lock package '{pkg}' version '{lock_ver}' != Cargo.toml '{cargo_str}'."),
                    ));
                }
            }
            if self.cargo_lock_present && self.cargo_lock_versions.is_empty() {
                issues.push((
                    "Cargo.lock".to_string(),
                    "Cargo.lock contains zero workspace adrkeep-* package entries.".to_string(),
                ));
            }
            if let Some(ref py_ver) = self.pyproject_version {
                match sv.to_pep440() {
                    None => issues.push((
                        "Cargo.toml".to_string(),
                        format!(
                            "Cargo.toml version '{cargo_str}' has no valid PEP 440 equivalent; use a prerelease of the form alpha.N, beta.N, rc.N or dev.N."
                        ),
                    )),
                    Some(expected) if py_ver.trim() != expected => issues.push((
                        "pyproject.toml".to_string(),
                        format!(
                            "pyproject.toml version '{py_ver}' does not match Cargo.toml '{cargo_str}' (expected PEP 440 '{expected}')."
                        ),
                    )),
                    Some(_) => {}
                }
            }
        }
        issues
    }
}

/// Validates the release-please configuration that owns tagging, `CHANGELOG.md`, and publishing.
///
/// Returns `(file, message)` pairs; an empty vector means the config is consistent with the
/// Cargo/pyproject manifests.
pub fn release_please_issues(
    repo_root: &Path,
    cargo_version: Option<&SemVer>,
) -> Vec<(String, String)> {
    let mut issues = Vec::new();
    let config_path = repo_root.join("release-please-config.json");
    let manifest_path = repo_root.join(".release-please-manifest.json");

    let config: Option<serde_json::Value> = match fs::read_to_string(&config_path) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(v) => Some(v),
            Err(err) => {
                issues.push((
                    "release-please-config.json".to_string(),
                    format!("invalid JSON: {err}"),
                ));
                None
            }
        },
        Err(_) => {
            issues.push((
                "release-please-config.json".to_string(),
                "file is missing".to_string(),
            ));
            None
        }
    };

    match fs::read_to_string(&manifest_path) {
        Ok(raw) => match serde_json::from_str::<serde_json::Value>(&raw) {
            Ok(v) => {
                let tracked = v.get(".").and_then(|x| x.as_str());
                match (tracked, cargo_version) {
                    (Some(t), Some(cur)) if t != cur.to_string() => issues.push((
                        ".release-please-manifest.json".to_string(),
                        format!("tracks version '{t}' but Cargo.toml is '{cur}'"),
                    )),
                    (None, _) => issues.push((
                        ".release-please-manifest.json".to_string(),
                        "missing root package (\".\") version".to_string(),
                    )),
                    _ => {}
                }
            }
            Err(err) => issues.push((
                ".release-please-manifest.json".to_string(),
                format!("invalid JSON: {err}"),
            )),
        },
        Err(_) => issues.push((
            ".release-please-manifest.json".to_string(),
            "file is missing".to_string(),
        )),
    }

    if let Some(cfg) = config {
        let extra: Vec<String> = cfg
            .pointer("/packages/./extra-files")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|e| e.get("path").and_then(|p| p.as_str()))
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();
        for required in ["Cargo.toml", "pyproject.toml", "Cargo.lock"] {
            if !extra.iter().any(|p| p == required) {
                issues.push((
                    "release-please-config.json".to_string(),
                    format!("extra-files does not bump '{required}' on release"),
                ));
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn release_please_config_is_validated_against_manifests() {
        let dir = tempfile::TempDir::new().unwrap();
        let v = SemVer::parse("0.1.0").unwrap();
        assert!(!release_please_issues(dir.path(), Some(&v)).is_empty());

        fs::write(
            dir.path().join("release-please-config.json"),
            r#"{"packages":{".":{"extra-files":[{"path":"Cargo.toml"},{"path":"pyproject.toml"},{"path":"Cargo.lock"}]}}}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join(".release-please-manifest.json"),
            r#"{".":"0.1.0"}"#,
        )
        .unwrap();
        assert!(release_please_issues(dir.path(), Some(&v)).is_empty());

        let v2 = SemVer::parse("0.2.0").unwrap();
        assert_eq!(release_please_issues(dir.path(), Some(&v2)).len(), 1);
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn snapshot(files: &[(&str, &str)]) -> ManifestSnapshot {
        let dir = TempDir::new().expect("tempdir");
        for (name, body) in files {
            fs::write(dir.path().join(name), body).expect("write");
        }
        ManifestSnapshot::load(dir.path())
    }

    fn issues(s: &ManifestSnapshot) -> String {
        s.parity_issues()
            .iter()
            .map(|(f, m)| format!("{f}: {m}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn missing_files_are_reported() {
        let s = snapshot(&[]);
        let all = issues(&s);
        assert!(all.contains("Cargo.toml is missing"), "{all}");
        assert!(all.contains("Cargo.lock"), "{all}");
    }

    #[test]
    fn invalid_toml_and_versions_are_reported() {
        let all = issues(&snapshot(&[
            ("Cargo.toml", "[broken"),
            ("Cargo.lock", "[broken"),
        ]));
        assert!(all.contains("Invalid TOML in Cargo.toml"), "{all}");
        assert!(all.contains("Invalid TOML in Cargo.lock"), "{all}");

        let all = issues(&snapshot(&[("Cargo.toml", "[package]\nname = \"x\"\n")]));
        assert!(all.contains("Missing [workspace.package].version"), "{all}");

        let all = issues(&snapshot(&[(
            "Cargo.toml",
            "[package]\nversion = \"one\"\n",
        )]));
        assert!(all.contains("Cargo.toml"), "{all}");
    }

    #[test]
    fn package_layout_drift_and_pep440_mismatch() {
        let s = snapshot(&[
            (
                "Cargo.toml",
                "[package]\nversion = \"0.2.0\"\nrepository = \"https://example.com/r\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n\n[workspace.dependencies]\nadrkeep-core = { version = \"0.1.0\", path = \"x\" }\n",
            ),
            (
                "Cargo.lock",
                "version = 3\n\n[[package]]\nname = \"adrkeep-core\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"openssl-sys\"\nversion = \"1\"\n\n[[package]]\nname = \"openssl-sys\"\nversion = \"2\"\n",
            ),
            ("pyproject.toml", "[project]\nversion = \"0.1.0\"\n"),
        ]);
        assert!(s.cargo_has_unsafe_forbid);
        assert_eq!(s.cargo_lock_banned_crates, vec!["openssl-sys".to_string()]);
        let all = issues(&s);
        assert!(
            all.contains("[workspace.dependencies].adrkeep-core"),
            "{all}"
        );
        assert!(all.contains("Cargo.lock package 'adrkeep-core'"), "{all}");
        assert!(all.contains("does not match Cargo.toml"), "{all}");
    }

    #[test]
    fn lock_without_workspace_crates_and_non_pep440_prerelease() {
        let s = snapshot(&[
            ("Cargo.toml", "[package]\nversion = \"0.2.0-weird.1\"\n"),
            ("Cargo.lock", "version = 3\n"),
            ("pyproject.toml", "[project]\nversion = \"0.2.0\"\n"),
        ]);
        let all = issues(&s);
        assert!(all.contains("zero workspace adrkeep-* package"), "{all}");
        assert!(all.contains("no valid PEP 440 equivalent"), "{all}");
    }

    #[test]
    fn release_please_manifest_variants() {
        let dir = TempDir::new().expect("tempdir");
        let v = SemVer::parse("0.1.0").expect("v");
        fs::write(dir.path().join("release-please-config.json"), "{bad").expect("w");
        fs::write(dir.path().join(".release-please-manifest.json"), "{bad").expect("w");
        let all = release_please_issues(dir.path(), Some(&v));
        assert_eq!(
            all.iter()
                .filter(|(_, m)| m.contains("invalid JSON"))
                .count(),
            2
        );

        fs::write(dir.path().join("release-please-config.json"), "{}").expect("w");
        fs::write(dir.path().join(".release-please-manifest.json"), "{}").expect("w");
        let all = release_please_issues(dir.path(), Some(&v));
        assert!(all.iter().any(|(_, m)| m.contains("missing root package")));
        assert_eq!(
            all.iter()
                .filter(|(_, m)| m.contains("extra-files"))
                .count(),
            3
        );
    }
}
