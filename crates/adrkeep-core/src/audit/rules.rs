//! Individual governance rule evaluators (`ADR001`–`ADR009`).
//!
//! Each check maps findings back to exact 1-indexed YAML frontmatter or Markdown
//! line numbers via `ParsedAuditDoc`. `ADR010` and `ADR011` live in `repo_scan.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::NaiveDate;

use crate::config::ResolvedConfig;
use crate::lifecycle::dag::SupersessionGraph;
use crate::models::{AdrRecord, AdrStatus, AuditFinding, AuditSeverity, FormatVersion};
use crate::parser::frontmatter_v2::{
    find_yaml_key_line, has_frontmatter_prefix, split_frontmatter,
};
use crate::slug::slugify;
use crate::templates::schema::FieldType;
use crate::templates::{resolve_archetype, ResolvedArchetype};

pub(crate) struct ParsedAuditDoc {
    pub(crate) record: AdrRecord,
    pub(crate) raw: String,
    pub(crate) yaml_slice: String,
    pub(crate) yaml_start_line: usize,
    pub(crate) yaml_end_line: usize,
    pub(crate) title_line: usize,
    pub(crate) yaml_mapping: Option<serde_yaml::Mapping>,
}

impl ParsedAuditDoc {
    pub(crate) fn from_raw(record: AdrRecord, raw: String) -> Self {
        let mut yaml_slice = String::new();
        let mut yaml_start_line = 1usize;
        let mut yaml_end_line = 0usize;
        let mut yaml_mapping = None;

        if record.format_version == FormatVersion::V2Frontmatter && has_frontmatter_prefix(&raw) {
            if let Ok(split) = split_frontmatter(&raw, &record.file_path) {
                yaml_slice = split.yaml_slice.to_string();
                yaml_start_line = split.yaml_start_line;
                yaml_end_line = split.body_line_offset.saturating_sub(1);
                yaml_mapping = serde_yaml::from_str::<serde_yaml::Mapping>(&yaml_slice).ok();
            }
        }

        let title_line = raw
            .lines()
            .enumerate()
            .skip(yaml_end_line)
            .find(|(_, line)| line.trim_start().starts_with("# "))
            .map(|(idx, _)| idx + 1)
            .unwrap_or(yaml_end_line + 1);

        Self {
            record,
            raw,
            yaml_slice,
            yaml_start_line,
            yaml_end_line,
            title_line,
            yaml_mapping,
        }
    }

    pub(crate) fn yaml_key_line(&self, key: &str, fallback: usize) -> usize {
        if self.yaml_slice.is_empty() {
            return fallback;
        }
        let prefix = format!("{key}:");
        if self
            .yaml_slice
            .lines()
            .any(|l| l.trim_start().starts_with(&prefix))
        {
            find_yaml_key_line(&self.yaml_slice, key, self.yaml_start_line)
        } else {
            fallback
        }
    }
}

