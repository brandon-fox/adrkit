//! Scoped ADR context resolver, offline full-text search, and token-budget packer.
//!
//! Enforces **Invariant I6 (Negative-Constraint Completeness)** by separating
//! active `accepted` decisions from `rejected`, `deprecated`, and `superseded`
//! tombstones (`do_not_follow`) across `affects:` globs and `ADR-NNNN` source citations.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use globset::{Glob, GlobMatcher};
use serde::Serialize;

use crate::config::ResolvedConfig;
use crate::git::GitClient;
use crate::lifecycle::LifecycleError;
use crate::models::{ActiveDecision, AdrRecord, AdrStatus, ContextBundle, DoNotFollowNotice};
use crate::parser::{discover_adr_files, parse_adr_file};

/// Default maximum token budget used by `adr context` and `adr_context_for_paths`.
pub const DEFAULT_TOKEN_BUDGET: usize = 2000;
/// Minimum allowed `--token-budget` accepted by [`resolve_context`].
pub const MIN_TOKEN_BUDGET: usize = 100;
const MAX_SOURCE_CITATION_BYTES: u64 = 512 * 1024;
const TOKEN_PLACEHOLDER: usize = 9999;

/// Input parameters for a scoped ADR context query (`adr context`).
#[derive(Debug, Clone)]
pub struct ContextQuery {
    /// Repository-relative file paths or prefixes to match against `affects:` globs and citations.
    pub paths: Vec<String>,
    /// Optional git base ref to gather changed branch + working-tree paths via `--diff`.
    pub diff_base: Option<String>,
    /// Maximum output token budget (must be at least [`MIN_TOKEN_BUDGET`]).
    pub token_budget: usize,
}

impl Default for ContextQuery {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            diff_base: None,
            token_budget: DEFAULT_TOKEN_BUDGET,
        }
    }
}

/// Ranked offline search match returned by [`search_adrs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    /// Four-digit numeric ID (or draft slug if unpromoted).
    pub id: String,
    /// ADR H1 document title.
    pub title: String,
    /// Lifecycle status of the matched ADR.
    pub status: AdrStatus,
    /// Archetype name declared by the record.
    pub archetype: String,
    /// Repository-relative path to the ADR Markdown file.
    pub path: String,
    /// Path globs listed in `affects:`.
    pub affects: Vec<String>,
    /// Short summary excerpt extracted from the decision section or title.
    pub excerpt: String,
}

#[derive(Debug, Clone)]
struct ScopedMatch {
    record: AdrRecord,
    matched_by: Vec<String>,
    score: usize,
}

/// Resolves token-budgeted active ADRs and `do_not_follow` guardrails for target paths or a git diff.
///
/// Enforces **Invariant I6**: only `accepted` records enter `active_decisions`, while
/// matched `rejected`, `deprecated`, and `superseded` records are routed to `do_not_follow`
/// (with `superseded_by` chains followed toward active replacements).
pub fn resolve_context(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    query: &ContextQuery,
) -> Result<ContextBundle, LifecycleError> {
    if query.token_budget < MIN_TOKEN_BUDGET {
        return Err(LifecycleError::InvalidInput {
            message: format!(
                "--token-budget must be at least {MIN_TOKEN_BUDGET} (received {}).",
                query.token_budget
            ),
            hint: format!(
                "Pass `--token-budget {MIN_TOKEN_BUDGET}` or higher, or omit for default {DEFAULT_TOKEN_BUDGET}."
            ),
        });
    }

    let queried_paths = collect_queried_paths(repo_root, query)?;
    let records = load_all_records(repo_root, cfg)?;
    let by_id = build_id_index(&records);
    let cited_by = collect_source_citations(repo_root, &queried_paths);

    let (active_candidates, do_not_follow_candidates) = collect_scoped_candidates(
        &records,
        &by_id,
        &queried_paths,
        &cited_by,
        query.diff_base.is_some(),
    );

    Ok(pack_bundle(
        queried_paths,
        query.diff_base.clone(),
        query.token_budget,
        active_candidates,
        do_not_follow_candidates,
    ))
}

