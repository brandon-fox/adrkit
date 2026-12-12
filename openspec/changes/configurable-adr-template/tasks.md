## 1. SDD
- [ ] 1.1 Validate this delta (`openspec validate --all --strict`); update `schemas/` for the `active` marker in `templates list`.
- [ ] 1.2 VERIFY by test: fetch MADR 2.1.2 / 3.0.0 / 4.0.0 templates from `raw.githubusercontent.com/adr/madr/<tag>/template/` and pin their headings in a fixture (3.0.0 has no minimal file; confirm 2.1.2 has none either).
- [ ] 1.3 ADR via `adrkeep propose`: amend ADR-0008 to re-admit four MADR archetypes (blocks on #121 amend relation, or supersede).

## 2. BDD
- [ ] 2.1 `tests/features/templates.feature`: one scenario per archetype (render, fill, audit clean), unknown template, init flag, migrate MADR 2.1.2.

## 3. TDD
- [ ] 3.1 Golden test: `legacy-madr2` output equals pyadr 0.19 `madr-template.md` (reuse #65 fixtures).
- [ ] 3.2 Add archetypes to `templates/builtins.rs`; `--template` to `init`; `active` to `templates list`; migrate target.
- [ ] 3.3 fmt, clippy, cargo test, pytest bdd, `audit --pre-merge`, `openspec validate --all --strict`.
