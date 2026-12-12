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
    /// `records_dir` is absolute, climbs with `..`, or resolves (via symlink) outside the
    /// repository root. Every write command operates inside this directory, so it must
    /// stay inside the repository (CWE-22).
    #[error(
        "records_dir '{value}' resolves outside the repository root '{repo_root}'; use a relative path inside the repository, or pass --repo-root"
    )]
    RecordsDirOutsideRepo { value: String, repo_root: String },
}

/// Rejects a `records_dir` that is absolute, contains `..`, or resolves outside `repo_root`.
///
/// A directory that does not exist yet is checked lexically only; an existing one is
/// canonicalized so a symlink pointing outside the repository is caught too.
pub fn validate_records_dir(repo_root: &Path, value: &str) -> Result<(), ConfigError> {
    let outside = || ConfigError::RecordsDirOutsideRepo {
        value: value.to_string(),
        repo_root: repo_root.display().to_string(),
    };
    let rel = Path::new(value);
    let lexically_escapes = rel.is_absolute()
        || rel.has_root()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
        || value.split(['/', '\\']).any(|seg| seg == "..");
    if lexically_escapes {
        return Err(outside());
    }
    let canon_root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    // Walk up to the deepest existing ancestor so a symlinked parent is caught even
    // when the leaf directory has not been created yet.
    let mut probe = repo_root.join(rel);
    loop {
        if let Ok(canon) = probe.canonicalize() {
            if !canon.starts_with(&canon_root) {
                return Err(outside());
            }
            return Ok(());
        }
        // A symlink that cannot be resolved (dangling) may point anywhere once its
        // target is created, so refuse it rather than trust the lexical path.
        if probe
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(outside());
        }
        // Stop at the repository root: what lies above it is not ours to judge.
        if !probe.pop() || probe.as_path() == repo_root {
            return Ok(());
        }
    }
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
        let cfg = Self::load_unchecked(repo_root, env_overrides)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Like [`ResolvedConfig::load`] but skips [`ResolvedConfig::validate`], so a caller can
    /// apply CLI overrides first (or repair config) and then validate the effective value.
    pub fn load_unchecked(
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

    /// Checks the effective `records_dir` stays inside the repository root.
    pub fn validate(&self) -> Result<(), ConfigError> {
        validate_records_dir(Path::new(&self.repo_root), &self.records_dir)
    }

    pub fn apply_cli_overrides(&mut self, records_dir: Option<&str>) -> Result<(), ConfigError> {
        if let Some(dir) = records_dir {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                return Err(ConfigError::InvalidValue {
                    key: "records_dir".to_string(),
                    value: dir.to_string(),
                });
            }
            validate_records_dir(Path::new(&self.repo_root), trimmed)?;
            self.records_dir = trimmed.to_string();
            self.config_source = ConfigSource::Cli;
        }
        Ok(())
    }

    pub fn get_value(&self, key: &str) -> Result<Option<String>, ConfigError> {
        let norm = key.trim().to_ascii_lowercase().replace('-', "_");
        match norm.as_str() {
            "records_dir" => Ok(Some(self.records_dir.clone())),
            "id_strategy" => Ok(Some(
                match self.id_strategy {
                    IdStrategy::DraftXxxx => "draft-xxxx",
                    IdStrategy::Sequential => "sequential",
                }
                .to_string(),
            )),
            "default_archetype" => Ok(Some(self.default_archetype.clone())),
            "template_pack_dir" => Ok(self.template_pack_dir.clone()),
            "base_branch" | "target_branch" => Ok(Some(self.base_branch.clone())),
            "enforce_strict_after_id" | "strict_after_id" => {
                Ok(self.strict_after_id.map(|v| v.to_string()))
            }
            "enforce_strict_after_date" | "strict_after_date" => Ok(self.strict_after_date.clone()),
            "max_proposed_age_days" => Ok(Some(self.max_proposed_age_days.to_string())),
            "scan_code_refs" => Ok(Some(self.scan_code_refs.to_string())),
            _ => Err(ConfigError::InvalidValue {
                key: key.to_string(),
                value: "unknown configuration key".to_string(),
            }),
        }
    }

    pub fn set_config_value(
        repo_root: &Path,
        key: &str,
        value: &str,
        legacy_ini: bool,
    ) -> Result<Self, ConfigError> {
        let trimmed_key = key.trim();
        let trimmed_val = value.trim();
        let norm = trimmed_key.to_ascii_lowercase().replace('-', "_");
        if norm == "records_dir" && !trimmed_val.is_empty() {
            validate_records_dir(repo_root, trimmed_val)?;
        }

        if legacy_ini {
            let ini_path = repo_root.join(".adr");
            let ini_key = match norm.as_str() {
                "records_dir" => {
                    if trimmed_val.is_empty() {
                        return Err(ConfigError::InvalidValue {
                            key: trimmed_key.to_string(),
                            value: value.to_string(),
                        });
                    }
                    "records-dir"
                }
                "base_branch" | "target_branch" => {
                    if trimmed_val.is_empty() {
                        return Err(ConfigError::InvalidValue {
                            key: trimmed_key.to_string(),
                            value: value.to_string(),
                        });
                    }
                    "base-branch"
                }
                "id_strategy" => {
                    if IdStrategy::parse(trimmed_val).is_none() {
                        return Err(ConfigError::InvalidValue {
                            key: trimmed_key.to_string(),
                            value: value.to_string(),
                        });
                    }
                    "id-strategy"
                }
                _ => {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    })
                }
            };
            let existing = if ini_path.is_file() {
                fs::read_to_string(&ini_path).map_err(|source| ConfigError::Io {
                    path: ini_path.display().to_string(),
                    source,
                })?
            } else {
                String::new()
            };
            let updated = update_legacy_ini_text(&existing, ini_key, trimmed_val);
            crate::parser::writer::atomic_write_str(&ini_path, &updated).map_err(|source| {
                ConfigError::Io {
                    path: ini_path.display().to_string(),
                    source,
                }
            })?;
            return Self::load(repo_root, &BTreeMap::new());
        }

        let toml_path = repo_root.join(".adr.toml");
        let existing = if toml_path.is_file() {
            fs::read_to_string(&toml_path).map_err(|source| ConfigError::Io {
                path: toml_path.display().to_string(),
                source,
            })?
        } else {
            String::new()
        };
        let mut doc =
            existing
                .parse::<toml_edit::DocumentMut>()
                .map_err(|e| ConfigError::InvalidValue {
                    key: toml_path.display().to_string(),
                    value: e.to_string(),
                })?;

        let typed_item: toml_edit::Item = match norm.as_str() {
            "records_dir" | "default_archetype" | "base_branch" | "template_pack_dir" => {
                if trimmed_val.is_empty() {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    });
                }
                toml_edit::value(trimmed_val)
            }
            "target_branch" => {
                if trimmed_val.is_empty() {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    });
                }
                toml_edit::value(trimmed_val)
            }
            "id_strategy" => {
                let parsed =
                    IdStrategy::parse(trimmed_val).ok_or_else(|| ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    })?;
                let canon = match parsed {
                    IdStrategy::DraftXxxx => "draft-xxxx",
                    IdStrategy::Sequential => "sequential",
                };
                toml_edit::value(canon)
            }
            "enforce_strict_after_id" | "strict_after_id" => {
                let n: i64 = trimmed_val.parse().map_err(|_| ConfigError::InvalidValue {
                    key: trimmed_key.to_string(),
                    value: value.to_string(),
                })?;
                if n < 0 {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    });
                }
                toml_edit::value(n)
            }
            "max_proposed_age_days" => {
                let n: i64 = trimmed_val.parse().map_err(|_| ConfigError::InvalidValue {
                    key: trimmed_key.to_string(),
                    value: value.to_string(),
                })?;
                if n < 1 {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    });
                }
                toml_edit::value(n)
            }
            "scan_code_refs" => {
                let b: bool = trimmed_val.parse().map_err(|_| ConfigError::InvalidValue {
                    key: trimmed_key.to_string(),
                    value: value.to_string(),
                })?;
                toml_edit::value(b)
            }
            "enforce_strict_after_date" | "strict_after_date" => {
                if trimmed_val.is_empty() {
                    return Err(ConfigError::InvalidValue {
                        key: trimmed_key.to_string(),
                        value: value.to_string(),
                    });
                }
                toml_edit::value(trimmed_val)
            }
            _ => {
                return Err(ConfigError::InvalidValue {
                    key: trimmed_key.to_string(),
                    value: value.to_string(),
                });
            }
        };

        let target_key = match norm.as_str() {
            "target_branch" => "base_branch",
            "strict_after_id" => "enforce_strict_after_id",
            "strict_after_date" => "enforce_strict_after_date",
            other => other,
        };

        if matches!(
            target_key,
            "enforce_strict_after_id"
                | "enforce_strict_after_date"
                | "max_proposed_age_days"
                | "scan_code_refs"
        ) {
            if !doc.contains_key("audit") || !doc["audit"].is_table_like() {
                doc["audit"] = toml_edit::Item::Table(toml_edit::Table::new());
            }
            doc["audit"][target_key] = typed_item;
        } else if doc.get("adr").is_some_and(toml_edit::Item::is_table_like) {
            doc["adr"][target_key] = typed_item;
        } else {
            doc[target_key] = typed_item;
        }

        crate::parser::writer::atomic_write_str(&toml_path, &doc.to_string()).map_err(
            |source| ConfigError::Io {
                path: toml_path.display().to_string(),
                source,
            },
        )?;
        Self::load(repo_root, &BTreeMap::new())
    }
}

