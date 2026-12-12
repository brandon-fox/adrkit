## MODIFIED Requirements

### Requirement: Format-preserving atomic writes

Lifecycle mutations MUST preserve Format v1 bullet layout or Format v2 Markdown body (`I4`), convert v1 to v2 only via `adrkeep migrate`, and stage writes via a same-directory `NamedTempFile` persisted atomically. The Format v1 header region ends at the first section heading the Markdown reader recognises (ATX or Setext, never inside a code fence).

#### Scenario: Format v1 status update leaves prose untouched
- **WHEN** a Format v1 record transitions from `proposed` to `accepted`
- **THEN** only `* Status:` and `* Date:` update in-place while all body sections remain byte-identical

#### Scenario: Setext section heading bounds the v1 header
- **WHEN** a Format v1 record whose `Context` section uses a `-------` underline and contains `* Status: example in body` is accepted
- **THEN** the body line `* Status: example in body` is unchanged
