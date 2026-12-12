//! ADR lifecycle state machine (`init`, `propose`, `accept`, `reject`,
//! `deprecate`, `supersede`, `index`, `sync`, `migrate`).
//!
//! Enforces **Invariants I1–I4**:
//! - `I1`: `XXXX-<slug>.md` drafts hold `numeric_id = None` and promote atomically to unique 4-digit IDs.
//! - `I2`: `supersede` validates DAG acyclicity and reciprocity before touching disk.
//! - `I3`: `rejected`, `deprecated`, and `superseded` are terminal sink states.
//! - `I4`: Format v1 (`MADR 2.1.2`) updates patch bullet metadata in-place without reformatting.

pub mod baseline_audit;
pub mod dag;
pub mod index;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

use crate::config::ResolvedConfig;
use crate::git::GitError;
use crate::models::{
    AdrRecord, AdrStatus, AuditSeverity, ConfigSource, Diagnostic, FormatVersion, IdStrategy,
    LifecycleReport,
};
use crate::parser::lines::parse_filename_identity;
use crate::parser::writer::{
    apply_patch, atomic_write_str, migrate_v1_to_v2, stage_temp_file, MutationPatch,
};
use crate::parser::{discover_adr_files, parse_adr_file, resolve_adr_target, ParseError};
use crate::slug::slugify;
use crate::templates::{render_archetype, resolve_archetype, TemplateError, TemplateRenderContext};

use dag::SupersessionGraph;
use index::{refresh_existing_index_if_present, write_index_file};

/// Errors produced by ADR lifecycle transitions and repository mutations.
#[derive(Debug, Error)]
pub enum LifecycleError {
    /// Underlying discovery, lookup, or ADR003 parse error.
    #[error(transparent)]
    Parse(#[from] ParseError),
    /// Archetype lookup, schema parsing, or `minijinja` rendering failure.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// Filesystem I/O failure during read, temp staging, persist, or unlink.
    #[error("I/O error on '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// `accept`/`reject` called without a target when zero proposed drafts exist.
    #[error("no proposed ADR draft found in records directory")]
    NoProposedAdr,
    /// `accept`/`reject` called without a target when multiple proposed drafts exist.
    #[error("multiple proposed ADRs found ({}); specify target explicitly", matches.join(", "))]
    AmbiguousProposedAdr { matches: Vec<String> },
    /// Disallowed lifecycle state transition (e.g. mutating a terminal ADR under Invariant I3).
    #[error(
        "cannot {attempted_action} ADR '{id_or_path}' because its status is '{current_status}'"
    )]
    InvalidStateTransition {
        id_or_path: String,
        current_status: String,
        attempted_action: String,
        hint: String,
    },
    /// Target proposal filename already exists on disk.
    #[error("ADR file already exists at '{path}'")]
    AlreadyExists { path: String },
    /// Supersession operation would create a self-loop or cycle (`ADR009` / Invariant I2).
    #[error("supersession DAG error: {message}")]
    DagViolation { message: String },
    /// Computed numeric ID collides with an existing file (`ADR001` / Invariant I1).
    #[error("duplicate ADR ID collision '{numeric_id}' at '{path}'")]
    DuplicateId { numeric_id: String, path: String },
    /// Underlying `git` CLI error during branch/stage/commit automation.
    #[error(transparent)]
    Git(#[from] GitError),
    /// Caller supplied invalid or incomplete arguments (exit code `2`).
    #[error("{message}")]
    InvalidInput { message: String, hint: String },
}

fn simple_diag(code: &str, file_path: Option<String>, message: String, hint: &str) -> Diagnostic {
    Diagnostic {
        code: code.to_string(),
        severity: AuditSeverity::Error,
        file_path,
        line_start: None,
        line_end: None,
        message,
        remediation_hint: Some(hint.to_string()),
    }
}

impl LifecycleError {
    /// Maps lifecycle errors to CLI exit codes (`1` for rule/state violations, `2` for usage/I/O).
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Parse(p) => p.exit_code(),
            Self::InvalidStateTransition { .. }
            | Self::AlreadyExists { .. }
            | Self::DagViolation { .. }
            | Self::DuplicateId { .. } => 1,
            Self::Io { .. }
            | Self::Template(_)
            | Self::NoProposedAdr
            | Self::AmbiguousProposedAdr { .. }
            | Self::Git(_)
            | Self::InvalidInput { .. } => 2,
        }
    }

    /// Converts this error into an actionable [`Diagnostic`] for `--json` envelopes.
    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Self::Parse(p) => p.to_diagnostic(),
            Self::Template(_) => simple_diag(
                "TEMPLATE_ERROR",
                None,
                self.to_string(),
                "Check `adrkeep templates list --json` and verify archetype template.md.j2 / schema.yaml.",
            ),
            Self::Io { path, .. } => simple_diag(
                "IO_ERROR",
                Some(path.clone()),
                self.to_string(),
                "Verify path permissions and free disk space.",
            ),
            Self::NoProposedAdr => simple_diag(
                "NO_PROPOSED_ADR",
                None,
                self.to_string(),
                "Create a draft first with `adrkeep propose <title>` or specify an explicit ADR ID.",
            ),
            Self::AmbiguousProposedAdr { .. } => simple_diag(
                "AMBIGUOUS_PROPOSED_ADR",
                None,
                self.to_string(),
                "Pass the specific ADR ID, stem, or path to accept/reject.",
            ),
            Self::InvalidStateTransition { hint, .. } => {
                simple_diag("INVALID_STATE_TRANSITION", None, self.to_string(), hint)
            }
            Self::AlreadyExists { path } => simple_diag(
                "ADR_ALREADY_EXISTS",
                Some(path.clone()),
                self.to_string(),
                "Choose a distinct ADR title or edit the existing file.",
            ),
            Self::DagViolation { message } => simple_diag(
                "ADR009",
                None,
                message.clone(),
                "Ensure supersession edges form a strict DAG without self-loops or cycles.",
            ),
            Self::DuplicateId { path, .. } => simple_diag(
                "ADR001",
                Some(path.clone()),
                self.to_string(),
                "Resolve duplicate numeric IDs with distinct 4-digit prefixes.",
            ),
            Self::Git(_) => simple_diag(
                "GIT_ERROR",
                None,
                self.to_string(),
                "Verify repository git state, branch name, and user.name/user.email config.",
            ),
            Self::InvalidInput { hint, .. } => {
                simple_diag("INVALID_INPUT", None, self.to_string(), hint)
            }
        }
    }
}

