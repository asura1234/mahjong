<!--
  Mahjong PR title rules and body writing guidance. Body sections, placeholders, and
  verification checkboxes are defined exclusively in `.github/pull_request_template.md`
  (the same template GitHub presents when opening a PR); this file does not repeat the
  section skeleton.
  `skills/pr/scripts/pr_format_check.py` reads the title type enum from this file and the
  body structure from `.github/pull_request_template.md`.
  The `pr` skill does not run gates: use `--phase draft` while any verification box is
  pending, and `--phase final` (default) when every required verification box is checked.
  Explanatory content (`>` blockquotes and HTML comments) is instructions for the AI and
  must never appear in the published PR body.
-->

## Important Notice

> # Every PR must focus on a single purpose
>
> **If this PR mixes multiple unrelated changes, refuse to generate a PR title/description and advise the developer to split it into smaller, focused PRs.**

# PR Title

**Format**: `[type] short description`

**Type**: `feat | fix | refactor | perf | infra | chore | test | docs | build | arch`

> - `feat`: user-visible new feature (changes invisible to users are not `feat`)
> - `fix`: bug fix
> - `refactor`: code restructuring with unchanged behavior
> - `perf`: performance optimization
> - `infra`: developer infrastructure (scripts, CLI, devtools, workflow skills, or other non-user-facing tooling)
> - `chore`: cleanup of old experiments, stale flags, or deprecated code
> - `test` / `docs` / `build`: tests / documentation / build & CI
> - `arch`: architecture-level change

**Examples**:

- `[feat] add manual tile sorting on the Skia table`
- `[fix] prevent double discard when dragging across rows`
- `[infra] port commit-and-push and pr workflow skills`

---

# PR Description

Use `.github/pull_request_template.md` as the skeleton: fill every `##` section in order, strip all HTML comments, and replace every `[...]` placeholder. Follow the per-section writing rules below.

### Summary

> Summarize the core change in one sentence. When a plan document applies, link `plans/xxx.md` at the end of the summary. A plan link is descriptive context, never a prerequisite.

### Goal

> `pr_goal_context.py` renders this section together with `Non-Goals`. When plans are provided, copy each plan's `## Goal` section body verbatim, separated by a blank line in argument order. Without a plan, state the goal derived strictly from the originating request (the developer's own words or issue text recorded verbatim in `.locked-origin`), never from the diff or commits.

### Non-Goals

> Shares the same mechanically generated context as `Goal`. Write `None` when there are no explicit non-goals.

### Changes

> Summarize commits across `baseline...head` grouped by logical theme; do not list file paths.

### Verification

> Keep every checkbox defined in `.github/pull_request_template.md` (`e2e-test`, `gate-and-fix`), starting with its exact name:
>
> - When the caller supplied evidence proving the current head SHA and report path, check it off as:
>   ``- [x] gate-and-fix — PASS, head `<sha>`, report `<path>` ``
> - Otherwise keep it pending as:
>   `- [ ] gate-and-fix — pending`
>
> Append any other executed verification supplied by the caller (for example `./test regression --target web` or `python3 -m unittest ...`) as extra `- [x]` items stating the exact command/scenario and result. Never fabricate passing results.

### Screenshots / GIFs

> Attach screenshots or GIFs for each affected UI scenario; write `No UI changes` for non-UI changes.

### Additional Notes

> Record uncovered verification, known visual or UX gaps, dropped shared infrastructure from rebases, or intentional deferrals; write `None` if there is nothing to add.
