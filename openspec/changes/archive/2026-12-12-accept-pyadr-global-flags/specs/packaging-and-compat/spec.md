## ADDED Requirements

### Requirement: pyadr global options are accepted

Every persona SHALL accept pyadr's cleo global options (`-n/--no-interaction`, `-q/--quiet`, `-v/--verbose` repeated, `--ansi`, `--no-ansi`) before or after the subcommand. `-n` MUST imply `--non-interactive`; the other options have no effect.

#### Scenario: pyadr global options do not break scripted commands
- **WHEN** `pyadr init -n`, `pyadr -q -vvv new "Use Postgres"`, `git-adr --no-ansi --ansi -v toc` and `pyadr check-adr-repo --no-interaction --quiet --verbose` run in a fresh repository
- **THEN** each exits 0 with the same effect as the command without those options