/// Optional structured draft payload accepted by [`propose_adr`] (`--from-json` / MCP).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DraftInput {
    pub archetype: Option<String>,
    pub review_after: Option<String>,
    pub context: Option<String>,
    pub decision: Option<String>,
    pub consequences: Option<String>,
    pub owners: Vec<String>,
    pub deciders: Vec<String>,
    pub tags: Vec<String>,
    pub affects: Vec<String>,
}

pub(crate) fn today_iso() -> String {
    crate::dates::today().to_string()
}

pub(crate) fn rel_path(repo_root: &Path, path: &Path) -> String {
    let canon_root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    path.strip_prefix(repo_root)
        .or_else(|_| path.strip_prefix(&canon_root))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) fn atomic_write_rel(
    repo_root: &Path,
    path: &Path,
    content: &str,
) -> Result<String, LifecycleError> {
    atomic_write_str(path, content).map_err(|source| LifecycleError::Io {
        path: path.display().to_string(),
        source,
    })?;
    Ok(rel_path(repo_root, path))
}

fn read_str(path: &Path) -> Result<String, LifecycleError> {
    fs::read_to_string(path).map_err(|source| LifecycleError::Io {
        path: path.display().to_string(),
        source,
    })
}

fn scan_all_records(
    repo_root: &Path,
    records_dir: &Path,
) -> Result<Vec<AdrRecord>, LifecycleError> {
    let paths = discover_adr_files(records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut records = Vec::with_capacity(paths.len());
    for path in paths {
        records.push(parse_adr_file(repo_root, &path)?);
    }
    Ok(records)
}

fn next_numeric_id(records_dir: &Path) -> Result<u32, LifecycleError> {
    let paths = discover_adr_files(records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut max_id: Option<u32> = None;
    for path in paths {
        let (num_opt, _, _) = parse_filename_identity(&path);
        if let Some(id_str) = num_opt {
            if let Ok(parsed) = id_str.parse::<u32>() {
                max_id = Some(max_id.map_or(parsed, |cur| cur.max(parsed)));
            }
        }
    }
    let next = max_id.map_or(1, |m| m + 1);
    if next > 9999 {
        return Err(LifecycleError::InvalidInput {
            message: "ADR numeric ID limit (9999) exceeded.".to_string(),
            hint: "Archive or consolidate older ADRs before creating ID > 9999.".to_string(),
        });
    }
    Ok(next)
}

fn non_empty_slug(rec: &AdrRecord) -> String {
    if rec.slug.is_empty() {
        slugify(&rec.title)
    } else {
        rec.slug.clone()
    }
}

fn render_adr_via_template(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    archetype_name: &str,
    title: &str,
    status: AdrStatus,
    date: &str,
    draft: &DraftInput,
) -> Result<String, LifecycleError> {
    let resolved = resolve_archetype(repo_root, cfg, archetype_name)?;
    let ctx = TemplateRenderContext {
        title: title.to_string(),
        status: status.as_str().to_string(),
        date: date.to_string(),
        archetype: resolved.name.clone(),
        owners: draft.owners.clone(),
        deciders: draft.deciders.clone(),
        tags: draft.tags.clone(),
        affects: draft.affects.clone(),
        review_after: draft.review_after.clone(),
        context: draft.context.clone().unwrap_or_else(|| {
            "Describe the architectural forces and problem context.".to_string()
        }),
        decision: draft.decision.clone().unwrap_or_else(|| {
            "Describe the chosen architectural decision and rationale.".to_string()
        }),
        consequences: draft.consequences.clone().unwrap_or_else(|| {
            "List positive, negative, and operational consequences.".to_string()
        }),
    };
    Ok(render_archetype(&resolved, &ctx)?)
}

fn legacy_template_v1() -> &'static str {
    "# [short title of solved problem and solution]\n\n* Status: proposed\n* Deciders: [list everyone involved in the decision]\n* Date: YYYY-MM-DD\n\n## Context and Problem Statement\n\n[Describe the context and problem statement.]\n\n## Decision Outcome\n\nChosen option: \"[option 1]\", because [justification].\n"
}

/// Initializes `<records_dir>`, `0000-record-architecture-decisions.md` (if absent),
/// `index.md`, and either `.adr.toml` (Format v2) or `template.md` (Format v1).
pub fn init_repo(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    format: FormatVersion,
    create_toml: bool,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    fs::create_dir_all(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let mut affected = Vec::new();
    if create_toml
        && format == FormatVersion::V2Frontmatter
        && !repo_root.join(".adr.toml").exists()
        && !repo_root.join(".adr").exists()
    {
        let mut doc = toml_edit::DocumentMut::new();
        doc["records_dir"] = toml_edit::value(cfg.records_dir.as_str());
        doc["default_archetype"] = toml_edit::value(cfg.default_archetype.as_str());
        doc["id_strategy"] = toml_edit::value("draft-xxxx");
        let toml_body = doc.to_string();
        affected.push(atomic_write_rel(
            repo_root,
            &repo_root.join(".adr.toml"),
            &toml_body,
        )?);
    }

    if format == FormatVersion::V1Madr2 {
        let tpl_path = records_dir.join("template.md");
        if !tpl_path.exists() {
            affected.push(atomic_write_rel(
                repo_root,
                &tpl_path,
                legacy_template_v1(),
            )?);
        }
    }

    let existing = scan_all_records(repo_root, &records_dir)?;
    let has_0000 = existing
        .iter()
        .any(|r| r.numeric_id.as_deref() == Some("0000"));
    let mut primary_record = None;
    if !has_0000 {
        let adr0000_path = records_dir.join("0000-record-architecture-decisions.md");
        let draft = DraftInput {
            context: Some(
                "We want to record significant architectural decisions in version-controlled Markdown files."
                    .to_string(),
            ),
            decision: Some(
                "Adopt Lightweight Architecture Decision Records managed with adrkeep.".to_string(),
            ),
            consequences: Some(
                "Architectural history remains searchable, auditable, and scoped for humans and agents."
                    .to_string(),
            ),
            ..Default::default()
        };
        let archetype_name = if format == FormatVersion::V1Madr2 {
            "legacy-madr2"
        } else {
            cfg.default_archetype.as_str()
        };
        let body = render_adr_via_template(
            repo_root,
            cfg,
            archetype_name,
            "Record Architecture Decisions",
            AdrStatus::Accepted,
            &today_iso(),
            &draft,
        )?;
        affected.push(atomic_write_rel(repo_root, &adr0000_path, &body)?);
        primary_record = Some(parse_adr_file(repo_root, &adr0000_path)?);
    }

    let index_rel = write_index_file(repo_root, &records_dir, false)?;
    affected.push(index_rel.clone());

    Ok(LifecycleReport {
        action: "init".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: Vec::new(),
        primary_record,
        secondary_record: None,
        index_path: Some(index_rel),
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

// Infers Format v1 when existing records are all MADR 2.1.2, `template.md` exists,
// or config originated from a legacy `.adr` / `.git/config` INI file.
fn infer_repo_format(
    repo_root: &Path,
    records_dir: &Path,
    cfg: &ResolvedConfig,
    explicit: Option<FormatVersion>,
) -> FormatVersion {
    if let Some(fmt) = explicit {
        return fmt;
    }
    if let Ok(records) = scan_all_records(repo_root, records_dir) {
        if !records.is_empty() {
            if records
                .iter()
                .all(|r| r.format_version == FormatVersion::V1Madr2)
            {
                return FormatVersion::V1Madr2;
            }
            return FormatVersion::V2Frontmatter;
        }
    }
    if records_dir.join("template.md").is_file() || cfg.config_source == ConfigSource::LegacyIni {
        return FormatVersion::V1Madr2;
    }
    FormatVersion::V2Frontmatter
}

/// Renders and creates a new `proposed` ADR (`XXXX-<slug>.md` or sequential `NNNN-<slug>.md`).
///
/// Refreshes `index.md` automatically if one already exists in `<records_dir>`.
pub fn propose_adr(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    title: &str,
    draft: &DraftInput,
    format_override: Option<FormatVersion>,
) -> Result<LifecycleReport, LifecycleError> {
    let trimmed_title = title.trim();
    let slug = slugify(trimmed_title);
    if slug.is_empty() {
        return Err(LifecycleError::InvalidInput {
            message: format!("Title '{title}' yields an empty ASCII slug."),
            hint: "Provide a descriptive ADR title containing alphanumeric words.".to_string(),
        });
    }

    let records_dir = repo_root.join(&cfg.records_dir);
    fs::create_dir_all(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let format = infer_repo_format(repo_root, &records_dir, cfg, format_override);
    let archetype_name = match draft
        .archetype
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(explicit) => explicit,
        None if format == FormatVersion::V1Madr2 => "legacy-madr2",
        None => cfg.default_archetype.as_str(),
    };

    let filename = match cfg.id_strategy {
        IdStrategy::DraftXxxx => format!("XXXX-{slug}.md"),
        IdStrategy::Sequential => {
            let next = next_numeric_id(&records_dir)?;
            format!("{next:04}-{slug}.md")
        }
    };
    let target = records_dir.join(&filename);
    if target.exists() {
        return Err(LifecycleError::AlreadyExists {
            path: rel_path(repo_root, &target),
        });
    }

    let content = render_adr_via_template(
        repo_root,
        cfg,
        archetype_name,
        trimmed_title,
        AdrStatus::Proposed,
        &today_iso(),
        draft,
    )?;
    let mut affected = vec![atomic_write_rel(repo_root, &target, &content)?];
    let primary = parse_adr_file(repo_root, &target)?;

    let index_path = refresh_existing_index_if_present(repo_root, &records_dir)?;
    if let Some(ref idx) = index_path {
        affected.push(idx.clone());
    }

    Ok(LifecycleReport {
        action: "propose".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: Vec::new(),
        primary_record: Some(primary),
        secondary_record: None,
        index_path,
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

fn resolve_sole_proposed_path(
    repo_root: &Path,
    records_dir: &Path,
) -> Result<PathBuf, LifecycleError> {
    resolve_sole_path(repo_root, records_dir, |rec| {
        rec.is_draft_xxxx || rec.frontmatter.status == AdrStatus::Proposed
    })
}

/// `XXXX` (any case) names the lone `XXXX-*` draft, the way pyadr users accept it (#53).
fn is_draft_placeholder(target: &str) -> bool {
    target.eq_ignore_ascii_case("XXXX")
}

fn resolve_sole_path(
    repo_root: &Path,
    records_dir: &Path,
    matches: impl Fn(&AdrRecord) -> bool,
) -> Result<PathBuf, LifecycleError> {
    let paths = discover_adr_files(records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut proposed = Vec::new();
    for path in paths {
        let rec = parse_adr_file(repo_root, &path)?;
        if matches(&rec) {
            proposed.push(path);
        }
    }
    match proposed.len() {
        0 => Err(LifecycleError::NoProposedAdr),
        1 => Ok(proposed.remove(0)),
        _ => Err(LifecycleError::AmbiguousProposedAdr {
            matches: proposed.iter().map(|p| rel_path(repo_root, p)).collect(),
        }),
    }
}

/// Promotes a `proposed` ADR to `accepted` or `rejected` and assigns a 4-digit numeric ID.
///
/// If `target` is `None`, automatically selects the sole `proposed` / `XXXX-` record
/// (`pyadr` parity) or returns [`LifecycleError::NoProposedAdr`] / [`LifecycleError::AmbiguousProposedAdr`].
pub fn transition_proposed(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    target: Option<&str>,
    new_status: AdrStatus,
) -> Result<LifecycleReport, LifecycleError> {
    if !matches!(new_status, AdrStatus::Accepted | AdrStatus::Rejected) {
        return Err(LifecycleError::InvalidInput {
            message: format!("Unsupported promotion status '{}'.", new_status.as_str()),
            hint: "Use accept (accepted) or reject (rejected).".to_string(),
        });
    }

    let records_dir = repo_root.join(&cfg.records_dir);
    let src_path = match target {
        Some(q) if is_draft_placeholder(q) => {
            resolve_sole_path(repo_root, &records_dir, |rec| rec.is_draft_xxxx)?
        }
        Some(q) => resolve_adr_target(repo_root, &records_dir, q)?,
        None => resolve_sole_proposed_path(repo_root, &records_dir)?,
    };

    let rec = parse_adr_file(repo_root, &src_path)?;
    if rec.frontmatter.status != AdrStatus::Proposed {
        return Err(LifecycleError::InvalidStateTransition {
            id_or_path: rec.file_path,
            current_status: rec.frontmatter.status.as_str().to_string(),
            attempted_action: new_status.as_str().to_string(),
            hint: "Only proposed ADRs can be accepted or rejected.".to_string(),
        });
    }

    let dest_path = if rec.numeric_id.is_some() {
        src_path.clone()
    } else {
        let next_num = next_numeric_id(&records_dir)?;
        let slug = non_empty_slug(&rec);
        records_dir.join(format!("{next_num:04}-{slug}.md"))
    };
    if dest_path != src_path && dest_path.exists() {
        return Err(LifecycleError::DuplicateId {
            numeric_id: dest_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string(),
            path: rel_path(repo_root, &dest_path),
        });
    }

    let raw = read_str(&src_path)?;
    let patch = MutationPatch {
        status: Some(new_status),
        date: Some(today_iso()),
        ..Default::default()
    };
    let updated = apply_patch(&raw, rec.format_version, &patch)?;
    // Write the numbered destination first, then unlink `XXXX-<slug>.md` so a crash
    // or disk error never leaves both files missing.
    let mut affected = vec![atomic_write_rel(repo_root, &dest_path, &updated)?];
    let mut removed = Vec::new();
    if dest_path != src_path {
        fs::remove_file(&src_path).map_err(|source| LifecycleError::Io {
            path: src_path.display().to_string(),
            source,
        })?;
        removed.push(rel_path(repo_root, &src_path));
    }

    let primary = parse_adr_file(repo_root, &dest_path)?;
    let index_path = refresh_existing_index_if_present(repo_root, &records_dir)?;
    if let Some(ref idx) = index_path {
        affected.push(idx.clone());
    }

    let action = if new_status == AdrStatus::Accepted {
        "accept"
    } else {
        "reject"
    };

    Ok(LifecycleReport {
        action: action.to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: removed,
        primary_record: Some(primary),
        secondary_record: None,
        index_path,
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

/// Transitions an `accepted` ADR to terminal `deprecated` status (`Invariant I3`).
pub fn deprecate_adr(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    target: &str,
    reason: Option<&str>,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let path = resolve_adr_target(repo_root, &records_dir, target)?;
    let rec = parse_adr_file(repo_root, &path)?;

    if rec.frontmatter.status != AdrStatus::Accepted {
        return Err(LifecycleError::InvalidStateTransition {
            id_or_path: rec.file_path,
            current_status: rec.frontmatter.status.as_str().to_string(),
            attempted_action: "deprecate".to_string(),
            hint: "Only accepted ADRs can transition to deprecated (Invariant I3).".to_string(),
        });
    }

    let raw = read_str(&path)?;
    let patch = MutationPatch {
        status: Some(AdrStatus::Deprecated),
        date: Some(today_iso()),
        deprecation_reason: reason
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        ..Default::default()
    };
    let updated = apply_patch(&raw, rec.format_version, &patch)?;
    let mut affected = vec![atomic_write_rel(repo_root, &path, &updated)?];
    let primary = parse_adr_file(repo_root, &path)?;

    let index_path = refresh_existing_index_if_present(repo_root, &records_dir)?;
    if let Some(ref idx) = index_path {
        affected.push(idx.clone());
    }

    Ok(LifecycleReport {
        action: "deprecate".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: Vec::new(),
        primary_record: Some(primary),
        secondary_record: None,
        index_path,
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

/// Atomically marks `old_target` as `superseded` by `new_target` with reciprocal
/// `superseded_by` / `supersedes` links (`Invariant I2`).
///
/// Validates both states and checks [`SupersessionGraph::validate_new_edge`] before
/// staging temp files for both records, ensuring cycle or I/O failures leave disk untouched.
pub fn supersede_adr(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    old_target: &str,
    new_target: &str,
    auto_accept_new: bool,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let old_path = resolve_adr_target(repo_root, &records_dir, old_target)?;
    let new_path = resolve_adr_target(repo_root, &records_dir, new_target)?;
    if old_path == new_path {
        return Err(LifecycleError::DagViolation {
            message: "An ADR cannot supersede itself.".to_string(),
        });
    }

    let all_records = scan_all_records(repo_root, &records_dir)?;
    let old_rec = parse_adr_file(repo_root, &old_path)?;
    let new_rec = parse_adr_file(repo_root, &new_path)?;

    if old_rec.frontmatter.status != AdrStatus::Accepted {
        return Err(LifecycleError::InvalidStateTransition {
            id_or_path: old_rec.file_path,
            current_status: old_rec.frontmatter.status.as_str().to_string(),
            attempted_action: "supersede (old)".to_string(),
            hint: "Only accepted ADRs can be superseded (Invariant I3).".to_string(),
        });
    }
    let Some(old_id) = old_rec.numeric_id.clone() else {
        return Err(LifecycleError::InvalidStateTransition {
            id_or_path: old_rec.file_path,
            current_status: old_rec.frontmatter.status.as_str().to_string(),
            attempted_action: "supersede (old)".to_string(),
            hint: "Assign a numeric ID before superseding this ADR.".to_string(),
        });
    };

    let promoting = auto_accept_new && new_rec.frontmatter.status == AdrStatus::Proposed;
    if new_rec.frontmatter.status != AdrStatus::Accepted && !promoting {
        return Err(LifecycleError::InvalidStateTransition {
            id_or_path: new_rec.file_path,
            current_status: new_rec.frontmatter.status.as_str().to_string(),
            attempted_action: "supersede (new)".to_string(),
            hint: "Accept the new ADR first or pass --accept.".to_string(),
        });
    }

    let (new_id, new_dest_path) = if let Some(ref existing_id) = new_rec.numeric_id {
        (existing_id.clone(), new_path.clone())
    } else {
        let next_num = next_numeric_id(&records_dir)?;
        let assigned = format!("{next_num:04}");
        let dest = records_dir.join(format!("{assigned}-{}.md", non_empty_slug(&new_rec)));
        (assigned, dest)
    };

    // Reject self-loops, existing graph cycles, and reverse edges before any disk writes.
    SupersessionGraph::from_records(&all_records)
        .validate_new_edge(&old_id, &new_id)
        .map_err(|message| LifecycleError::DagViolation { message })?;

    let today = today_iso();
    let old_raw = read_str(&old_path)?;
    let new_raw = read_str(&new_path)?;

    let old_patch = MutationPatch {
        status: Some(AdrStatus::Superseded),
        date: Some(today.clone()),
        superseded_by: Some(new_id.clone()),
        ..Default::default()
    };
    let new_patch = MutationPatch {
        status: if promoting {
            Some(AdrStatus::Accepted)
        } else {
            None
        },
        date: if promoting { Some(today) } else { None },
        add_supersedes: vec![old_id],
        ..Default::default()
    };

    let old_updated = apply_patch(&old_raw, old_rec.format_version, &old_patch)?;
    let new_updated = apply_patch(&new_raw, new_rec.format_version, &new_patch)?;

    // Stage both temp files in `records_dir` before persisting either target.
    let old_tmp =
        stage_temp_file(&old_path, &old_updated).map_err(|source| LifecycleError::Io {
            path: old_path.display().to_string(),
            source,
        })?;
    let new_tmp =
        stage_temp_file(&new_dest_path, &new_updated).map_err(|source| LifecycleError::Io {
            path: new_dest_path.display().to_string(),
            source,
        })?;

    old_tmp
        .persist(&old_path)
        .map_err(|err| LifecycleError::Io {
            path: old_path.display().to_string(),
            source: err.error,
        })?;
    new_tmp
        .persist(&new_dest_path)
        .map_err(|err| LifecycleError::Io {
            path: new_dest_path.display().to_string(),
            source: err.error,
        })?;

    let mut affected = vec![
        rel_path(repo_root, &old_path),
        rel_path(repo_root, &new_dest_path),
    ];
    let mut removed = Vec::new();
    if new_dest_path != new_path {
        fs::remove_file(&new_path).map_err(|source| LifecycleError::Io {
            path: new_path.display().to_string(),
            source,
        })?;
        removed.push(rel_path(repo_root, &new_path));
    }

    let old_after = parse_adr_file(repo_root, &old_path)?;
    let new_after = parse_adr_file(repo_root, &new_dest_path)?;

    let index_path = refresh_existing_index_if_present(repo_root, &records_dir)?;
    if let Some(ref idx) = index_path {
        affected.push(idx.clone());
    }

    Ok(LifecycleReport {
        action: "supersede".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: removed,
        primary_record: Some(old_after),
        secondary_record: Some(new_after),
        index_path,
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

/// Renders `<records_dir>/index.md` in memory without writing to disk.
pub fn render_index_preview(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    include_mermaid: bool,
) -> Result<String, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut records = Vec::with_capacity(paths.len());
    for path in paths {
        records.push(parse_adr_file(repo_root, &path)?);
    }
    Ok(index::render_index_markdown(&records, include_mermaid))
}

/// Regenerates `<records_dir>/index.md` and wraps the result in a [`LifecycleReport`].
pub fn build_index_report(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    include_mermaid: bool,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let idx_rel = write_index_file(repo_root, &records_dir, include_mermaid)?;
    Ok(LifecycleReport {
        action: "index".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: vec![idx_rel.clone()],
        removed_files: Vec::new(),
        primary_record: None,
        secondary_record: None,
        index_path: Some(idx_rel),
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

/// Renames ADR files whose filename slugs drifted from `# <Title>` (`ADR002` auto-fix).
///
/// Pre-computes all target paths first so duplicate numeric IDs fail cleanly before
/// any file on disk is moved.
pub fn sync_filenames(
    repo_root: &Path,
    cfg: &ResolvedConfig,
) -> Result<LifecycleReport, LifecycleError> {
    sync_filenames_for(repo_root, cfg, None)
}

pub fn sync_filenames_for(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    target: Option<&str>,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let target_canon = match target {
        Some(q) => Some(resolve_adr_target(repo_root, &records_dir, q)?),
        None => None,
    };
    let paths = discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;

    let mut plans = Vec::new();
    let mut destinations = BTreeSet::new();
    let mut numeric_ids = BTreeSet::new();
    for path in paths {
        let rec = parse_adr_file(repo_root, &path)?;
        let prefix = if let Some(ref id) = rec.numeric_id {
            if !numeric_ids.insert(id.clone()) {
                return Err(LifecycleError::DuplicateId {
                    numeric_id: id.clone(),
                    path: rel_path(repo_root, &path),
                });
            }
            id.as_str()
        } else if rec.is_draft_xxxx {
            "XXXX"
        } else {
            continue;
        };
        let slug = slugify(&rec.title);
        if slug.is_empty() {
            return Err(LifecycleError::InvalidInput {
                message: format!(
                    "title of '{}' has no characters usable in a filename",
                    rel_path(repo_root, &path)
                ),
                hint: "Give the ADR a title with letters or digits.".to_string(),
            });
        }
        let target_name = format!("{prefix}-{slug}.md");
        let dest = records_dir.join(target_name);
        if !destinations.insert(dest.clone()) {
            return Err(LifecycleError::DuplicateId {
                numeric_id: prefix.to_string(),
                path: rel_path(repo_root, &dest),
            });
        }
        let is_selected = match &target_canon {
            Some(sel) => sel == &path,
            None => true,
        };
        let dest_cmp = dest.canonicalize().unwrap_or_else(|_| dest.clone());
        let path_cmp = path.canonicalize().unwrap_or_else(|_| path.clone());
        if is_selected && dest_cmp != path_cmp {
            plans.push((path, dest));
        }
    }

    // Never overwrite a file that is not itself being renamed away: an unselected
    // ADR (targeted sync) or a stray file at the destination would be lost (#51).
    let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let moving: BTreeSet<PathBuf> = plans.iter().map(|(src, _)| canonical(src)).collect();
    if let Some((_, dest)) = plans
        .iter()
        .find(|(_, dest)| dest.exists() && !moving.contains(&canonical(dest)))
    {
        return Err(LifecycleError::AlreadyExists {
            path: rel_path(repo_root, dest),
        });
    }

    let mut affected = Vec::new();
    let mut removed = Vec::new();
    // Read every source before writing anything, so renames that swap or cycle
    // between files cannot overwrite content that has not been read yet.
    let staged = plans
        .iter()
        .map(|(src, dest)| Ok((src, dest, read_str(src)?)))
        .collect::<Result<Vec<_>, LifecycleError>>()?;
    for (_, dest, content) in &staged {
        affected.push(atomic_write_rel(repo_root, dest, content)?);
    }
    // Compare canonical paths: sources may come back resolved through a symlink
    // (e.g. macOS /var -> /private/var) while destinations are built unresolved.
    let planned_dests: BTreeSet<PathBuf> = plans.iter().map(|(_, dest)| canonical(dest)).collect();
    for (src, _, _) in &staged {
        if planned_dests.contains(&canonical(src)) {
            continue;
        }
        fs::remove_file(src).map_err(|source| LifecycleError::Io {
            path: src.display().to_string(),
            source,
        })?;
        removed.push(rel_path(repo_root, src));
    }

    let index_path = refresh_existing_index_if_present(repo_root, &records_dir)?;
    if let Some(ref idx) = index_path {
        affected.push(idx.clone());
    }

    Ok(LifecycleReport {
        action: "sync".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: removed,
        primary_record: None,
        secondary_record: None,
        index_path,
        git_branch: None,
        git_commit: None,
        output: None,
    })
}

/// Converts Format v1 (`MADR 2.1.2`) ADR files into Format v2 YAML frontmatter in-place.
///
/// When `dry_run` is `true`, planned file migrations are reported in `output` without
/// mutating ADR files or refreshing `index.md`.
pub fn migrate_records(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    target: Option<&str>,
    all: bool,
    dry_run: bool,
) -> Result<LifecycleReport, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = if let Some(q) = target {
        vec![resolve_adr_target(repo_root, &records_dir, q)?]
    } else if all {
        discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
            path: records_dir.display().to_string(),
            source,
        })?
    } else {
        return Err(LifecycleError::InvalidInput {
            message: "Specify an ADR target or pass --all to migrate Format v1 records."
                .to_string(),
            hint: "Run `adrkeep migrate --all --json` or `adrkeep migrate <id_or_path>`."
                .to_string(),
        });
    };

    let mut affected = Vec::new();
    let mut planned = Vec::new();
    let mut primary_record = None;
    for path in paths {
        let rec = parse_adr_file(repo_root, &path)?;
        if rec.format_version == FormatVersion::V1Madr2 {
            let raw = read_str(&path)?;
            let migrated = migrate_v1_to_v2(&raw, &rec.file_path)?;
            if dry_run {
                planned.push(format!(
                    "- {} ({} -> {} bytes)",
                    rec.file_path,
                    raw.len(),
                    migrated.len()
                ));
                affected.push(rec.file_path.clone());
                if primary_record.is_none() {
                    primary_record = Some(rec);
                }
            } else {
                affected.push(atomic_write_rel(repo_root, &path, &migrated)?);
                let parsed = parse_adr_file(repo_root, &path)?;
                if primary_record.is_none() {
                    primary_record = Some(parsed);
                }
            }
        }
    }

    let index_path = if dry_run {
        None
    } else {
        let refreshed = refresh_existing_index_if_present(repo_root, &records_dir)?;
        if let Some(ref idx) = refreshed {
            affected.push(idx.clone());
        }
        refreshed
    };

    let output = if dry_run {
        if planned.is_empty() {
            Some("Dry run: 0 Format v1 records require migration.".to_string())
        } else {
            Some(format!(
                "Dry run: {} record(s) would be migrated:\n{}",
                planned.len(),
                planned.join("\n")
            ))
        }
    } else {
        None
    };

    Ok(LifecycleReport {
        action: "migrate".to_string(),
        records_dir: cfg.records_dir.clone(),
        affected_files: affected,
        removed_files: Vec::new(),
        primary_record,
        secondary_record: None,
        index_path,
        git_branch: None,
        git_commit: None,
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn write_draft(dir: &Path, name: &str, title: &str, body: &str) {
        let adr_dir = dir.join("docs/adr");
        fs::create_dir_all(&adr_dir).expect("mkdir");
        fs::write(
            adr_dir.join(name),
            format!("---\nstatus: proposed\ndate: 2026-12-01\n---\n\n# {title}\n\n{body}\n"),
        )
        .expect("write");
    }

    // Issue #6.2: swapping two drafts' titles must not destroy either file.
    #[test]
    fn sync_swap_preserves_both_files() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "XXXX-a.md", "B", "body-of-a");
        write_draft(dir.path(), "XXXX-b.md", "A", "body-of-b");
        sync_filenames(dir.path(), &cfg).expect("sync");
        let a = fs::read_to_string(dir.path().join("docs/adr/XXXX-a.md")).expect("a");
        let b = fs::read_to_string(dir.path().join("docs/adr/XXXX-b.md")).expect("b");
        assert!(a.contains("# A") && a.contains("body-of-b"), "{a}");
        assert!(b.contains("# B") && b.contains("body-of-a"), "{b}");
    }

    // macOS temp dirs live behind a symlink (/var -> /private/var); a swap must
    // still keep both files when the repo root is reached through a symlink.
    #[cfg(unix)]
    #[test]
    fn sync_swap_preserves_both_files_through_symlinked_root() {
        let real = TempDir::new().expect("tempdir");
        let links = TempDir::new().expect("tempdir");
        let root = links.path().join("repo");
        std::os::unix::fs::symlink(real.path(), &root).expect("symlink");
        let cfg = ResolvedConfig::load(&root, &BTreeMap::new()).expect("cfg");
        write_draft(&root, "XXXX-a.md", "B", "body-of-a");
        write_draft(&root, "XXXX-b.md", "A", "body-of-b");
        sync_filenames(&root, &cfg).expect("sync");
        let a = fs::read_to_string(root.join("docs/adr/XXXX-a.md")).expect("a");
        let b = fs::read_to_string(root.join("docs/adr/XXXX-b.md")).expect("b");
        assert!(a.contains("body-of-b") && b.contains("body-of-a"));
    }

    // Issue #53: `accept XXXX` names the lone draft, as pyadr users type it.
    #[test]
    fn accept_xxxx_resolves_the_lone_draft() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "XXXX-use-d.md", "Use D", "body-of-d");
        let rep = transition_proposed(dir.path(), &cfg, Some("XXXX"), AdrStatus::Accepted)
            .expect("accept XXXX");
        assert!(
            rep.affected_files
                .iter()
                .any(|f| f.ends_with("0001-use-d.md")),
            "{rep:?}"
        );
        assert!(!dir.path().join("docs/adr/XXXX-use-d.md").exists());
    }

    // Issue #53: with several drafts, `XXXX` is ambiguous and changes nothing.
    #[test]
    fn accept_xxxx_with_two_drafts_is_ambiguous() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "XXXX-a.md", "A", "body-of-a");
        write_draft(dir.path(), "XXXX-b.md", "B", "body-of-b");
        let err =
            transition_proposed(dir.path(), &cfg, Some("xxxx"), AdrStatus::Rejected).unwrap_err();
        assert!(
            matches!(err, LifecycleError::AmbiguousProposedAdr { .. }),
            "{err:?}"
        );
        assert_eq!(body_markers(dir.path()), ["body-of-a", "body-of-b"]);
    }

    /// Every `body-of-*` marker in the records dir, so a test can assert that
    /// sync moved content around without losing or duplicating any of it.
    fn body_markers(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(dir.join("docs/adr"))
            .expect("read_dir")
            .flat_map(|e| {
                let text = fs::read_to_string(e.expect("entry").path()).unwrap_or_default();
                text.split_whitespace()
                    .filter(|w| w.starts_with("body-of-"))
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect();
        out.sort();
        out
    }

    // Issue #51: a targeted sync must not overwrite an unselected ADR that
    // already sits at the selected ADR's new filename.
    #[test]
    fn targeted_sync_refuses_to_overwrite_unselected_adr() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "XXXX-a.md", "B", "body-of-a");
        write_draft(dir.path(), "XXXX-b.md", "A", "body-of-b");
        let before_a = fs::read(dir.path().join("docs/adr/XXXX-a.md")).expect("a");
        let before_b = fs::read(dir.path().join("docs/adr/XXXX-b.md")).expect("b");
        let err = sync_filenames_for(dir.path(), &cfg, Some("docs/adr/XXXX-a.md")).unwrap_err();
        assert!(
            matches!(err, LifecycleError::AlreadyExists { .. }),
            "{err:?}"
        );
        assert_eq!(
            fs::read(dir.path().join("docs/adr/XXXX-a.md")).expect("a"),
            before_a
        );
        assert_eq!(
            fs::read(dir.path().join("docs/adr/XXXX-b.md")).expect("b"),
            before_b
        );
        assert_eq!(body_markers(dir.path()), ["body-of-a", "body-of-b"]);
    }

    // Issue #6.2: duplicate numeric IDs with different titles fail with ADR001 and change nothing.
    #[test]
    fn sync_rejects_duplicate_numeric_ids() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "0001-foo.md", "Foo", "x");
        write_draft(dir.path(), "0001-bar.md", "Bar renamed", "y");
        let err = sync_filenames(dir.path(), &cfg).unwrap_err();
        assert!(matches!(err, LifecycleError::DuplicateId { .. }), "{err:?}");
        assert!(dir.path().join("docs/adr/0001-bar.md").exists());
    }

    // Issue #6.2: a title that slugifies to nothing must not produce `0001-.md`.
    #[test]
    fn sync_rejects_empty_slug() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        write_draft(dir.path(), "XXXX-a.md", "!!!", "x");
        assert!(sync_filenames(dir.path(), &cfg).is_err());
        assert!(dir.path().join("docs/adr/XXXX-a.md").exists());
        assert!(!dir.path().join("docs/adr/XXXX-.md").exists());
    }

    #[test]
    fn full_lifecycle_enforces_invariants_and_zero_mutation_on_cycle() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");

        let init = init_repo(dir.path(), &cfg, FormatVersion::V2Frontmatter, true).expect("init");
        assert!(init
            .affected_files
            .iter()
            .any(|f| f.ends_with("0000-record-architecture-decisions.md")));

        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("reload");
        let p1 = propose_adr(
            dir.path(),
            &cfg,
            "Use Postgres",
            &DraftInput::default(),
            None,
        )
        .expect("propose 1");
        assert!(p1.primary_record.as_ref().unwrap().is_draft_xxxx);

        let a1 =
            transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).expect("accept 1");
        assert_eq!(
            a1.primary_record.as_ref().unwrap().numeric_id.as_deref(),
            Some("0001")
        );

        let p2 = propose_adr(dir.path(), &cfg, "Use SQLite", &DraftInput::default(), None)
            .expect("propose 2");
        assert!(p2.primary_record.as_ref().unwrap().is_draft_xxxx);

        let sup = supersede_adr(dir.path(), &cfg, "0001", "XXXX-use-sqlite", true)
            .expect("supersede with --accept");
        assert_eq!(
            sup.primary_record.as_ref().unwrap().frontmatter.status,
            AdrStatus::Superseded
        );
        assert_eq!(
            sup.primary_record
                .as_ref()
                .unwrap()
                .frontmatter
                .superseded_by
                .as_deref(),
            Some("0002")
        );
        assert_eq!(
            sup.secondary_record
                .as_ref()
                .unwrap()
                .frontmatter
                .supersedes,
            vec!["0001"]
        );

        // Terminal invariant I3: cannot deprecate already-superseded 0001
        let err_dep = deprecate_adr(dir.path(), &cfg, "0001", Some("too late")).unwrap_err();
        assert_eq!(err_dep.to_diagnostic().code, "INVALID_STATE_TRANSITION");

        // Cyclic supersession rejection leaves 0002 untouched
        let err_cyc = supersede_adr(dir.path(), &cfg, "0002", "0001", false).unwrap_err();
        assert_eq!(err_cyc.to_diagnostic().code, "INVALID_STATE_TRANSITION");
    }

    #[test]
    fn accept_ambiguity_and_terminal_rejection_work_cleanly() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        assert!(matches!(
            transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).unwrap_err(),
            LifecycleError::NoProposedAdr
        ));

        propose_adr(
            dir.path(),
            &cfg,
            "First Draft",
            &DraftInput::default(),
            None,
        )
        .unwrap();
        propose_adr(
            dir.path(),
            &cfg,
            "Second Draft",
            &DraftInput::default(),
            None,
        )
        .unwrap();
        assert!(matches!(
            transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).unwrap_err(),
            LifecycleError::AmbiguousProposedAdr { .. }
        ));

        let rej = transition_proposed(
            dir.path(),
            &cfg,
            Some("XXXX-first-draft"),
            AdrStatus::Rejected,
        )
        .expect("reject");
        assert_eq!(
            rej.primary_record.as_ref().unwrap().numeric_id.as_deref(),
            Some("0001")
        );
        let err_reaccept =
            transition_proposed(dir.path(), &cfg, Some("0001"), AdrStatus::Accepted).unwrap_err();
        assert_eq!(
            err_reaccept.to_diagnostic().code,
            "INVALID_STATE_TRANSITION"
        );
    }

    #[test]
    fn init_repo_escapes_backslashes_and_sync_filenames_for_targets_single_adr() {
        let dir = TempDir::new().expect("tempdir");
        let mut cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        cfg.records_dir = r"docs\adr".to_string();

        init_repo(dir.path(), &cfg, FormatVersion::V2Frontmatter, true).expect("init with \\");
        let reloaded = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("reload toml");
        assert_eq!(reloaded.records_dir, r"docs\adr");

        let dir2 = TempDir::new().expect("tempdir 2");
        let mut cfg2 = ResolvedConfig::load(dir2.path(), &BTreeMap::new()).expect("cfg2");
        cfg2.records_dir = "docs/adr".to_string();
        let records = dir2.path().join("docs/adr");
        fs::create_dir_all(&records).expect("mkdir");
        fs::write(
            records.join("0001-wrong-slug.md"),
            "---\nstatus: accepted\ndate: 2026-01-01\n---\n\n# First Decision\n",
        )
        .expect("write 1");
        fs::write(
            records.join("0002-also-wrong.md"),
            "---\nstatus: accepted\ndate: 2026-01-02\n---\n\n# Second Decision\n",
        )
        .expect("write 2");

        let rep = sync_filenames_for(dir2.path(), &cfg2, Some("1")).expect("sync single");
        assert_eq!(rep.affected_files, vec!["docs/adr/0001-first-decision.md"]);
        assert_eq!(rep.removed_files, vec!["docs/adr/0001-wrong-slug.md"]);
        assert!(records.join("0002-also-wrong.md").is_file());
    }

    #[test]
    fn migrate_dry_run_previews_without_mutating_files() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        let records = dir.path().join(&cfg.records_dir);
        std::fs::create_dir_all(&records).expect("mkdir");
        let legacy = "# 1. Legacy Decision\n\n* Status: accepted\n* Date: 2026-01-01\n\n## Context\n\nOld format\n";
        let path = records.join("0001-legacy-decision.md");
        std::fs::write(&path, legacy).expect("write");

        let preview = migrate_records(dir.path(), &cfg, None, true, true).expect("dry run");
        assert_eq!(
            preview.affected_files,
            vec!["docs/adr/0001-legacy-decision.md"]
        );
        assert!(preview
            .output
            .as_deref()
            .unwrap_or("")
            .contains("Dry run: 1 record(s) would be migrated"));
        assert_eq!(std::fs::read_to_string(&path).expect("read"), legacy);
    }
}
