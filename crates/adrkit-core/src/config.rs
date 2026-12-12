//! Layered repository configuration resolution (`ResolvedConfig`).
//!
//! Settings merge from lowest to highest precedence so modern projects can adopt
//! `.adr.toml` or `pyproject.toml` while legacy `pyadr` / `git-adr` repositories
//! keep working with zero file changes:
//!
//! 1. Built-in defaults (`records_dir = "docs/adr"`, `id_strategy = "draft-xxxx"`, etc.)
//! 2. `.git/config` INI `[adr]` / `[git-adr]` sections (read directly without spawning `git`)
//! 3. `.adr` legacy INI file (`pyadr` convention)
//! 4. `pyproject.toml` under `[tool.adr]`
//! 5. `.adr.toml` (`[tool.adr]`, `[adr]`, or top-level keys)
//! 6. `ADR_*` environment variables (`ADR_RECORDS_DIR`, `ADR_TEMPLATE_PACK_DIR`, etc.)

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use thiserror::Error;

use crate::models::{ConfigSource, IdStrategy, ResolvedConfigSummary};

/// Errors produced while loading or validating repository configuration files.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Failed to read an existing config file from disk.
    #[error("failed to read configuration file '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Invalid TOML syntax in `.adr.toml` or `pyproject.toml`.
    #[error("failed to parse TOML configuration '{path}': {source}")]
    Toml {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    /// Valid TOML/INI/env syntax containing an unsupported setting value.
    #[error("invalid configuration value for '{key}': {value}")]
    InvalidValue { key: String, value: String },
}

/// Effective configuration resolved for a repository and invocation environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    /// Canonicalized (or fallback) path to the repository root.
    pub repo_root: String,
    /// Repository-relative directory holding ADR Markdown files (default `"docs/adr"`).
    pub records_dir: String,
    /// Highest-precedence source that contributed to this configuration.
    pub config_source: ConfigSource,
    /// Naming strategy for new `propose` drafts (`draft-xxxx` or `sequential`).
    pub id_strategy: IdStrategy,
    /// Fallback archetype used when `propose` omits `--type`.
    pub default_archetype: String,
    /// Optional Tier-2 organization template pack directory override.
    pub template_pack_dir: Option<String>,
    /// Grandfathering watermark: records with `numeric_id <= strict_after_id` suppress `ADR002`/`ADR004`/`ADR005`/`ADR010`.
    pub strict_after_id: Option<u32>,
    /// Grandfathering watermark: records with `date <= strict_after_date` suppress strict checks.
    pub strict_after_date: Option<String>,
    /// Maximum age in days before a `proposed` ADR emits `ADR007` (clamped to >= 1).
    pub max_proposed_age_days: u32,
    /// Whether `adr audit` scans source files for `ADR-NNNN` comments (`ADR011`).
    pub scan_code_refs: bool,
    /// Default base branch used by `git-adr` branch workflows (default `"main"`).
    pub base_branch: String,
}

impl ResolvedConfig {
    /// Converts into the serializable summary exposed by `adr capabilities` and `adr config`.
    pub fn to_summary(&self) -> ResolvedConfigSummary {
        ResolvedConfigSummary {
            repo_root: self.repo_root.clone(),
            records_dir: self.records_dir.clone(),
            config_source: self.config_source,
            id_strategy: self.id_strategy,
            default_archetype: self.default_archetype.clone(),
            template_pack_dir: self.template_pack_dir.clone(),
            strict_after_id: self.strict_after_id,
            strict_after_date: self.strict_after_date.clone(),
            max_proposed_age_days: self.max_proposed_age_days,
            scan_code_refs: self.scan_code_refs,
            base_branch: self.base_branch.clone(),
        }
    }

