//! 3-tier sandboxed `minijinja` template resolution and rendering engine.
//!
//! Archetypes resolve strictly in the following precedence order:
//! 1. **Tier 1 (`RepoLocal`):** `<records_dir>/.templates/<name>/`
//! 2. **Tier 2 (`OrgPack`):** `<template_pack_dir>/<name>/` or `$XDG_CACHE_HOME/adrkeep/packs/<name>/`
//! 3. **Tier 3 (`Builtin`):** Embedded archetypes compiled into `adrkeep-core`
//!
//! Rendering runs inside an isolated `minijinja::Environment` with a fixed fuel
//! cap (`TEMPLATE_RENDER_FUEL` = `50_000`) and zero filesystem loaders, preventing
//! runaway template loops or `include`/`extends` path escapes.

pub mod builtins;
pub mod schema;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use crate::config::ResolvedConfig;
use crate::models::{ArchetypeDescriptor, FormatVersion};
use crate::parser::frontmatter_v2::has_frontmatter_prefix;

use builtins::{all_builtins, find_builtin};
use schema::ArchetypeSchema;

// Caps Jinja2 template execution steps so hostile or buggy templates fail fast
// rather than hanging CLI or MCP calls.
const TEMPLATE_RENDER_FUEL: u64 = 50_000;

/// Precedence tier from which an archetype template was loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateTier {
    /// Repository-local override under `<records_dir>/.templates/<name>/`.
    RepoLocal,
    /// Shared organization pack directory or `$XDG_CACHE_HOME/adrkeep/packs`.
    OrgPack,
    /// Compiled-in default archetype (`builtins.rs`).
    Builtin,
}

impl TemplateTier {
    /// Returns the snake_case tier identifier used in CLI JSON output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RepoLocal => "repo_local",
            Self::OrgPack => "org_pack",
            Self::Builtin => "builtin",
        }
    }
}

/// Resolved template source paired with its `schema.yaml` governance contract.
#[derive(Debug, Clone)]
pub struct ResolvedArchetype {
    pub name: String,
    pub tier: TemplateTier,
    pub format: FormatVersion,
    pub template_j2: String,
    pub schema: ArchetypeSchema,
}

impl ResolvedArchetype {
    /// Builds a serializable summary descriptor for `adr templates list|show`.
    pub fn descriptor(&self) -> ArchetypeDescriptor {
        ArchetypeDescriptor {
            name: self.name.clone(),
            tier: self.tier.as_str().to_string(),
            summary: self
                .schema
                .description
                .clone()
                .unwrap_or_else(|| format!("Custom {} archetype", self.tier.as_str())),
            max_ttl_days: self.schema.max_ttl_days,
            required_frontmatter_keys: self
                .schema
                .required_frontmatter
                .iter()
                .filter(|c| c.required)
                .map(|c| c.key.clone())
                .collect(),
            required_sections: self
                .schema
                .required_sections
                .iter()
                .filter(|s| s.required)
                .map(|s| s.heading.clone())
                .collect(),
        }
    }
}

/// Variables exposed to `template.md.j2` during sandboxed rendering.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateRenderContext {
    pub title: String,
    pub status: String,
    pub date: String,
    pub archetype: String,
    pub owners: Vec<String>,
    pub deciders: Vec<String>,
    pub tags: Vec<String>,
    pub affects: Vec<String>,
    pub review_after: Option<String>,
    pub context: String,
    pub decision: String,
    pub consequences: String,
}

/// Errors raised when resolving, parsing `schema.yaml`, or rendering an archetype.
#[derive(Debug, Error)]
pub enum TemplateError {
    /// Archetype name is unknown or rejected by [`is_safe_archetype_name`].
    #[error("unknown or unsafe archetype name '{name}'")]
    UnknownArchetype { name: String },
    /// Filesystem I/O failure while reading a local or org-pack template/schema.
    #[error("failed to read template or schema at '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Invalid YAML syntax in an archetype's `schema.yaml`.
    #[error("invalid schema.yaml at '{path}': {message}")]
    InvalidSchema { path: String, message: String },
    /// `minijinja` compilation or sandboxed evaluation failure (including fuel exhaustion).
    #[error("failed to render sandboxed template '{archetype}': {message}")]
    Render { archetype: String, message: String },
}