fn update_legacy_ini_text(existing: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = existing.lines().map(ToString::to_string).collect();
    let mut in_adr = false;
    let mut adr_header_idx = None;
    let mut adr_end_idx = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_adr && adr_end_idx.is_none() {
                adr_end_idx = Some(idx);
            }
            let sec = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            in_adr = sec == "adr";
            if in_adr {
                adr_header_idx = Some(idx);
            }
            continue;
        }
        if in_adr {
            if let Some((k, _)) = trimmed.split_once('=') {
                let k_norm = k.trim().to_ascii_lowercase().replace('_', "-");
                if k_norm == key {
                    *line = format!("{key} = {value}");
                    replaced = true;
                    break;
                }
            }
        }
    }

    if !replaced {
        let entry = format!("{key} = {value}");
        if let Some(hdr) = adr_header_idx {
            let insert_at = adr_end_idx.unwrap_or(lines.len());
            let pos = if insert_at <= hdr { hdr + 1 } else { insert_at };
            lines.insert(pos, entry);
        } else {
            if !lines.is_empty() && !lines.last().unwrap_or(&String::new()).is_empty() {
                lines.push(String::new());
            }
            lines.push("[adr]".to_string());
            lines.push(entry);
        }
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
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

    #[test]
    fn cli_override_and_toml_edit_get_set_roundtrip() {
        let dir = TempDir::new().expect("tempdir");
        let mut cfg = ResolvedConfig::set_config_value(dir.path(), "base_branch", "trunk", false)
            .expect("set base_branch");
        assert_eq!(cfg.base_branch, "trunk");
        assert_eq!(cfg.config_source, ConfigSource::Toml);
        assert_eq!(
            cfg.get_value("base_branch").expect("get base_branch"),
            Some("trunk".to_string())
        );

        let cfg2 =
            ResolvedConfig::set_config_value(dir.path(), "max_proposed_age_days", "45", false)
                .expect("set audit key");
        assert_eq!(cfg2.max_proposed_age_days, 45);

        cfg.apply_cli_overrides(Some("custom/decisions"))
            .expect("cli override");
        assert_eq!(cfg.records_dir, "custom/decisions");
        assert_eq!(cfg.config_source, ConfigSource::Cli);

        assert!(ResolvedConfig::set_config_value(dir.path(), "unknown_key", "x", false).is_err());

        let legacy_dir = TempDir::new().expect("tempdir");
        let cfg_ini =
            ResolvedConfig::set_config_value(legacy_dir.path(), "records-dir", "doc/adrs", true)
                .expect("set legacy .adr");
        assert_eq!(cfg_ini.records_dir, "doc/adrs");
        assert_eq!(cfg_ini.config_source, ConfigSource::LegacyIni);
    }

    #[test]
    fn records_dir_outside_repo_root_is_rejected_from_every_source() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"../victim\"\n",
        )
        .expect("write");
        let err = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect_err("parent escape");
        assert!(
            matches!(err, ConfigError::RecordsDirOutsideRepo { .. }),
            "{err}"
        );

        let abs = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join(".adr.toml"),
            format!("records_dir = {:?}\n", abs.path().display().to_string()),
        )
        .expect("write");
        assert!(ResolvedConfig::load(dir.path(), &BTreeMap::new()).is_err());

        fs::remove_file(dir.path().join(".adr.toml")).expect("rm");
        let mut env = BTreeMap::new();
        env.insert("ADR_RECORDS_DIR".to_string(), "docs/../../x".to_string());
        assert!(ResolvedConfig::load(dir.path(), &env).is_err());

        let mut cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("defaults");
        assert!(cfg.apply_cli_overrides(Some("../elsewhere")).is_err());
        assert_eq!(cfg.records_dir, "docs/adr");

        assert!(
            ResolvedConfig::set_config_value(dir.path(), "records_dir", "../x", false).is_err()
        );
        assert!(
            !dir.path().join(".adr.toml").exists(),
            "nothing written on rejection"
        );
        assert!(
            ResolvedConfig::set_config_value(dir.path(), "records-dir", "/tmp/x", true).is_err()
        );
        assert!(
            !dir.path().join(".adr").exists(),
            "nothing written on rejection"
        );
    }

    #[cfg(unix)]
    #[test]
    fn records_dir_symlink_escaping_repo_root_is_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let outside = TempDir::new().expect("tempdir");
        fs::create_dir_all(dir.path().join("docs")).expect("mkdir");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("docs/adr")).expect("symlink");
        let err = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect_err("symlink escape");
        assert!(
            matches!(err, ConfigError::RecordsDirOutsideRepo { .. }),
            "{err}"
        );
    }

    #[test]
    fn records_dir_nested_inside_repo_is_allowed() {
        let dir = TempDir::new().expect("tempdir");
        fs::create_dir_all(dir.path().join("arch/./decisions")).expect("mkdir");
        fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"arch/./decisions\"\n",
        )
        .expect("write");
        let mut cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("nested ok");
        assert_eq!(cfg.records_dir, "arch/./decisions");
        cfg.apply_cli_overrides(Some("not/yet/created"))
            .expect("missing dir ok");
    }

    #[cfg(unix)]
    #[test]
    fn dangling_records_dir_symlink_is_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let outside = TempDir::new().expect("tempdir");
        fs::create_dir_all(dir.path().join("docs")).expect("mkdir");
        std::os::unix::fs::symlink(outside.path().join("not-yet"), dir.path().join("docs/adr"))
            .expect("symlink");
        let err = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect_err("dangling link");
        assert!(
            matches!(err, ConfigError::RecordsDirOutsideRepo { .. }),
            "{err}"
        );
    }

    #[test]
    fn invalid_stored_records_dir_can_be_overridden_or_repaired() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"../victim\"\n",
        )
        .expect("write");
        let mut cfg =
            ResolvedConfig::load_unchecked(dir.path(), &BTreeMap::new()).expect("unchecked load");
        assert!(cfg.validate().is_err());
        cfg.apply_cli_overrides(Some("docs/adr"))
            .expect("cli rescue");
        cfg.validate().expect("effective value is valid");

        let repaired =
            ResolvedConfig::set_config_value(dir.path(), "records_dir", "docs/adr", false)
                .expect("config set repairs an invalid stored value");
        assert_eq!(repaired.records_dir, "docs/adr");
    }
}

