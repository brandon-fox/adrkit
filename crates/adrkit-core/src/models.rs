use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdrStatus {
    Proposed,
    Accepted,
    Rejected,
    Deprecated,
    Superseded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatVersion {
    V1Madr2,
    V2Frontmatter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IdStrategy {
    #[default]
    DraftXxxx,
    Sequential,
}

impl IdStrategy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "draft-xxxx" | "draft_xxxx" => Some(Self::DraftXxxx),
            "sequential" => Some(Self::Sequential),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    Env,
    Toml,
    Pyproject,
    LegacyIni,
    Default,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvocationPersona {
    #[serde(rename = "adr")]
    Adr,
    #[serde(rename = "pyadr")]
    Pyadr,
    #[serde(rename = "git-adr")]
    GitAdr,
}

impl InvocationPersona {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adr => "adr",
            Self::Pyadr => "pyadr",
            Self::GitAdr => "git-adr",
        }
    }

    pub fn from_name(name: &str) -> Self {
        let lower = name.trim().to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        match stem {
            "pyadr" => Self::Pyadr,
            "git-adr" => Self::GitAdr,
            _ => Self::Adr,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdrFrontmatter {
    pub status: AdrStatus,
    pub date: String,
    #[serde(default = "default_archetype_name")]
    pub archetype: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deciders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relates_to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecation_reason: Option<String>,
}

fn default_archetype_name() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdrSection {
    pub heading_level: u8,
    pub heading_text: String,
    pub line_start: usize,
    pub line_end: usize,
    pub body_markdown: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkRelation {
    Supersedes,
    SupersededBy,
    RelatesTo,
    Amends,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdrLink {
    pub target_numeric_id: String,
    pub relation_type: LinkRelation,
    pub is_reciprocal: bool,
    pub line_number: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdrRecord {
    pub adr_uid: String,
    pub numeric_id: Option<String>,
    pub is_draft_xxxx: bool,
    pub slug: String,
    pub file_path: String,
    pub format_version: FormatVersion,
    pub title: String,
    pub frontmatter: AdrFrontmatter,
    pub sections: Vec<AdrSection>,
    pub links: Vec<AdrLink>,
    pub content_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: AuditSeverity,
    pub file_path: Option<String>,
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    pub message: String,
    pub remediation_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliEnvelope<T> {
    pub schema_version: String,
    pub ok: bool,
    pub command: String,
    pub exit_code: i32,
    pub data: Option<T>,
    pub diagnostics: Vec<Diagnostic>,
}

impl<T> CliEnvelope<T> {
    pub fn success(command: impl Into<String>, data: T) -> Self {
        Self {
            schema_version: "1.0".to_string(),
            ok: true,
            command: command.into(),
            exit_code: 0,
            data: Some(data),
            diagnostics: Vec::new(),
        }
    }

    pub fn failure(
        command: impl Into<String>,
        exit_code: i32,
        diagnostics: Vec<Diagnostic>,
    ) -> Self {
        Self {
            schema_version: "1.0".to_string(),
            ok: false,
            command: command.into(),
            exit_code,
            data: None,
            diagnostics,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveDecision {
    pub id: String,
    pub title: String,
    pub status: String,
    pub archetype: String,
    pub path: String,
    pub matched_by: Vec<String>,
    pub owners: Vec<String>,
    pub review_after: Option<String>,
    pub decision_summary: String,
    pub key_consequences: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoNotFollowNotice {
    pub id: String,
    pub title: String,
    pub status: AdrStatus,
    pub superseded_by: Option<String>,
    pub path: String,
    pub notice: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextBundle {
    pub queried_paths: Vec<String>,
    pub diff_base: Option<String>,
    pub token_budget: usize,
    pub token_estimate: usize,
    pub truncated: bool,
    pub active_decisions: Vec<ActiveDecision>,
    pub do_not_follow: Vec<DoNotFollowNotice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    Ready,
    Planned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDescriptor {
    pub name: String,
    pub status: CommandStatus,
    pub milestone: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleCatalogEntry {
    pub rule_id: String,
    pub name: String,
    pub default_severity: AuditSeverity,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedConfigSummary {
    pub repo_root: String,
    pub records_dir: String,
    pub config_source: ConfigSource,
    pub id_strategy: IdStrategy,
    pub default_archetype: String,
    pub template_pack_dir: Option<String>,
    pub strict_after_id: Option<u32>,
    pub strict_after_date: Option<String>,
    pub max_proposed_age_days: u32,
    pub scan_code_refs: bool,
    pub base_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilitiesReport {
    pub binary_name: String,
    pub invoked_as: InvocationPersona,
    pub version: String,
    pub non_interactive: bool,
    pub supported_personas: Vec<InvocationPersona>,
    pub supported_formats: Vec<String>,
    pub commands: Vec<CommandDescriptor>,
    pub audit_rules: Vec<RuleCatalogEntry>,
    pub resolved_config: ResolvedConfigSummary,
}

pub fn builtin_command_catalog() -> Vec<CommandDescriptor> {
    vec![
        CommandDescriptor {
            name: "capabilities".to_string(),
            status: CommandStatus::Ready,
            milestone: "M0".to_string(),
            summary: "Emit self-describing CLI capabilities, rules, and resolved repository config"
                .to_string(),
        },
        CommandDescriptor {
            name: "schema".to_string(),
            status: CommandStatus::Ready,
            milestone: "M0".to_string(),
            summary: "Serve embedded Draft 2020-12 JSON Schemas offline".to_string(),
        },
        CommandDescriptor {
            name: "config".to_string(),
            status: CommandStatus::Ready,
            milestone: "M0".to_string(),
            summary: "Inspect resolved repository configuration and source tier".to_string(),
        },
        CommandDescriptor {
            name: "mcp".to_string(),
            status: CommandStatus::Ready,
            milestone: "M0".to_string(),
            summary: "Run zero-extra-dependency JSON-RPC 2.0 MCP server over stdio".to_string(),
        },
        CommandDescriptor {
            name: "init".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Initialize ADR repository directory, templates, and optional agent skills"
                .to_string(),
        },
        CommandDescriptor {
            name: "propose".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Create a new ADR draft (XXXX-slug.md or sequential NNNN-slug.md)".to_string(),
        },
        CommandDescriptor {
            name: "accept".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Accept a proposed ADR and assign its sequential numeric ID".to_string(),
        },
        CommandDescriptor {
            name: "reject".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Reject a proposed ADR and assign its sequential numeric ID".to_string(),
        },
        CommandDescriptor {
            name: "deprecate".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Mark an accepted ADR as deprecated with date and reason".to_string(),
        },
        CommandDescriptor {
            name: "supersede".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Atomically supersede an accepted ADR with bidirectional DAG validation"
                .to_string(),
        },
        CommandDescriptor {
            name: "index".to_string(),
            status: CommandStatus::Planned,
            milestone: "M2".to_string(),
            summary: "Regenerate index.md across all statuses with optional Mermaid lineage"
                .to_string(),
        },
        CommandDescriptor {
            name: "audit".to_string(),
            status: CommandStatus::Planned,
            milestone: "M3".to_string(),
            summary: "Run ADR001-ADR011 governance and schema audits (text/json/sarif/github)"
                .to_string(),
        },
        CommandDescriptor {
            name: "context".to_string(),
            status: CommandStatus::Planned,
            milestone: "M4".to_string(),
            summary:
                "Return token-budgeted active ADRs and do_not_follow guardrails for paths/diff"
                    .to_string(),
        },
    ]
}

pub fn builtin_rule_catalog() -> Vec<RuleCatalogEntry> {
    vec![
        RuleCatalogEntry {
            rule_id: "ADR001".to_string(),
            name: "Duplicate ID".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Two or more numbered ADRs share the same 4-digit ID prefix.".to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR002".to_string(),
            name: "Filename / Slug Drift".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Filename prefix disagrees with status or slug mismatches # Title."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR003".to_string(),
            name: "Missing Core Metadata".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Record lacks parseable title, valid status, or ISO-8601 date."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR004".to_string(),
            name: "Archetype Schema Violation".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Frontmatter field, TTL bound, or Markdown heading violates archetype schema.yaml."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR005".to_string(),
            name: "Unfilled Boilerplate".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Record still contains template placeholders such as TBD, TODO, or YYYY-MM-DD."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR006".to_string(),
            name: "Proposed ADR on Protected Branch".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Blocks merging proposed or XXXX- draft ADRs under --pre-merge."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR007".to_string(),
            name: "Stale Proposal".to_string(),
            default_severity: AuditSeverity::Warning,
            description: "Proposed ADR exceeds configured max_proposed_age_days.".to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR008".to_string(),
            name: "Expired Decision or Waiver".to_string(),
            default_severity: AuditSeverity::Warning,
            description: "Accepted record has review_after earlier than current date.".to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR009".to_string(),
            name: "Broken or Cyclic Supersession Link".to_string(),
            default_severity: AuditSeverity::Error,
            description: "Supersession link target is missing, asymmetric, non-accepted, or cyclic."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR010".to_string(),
            name: "Dead affects Path Glob".to_string(),
            default_severity: AuditSeverity::Warning,
            description: "Glob pattern in frontmatter affects matches zero repository files."
                .to_string(),
        },
        RuleCatalogEntry {
            rule_id: "ADR011".to_string(),
            name: "Stale In-Code Reference".to_string(),
            default_severity: AuditSeverity::Warning,
            description: "Source comment citing ADR-NNNN points to rejected, deprecated, superseded, or missing ADR."
                .to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_envelope_serializes_with_expected_schema_keys() {
        let env = CliEnvelope::success("capabilities", serde_json::json!({"ready": true}));
        let val = serde_json::to_value(&env).expect("envelope serializes");
        assert_eq!(val["schema_version"], "1.0");
        assert_eq!(val["ok"], true);
        assert_eq!(val["command"], "capabilities");
        assert_eq!(val["exit_code"], 0);
        assert!(val["diagnostics"].is_array());
    }

    #[test]
    fn invocation_persona_handles_windows_suffix_and_aliases() {
        assert_eq!(InvocationPersona::from_name("adr"), InvocationPersona::Adr);
        assert_eq!(
            InvocationPersona::from_name("pyadr.exe"),
            InvocationPersona::Pyadr
        );
        assert_eq!(
            InvocationPersona::from_name("git-adr"),
            InvocationPersona::GitAdr
        );
    }

    #[test]
    fn rule_catalog_contains_all_eleven_rules() {
        let rules = builtin_rule_catalog();
        assert_eq!(rules.len(), 11);
        assert_eq!(rules.first().expect("first rule").rule_id, "ADR001");
        assert_eq!(rules.last().expect("last rule").rule_id, "ADR011");
    }
}