/// Performs deterministic offline keyword search across ADR IDs, titles, metadata, and bodies.
pub fn search_adrs(
    repo_root: &Path,
    cfg: &ResolvedConfig,
    query: &str,
    status_filter: Option<AdrStatus>,
) -> Result<Vec<SearchHit>, LifecycleError> {
    let records = load_all_records(repo_root, cfg)?;
    let q_lower = query.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();

    let mut ranked: Vec<(usize, SearchHit)> = Vec::new();
    for rec in records {
        if let Some(expected) = status_filter {
            if rec.frontmatter.status != expected {
                continue;
            }
        }

        let id = format_adr_id(&rec);
        let adr_prefixed = format!("ADR-{id}");
        let title_lower = rec.title.to_ascii_lowercase();
        let id_lower = format!(
            "{} {}",
            id.to_ascii_lowercase(),
            adr_prefixed.to_ascii_lowercase()
        );
        let meta_blob = format!(
            "{} {} {} {} {}",
            rec.slug,
            rec.frontmatter.tags.join(" "),
            rec.frontmatter.affects.join(" "),
            rec.frontmatter.owners.join(" "),
            rec.frontmatter.archetype
        )
        .to_ascii_lowercase();
        let body_blob = rec
            .sections
            .iter()
            .map(|s| format!("{} {}", s.heading_text, s.body_markdown))
            .collect::<Vec<_>>()
            .join("\n")
            .to_ascii_lowercase();

        let score = if tokens.is_empty() {
            1
        } else {
            let mut s = 0usize;
            for tok in &tokens {
                if id_lower.contains(tok) {
                    s += 10;
                }
                if title_lower.contains(tok) {
                    s += 6;
                }
                if meta_blob.contains(tok) {
                    s += 3;
                }
                if body_blob.contains(tok) {
                    s += 1;
                }
            }
            // Boost exact phrase matches
            if title_lower.contains(&q_lower) {
                s += 8;
            } else if body_blob.contains(&q_lower) {
                s += 2;
            }
            s
        };

        if score == 0 {
            continue;
        }

        let excerpt = extract_decision_summary(&rec);
        ranked.push((
            score,
            SearchHit {
                id,
                title: rec.title,
                status: rec.frontmatter.status,
                archetype: rec.frontmatter.archetype,
                path: rec.file_path,
                affects: rec.frontmatter.affects,
                excerpt,
            },
        ));
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(ranked.into_iter().map(|(_, hit)| hit).collect())
}

fn load_all_records(
    repo_root: &Path,
    cfg: &ResolvedConfig,
) -> Result<Vec<AdrRecord>, LifecycleError> {
    let records_dir = repo_root.join(&cfg.records_dir);
    let paths = discover_adr_files(&records_dir).map_err(|source| LifecycleError::Io {
        path: records_dir.display().to_string(),
        source,
    })?;
    let mut records = Vec::with_capacity(paths.len());
    for path in paths {
        records.push(parse_adr_file(repo_root, &path)?);
    }
    Ok(records)
}

fn build_id_index(records: &[AdrRecord]) -> BTreeMap<String, AdrRecord> {
    let mut map = BTreeMap::new();
    for rec in records {
        if let Some(ref id) = rec.numeric_id {
            map.insert(id.clone(), rec.clone());
        }
    }
    map
}

fn normalize_rel_input(raw: &str) -> Option<String> {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string();
    if norm.is_empty() {
        None
    } else {
        Some(norm)
    }
}

fn collect_queried_paths(
    repo_root: &Path,
    query: &ContextQuery,
) -> Result<Vec<String>, LifecycleError> {
    let mut paths = BTreeSet::new();
    for raw in &query.paths {
        if let Some(norm) = normalize_rel_input(raw) {
            paths.insert(norm);
        }
    }
    if let Some(ref base) = query.diff_base {
        let git = GitClient::new(repo_root);
        let changed = git
            .diff_changed_paths(base)
            .map_err(|err| LifecycleError::InvalidInput {
                message: format!("Failed to resolve changed paths for `--diff {base}`: {err}"),
                hint: "Verify the repository has git history and the base revision exists."
                    .to_string(),
            })?;
        for rel in changed {
            if let Some(norm) = normalize_rel_input(&rel) {
                paths.insert(norm);
            }
        }
    }
    Ok(paths.into_iter().collect())
}

/// Reads queried files up to `MAX_SOURCE_CITATION_BYTES` and indexes explicit `ADR-NNNN` references.
fn collect_source_citations(
    repo_root: &Path,
    queried_paths: &[String],
) -> BTreeMap<String, Vec<String>> {
    let mut cited_by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for rel in queried_paths {
        let full = repo_root.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_SOURCE_CITATION_BYTES {
            continue;
        }
        let Ok(content) = fs::read_to_string(&full) else {
            continue;
        };
        for id in scan_adr_ids_in_text(&content) {
            cited_by.entry(id).or_default().insert(rel.clone());
        }
    }
    cited_by
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}

/// Extracts unique 4-digit `ADR-NNNN` IDs without matching longer tokens like `ADR-NNNNX` or 5-digit runs.
fn scan_adr_ids_in_text(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut ids = Vec::new();
    let mut pos = 0usize;
    while let Some(offset) = text[pos..].find("ADR-") {
        let idx = pos + offset;
        let id_start = idx + 4;
        if id_start + 4 <= bytes.len() {
            let digits = &bytes[id_start..id_start + 4];
            let next_ok = id_start + 4 == bytes.len() || !bytes[id_start + 4].is_ascii_digit();
            if next_ok && digits.iter().all(u8::is_ascii_digit) {
                if let Ok(id) = String::from_utf8(digits.to_vec()) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        pos = id_start;
    }
    ids
}

fn compile_glob_matcher(pattern: &str) -> Option<GlobMatcher> {
    let cleaned = pattern.trim().replace('\\', "/");
    if cleaned.is_empty() {
        return None;
    }
    let normalized = if cleaned.ends_with('/') {
        format!("{cleaned}**")
    } else {
        cleaned
    };
    Glob::new(&normalized).ok().map(|g| g.compile_matcher())
}

fn pattern_matches_path(pattern: &str, matcher: Option<&GlobMatcher>, path: &str) -> bool {
    if let Some(m) = matcher {
        if m.is_match(path) {
            return true;
        }
    }
    let trimmed = pattern
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    !trimmed.is_empty()
        && !trimmed.contains(['*', '?', '[', '{'])
        && (path == trimmed || path.starts_with(&format!("{trimmed}/")))
}

/// Scores how strongly an ADR governs `queried_paths` via `affects:` globs (+4) and direct citations (+6).
fn match_record_reasons(
    rec: &AdrRecord,
    queried_paths: &[String],
    cited_by: &BTreeMap<String, Vec<String>>,
) -> (Vec<String>, usize) {
    let mut reasons = Vec::new();
    let mut score = 0usize;

    for raw_pat in &rec.frontmatter.affects {
        let matcher = compile_glob_matcher(raw_pat);
        if queried_paths
            .iter()
            .any(|q| pattern_matches_path(raw_pat, matcher.as_ref(), q))
        {
            reasons.push(format!("glob:{raw_pat}"));
            score += 4;
        }
    }

    if let Some(ref num) = rec.numeric_id {
        if let Some(sources) = cited_by.get(num) {
            for src in sources {
                reasons.push(format!("cited:{src}"));
                score += 6;
            }
        }
    }

    (reasons, score)
}

/// Routes matched ADRs into `active_decisions` vs. `do_not_follow` per Invariant I6.
///
/// When neither paths nor `--diff` were requested, falls back to listing all `accepted`
/// ADRs repository-wide. Matching `superseded` records stay in `do_not_follow` while their
/// supersession chain is walked to surface active replacements.
fn collect_scoped_candidates(
    records: &[AdrRecord],
    by_id: &BTreeMap<String, AdrRecord>,
    queried_paths: &[String],
    cited_by: &BTreeMap<String, Vec<String>>,
    has_diff_base: bool,
) -> (Vec<ActiveDecision>, Vec<DoNotFollowNotice>) {
    let repo_fallback = queried_paths.is_empty() && !has_diff_base;
    let mut active_by_id: BTreeMap<String, ScopedMatch> = BTreeMap::new();
    let mut notices_by_id: BTreeMap<String, (usize, DoNotFollowNotice)> = BTreeMap::new();

    for rec in records {
        let (mut reasons, mut score) = if repo_fallback {
            if rec.frontmatter.status == AdrStatus::Accepted {
                (vec!["repo:all".to_string()], 1)
            } else {
                (Vec::new(), 0)
            }
        } else {
            match_record_reasons(rec, queried_paths, cited_by)
        };

        if reasons.is_empty() {
            continue;
        }

        match rec.frontmatter.status {
            AdrStatus::Accepted => {
                insert_active_candidate(&mut active_by_id, rec, reasons, score);
            }
            AdrStatus::Rejected | AdrStatus::Deprecated => {
                insert_do_not_follow(&mut notices_by_id, rec, score);
            }
            AdrStatus::Superseded => {
                insert_do_not_follow(&mut notices_by_id, rec, score);
                follow_superseded_chain(
                    rec,
                    by_id,
                    &mut active_by_id,
                    &mut notices_by_id,
                    &mut reasons,
                    &mut score,
                );
            }
            AdrStatus::Proposed => {
                // Proposed records are non-authoritative drafts and must never leak into active_decisions.
            }
        }
    }

    let mut ranked_active: Vec<ScopedMatch> = active_by_id.into_values().collect();
    ranked_active.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| format_adr_id(&a.record).cmp(&format_adr_id(&b.record)))
    });
    let active_decisions = ranked_active
        .into_iter()
        .map(build_active_decision)
        .collect();

    let mut ranked_notices: Vec<(usize, DoNotFollowNotice)> = notices_by_id.into_values().collect();
    ranked_notices.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let do_not_follow = ranked_notices.into_iter().map(|(_, n)| n).collect();

    (active_decisions, do_not_follow)
}

