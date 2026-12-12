//! Embedded Draft 2020-12 JSON Schema registry (`schemas/*.schema.json`).
//!
//! Embedding schemas at compile time via `include_str!` guarantees that
//! `adr schema <name>` works completely offline (`ADR-0003`) regardless of
//! where the static binary or wheel script is installed.

use serde_json::Value;

/// Supported JSON Schema targets embedded into the `adrkeep` binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaKind {
    /// Format v2 YAML frontmatter metadata schema (`adr-frontmatter.schema.json`).
    Frontmatter,
    /// Universal `--json` CLI output envelope (`cli-envelope.schema.json`).
    Envelope,
    /// Scoped M4 agent context payload (`context-bundle.schema.json`).
    Context,
    /// `adr capabilities --json` payload (`capabilities.schema.json`).
    Capabilities,
    /// Parsed `AdrRecord` inspection/list payload (`adr-record.schema.json`).
    Record,
    /// Mutating lifecycle command report (`lifecycle-result.schema.json`).
    Lifecycle,
    /// Repository governance audit payload (`audit-report.schema.json`).
    Audit,
    Release,
}

impl SchemaKind {
    /// Resolves a CLI target name (short name or filename stem) to a [`SchemaKind`].
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "frontmatter" | "adr-frontmatter" => Some(Self::Frontmatter),
            "envelope" | "cli-envelope" => Some(Self::Envelope),
            "context" | "context-bundle" => Some(Self::Context),
            "capabilities" => Some(Self::Capabilities),
            "record" | "adr-record" => Some(Self::Record),
            "lifecycle" | "lifecycle-result" => Some(Self::Lifecycle),
            "audit" | "audit-report" => Some(Self::Audit),
            "release" | "release-report" => Some(Self::Release),
            _ => None,
        }
    }

    /// Returns the raw embedded Draft 2020-12 JSON Schema string.
    pub fn raw_json(self) -> &'static str {
        match self {
            Self::Frontmatter => include_str!("../../../schemas/adr-frontmatter.schema.json"),
            Self::Envelope => include_str!("../../../schemas/cli-envelope.schema.json"),
            Self::Context => include_str!("../../../schemas/context-bundle.schema.json"),
            Self::Capabilities => include_str!("../../../schemas/capabilities.schema.json"),
            Self::Record => include_str!("../../../schemas/adr-record.schema.json"),
            Self::Lifecycle => include_str!("../../../schemas/lifecycle-result.schema.json"),
            Self::Audit => include_str!("../../../schemas/audit-report.schema.json"),
            Self::Release => include_str!("../../../schemas/release-report.schema.json"),
        }
    }

    /// Parses the embedded schema into a [`serde_json::Value`] for `--json` envelope wrapping.
    pub fn to_value(self) -> Result<Value, serde_json::Error> {
        serde_json::from_str(self.raw_json())
    }
}

#[cfg(test)]
mod tests {
    use super::SchemaKind;

    #[test]
    fn all_embedded_schemas_parse_as_valid_draft_2020_12() {
        for kind in [
            SchemaKind::Frontmatter,
            SchemaKind::Envelope,
            SchemaKind::Context,
            SchemaKind::Capabilities,
            SchemaKind::Record,
            SchemaKind::Lifecycle,
            SchemaKind::Audit,
            SchemaKind::Release,
        ] {
            let parsed = kind.to_value().expect("schema JSON parses cleanly");
            assert_eq!(
                parsed["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            );
            assert!(parsed["title"].is_string());
        }
    }
}