    /// Loads and merges configuration for `repo_root` with explicit `env_overrides`.
    ///
    /// Taking `env_overrides` as a parameter keeps unit tests deterministic and
    /// avoids mutating process-global environment variables across parallel tests.
    pub fn load(
        repo_root: &Path,
        env_overrides: &BTreeMap<String, String>,
    ) -> Result<Self, ConfigError> {
        let canonical_root = repo_root
            .canonicalize()
            .unwrap_or_else(|_| repo_root.to_path_buf());

        let mut cfg = Self {
            repo_root: canonical_root.to_string_lossy().into_owned(),
            records_dir: "docs/adr".to_string(),
            config_source: ConfigSource::Default,
            id_strategy: IdStrategy::DraftXxxx,
            default_archetype: "default".to_string(),
            template_pack_dir: None,
            strict_after_id: None,
            strict_after_date: None,
            max_proposed_age_days: 30,
            scan_code_refs: true,
            base_branch: "main".to_string(),
        };

        // 5. Lowest-tier `.git/config` INI used by `git-adr` (parsed directly so config
        // loading works even without spawning a `git` subprocess).
        let git_config_path = repo_root.join(".git/config");
        if git_config_path.is_file() {
            if let Ok(raw) = fs::read_to_string(&git_config_path) {
                if apply_legacy_ini(&mut cfg, &raw)? {
                    cfg.config_source = ConfigSource::LegacyIni;
                }
            }
        }

        // 4. Legacy `.adr` INI (overrides `.git/config`, matches pyadr)
        let ini_path = repo_root.join(".adr");
        if ini_path.is_file() {
            let raw = fs::read_to_string(&ini_path).map_err(|source| ConfigError::Io {
                path: ini_path.display().to_string(),
                source,
            })?;
            apply_legacy_ini(&mut cfg, &raw)?;
            cfg.config_source = ConfigSource::LegacyIni;
        }

        // 3. `pyproject.toml` under `[tool.adr]`
        let pyproject_path = repo_root.join("pyproject.toml");
        if pyproject_path.is_file() {
            let raw = fs::read_to_string(&pyproject_path).map_err(|source| ConfigError::Io {
                path: pyproject_path.display().to_string(),
                source,
            })?;
            let parsed: PyprojectToml =
                toml::from_str(&raw).map_err(|source| ConfigError::Toml {
                    path: pyproject_path.display().to_string(),
                    source,
                })?;
            if let Some(adr_section) = parsed.tool.and_then(|t| t.adr) {
                apply_toml_section(&mut cfg, adr_section)?;
                cfg.config_source = ConfigSource::Pyproject;
            }
        }

        // 2. `.adr.toml` at repository root
        let adr_toml_path = repo_root.join(".adr.toml");
        if adr_toml_path.is_file() {
            let raw = fs::read_to_string(&adr_toml_path).map_err(|source| ConfigError::Io {
                path: adr_toml_path.display().to_string(),
                source,
            })?;
            let parsed: AdrTomlFile = toml::from_str(&raw).map_err(|source| ConfigError::Toml {
                path: adr_toml_path.display().to_string(),
                source,
            })?;
            if let Some(section) = parsed.extract_section() {
                apply_toml_section(&mut cfg, section)?;
                cfg.config_source = ConfigSource::Toml;
            }
        }

        // 1. Environment variable overrides (`ADR_*`)
        apply_env(&mut cfg, env_overrides)?;

        Ok(cfg)
    }
}

#[derive(Debug, Deserialize, Default)]
struct PyprojectToml {
    tool: Option<PyprojectTool>,
}

#[derive(Debug, Deserialize, Default)]
struct PyprojectTool {
    adr: Option<TomlAdrSection>,
}

// `.adr.toml` accepts `[tool.adr]`, `[adr]`, or flat top-level keys (`#[serde(flatten)]`)
// so users can copy snippets from `pyproject.toml` or write standalone `.adr.toml` files.
#[derive(Debug, Deserialize, Default)]
struct AdrTomlFile {
    tool: Option<PyprojectTool>,
    adr: Option<TomlAdrSection>,
    #[serde(flatten)]
    root: TomlAdrSection,
}