#[cfg(test)]
mod value_tests {
    use super::*;
    use tempfile::TempDir;

    fn load(dir: &Path) -> Result<ResolvedConfig, ConfigError> {
        ResolvedConfig::load(dir, &BTreeMap::new())
    }

    #[test]
    fn get_value_reports_every_known_key_and_rejects_unknown() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = load(dir.path()).expect("defaults");
        for (key, want) in [
            ("records_dir", Some("docs/adr")),
            ("id-strategy", Some("draft-xxxx")),
            ("default_archetype", Some("default")),
            ("template_pack_dir", None),
            ("base_branch", Some("main")),
            ("target_branch", Some("main")),
            ("enforce_strict_after_id", None),
            ("strict_after_id", None),
            ("enforce_strict_after_date", None),
            ("strict_after_date", None),
            ("max_proposed_age_days", Some("30")),
            ("scan_code_refs", Some("true")),
        ] {
            assert_eq!(cfg.get_value(key).expect(key).as_deref(), want, "key {key}");
        }
        assert!(matches!(
            cfg.get_value("nope"),
            Err(ConfigError::InvalidValue { .. })
        ));
    }

    #[test]
    fn set_toml_values_round_trip_through_load() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        for (key, val) in [
            ("records_dir", "decisions"),
            ("default_archetype", "legacy-madr2"),
            ("template_pack_dir", "packs"),
            ("target_branch", "trunk"),
            ("id_strategy", "sequential"),
            ("strict_after_id", "7"),
            ("max_proposed_age_days", "45"),
            ("scan_code_refs", "false"),
            ("strict_after_date", "2026-01-01"),
        ] {
            ResolvedConfig::set_config_value(root, key, val, false).expect(key);
        }
        let cfg = load(root).expect("load");
        assert_eq!(cfg.records_dir, "decisions");
        assert_eq!(cfg.default_archetype, "legacy-madr2");
        assert_eq!(cfg.template_pack_dir.as_deref(), Some("packs"));
        assert_eq!(cfg.base_branch, "trunk");
        assert_eq!(cfg.id_strategy, IdStrategy::Sequential);
        assert_eq!(cfg.strict_after_id, Some(7));
        assert_eq!(cfg.max_proposed_age_days, 45);
        assert!(!cfg.scan_code_refs);
        assert_eq!(cfg.strict_after_date.as_deref(), Some("2026-01-01"));
        assert_eq!(cfg.config_source, ConfigSource::Toml);
    }

    #[test]
    fn set_toml_writes_into_existing_adr_table() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(dir.path().join(".adr.toml"), "[adr]\nrecords_dir = \"a\"\n").expect("w");
        ResolvedConfig::set_config_value(dir.path(), "base_branch", "dev", false).expect("set");
        let raw = fs::read_to_string(dir.path().join(".adr.toml")).expect("r");
        assert!(
            raw.contains("[adr]") && raw.contains("base_branch = \"dev\""),
            "{raw}"
        );
        assert_eq!(load(dir.path()).expect("load").base_branch, "dev");
    }

    #[test]
    fn set_toml_rejects_invalid_values() {
        let dir = TempDir::new().expect("tempdir");
        for (key, val) in [
            ("records_dir", " "),
            ("default_archetype", ""),
            ("target_branch", ""),
            ("id_strategy", "random"),
            ("strict_after_id", "x"),
            ("strict_after_id", "-1"),
            ("max_proposed_age_days", "y"),
            ("max_proposed_age_days", "0"),
            ("scan_code_refs", "maybe"),
            ("strict_after_date", ""),
            ("unknown_key", "v"),
        ] {
            assert!(
                matches!(
                    ResolvedConfig::set_config_value(dir.path(), key, val, false),
                    Err(ConfigError::InvalidValue { .. })
                ),
                "{key}={val:?} should be rejected"
            );
        }
        assert!(!dir.path().join(".adr.toml").exists());
    }

    #[test]
    fn set_toml_rejects_unparseable_existing_file() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(dir.path().join(".adr.toml"), "not = [valid").expect("w");
        assert!(matches!(
            ResolvedConfig::set_config_value(dir.path(), "base_branch", "x", false),
            Err(ConfigError::InvalidValue { .. })
        ));
    }

    #[test]
    fn set_legacy_ini_values_and_rejections() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::write(
            root.join(".adr"),
            "[other]\nk = v\n[adr]\nrecords-dir = old\n[tail]\n",
        )
        .expect("w");
        ResolvedConfig::set_config_value(root, "records_dir", "new", true).expect("records");
        ResolvedConfig::set_config_value(root, "target_branch", "trunk", true).expect("branch");
        ResolvedConfig::set_config_value(root, "id_strategy", "sequential", true).expect("id");
        let raw = fs::read_to_string(root.join(".adr")).expect("r");
        assert!(raw.contains("records-dir = new"), "{raw}");
        assert!(raw.contains("base-branch = trunk"), "{raw}");
        let cfg = load(root).expect("load");
        assert_eq!(cfg.records_dir, "new");
        assert_eq!(cfg.base_branch, "trunk");
        assert_eq!(cfg.id_strategy, IdStrategy::Sequential);
        assert_eq!(cfg.config_source, ConfigSource::LegacyIni);

        for (key, val) in [
            ("records_dir", ""),
            ("base_branch", ""),
            ("id_strategy", "nope"),
            ("default_archetype", "x"),
        ] {
            assert!(
                matches!(
                    ResolvedConfig::set_config_value(root, key, val, true),
                    Err(ConfigError::InvalidValue { .. })
                ),
                "{key}"
            );
        }
    }

    #[test]
    fn update_legacy_ini_text_appends_section_or_entry() {
        assert_eq!(
            update_legacy_ini_text("[x]\na = 1", "records-dir", "d"),
            "[x]\na = 1\n\n[adr]\nrecords-dir = d\n"
        );
        assert_eq!(
            update_legacy_ini_text("", "records-dir", "d"),
            "[adr]\nrecords-dir = d\n"
        );
        assert_eq!(
            update_legacy_ini_text("[adr]\n", "base-branch", "b"),
            "[adr]\nbase-branch = b\n"
        );
    }

    #[test]
    fn pyproject_and_adr_toml_layouts_are_read() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::write(
            root.join("pyproject.toml"),
            "[tool.adr]\nrecords-dir = \"py\"\nid_strategy = \"sequential\"\ndefault_archetype = \"legacy-madr2\"\ntemplate_pack_dir = \"tp\"\nbase_branch = \"b\"\n[tool.adr.audit]\nenforce_strict_after_id = 3\nenforce_strict_after_date = \"2025-01-01\"\nmax_proposed_age_days = 0\nscan_code_refs = false\n",
        )
        .expect("w");
        let cfg = load(root).expect("load");
        assert_eq!(cfg.config_source, ConfigSource::Pyproject);
        assert_eq!(cfg.records_dir, "py");
        assert_eq!(cfg.template_pack_dir.as_deref(), Some("tp"));
        assert_eq!(cfg.strict_after_id, Some(3));
        assert_eq!(cfg.max_proposed_age_days, 1, "clamped to at least one day");
        assert!(!cfg.scan_code_refs);

        for body in [
            "[tool.adr]\nrecords_dir = \"t1\"\n",
            "[adr]\nrecords_dir = \"t1\"\n",
            "records_dir = \"t1\"\n",
        ] {
            fs::write(root.join(".adr.toml"), body).expect("w");
            let cfg = load(root).expect(body);
            assert_eq!(cfg.records_dir, "t1", "{body}");
            assert_eq!(cfg.config_source, ConfigSource::Toml);
        }
        fs::write(root.join(".adr.toml"), "unrelated = 1\n").expect("w");
        assert_eq!(
            load(root).expect("load").config_source,
            ConfigSource::Pyproject
        );
    }

    #[test]
    fn invalid_config_files_are_reported() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::write(root.join("pyproject.toml"), "[tool.adr\n").expect("w");
        assert!(matches!(load(root), Err(ConfigError::Toml { .. })));
        fs::remove_file(root.join("pyproject.toml")).expect("rm");

        fs::write(root.join(".adr.toml"), "id_strategy = \"bogus\"\n").expect("w");
        assert!(matches!(load(root), Err(ConfigError::InvalidValue { .. })));
        fs::write(root.join(".adr.toml"), "= broken").expect("w");
        assert!(matches!(load(root), Err(ConfigError::Toml { .. })));
        fs::remove_file(root.join(".adr.toml")).expect("rm");

        fs::write(root.join(".adr"), "[adr]\nid-strategy = bogus\n").expect("w");
        assert!(matches!(load(root), Err(ConfigError::InvalidValue { .. })));
    }

    #[test]
    fn git_config_and_env_layers_apply() {
        let dir = TempDir::new().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join(".git")).expect("mkdir");
        fs::write(
            root.join(".git/config"),
            "# comment\n; other\n[git-adr]\ntarget-branch = \"develop\"\nrecords_dir = 'gdocs'\n",
        )
        .expect("w");
        let cfg = load(root).expect("load");
        assert_eq!(cfg.base_branch, "develop");
        assert_eq!(cfg.records_dir, "gdocs");
        assert_eq!(cfg.config_source, ConfigSource::LegacyIni);

        let env: BTreeMap<String, String> = [
            ("ADR_RECORDS_DIR", "envdir"),
            ("ADR_TEMPLATE_PACK_DIR", "envpack"),
            ("ADR_DEFAULT_ARCHETYPE", "legacy-madr2"),
            ("ADR_BASE_BRANCH", "envbranch"),
            ("ADR_ID_STRATEGY", "sequential"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let cfg = ResolvedConfig::load(root, &env).expect("env");
        assert_eq!(cfg.records_dir, "envdir");
        assert_eq!(cfg.template_pack_dir.as_deref(), Some("envpack"));
        assert_eq!(cfg.default_archetype, "legacy-madr2");
        assert_eq!(cfg.base_branch, "envbranch");
        assert_eq!(cfg.id_strategy, IdStrategy::Sequential);
        assert_eq!(cfg.config_source, ConfigSource::Env);

        let bad: BTreeMap<String, String> =
            [("ADR_ID_STRATEGY".to_string(), "zzz".to_string())].into();
        assert!(matches!(
            ResolvedConfig::load(root, &bad),
            Err(ConfigError::InvalidValue { .. })
        ));
    }

    #[test]
    fn cli_override_validates_records_dir() {
        let dir = TempDir::new().expect("tempdir");
        let mut cfg = load(dir.path()).expect("load");
        assert!(matches!(
            cfg.apply_cli_overrides(Some("  ")),
            Err(ConfigError::InvalidValue { .. })
        ));
        assert!(matches!(
            cfg.apply_cli_overrides(Some("../escape")),
            Err(ConfigError::RecordsDirOutsideRepo { .. })
        ));
        cfg.apply_cli_overrides(Some(" adrs ")).expect("ok");
        assert_eq!(cfg.records_dir, "adrs");
        assert_eq!(cfg.config_source, ConfigSource::Cli);
        cfg.apply_cli_overrides(None).expect("none");
        cfg.validate().expect("valid");
    }
}
