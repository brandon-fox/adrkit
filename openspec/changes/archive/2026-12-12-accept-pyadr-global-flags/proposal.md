## Why

`pyadr init -n` exits 2 under the `pyadr` shim (`error: unexpected argument '-n' found`). pyadr 0.19.0
is built on cleo, which accepts `-n/--no-interaction`, `-q/--quiet`, `-v/-vv/-vvv/--verbose`,
`--ansi` and `--no-ansi` on every command. Scripts and CI jobs written for pyadr break on the
drop-in (issue #62). Found by running pyadr 0.19.0 and the shim side by side.

## What Changes

- The CLI accepts cleo's global flags before or after the subcommand, for every persona.
- `-n/--no-interaction` is an alias of `--non-interactive`. The others are accepted and have no
  effect: adrkeep has no colour output or verbosity levels, and `--quiet` is not implemented.
- The flags are hidden from `--help` so the adrkeep surface does not grow.

## Impact

- Affected spec: `packaging-and-compat`.
- CLI only; no schema, core or wheel change.
