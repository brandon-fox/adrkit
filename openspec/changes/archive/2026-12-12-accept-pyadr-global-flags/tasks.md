## 1. Spec

- [x] 1.1 Add the pyadr global options requirement to `packaging-and-compat`

## 2. Test first

- [x] 2.1 `tests/features/pyadr_compat.feature` scenarios fail with exit 2 on `-n`, `-q`, `-v`, `--no-ansi`

## 3. Fix

- [x] 3.1 Accept the flags as hidden global arguments in `crates/adrkeep-cli/src/main.rs`