fn insert_active_candidate(
    active_by_id: &mut BTreeMap<String, ScopedMatch>,
    rec: &AdrRecord,
    reasons: Vec<String>,
    score: usize,
) {
    // Defense-in-depth for Invariant I6
    if rec.frontmatter.status != AdrStatus::Accepted {
        return;
    }
    let key = format_adr_id(rec);
    match active_by_id.get_mut(&key) {
        Some(existing) => {
            for r in reasons {
                if !existing.matched_by.contains(&r) {
                    existing.matched_by.push(r);
                }
            }
            existing.score = existing.score.max(score);
        }
        None => {
            active_by_id.insert(
                key,
                ScopedMatch {
                    record: rec.clone(),
                    matched_by: reasons,
                    score,
                },
            );
        }
    }
}

fn insert_do_not_follow(
    notices_by_id: &mut BTreeMap<String, (usize, DoNotFollowNotice)>,
    rec: &AdrRecord,
    score: usize,
) {
    if !matches!(
        rec.frontmatter.status,
        AdrStatus::Rejected | AdrStatus::Deprecated | AdrStatus::Superseded
    ) {
        return;
    }
    let id = format_adr_id(rec);
    if notices_by_id.contains_key(&id) {
        return;
    }
    let superseded_by = rec
        .frontmatter
        .superseded_by
        .as_deref()
        .map(normalize_bare_id);
    let notice = format_guardrail_notice(rec, superseded_by.as_deref());
    notices_by_id.insert(
        id.clone(),
        (
            score,
            DoNotFollowNotice {
                id,
                title: rec.title.clone(),
                status: rec.frontmatter.status,
                superseded_by,
                path: rec.file_path.clone(),
                notice,
            },
        ),
    );
}

