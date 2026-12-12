## 1. SDD
- [ ] 1.1 Validate delta; add `ADR012`/`ADR013` to rule enums in `schemas/` and `capabilities --json`.
- [ ] 1.2 Depends on `configurable-adr-template` and `axiomatic-init` (frontmatter `decides`/`template`).

## 2. BDD
- [ ] 2.1 `tests/features/audit_template.feature`: config drift, two live template ADRs, unknown template, empty section, legacy repo stays green, first template ADR enables enforcement, template-in-force by ID incl. superseded, out-of-order accept.

## 3. TDD
- [ ] 3.1 Proptest: any supersede chain yields exactly one live template ADR or a finding.
- [ ] 3.2 Implement in `audit/rules.rs`; extend `forbid_placeholders` from archetype text.
- [ ] 3.3 Dogfood: adrkeep's own `docs/adr` must pass (it has no template ADR, so ADR012 is silent; decide whether to add one to dogfood enforcement).
- [ ] 3.4 Gates: fmt, clippy, cargo test, pytest bdd, `audit --pre-merge`, `openspec validate --all --strict`.
