# Commit Message Template

When the target repository's `commit_style` is `conventional` (as configured in `.mahjong/repo.toml`), every commit message must follow Conventional Commits and pass `scripts/conventional_commits.py`.

## Format

```text
<type>(<optional-scope>): <short imperative description>

<Optional 2-3 sentence body explaining motivation, context, or issue references.>

<Optional Co-Authored-By trailer per your agent's convention>
```

## Subject Rules

- **Shape**: `<type>(<optional-scope>): <short description>` (or `<type>!: ...` for breaking changes).
- **Allowed types**:
  - `feat`: user-visible new feature
  - `fix`: bug fix
  - `perf`: performance improvement
  - `refactor`: behavior-preserving code restructuring
  - `infra`: developer tooling, workflow skills, scripts, or repo automation
  - `docs`: documentation-only change
  - `test`: adding or updating tests
  - `ci`: CI/CD workflow or runner configuration
  - `build`: build system or dependency changes
  - `chore`: cleanup, maintenance, or housekeeping
  - `release`: release packaging or version bumps
- Write the subject in concise, imperative English (e.g., `add`, `fix`, `port`, `update`), with no trailing period.
- Each commit must do **exactly one thing**; never bundle unrelated docs, tooling, tests, or behavior in one commit.

## Body Rules

- Leave one blank line between the subject and the body.
- Keep the body brief (2–3 sentences) and focus on *why* the change is needed rather than repeating file diffs.
- Omit the body when the subject alone is completely self-explanatory.

## Examples

```text
infra(skills): add cross-provider skill installer

Port the standalone skill installer and ./run wrapper so skills in skills/
can be installed cleanly across Claude, Codex, Cursor, Grok, Kimi, and AGY
without shadowing user-managed skills.
```

```text
fix(engine): reject duplicate kong declaration in same turn
```

```text
docs(methodology): clarify pre-merge feature QA handoff
```
