//! Declarative `schema.yaml` contract types enforced on ADR archetypes (`ADR004`/`ADR005`).

use serde::{Deserialize, Serialize};

/// Expected YAML frontmatter field value type declared in `schema.yaml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    /// Scalar string value.
    #[default]
    String,
    /// Strict `YYYY-MM-DD` ISO-8601 calendar date.
    Date,
    /// Non-empty list of strings.
    ListStr,
    /// List of valid `globset` file-path glob patterns.
    ListGlob,
}

fn default_true() -> bool {
    true
}

/// Default placeholder tokens flagged outside fenced code blocks by `ADR005`.
pub fn default_forbidden_placeholders() -> Vec<String> {
    vec![
        "TBD".to_string(),
        "TODO".to_string(),
        "YYYY-MM-DD".to_string(),
        "[short title".to_string(),
        "[Describe".to_string(),
        "[option 1]".to_string(),
    ]
}

/// Requirement for a single frontmatter field in an archetype's `schema.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontmatterFieldConstraint {
    pub key: String,
    #[serde(default)]
    pub field_type: FieldType,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub min_items: Option<usize>,
}

/// Requirement for a Markdown `##` heading (plus accepted heading aliases).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionConstraint {
    pub heading: String,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// Full declarative governance schema paired with an archetype `template.md.j2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeSchema {
    #[serde(default)]
    pub description: Option<String>,
    /// Maximum allowed days between `date` and `review_after` (`Invariant I5`).
    #[serde(default)]
    pub max_ttl_days: Option<u32>,
    #[serde(default = "default_forbidden_placeholders")]
    pub forbid_placeholders: Vec<String>,
    #[serde(default)]
    pub required_frontmatter: Vec<FrontmatterFieldConstraint>,
    #[serde(default)]
    pub required_sections: Vec<SectionConstraint>,
}

impl Default for ArchetypeSchema {
    fn default() -> Self {
        Self {
            description: None,
            max_ttl_days: None,
            forbid_placeholders: default_forbidden_placeholders(),
            required_frontmatter: Vec::new(),
            required_sections: Vec::new(),
        }
    }
}