/// Walks `superseded_by` links to surface an active successor while guarding against malformed cycles.
fn follow_superseded_chain(
    start: &AdrRecord,
    by_id: &BTreeMap<String, AdrRecord>,
    active_by_id: &mut BTreeMap<String, ScopedMatch>,
    notices_by_id: &mut BTreeMap<String, (usize, DoNotFollowNotice)>,
    _reasons: &mut [String],
    score: &mut usize,
) {
    let mut visited = BTreeSet::new();
    if let Some(ref start_id) = start.numeric_id {
        visited.insert(start_id.clone());
    }
    let origin_label = format!("superseded_successor:{}", format_adr_id(start));
    let mut current_target = start.frontmatter.superseded_by.clone();

    while let Some(target_id) = current_target {
        if !visited.insert(target_id.clone()) {
            break;
        }
        let Some(next) = by_id.get(&target_id) else {
            break;
        };
        match next.frontmatter.status {
            AdrStatus::Accepted => {
                insert_active_candidate(
                    active_by_id,
                    next,
                    vec![origin_label.clone()],
                    (*score).saturating_sub(1).max(1),
                );
                break;
            }
            AdrStatus::Superseded => {
                insert_do_not_follow(notices_by_id, next, *score);
                current_target = next.frontmatter.superseded_by.clone();
            }
            AdrStatus::Rejected | AdrStatus::Deprecated => {
                insert_do_not_follow(notices_by_id, next, *score);
                break;
            }
            AdrStatus::Proposed => break,
        }
    }
}