/// Guards filesystem template resolution against path traversal (`../`, `/`, etc.).
///
/// Permits only lowercase ASCII letters, digits, `-`, and `_`.
pub fn is_safe_archetype_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn load_archetype_dir(
    dir: &Path,
    name: &str,
    tier: TemplateTier,
) -> Result<Option<ResolvedArchetype>, TemplateError> {
    let tpl_path = dir.join("template.md.j2");
    if !tpl_path.is_file() {
        return Ok(None);
    }
    let template_j2 = fs::read_to_string(&tpl_path).map_err(|source| TemplateError::Io {
        path: tpl_path.display().to_string(),
        source,
    })?;

    // If an override directory customizes `template.md.j2` without providing its own
    // `schema.yaml`, inherit the matching built-in schema (if one exists) instead of dropping rules.
    let schema_path = dir.join("schema.yaml");
    let schema = if schema_path.is_file() {
        let raw_schema = fs::read_to_string(&schema_path).map_err(|source| TemplateError::Io {
            path: schema_path.display().to_string(),
            source,
        })?;
        serde_yaml::from_str::<ArchetypeSchema>(&raw_schema).map_err(|err| {
            TemplateError::InvalidSchema {
                path: schema_path.display().to_string(),
                message: err.to_string(),
            }
        })?
    } else if let Some(builtin) = find_builtin(name) {
        builtin.schema
    } else {
        ArchetypeSchema::default()
    };

    let format =
        if has_frontmatter_prefix(&template_j2) || template_j2.trim_start().starts_with("---") {
            FormatVersion::V2Frontmatter
        } else {
            FormatVersion::V1Madr2
        };

    Ok(Some(ResolvedArchetype {
        name: name.to_string(),
        tier,
        format,
        template_j2,
        schema,
    }))
}

fn org_pack_dir(repo_root: &Path, cfg: &ResolvedConfig) -> Option<PathBuf> {
    if let Some(ref pack_dir) = cfg.template_pack_dir {
        let p = Path::new(pack_dir);
        return Some(if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo_root.join(p)
        });
    }
    std::env::var_os("XDG_CACHE_HOME").map(|xdg| PathBuf::from(xdg).join("adrkeep/packs"))
}

/// Resolves an archetype across `RepoLocal` -> `OrgPack` -> `Builtin` tiers.
pub fn resolve_archetype(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    name: &str,
) -> Result<ResolvedArchetype, TemplateError> {
    let trimmed = name.trim();
    if !is_safe_archetype_name(trimmed) {
        return Err(TemplateError::UnknownArchetype {
            name: name.to_string(),
        });
    }

    let repo_local_dir = repo_root
        .join(&cfg.records_dir)
        .join(".templates")
        .join(trimmed);
    if let Some(arch) = load_archetype_dir(&repo_local_dir, trimmed, TemplateTier::RepoLocal)? {
        return Ok(arch);
    }

    if let Some(pack_root) = org_pack_dir(repo_root, cfg) {
        if let Some(arch) =
            load_archetype_dir(&pack_root.join(trimmed), trimmed, TemplateTier::OrgPack)?
        {
            return Ok(arch);
        }
    }

    if let Some(builtin) = find_builtin(trimmed) {
        return Ok(ResolvedArchetype {
            name: builtin.name.to_string(),
            tier: TemplateTier::Builtin,
            format: builtin.format,
            template_j2: builtin.template_j2.to_string(),
            schema: builtin.schema,
        });
    }

    Err(TemplateError::UnknownArchetype {
        name: trimmed.to_string(),
    })
}

fn collect_dir_names(dir: &Path, out: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.join("template.md.j2").is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if is_safe_archetype_name(name) {
                    out.insert(name.to_string());
                }
            }
        }
    }
}

/// Discovers all unique archetypes visible to `repo_root`, sorted alphabetically and
/// annotated with their highest-precedence active tier.
pub fn list_archetypes(repo_root: &Path, cfg: &ResolvedConfig) -> Vec<ArchetypeDescriptor> {
    let mut names = BTreeSet::new();
    for builtin in all_builtins() {
        names.insert(builtin.name.to_string());
    }
    collect_dir_names(
        &repo_root.join(&cfg.records_dir).join(".templates"),
        &mut names,
    );
    if let Some(pack_root) = org_pack_dir(repo_root, cfg) {
        collect_dir_names(&pack_root, &mut names);
    }

    names
        .into_iter()
        .filter_map(|name| resolve_archetype(repo_root, cfg, &name).ok())
        .map(|arch| arch.descriptor())
        .collect()
}

