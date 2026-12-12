<!-- AGENTS.md owns the shared rules. Add only Gemini CLI quirks below the import. -->
@./AGENTS.md

## Gemini CLI notes

- Gemini CLI discovers the skills in `.agents/skills/` on its own. Where AGENTS.md writes `/openspec-propose` and similar, activate that skill (`/skills list` shows them).
- On Windows, shell commands run in PowerShell, which rejects the inline `VAR=1 command` form. Set the variables first: `$env:OPENSPEC_TELEMETRY='0'; $env:DO_NOT_TRACK='1'; openspec validate --all --strict`.