impl AdrTomlFile {
    fn extract_section(self) -> Option<TomlAdrSection> {
        if let Some(sec) = self.tool.and_then(|t| t.adr) {
            return Some(sec);
        }
        if let Some(sec) = self.adr {
            return Some(sec);
        }
        if self.root.has_any() {
            return Some(self.root);
        }
        None
    }
}

#[derive(Debug, Deserialize, Default)]
struct TomlAdrSection {
    records_dir: Option<String>,
    #[serde(rename = "records-dir")]
    records_dir_kebab: Option<String>,
    id_strategy: Option<String>,
    default_archetype: Option<String>,
    template_pack_dir: Option<String>,
    base_branch: Option<String>,
    audit: Option<TomlAuditSection>,
}

impl TomlAdrSection {
    fn has_any(&self) -> bool {
        self.records_dir.is_some()
            || self.records_dir_kebab.is_some()
            || self.id_strategy.is_some()
            || self.default_archetype.is_some()
            || self.template_pack_dir.is_some()
            || self.base_branch.is_some()
            || self.audit.is_some()
    }
}

#[derive(Debug, Deserialize, Default)]
struct TomlAuditSection {
    enforce_strict_after_id: Option<u32>,
    enforce_strict_after_date: Option<String>,
    max_proposed_age_days: Option<u32>,
    scan_code_refs: Option<bool>,
}

fn apply_toml_section(cfg: &mut ResolvedConfig, sec: TomlAdrSection) -> Result<(), ConfigError> {
    if let Some(dir) = sec.records_dir.or(sec.records_dir_kebab) {
        cfg.records_dir = dir;
    }
    if let Some(strategy) = sec.id_strategy {
        cfg.id_strategy =
            IdStrategy::parse(&strategy).ok_or_else(|| ConfigError::InvalidValue {
                key: "id_strategy".to_string(),
                value: strategy,
            })?;
    }
    if let Some(arch) = sec.default_archetype {
        cfg.default_archetype = arch;
    }
    if let Some(pack_dir) = sec.template_pack_dir {
        cfg.template_pack_dir = Some(pack_dir);
    }
    if let Some(branch) = sec.base_branch {
        cfg.base_branch = branch;
    }
    if let Some(audit) = sec.audit {
        if let Some(id) = audit.enforce_strict_after_id {
            cfg.strict_after_id = Some(id);
        }
        if let Some(dt) = audit.enforce_strict_after_date {
            cfg.strict_after_date = Some(dt);
        }
        if let Some(days) = audit.max_proposed_age_days {
            cfg.max_proposed_age_days = days.max(1);
        }
        if let Some(scan) = audit.scan_code_refs {
            cfg.scan_code_refs = scan;
        }
    }
    Ok(())
}