/// Renders `arch` with `ctx` inside a fuel-bounded, filesystem-isolated `minijinja` sandbox.
pub fn render_archetype(
    arch: &ResolvedArchetype,
    ctx: &TemplateRenderContext,
) -> Result<String, TemplateError> {
    let mut env = minijinja::Environment::new();
    env.set_fuel(Some(TEMPLATE_RENDER_FUEL));
    env.add_template(&arch.name, &arch.template_j2)
        .map_err(|err| TemplateError::Render {
            archetype: arch.name.clone(),
            message: err.to_string(),
        })?;
    let tmpl = env
        .get_template(&arch.name)
        .map_err(|err| TemplateError::Render {
            archetype: arch.name.clone(),
            message: err.to_string(),
        })?;
    let mj_ctx = minijinja::context!(
        title => ctx.title.clone(),
        status => ctx.status.clone(),
        date => ctx.date.clone(),
        archetype => ctx.archetype.clone(),
        owners => ctx.owners.clone(),
        deciders => ctx.deciders.clone(),
        tags => ctx.tags.clone(),
        affects => ctx.affects.clone(),
        review_after => ctx.review_after.clone(),
        context => ctx.context.clone(),
        decision => ctx.decision.clone(),
        consequences => ctx.consequences.clone(),
    );
    let mut rendered = tmpl.render(mj_ctx).map_err(|err| TemplateError::Render {
        archetype: arch.name.clone(),
        message: err.to_string(),
    })?;
    if !rendered.ends_with('\n') {
        rendered.push('\n');
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_adr_str;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn sample_ctx(archetype: &str) -> TemplateRenderContext {
        TemplateRenderContext {
            title: "Use Encrypted Tokens".to_string(),
            status: "proposed".to_string(),
            date: "2026-12-11".to_string(),
            archetype: archetype.to_string(),
            owners: vec!["@security-team".to_string()],
            deciders: vec!["Alice".to_string()],
            tags: vec!["security".to_string()],
            affects: vec!["src/**".to_string()],
            review_after: Some("2027-03-01".to_string()),
            context: "Current tokens are plain JWTs.".to_string(),
            decision: "Adopt AEAD envelope encryption.".to_string(),
            consequences: "Minor CPU overhead on verify.".to_string(),
        }
    }

    #[test]
    fn all_six_builtins_render_and_reparse_cleanly() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let list = list_archetypes(dir.path(), &cfg);
        assert_eq!(list.len(), 6);

        for item in list {
            let arch = resolve_archetype(dir.path(), &cfg, &item.name).expect("resolve");
            let rendered = render_archetype(&arch, &sample_ctx(&item.name)).expect("render");
            let parsed = parse_adr_str(&rendered, "docs/adr/XXXX-use-encrypted-tokens.md")
                .unwrap_or_else(|err| panic!("archetype '{}' failed reparse: {err}", item.name));
            assert_eq!(parsed.title, "Use Encrypted Tokens");
        }
    }

    #[test]
    fn repo_local_overrides_org_pack_and_fuel_bounds_loops() {
        let dir = TempDir::new().expect("tempdir");
        let pack_dir = dir.path().join("org-pack");
        let repo_tpl = dir.path().join("docs/adr/.templates/default");
        fs::create_dir_all(pack_dir.join("default")).expect("mkdir pack");
        fs::create_dir_all(&repo_tpl).expect("mkdir repo");
        fs::write(
            pack_dir.join("default/template.md.j2"),
            "---\nstatus: {{ status }}\ndate: {{ date }}\n---\n\n# {{ title }}\n\nOrg\n",
        )
        .expect("write org");
        fs::write(
            repo_tpl.join("template.md.j2"),
            "---\nstatus: {{ status }}\ndate: {{ date }}\n---\n\n# {{ title }}\n\nRepo Override\n",
        )
        .expect("write repo");

        let mut env = BTreeMap::new();
        env.insert(
            "ADR_TEMPLATE_PACK_DIR".to_string(),
            pack_dir.to_string_lossy().into_owned(),
        );
        let cfg = ResolvedConfig::load(dir.path(), &env).expect("cfg");
        let resolved = resolve_archetype(dir.path(), &cfg, "default").expect("resolve");
        assert_eq!(resolved.tier, TemplateTier::RepoLocal);

        // Path traversal / unsafe names rejected
        assert!(resolve_archetype(dir.path(), &cfg, "../etc").is_err());

        // Fuel-bounded sandbox stops runaway template loops
        let heavy = ResolvedArchetype {
            name: "runaway".to_string(),
            tier: TemplateTier::RepoLocal,
            format: FormatVersion::V2Frontmatter,
            template_j2: "{% for i in range(50000) %}x{% endfor %}".to_string(),
            schema: ArchetypeSchema::default(),
        };
        assert!(render_archetype(&heavy, &sample_ctx("runaway")).is_err());
    }

    fn cfg_with_pack(root: &Path, pack: &str) -> ResolvedConfig {
        let mut env = BTreeMap::new();
        env.insert("ADR_TEMPLATE_PACK_DIR".to_string(), pack.to_string());
        ResolvedConfig::load(root, &env).expect("cfg")
    }

    fn write_template(dir: &Path, body: &str) {
        fs::create_dir_all(dir).expect("mkdir");
        fs::write(dir.join("template.md.j2"), body).expect("write template");
    }

    #[test]
    fn org_pack_resolves_relative_to_the_repo_and_beats_builtins() {
        let dir = TempDir::new().expect("tempdir");
        write_template(
            &dir.path().join("packs/default"),
            "---\nstatus: {{ status }}\n---\n\n# {{ title }}\n",
        );
        let cfg = cfg_with_pack(dir.path(), "packs");
        let arch = resolve_archetype(dir.path(), &cfg, " default ").expect("resolve");
        assert_eq!(arch.tier, TemplateTier::OrgPack);
        assert_eq!(arch.format, FormatVersion::V2Frontmatter);

        let listed = list_archetypes(dir.path(), &cfg);
        let default = listed
            .iter()
            .find(|a| a.name == "default")
            .expect("default");
        assert_eq!(default.tier, TemplateTier::OrgPack.as_str());
        assert_eq!(
            listed.len(),
            6,
            "an override must not add a duplicate entry"
        );
    }

    #[test]
    fn plain_markdown_template_is_a_v1_archetype() {
        let dir = TempDir::new().expect("tempdir");
        write_template(
            &dir.path().join("docs/adr/.templates/legacy"),
            "# {{ title }}\n\n* Status: {{ status }}\n",
        );
        let cfg = cfg_with_pack(dir.path(), "none");
        let arch = resolve_archetype(dir.path(), &cfg, "legacy").expect("resolve");
        assert_eq!(arch.format, FormatVersion::V1Madr2);
        assert_eq!(arch.tier, TemplateTier::RepoLocal);
        assert!(list_archetypes(dir.path(), &cfg)
            .iter()
            .any(|a| a.name == "legacy"));
    }

    #[test]
    fn override_without_schema_inherits_the_builtin_schema() {
        let dir = TempDir::new().expect("tempdir");
        let tpl = dir.path().join("docs/adr/.templates/default");
        write_template(&tpl, "---\nstatus: {{ status }}\n---\n\n# {{ title }}\n");
        let cfg = cfg_with_pack(dir.path(), "none");
        let arch = resolve_archetype(dir.path(), &cfg, "default").expect("resolve");
        let builtin = find_builtin("default").expect("builtin").schema;
        assert_eq!(
            serde_json::to_value(&arch.schema).expect("json"),
            serde_json::to_value(&builtin).expect("json")
        );

        // An unknown name with no schema falls back to the empty default schema.
        write_template(
            &dir.path().join("docs/adr/.templates/custom"),
            "---\nstatus: {{ status }}\n---\n",
        );
        let custom = resolve_archetype(dir.path(), &cfg, "custom").expect("custom");
        assert_eq!(
            serde_json::to_value(&custom.schema).expect("json"),
            serde_json::to_value(ArchetypeSchema::default()).expect("json")
        );
    }

    #[test]
    fn invalid_schema_and_unknown_names_fail_with_typed_errors() {
        let dir = TempDir::new().expect("tempdir");
        let tpl = dir.path().join("docs/adr/.templates/broken");
        write_template(&tpl, "---\nstatus: {{ status }}\n---\n");
        fs::write(tpl.join("schema.yaml"), "required_sections: [unclosed\n").expect("schema");
        let cfg = cfg_with_pack(dir.path(), "none");

        let err = resolve_archetype(dir.path(), &cfg, "broken").expect_err("bad schema");
        assert!(
            matches!(err, TemplateError::InvalidSchema { .. }),
            "{err:?}"
        );
        assert!(err.to_string().contains("schema.yaml"), "{err}");

        for name in ["nope", "", "a/b", "UPPER", ".."] {
            let err = resolve_archetype(dir.path(), &cfg, name).expect_err(name);
            assert!(
                matches!(err, TemplateError::UnknownArchetype { .. }),
                "{name}: {err:?}"
            );
        }
    }

    #[test]
    fn a_template_that_does_not_compile_reports_a_render_error() {
        let arch = ResolvedArchetype {
            name: "bad".to_string(),
            tier: TemplateTier::RepoLocal,
            format: FormatVersion::V2Frontmatter,
            template_j2: "{% if %}".to_string(),
            schema: ArchetypeSchema::default(),
        };
        let err = render_archetype(&arch, &sample_ctx("bad")).expect_err("syntax error");
        assert!(matches!(err, TemplateError::Render { .. }), "{err:?}");
        assert!(err.to_string().contains("bad"), "{err}");
    }
}
