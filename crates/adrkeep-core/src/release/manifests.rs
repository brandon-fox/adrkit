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
                if !sv.matches_pep440(py_ver) {
                    issues.push((
                        "pyproject.toml".to_string(),
                        format!(
                            "pyproject.toml version '{py_ver}' does not match Cargo.toml '{cargo_str}' (expected PEP 440 '{}').",
                            sv.to_pep440()
                        ),
                    ));
                }
            }
        }
        issues
    }
}

fn replace_quoted_assignment_value(line: &str, new_val: &str) -> Option<String> {
    let eq_idx = line.find('=')?;
    let after_eq = &line[eq_idx + 1..];
    let q1_rel = after_eq.find('"')?;
    let rest = &after_eq[q1_rel + 1..];
    let q2_rel = rest.find('"')?;
    let mut out = String::with_capacity(line.len() + new_val.len());
    out.push_str(&line[..eq_idx + 1]);
    out.push_str(&after_eq[..q1_rel + 1]);
    out.push_str(new_val);
    out.push_str(&rest[q2_rel..]);
    Some(out)
}

fn replace_inline_table_version(line: &str, new_val: &str) -> Option<String> {
    let ver_pos = line.find("version")?;
    let after_ver = &line[ver_pos + "version".len()..];
    let eq_rel = after_ver.find('=')?;
    let after_eq = &after_ver[eq_rel + 1..];
    let q1_rel = after_eq.find('"')?;
    let rest = &after_eq[q1_rel + 1..];
    let q2_rel = rest.find('"')?;

    let prefix_end = ver_pos + "version".len() + eq_rel + 1 + q1_rel + 1;
    let suffix_start = prefix_end + q2_rel;
    let mut out = String::with_capacity(line.len() + new_val.len());
    out.push_str(&line[..prefix_end]);
    out.push_str(new_val);
    out.push_str(&line[suffix_start..]);
    Some(out)
}

pub fn render_updated_cargo_toml(raw: &str, target: &SemVer) -> Result<String, String> {
    let ver_str = target.to_string();
    let trailing_nl = raw.ends_with('\n');
    let mut section = String::new();
    let mut lines = Vec::new();
    let mut replaced_pkg_ver = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") && trimmed.ends_with(']') {
            section = trimmed.to_string();
            lines.push(line.to_string());
            continue;
        }
        if (section == "[workspace.package]" || section == "[package]")
            && trimmed.starts_with("version")
            && trimmed.contains('=')
        {
            if let Some(updated) = replace_quoted_assignment_value(line, &ver_str) {
                lines.push(updated);
                replaced_pkg_ver = true;
                continue;
            }
        } else if section == "[workspace.dependencies]" {
            let is_ws_crate = WORKSPACE_CRATES.iter().any(|c| {
                trimmed.starts_with(c) && trimmed[c.len()..].trim_start().starts_with('=')
            });
            if is_ws_crate && trimmed.contains("version") {
                if let Some(updated) = replace_inline_table_version(line, &ver_str) {
                    lines.push(updated);
                    continue;
                }
            }
        }
        lines.push(line.to_string());
    }

    if !replaced_pkg_ver {
        return Err(
            "Could not locate [workspace.package].version or [package].version in Cargo.toml."
                .to_string(),
        );
    }

    let mut out = lines.join("\n");
    if trailing_nl {
        out.push('\n');
    }
    toml::from_str::<toml::Value>(&out)
        .map_err(|e| format!("Updated Cargo.toml failed TOML validation: {e}"))?;
    Ok(out)
}

pub fn render_updated_cargo_lock(raw: &str, target: &SemVer) -> Result<String, String> {
    let ver_str = target.to_string();
    let trailing_nl = raw.ends_with('\n');
    let mut in_pkg = false;
    let mut current_name = String::new();
    let mut lines = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "[[package]]" {
            in_pkg = true;
            current_name.clear();
            lines.push(line.to_string());
            continue;
        }
        if trimmed.starts_with('[') && trimmed != "[[package]]" {
            in_pkg = false;
            current_name.clear();
            lines.push(line.to_string());
            continue;
        }
        if in_pkg && trimmed.starts_with("name") && trimmed.contains('=') {
            if let Some(val) = trimmed
                .split_once('=')
                .map(|(_, r)| r.trim().trim_matches('"'))
            {
                current_name = val.to_string();
            }
        } else if in_pkg
            && WORKSPACE_CRATES.contains(&current_name.as_str())
            && trimmed.starts_with("version")
            && trimmed.contains('=')
        {
            if let Some(updated) = replace_quoted_assignment_value(line, &ver_str) {
                lines.push(updated);
                continue;
            }
        }
        lines.push(line.to_string());
    }

    let mut out = lines.join("\n");
    if trailing_nl {
        out.push('\n');
    }
    toml::from_str::<toml::Value>(&out)
        .map_err(|e| format!("Updated Cargo.lock failed TOML validation: {e}"))?;
    Ok(out)
}

pub fn render_updated_pyproject_toml(raw: &str, target: &SemVer) -> Result<String, String> {
    let pep_ver = target.to_pep440();
    let trailing_nl = raw.ends_with('\n');
    let mut section = String::new();
    let mut lines = Vec::new();
    let mut replaced = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            lines.push(line.to_string());
            continue;
        }
        if section == "[project]" && trimmed.starts_with("version") && trimmed.contains('=') {
            if let Some(updated) = replace_quoted_assignment_value(line, &pep_ver) {
                lines.push(updated);
                replaced = true;
                continue;
            }
        }
        lines.push(line.to_string());
    }

    if !replaced {
        return Err("Could not locate [project].version in pyproject.toml.".to_string());
    }

    let mut out = lines.join("\n");
    if trailing_nl {
        out.push('\n');
    }
    toml::from_str::<toml::Value>(&out)
        .map_err(|e| format!("Updated pyproject.toml failed TOML validation: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_updaters_keep_toml_valid_and_sync_prerelease_pep440() {
        let cargo = "\
[workspace]
members = [\"crates/adrkeep-core\"]

[workspace.package]
version = \"0.1.0\"

[workspace.dependencies]
adrkeep-core = { path = \"crates/adrkeep-core\", version = \"0.1.0\" }
";
        let lock = "\
version = 3

[[package]]
name = \"adrkeep-core\"
version = \"0.1.0\"

[[package]]
name = \"serde\"
version = \"1.0.200\"
";
        let py = "\
[project]
name = \"adrkeep\"
version = \"0.1.0\"
dependencies = []
";

        let target = SemVer::parse("0.2.0-rc.1").unwrap();
        let next_cargo = render_updated_cargo_toml(cargo, &target).unwrap();
        let next_lock = render_updated_cargo_lock(lock, &target).unwrap();
        let next_py = render_updated_pyproject_toml(py, &target).unwrap();

        assert!(next_cargo.contains("version = \"0.2.0-rc.1\""));
        assert!(next_cargo.contains(
            "adrkeep-core = { path = \"crates/adrkeep-core\", version = \"0.2.0-rc.1\" }"
        ));
        assert!(next_lock.contains("name = \"adrkeep-core\"\nversion = \"0.2.0-rc.1\""));
        assert!(next_lock.contains("name = \"serde\"\nversion = \"1.0.200\""));
        assert!(next_py.contains("version = \"0.2.0rc1\""));
    }
}