fn apply_legacy_ini(cfg: &mut ResolvedConfig, raw: &str) -> Result<bool, ConfigError> {
    let mut matched = false;
    let mut current_section = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        if current_section == "adr" || current_section == "git-adr" {
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match key.as_str() {
                    "records-dir" | "records_dir" => {
                        cfg.records_dir = val;
                        matched = true;
                    }
                    "base-branch" | "base_branch" | "target-branch" => {
                        cfg.base_branch = val;
                        matched = true;
                    }
                    "id-strategy" | "id_strategy" => {
                        let parsed = IdStrategy::parse(&val);
                        cfg.id_strategy =
                            parsed.ok_or(ConfigError::InvalidValue { key, value: val })?;
                        matched = true;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(matched)
}

fn apply_env(cfg: &mut ResolvedConfig, env: &BTreeMap<String, String>) -> Result<(), ConfigError> {
    let mut touched = false;
    if let Some(v) = env.get("ADR_RECORDS_DIR").filter(|s| !s.is_empty()) {
        cfg.records_dir = v.clone();
        touched = true;
    }
    if let Some(v) = env.get("ADR_TEMPLATE_PACK_DIR").filter(|s| !s.is_empty()) {
        cfg.template_pack_dir = Some(v.clone());
        touched = true;
    }
    if let Some(v) = env.get("ADR_DEFAULT_ARCHETYPE").filter(|s| !s.is_empty()) {
        cfg.default_archetype = v.clone();
        touched = true;
    }
    if let Some(v) = env.get("ADR_BASE_BRANCH").filter(|s| !s.is_empty()) {
        cfg.base_branch = v.clone();
        touched = true;
    }
    if let Some(v) = env.get("ADR_ID_STRATEGY").filter(|s| !s.is_empty()) {
        cfg.id_strategy = IdStrategy::parse(v).ok_or_else(|| ConfigError::InvalidValue {
            key: "ADR_ID_STRATEGY".to_string(),
            value: v.clone(),
        })?;
        touched = true;
    }
    if touched {
        cfg.config_source = ConfigSource::Env;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn defaults_when_no_config_present() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load defaults");
        assert_eq!(cfg.records_dir, "docs/adr");
        assert_eq!(cfg.config_source, ConfigSource::Default);
        assert_eq!(cfg.id_strategy, IdStrategy::DraftXxxx);
    }

    #[test]
    fn legacy_ini_is_supported_and_overridden_by_toml_and_env() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join(".adr"),
            "[adr]\nrecords-dir = doc/decisions\n",
        )
        .expect("write .adr");

        let cfg_ini = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load .adr");
        assert_eq!(cfg_ini.records_dir, "doc/decisions");
        assert_eq!(cfg_ini.config_source, ConfigSource::LegacyIni);

        fs::write(
            dir.path().join("pyproject.toml"),
            "[tool.adr]\nrecords_dir = \"arch/adrs\"\n",
        )
        .expect("write pyproject.toml");
        let cfg_py = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load pyproject");
        assert_eq!(cfg_py.records_dir, "arch/adrs");
        assert_eq!(cfg_py.config_source, ConfigSource::Pyproject);

        fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"docs/decisions\"\nid_strategy = \"sequential\"\n\n[audit]\nenforce_strict_after_id = 45\n",
        )
        .expect("write .adr.toml");
        let cfg_toml = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load .adr.toml");
        assert_eq!(cfg_toml.records_dir, "docs/decisions");
        assert_eq!(cfg_toml.id_strategy, IdStrategy::Sequential);
        assert_eq!(cfg_toml.strict_after_id, Some(45));
        assert_eq!(cfg_toml.config_source, ConfigSource::Toml);

        let mut env = BTreeMap::new();
        env.insert("ADR_RECORDS_DIR".to_string(), "override/adr".to_string());
        let cfg_env = ResolvedConfig::load(dir.path(), &env).expect("load env");
        assert_eq!(cfg_env.records_dir, "override/adr");
        assert_eq!(cfg_env.config_source, ConfigSource::Env);
    }

    #[test]
    fn git_config_ini_fallback_is_applied_and_overridden_by_dot_adr() {
        let dir = TempDir::new().expect("tempdir");
        fs::create_dir_all(dir.path().join(".git")).expect("mkdir .git");
        fs::write(
            dir.path().join(".git/config"),
            "[core]\n\tbare = false\n[adr]\n\trecords-dir = adr-from-git\n\tbase-branch = trunk\n",
        )
        .expect("write .git/config");

        let cfg_git = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load .git/config");
        assert_eq!(cfg_git.records_dir, "adr-from-git");
        assert_eq!(cfg_git.base_branch, "trunk");
        assert_eq!(cfg_git.config_source, ConfigSource::LegacyIni);

        fs::write(
            dir.path().join(".adr"),
            "[adr]\nrecords-dir = dot-adr-wins\n",
        )
        .expect("write .adr");
        let cfg_dot_adr = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("load .adr");
        assert_eq!(cfg_dot_adr.records_dir, "dot-adr-wins");
        assert_eq!(cfg_dot_adr.base_branch, "trunk");
    }
}
