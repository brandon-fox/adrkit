use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    #[default]
    String,
    Date,
    ListStr,
    ListGlob,
}

fn default_true() -> bool {
    true
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionConstraint {
    pub heading: String,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeSchema {
    #[serde(default)]
    pub description: Option<String>,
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