fn build_active_decision(scoped: ScopedMatch) -> ActiveDecision {
    let rec = &scoped.record;
    ActiveDecision {
        id: format_adr_id(rec),
        title: rec.title.clone(),
        status: "accepted".to_string(),
        archetype: rec.frontmatter.archetype.clone(),
        path: rec.file_path.clone(),
        matched_by: scoped.matched_by,
        owners: rec.frontmatter.owners.clone(),
        review_after: rec.frontmatter.review_after.clone(),
        decision_summary: extract_decision_summary(rec),
        key_consequences: extract_key_consequences(rec),
    }
}

fn format_adr_id(rec: &AdrRecord) -> String {
    match rec.numeric_id {
        Some(ref id) => id.clone(),
        None => rec.slug.clone(),
    }
}

fn normalize_bare_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("ADR-") {
        rest.to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_guardrail_notice(rec: &AdrRecord, superseded_by: Option<&str>) -> String {
    match rec.frontmatter.status {
        AdrStatus::Superseded => match superseded_by {
            Some(succ) => format!("Superseded by {succ}; do not follow this obsolete record."),
            None => "Superseded ADR; do not follow this obsolete record.".to_string(),
        },
        AdrStatus::Rejected => {
            "Rejected proposal; explicitly do not follow this pattern.".to_string()
        }
        AdrStatus::Deprecated => match rec.frontmatter.deprecation_reason.as_deref() {
            Some(reason) if !reason.trim().is_empty() => {
                format!("Deprecated ({}); do not follow.", reason.trim())
            }
            _ => "Deprecated ADR; do not follow for new changes.".to_string(),
        },
        AdrStatus::Accepted | AdrStatus::Proposed => String::new(),
    }
}

fn extract_decision_summary(rec: &AdrRecord) -> String {
    let chosen = rec
        .sections
        .iter()
        .find(|s| s.heading_text.to_ascii_lowercase().starts_with("decision"))
        .or_else(|| {
            rec.sections
                .iter()
                .find(|s| !s.body_markdown.trim().is_empty())
        });
    let Some(section) = chosen else {
        return rec.title.clone();
    };
    let collapsed = section
        .body_markdown
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return rec.title.clone();
    }
    truncate_chars(&collapsed, 240)
}