pub(crate) fn finding(
    rule_id: &str,
    severity: AuditSeverity,
    rec: &AdrRecord,
    line_start: usize,
    is_grandfathered: bool,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> AuditFinding {
    let clamped = line_start.max(1);
    AuditFinding {
        rule_id: rule_id.to_string(),
        severity,
        file_path: rec.file_path.clone(),
        adr_id: rec.numeric_id.clone(),
        line_start: clamped,
        line_end: clamped,
        is_grandfathered,
        message: message.into(),
        remediation_hint: hint.into(),
    }
}

// Legacy grandfathering applies to `ADR002` (slug drift only), `ADR004`, `ADR005`,
// and `ADR010` so older ADRs never block adoption while structural/expiry rules remain strict.
pub(crate) fn is_record_grandfathered(rec: &AdrRecord, cfg: &ResolvedConfig) -> bool {
    if let Some(limit_id) = cfg.strict_after_id {
        if let Some(num) = rec
            .numeric_id
            .as_deref()
            .and_then(|s| s.parse::<u32>().ok())
        {
            if num <= limit_id {
                return true;
            }
        }
    }
    if let Some(ref limit_date) = cfg.strict_after_date {
        let trimmed = limit_date.trim();
        if !trimmed.is_empty() && rec.frontmatter.date.as_str() <= trimmed {
            return true;
        }
    }
    false
}

pub(crate) fn check_duplicate_ids(docs: &[ParsedAuditDoc], out: &mut Vec<AuditFinding>) {
    let mut by_id: BTreeMap<&str, Vec<&ParsedAuditDoc>> = BTreeMap::new();
    for doc in docs {
        if let Some(ref id) = doc.record.numeric_id {
            by_id.entry(id.as_str()).or_default().push(doc);
        }
    }
    for (id, group) in by_id {
        if group.len() > 1 {
            for doc in group {
                out.push(finding(
                    "ADR001",
                    AuditSeverity::Error,
                    &doc.record,
                    1,
                    false,
                    format!("Duplicate numeric ADR ID '{id}'."),
                    "Assign unique sequential 4-digit IDs to each ADR file.",
                ));
            }
        }
    }
}

pub(crate) fn check_adr002(
    doc: &ParsedAuditDoc,
    cfg: &ResolvedConfig,
    check_slug_drift: bool,
    out: &mut Vec<AuditFinding>,
) {
    let rec = &doc.record;
    if rec.is_draft_xxxx && rec.frontmatter.status != AdrStatus::Proposed {
        out.push(finding(
            "ADR002",
            AuditSeverity::Error,
            rec,
            1,
            false,
            format!(
                "Draft XXXX filename has non-proposed status '{}'.",
                rec.frontmatter.status.as_str()
            ),
            "Run `adrkeep accept` or `adrkeep reject` to promote this ADR to a numbered ID.",
        ));
        return;
    }

    if rec.numeric_id.is_some() && rec.frontmatter.status == AdrStatus::Proposed {
        out.push(finding(
            "ADR002",
            AuditSeverity::Error,
            rec,
            1,
            false,
            "Numbered ADR file still has 'proposed' status.",
            "Promote status to accepted/rejected or move draft back to XXXX-*.",
        ));
    }

    if check_slug_drift && (rec.numeric_id.is_some() || rec.is_draft_xxxx) {
        let expected_slug = slugify(&rec.title);
        if !expected_slug.is_empty() && rec.slug != expected_slug {
            let grandfathered = is_record_grandfathered(rec, cfg);
            out.push(finding(
                "ADR002",
                AuditSeverity::Error,
                rec,
                doc.title_line,
                grandfathered,
                format!(
                    "Filename slug '{}' drifts from '# {}' ('{}').",
                    rec.slug, rec.title, expected_slug
                ),
                "Run `adrkeep sync` or `adrkeep audit --fix` to align filenames with # Title.",
            ));
        }
    }
}

pub(crate) fn check_adr006(doc: &ParsedAuditDoc, out: &mut Vec<AuditFinding>) {
    let rec = &doc.record;
    if rec.is_draft_xxxx || rec.frontmatter.status == AdrStatus::Proposed {
        out.push(finding(
            "ADR006",
            AuditSeverity::Error,
            rec,
            1,
            false,
            "Proposed or XXXX draft ADR cannot be merged onto a protected branch.",
            "Run `adrkeep accept` or `adrkeep reject` before merging.",
        ));
    }
}

fn validate_frontmatter_key(
    doc: &ParsedAuditDoc,
    key: &str,
    field_type: FieldType,
    min_items: usize,
    grandfathered: bool,
    out: &mut Vec<AuditFinding>,
) {
    let rec = &doc.record;
    let arch_line = doc.yaml_key_line("archetype", doc.yaml_start_line);
    let key_line = doc.yaml_key_line(key, arch_line);

    let list_check = |items: &[String], check_globs: bool| -> Option<String> {
        if items.len() < min_items {
            return Some(format!(
                "Archetype requires frontmatter '{key}' with at least {min_items} item(s)."
            ));
        }
        if check_globs {
            for pat in items {
                if let Err(err) = globset::Glob::new(pat) {
                    return Some(format!("Invalid affects glob pattern '{pat}': {err}"));
                }
            }
        }
        None
    };

    let err_msg = match key {
        "owners" => list_check(&rec.frontmatter.owners, false),
        "deciders" => list_check(&rec.frontmatter.deciders, false),
        "tags" => list_check(&rec.frontmatter.tags, false),
        "affects" => list_check(&rec.frontmatter.affects, field_type == FieldType::ListGlob),
        "review_after" => match rec.frontmatter.review_after {
            None => {
                Some("Archetype requires frontmatter key 'review_after' (YYYY-MM-DD).".to_string())
            }
            Some(ref dt) if NaiveDate::parse_from_str(dt, "%Y-%m-%d").is_err() => {
                Some(format!("Invalid date '{dt}' in 'review_after'."))
            }
            Some(_) => None,
        },
        other => match doc
            .yaml_mapping
            .as_ref()
            .and_then(|m| m.get(serde_yaml::Value::String(other.to_string())))
        {
            None => Some(format!("Missing required frontmatter key '{other}'.")),
            Some(serde_yaml::Value::Null) => {
                Some(format!("Frontmatter key '{other}' cannot be null."))
            }
            Some(serde_yaml::Value::Sequence(seq)) if seq.len() < min_items => Some(format!(
                "Frontmatter list '{other}' requires at least {min_items} item(s)."
            )),
            _ => None,
        },
    };

    if let Some(msg) = err_msg {
        out.push(finding(
            "ADR004",
            AuditSeverity::Error,
            rec,
            key_line,
            grandfathered,
            msg,
            format!("Add or fix '{key}' in ADR frontmatter."),
        ));
    }
}

// Enforces Invariant I5 (`created < review_after <= created + max_ttl_days`) and
// ensures required `##` sections (or configured aliases) exist in Markdown.
fn validate_ttl_and_sections(
    doc: &ParsedAuditDoc,
    arch: &ResolvedArchetype,
    grandfathered: bool,
    out: &mut Vec<AuditFinding>,
) {
    let rec = &doc.record;
    let arch_line = doc.yaml_key_line("archetype", doc.yaml_start_line);

    if let Some(max_ttl) = arch.schema.max_ttl_days {
        match rec.frontmatter.review_after.as_deref() {
            None => out.push(finding(
                "ADR004",
                AuditSeverity::Error,
                rec,
                arch_line,
                grandfathered,
                format!(
                    "Archetype '{}' requires 'review_after' bounded by max_ttl_days={max_ttl}.",
                    arch.name
                ),
                "Set `review_after: YYYY-MM-DD` within the archetype TTL window.",
            )),
            Some(rev) => {
                let rev_line = doc.yaml_key_line("review_after", arch_line);
                if let (Ok(created), Ok(expiry)) = (
                    NaiveDate::parse_from_str(&rec.frontmatter.date, "%Y-%m-%d"),
                    NaiveDate::parse_from_str(rev, "%Y-%m-%d"),
                ) {
                    let ttl_days = (expiry - created).num_days();
                    if ttl_days <= 0 || ttl_days > i64::from(max_ttl) {
                        out.push(finding(
                            "ADR004",
                            AuditSeverity::Error,
                            rec,
                            rev_line,
                            grandfathered,
                            format!(
                                "Waiver TTL of {ttl_days} day(s) breaches max_ttl_days={max_ttl} for archetype '{}'.",
                                arch.name
                            ),
                            format!("Adjust 'review_after' so expiry is between 1 and {max_ttl} days after '{}'.", rec.frontmatter.date),
                        ));
                    }
                }
            }
        }
    }

    for sec_req in &arch.schema.required_sections {
        if !sec_req.required {
            continue;
        }
        let found = rec.sections.iter().any(|sec| {
            let actual = sec.heading_text.trim();
            actual.eq_ignore_ascii_case(sec_req.heading.trim())
                || sec_req
                    .aliases
                    .iter()
                    .any(|alias| actual.eq_ignore_ascii_case(alias.trim()))
        });
        if !found {
            out.push(finding(
                "ADR004",
                AuditSeverity::Error,
                rec,
                doc.title_line,
                grandfathered,
                format!(
                    "Missing required section '## {}' for archetype '{}'.",
                    sec_req.heading, arch.name
                ),
                format!("Add a `## {}` Markdown section.", sec_req.heading),
            ));
        }
    }
}

fn contains_placeholder_token(line: &str, token: &str) -> bool {
    if token == "TBD" || token == "TODO" {
        line.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == token)
    } else {
        line.contains(token)
    }
}

