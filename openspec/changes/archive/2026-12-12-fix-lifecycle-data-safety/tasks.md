## 1. Spec

- [x] 1.1 Delta requirements and scenarios for `lifecycle-graph` and `dual-parser`

## 2. Test first

- [x] 2.1 Unit tests fail on `main`: `targeted_sync_refuses_to_overwrite_unselected_adr`, `v1_patch_leaves_body_under_setext_heading_untouched`, `v1_patch_ignores_heading_lookalike_inside_fence`, `accept_xxxx_resolves_the_lone_draft`, `accept_xxxx_with_two_drafts_is_ambiguous`
- [x] 2.2 Gherkin regression scenarios in `tests/features/pyadr_compat.feature`

## 3. Fix

- [x] 3.1 `sync_filenames_for` destination guard
- [x] 3.2 `patch_v1` header end from `parse_markdown_body`
- [x] 3.3 `XXXX` placeholder in `transition_proposed`