fn extract_key_consequences(rec: &AdrRecord) -> Vec<String> {
    let Some(section) = rec
        .sections
        .iter()
        .find(|s| s.heading_text.to_ascii_lowercase().contains("consequence"))
    else {
        return Vec::new();
    };

    let mut bullets = Vec::new();
    for line in section.body_markdown.lines() {
        let trimmed = line.trim();
        let item = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "));
        if let Some(text) = item {
            let cleaned = text.trim();
            if !cleaned.is_empty() {
                bullets.push(truncate_chars(cleaned, 120));
                if bullets.len() >= 4 {
                    break;
                }
            }
        }
    }
    bullets
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

fn estimate_tokens(bundle: &ContextBundle) -> usize {
    let serialized = serde_json::to_string(bundle).unwrap_or_default();
    serialized.chars().count().div_ceil(4)
}

fn compact_active_decision(item: &ActiveDecision) -> ActiveDecision {
    ActiveDecision {
        id: item.id.clone(),
        title: truncate_chars(&item.title, 80),
        status: "accepted".to_string(),
        archetype: item.archetype.clone(),
        path: item.path.clone(),
        matched_by: item.matched_by.iter().take(1).cloned().collect(),
        owners: Vec::new(),
        review_after: item.review_after.clone(),
        decision_summary: truncate_chars(&item.decision_summary, 72),
        key_consequences: Vec::new(),
    }
}

fn compact_notice(item: &DoNotFollowNotice) -> DoNotFollowNotice {
    DoNotFollowNotice {
        id: item.id.clone(),
        title: truncate_chars(&item.title, 60),
        status: item.status,
        superseded_by: item.superseded_by.clone(),
        path: item.path.clone(),
        notice: truncate_chars(&item.notice, 64),
    }
}

/// Packs `do_not_follow` guardrails first, then ranked `active_decisions`, within `token_budget`.
///
/// Tries full payloads first, falls back to compacted summaries before stopping, and
/// sets `truncated = true` whenever any field or item is trimmed to respect the budget.
fn pack_bundle(
    queried_paths: Vec<String>,
    diff_base: Option<String>,
    token_budget: usize,
    active_candidates: Vec<ActiveDecision>,
    do_not_follow_candidates: Vec<DoNotFollowNotice>,
) -> ContextBundle {
    let mut bundle = ContextBundle {
        queried_paths,
        diff_base,
        token_budget,
        token_estimate: TOKEN_PLACEHOLDER,
        truncated: false,
        active_decisions: Vec::new(),
        do_not_follow: Vec::new(),
    };

    // Trim long path echoes before dropping decision records or guardrails.
    while !bundle.queried_paths.is_empty() && estimate_tokens(&bundle) > token_budget {
        bundle.queried_paths.pop();
        bundle.truncated = true;
    }

    // Prioritize negative guardrails (Invariant I6) ahead of positive decisions under tight budgets.
    for notice in do_not_follow_candidates {
        bundle.do_not_follow.push(notice.clone());
        if estimate_tokens(&bundle) <= token_budget {
            continue;
        }
        bundle.do_not_follow.pop();
        let compacted = compact_notice(&notice);
        bundle.do_not_follow.push(compacted);
        if estimate_tokens(&bundle) <= token_budget {
            bundle.truncated = true;
            continue;
        }
        bundle.do_not_follow.pop();
        bundle.truncated = true;
        break;
    }

    for decision in active_candidates {
        bundle.active_decisions.push(decision.clone());
        if estimate_tokens(&bundle) <= token_budget {
            continue;
        }
        bundle.active_decisions.pop();
        let compacted = compact_active_decision(&decision);
        bundle.active_decisions.push(compacted);
        if estimate_tokens(&bundle) <= token_budget {
            bundle.truncated = true;
            continue;
        }
        bundle.active_decisions.pop();
        bundle.truncated = true;
        break;
    }

    bundle.token_estimate = estimate_tokens(&bundle);
    bundle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{
        deprecate_adr, init_repo, propose_adr, supersede_adr, transition_proposed, DraftInput,
    };
    use crate::models::FormatVersion;
    use proptest::prelude::*;
    use tempfile::TempDir;

    fn setup_sample_repo() -> (TempDir, ResolvedConfig) {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        init_repo(dir.path(), &cfg, FormatVersion::V2Frontmatter, false).expect("init");
        (dir, cfg)
    }

    #[test]
    fn resolves_scoped_decisions_chains_superseded_and_enforces_invariant_i6() {
        let (dir, cfg) = setup_sample_repo();

        propose_adr(
            dir.path(),
            &cfg,
            "Legacy Mutex Retry",
            &DraftInput {
                affects: vec!["src/payments/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("propose 1");
        transition_proposed(
            dir.path(),
            &cfg,
            Some("XXXX-legacy-mutex-retry"),
            AdrStatus::Accepted,
        )
        .expect("accept 1");

        propose_adr(
            dir.path(),
            &cfg,
            "Bad Global State",
            &DraftInput {
                affects: vec!["src/payments/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("propose 2");
        transition_proposed(
            dir.path(),
            &cfg,
            Some("XXXX-bad-global-state"),
            AdrStatus::Rejected,
        )
        .expect("reject 2");

        propose_adr(
            dir.path(),
            &cfg,
            "Idempotency Keys",
            &DraftInput {
                affects: vec!["src/orders/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("propose 3");
        supersede_adr(dir.path(), &cfg, "0001", "XXXX-idempotency-keys", true)
            .expect("supersede 1->3");

        propose_adr(
            dir.path(),
            &cfg,
            "Old Caching Rule",
            &DraftInput {
                affects: vec!["src/payments/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("propose 4");
        transition_proposed(
            dir.path(),
            &cfg,
            Some("XXXX-old-caching-rule"),
            AdrStatus::Accepted,
        )
        .expect("accept 4");
        deprecate_adr(dir.path(), &cfg, "0004", Some("replaced by platform cache"))
            .expect("deprecate 4");

        let bundle = resolve_context(
            dir.path(),
            &cfg,
            &ContextQuery {
                paths: vec!["src/payments/retry.rs".to_string()],
                diff_base: None,
                token_budget: 800,
            },
        )
        .expect("context");

        let active_ids: Vec<&str> = bundle
            .active_decisions
            .iter()
            .map(|d| d.id.as_str())
            .collect();
        let dnf_ids: Vec<&str> = bundle.do_not_follow.iter().map(|n| n.id.as_str()).collect();

        assert!(active_ids.contains(&"0003"), "successor should surface");
        assert!(!active_ids.contains(&"0001"));
        assert!(!active_ids.contains(&"0002"));
        assert!(!active_ids.contains(&"0004"));
        assert!(dnf_ids.contains(&"0001"));
        assert!(dnf_ids.contains(&"0002"));
        assert!(dnf_ids.contains(&"0004"));
        assert!(bundle.token_estimate <= bundle.token_budget);
    }

    #[test]
    fn enforces_min_token_budget_and_truncates_when_budget_is_tight() {
        let (dir, cfg) = setup_sample_repo();
        assert!(resolve_context(
            dir.path(),
            &cfg,
            &ContextQuery {
                token_budget: 99,
                ..ContextQuery::default()
            }
        )
        .is_err());

        for idx in 1..=6 {
            propose_adr(
                dir.path(),
                &cfg,
                &format!("Architecture Standard Number {idx}"),
                &DraftInput {
                    affects: vec!["src/**".to_string()],
                    ..DraftInput::default()
                },
                None,
            )
            .expect("propose");
            transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).expect("accept");
        }

        let bundle = resolve_context(
            dir.path(),
            &cfg,
            &ContextQuery {
                paths: vec!["src/lib.rs".to_string()],
                diff_base: None,
                token_budget: 120,
            },
        )
        .expect("tight context");

        assert!(bundle.truncated);
        assert!(bundle.token_estimate <= 120);
        assert!(bundle.active_decisions.len() < 6);
    }

    #[test]
    fn source_citations_and_search_work_offline() {
        let (dir, cfg) = setup_sample_repo();
        propose_adr(
            dir.path(),
            &cfg,
            "Deterministic Ledger Math",
            &DraftInput::default(),
            None,
        )
        .expect("propose");
        transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).expect("accept");

        fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        fs::write(
            dir.path().join("src/ledger.rs"),
            "// Per ADR-0001 keep cents integer\npub fn sum() -> i64 { 0 }\n",
        )
        .expect("write");

        let bundle = resolve_context(
            dir.path(),
            &cfg,
            &ContextQuery {
                paths: vec!["src/ledger.rs".to_string()],
                diff_base: None,
                token_budget: 600,
            },
        )
        .expect("cited context");

        assert_eq!(bundle.active_decisions.len(), 1);
        assert!(bundle.active_decisions[0]
            .matched_by
            .contains(&"cited:src/ledger.rs".to_string()));

        let hits =
            search_adrs(dir.path(), &cfg, "Ledger", Some(AdrStatus::Accepted)).expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "0001");
    }

    proptest! {
        #[test]
        fn invariant_i6_and_budget_hold_for_arbitrary_status_mix(
            budget in 100usize..1200usize,
            statuses in proptest::collection::vec(0usize..5usize, 1..8),
        ) {
            let dir = TempDir::new().expect("tempdir");
            let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
            let records_dir = dir.path().join(&cfg.records_dir);
            fs::create_dir_all(&records_dir).expect("mkdir");

            let mut forbidden_ids = BTreeSet::new();
            for (idx, code) in statuses.into_iter().enumerate() {
                let num = format!("{:04}", idx + 1);
                let (status_str, extra) = match code {
                    0 => ("accepted", String::new()),
                    1 => {
                        forbidden_ids.insert(num.clone());
                        ("rejected", String::new())
                    }
                    2 => {
                        forbidden_ids.insert(num.clone());
                        ("deprecated", "deprecation_reason: legacy\n".to_string())
                    }
                    3 => {
                        forbidden_ids.insert(num.clone());
                        ("superseded", "superseded_by: \"0001\"\n".to_string())
                    }
                    _ => {
                        forbidden_ids.insert(num.clone());
                        ("proposed", String::new())
                    }
                };
                let body = format!(
                    "---\nstatus: {status_str}\ndate: 2026-12-01\narchetype: m2\n{extra}affects:\n  - \"src/**\"\n---\n\n# Decision {num}\n\n## Decision\n\nPick option {num}.\n"
                );
                fs::write(records_dir.join(format!("{num}-decision-{num}.md")), body).expect("write");
            }

            let bundle = resolve_context(
                dir.path(),
                &cfg,
                &ContextQuery {
                    paths: vec!["src/service.rs".to_string()],
                    diff_base: None,
                    token_budget: budget,
                },
            ).expect("resolve");

            prop_assert!(bundle.token_estimate <= budget);
            for dec in &bundle.active_decisions {
                prop_assert_eq!(&dec.status, "accepted");
                prop_assert!(!forbidden_ids.contains(&dec.id));
            }
        }
    }
}