fn check_adr005(
    doc: &ParsedAuditDoc,
    placeholders: &[String],
    grandfathered: bool,
    out: &mut Vec<AuditFinding>,
) {
    // Skip frontmatter YAML lines and fenced code blocks (` ``` ` / ` ~~~ `) so code
    // snippets or config examples mentioning `TODO`/`YYYY-MM-DD` are not flagged.
    let mut in_fence = false;
    for (idx, line) in doc.raw.lines().enumerate() {
        let line_num = idx + 1;
        if line_num <= doc.yaml_end_line {
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(tok) = placeholders
            .iter()
            .find(|tok| contains_placeholder_token(line, tok))
        {
            out.push(finding(
                "ADR005",
                AuditSeverity::Error,
                &doc.record,
                line_num,
                grandfathered,
                format!("Unfilled template placeholder '{tok}' found in ADR text."),
                "Replace placeholder text with the actual architectural decision details.",
            ));
        }
    }
}

fn check_adr007_and_adr008(
    doc: &ParsedAuditDoc,
    cfg: &ResolvedConfig,
    today: NaiveDate,
    has_max_ttl: bool,
    out: &mut Vec<AuditFinding>,
) {
    let rec = &doc.record;
    if rec.frontmatter.status == AdrStatus::Proposed {
        if let Ok(created) = NaiveDate::parse_from_str(&rec.frontmatter.date, "%Y-%m-%d") {
            let age = (today - created).num_days();
            if age > i64::from(cfg.max_proposed_age_days) {
                let date_line = doc.yaml_key_line("date", doc.title_line);
                out.push(finding(
                    "ADR007",
                    AuditSeverity::Warning,
                    rec,
                    date_line,
                    false,
                    format!(
                        "Proposed ADR has been open {age} days (limit: {}).",
                        cfg.max_proposed_age_days
                    ),
                    "Accept, reject, or refresh the proposal.",
                ));
            }
        }
    }

    if rec.frontmatter.status == AdrStatus::Accepted {
        if let Some(ref rev) = rec.frontmatter.review_after {
            if let Ok(expiry) = NaiveDate::parse_from_str(rev, "%Y-%m-%d") {
                if today > expiry {
                    // Time-bounded waivers (`max_ttl_days` set) escalate expiry to Error;
                    // optional review reminders stay Warnings.
                    let sev = if has_max_ttl {
                        AuditSeverity::Error
                    } else {
                        AuditSeverity::Warning
                    };
                    let rev_line = doc.yaml_key_line("review_after", doc.title_line);
                    out.push(finding(
                        "ADR008",
                        sev,
                        rec,
                        rev_line,
                        false,
                        format!("Decision/waiver expired on '{rev}' (today is '{today}')."),
                        "Renew review_after or supersede/deprecate this record.",
                    ));
                }
            }
        }
    }
}

pub(crate) fn check_record_archetype_placeholders_and_dates(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    doc: &ParsedAuditDoc,
    today: NaiveDate,
    out: &mut Vec<AuditFinding>,
) {
    let rec = &doc.record;
    let grandfathered = is_record_grandfathered(rec, cfg);
    match resolve_archetype(repo_root, cfg, &rec.frontmatter.archetype) {
        Ok(arch) => {
            for c in &arch.schema.required_frontmatter {
                if c.required {
                    validate_frontmatter_key(
                        doc,
                        &c.key,
                        c.field_type,
                        c.min_items.unwrap_or(1),
                        grandfathered,
                        out,
                    );
                }
            }
            validate_ttl_and_sections(doc, &arch, grandfathered, out);
            check_adr005(doc, &arch.schema.forbid_placeholders, grandfathered, out);
            check_adr007_and_adr008(doc, cfg, today, arch.schema.max_ttl_days.is_some(), out);
        }
        Err(_) => {
            let line = doc.yaml_key_line("archetype", doc.yaml_start_line);
            out.push(finding(
                "ADR004",
                AuditSeverity::Error,
                rec,
                line,
                grandfathered,
                format!("Unknown archetype '{}'.", rec.frontmatter.archetype),
                "Use an archetype listed by `adrkeep templates list`.",
            ));
            check_adr007_and_adr008(doc, cfg, today, false, out);
        }
    }
}

// Verifies Invariant I2 across all parsed records: missing targets, asymmetric
// backlinks, invalid successor states, and cycles in the supersession graph.
pub(crate) fn check_supersession_links(docs: &[ParsedAuditDoc], out: &mut Vec<AuditFinding>) {
    let records: Vec<AdrRecord> = docs.iter().map(|d| d.record.clone()).collect();
    let by_id: BTreeMap<&str, &ParsedAuditDoc> = docs
        .iter()
        .filter_map(|d| d.record.numeric_id.as_deref().map(|id| (id, d)))
        .collect();

    for doc in docs {
        let rec = &doc.record;
        if let Some(ref sup_by) = rec.frontmatter.superseded_by {
            let by_line = doc.yaml_key_line("superseded_by", doc.title_line);
            match by_id.get(sup_by.as_str()) {
                None => out.push(finding(
                    "ADR009",
                    AuditSeverity::Error,
                    rec,
                    by_line,
                    false,
                    format!("Broken superseded_by reference to unknown ADR '{sup_by}'."),
                    "Point superseded_by to an existing numbered ADR.",
                )),
                Some(succ) => {
                    if let Some(ref cur_id) = rec.numeric_id {
                        if !succ.record.frontmatter.supersedes.contains(cur_id) {
                            out.push(finding(
                                "ADR009",
                                AuditSeverity::Error,
                                rec,
                                by_line,
                                false,
                                format!(
                                    "Asymmetric supersession: ADR '{cur_id}' lists superseded_by '{sup_by}', but '{sup_by}' omits '{cur_id}' in supersedes."
                                ),
                                "Run `adrkeep supersede` to repair reciprocal links.",
                            ));
                        }
                    }
                    if succ.record.frontmatter.status == AdrStatus::Rejected
                        || succ.record.frontmatter.status == AdrStatus::Proposed
                    {
                        out.push(finding(
                            "ADR009",
                            AuditSeverity::Error,
                            rec,
                            by_line,
                            false,
                            format!(
                                "Successor ADR '{sup_by}' has invalid status '{}'.",
                                succ.record.frontmatter.status.as_str()
                            ),
                            "Successor ADRs must be accepted (or later superseded/deprecated in a chain).",
                        ));
                    }
                }
            }
        }

        let sup_line = doc.yaml_key_line("supersedes", doc.title_line);
        for old_id in &rec.frontmatter.supersedes {
            if !by_id.contains_key(old_id.as_str()) {
                out.push(finding(
                    "ADR009",
                    AuditSeverity::Error,
                    rec,
                    sup_line,
                    false,
                    format!("Broken supersedes reference to unknown ADR '{old_id}'."),
                    "Ensure the superseded ADR ID exists in records_dir.",
                ));
            }
        }
    }

    let graph = SupersessionGraph::from_records(&records);
    let mut seen_cycles = BTreeSet::new();
    for cycle in graph.find_cycles() {
        if seen_cycles.insert(cycle.clone()) {
            let first_rec = &docs[0].record;
            out.push(AuditFinding {
                rule_id: "ADR009".to_string(),
                severity: AuditSeverity::Error,
                file_path: first_rec.file_path.clone(),
                adr_id: None,
                line_start: 1,
                line_end: 1,
                is_grandfathered: false,
                message: format!("Cyclic supersession detected: {cycle}"),
                remediation_hint:
                    "Break the cycle in frontmatter supersedes / superseded_by links.".to_string(),
            });
        }
    }
}
