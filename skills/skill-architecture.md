# Workflow Skills Architecture and Cross-Provider Setup

This document defines the layered structure, single sources of truth, and cross-provider installation model for workflow skills in the Mahjong repository.

## Core principles

A workflow skill separates four kinds of responsibility:

| Layer      | Medium                     | Owns                                                                                              | Does not own                                              |
| ---------- | -------------------------- | ------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Execution  | `SKILL.md`                 | executable pseudocode, command order, branches, loops, STOP conditions, when to read other SOTs   | long rationale, complete format templates, manual parsing |
| Principles | `guide.md` or shared guide | judgment principles, boundaries, priorities, risks, and exceptions                                | field order, fixed headings, mechanical validation        |
| Mechanics  | Python scripts             | parsing, normalization, validation, state computation, fail-closed gates, deterministic rendering | semantic judgment and architecture trade-offs             |
| Format     | `*-template.md` / `*-format.md` | strict structure, fields, enums, order, and empty-value conventions                          | workflow order, judgment principles, script internals     |

Each rule belongs to one authoritative layer. Other layers reference it instead of duplicating it.

## Cross-provider skill installation

The canonical skill sources live in `skills/`. The repository intentionally has no `.claude/skills` or `.agents/skills` directory so repo-local registries never shadow or duplicate user-installed skills.

Use `./run` to install, inspect, or remove this repository's skills across all supported model providers:

```sh
./run install-skills --yes
./run skills-status
./run remove-skills --yes
```

`./run install-skills` copies each skill in `skills/` (plus shared runtime helpers in `skills/_mahjong/`) into each provider's user skill directory as `<directory>/<name>/SKILL.md`:

- Claude: `~/.claude/skills`
- Codex: `~/.agents/skills`
- Cursor: `~/.cursor/skills`
- Grok: `~/.grok/skills`
- Kimi Code: `~/.kimi-code/skills`
- Antigravity (AGY): `~/.gemini/config/skills`

Ownership and SHA-256 digests are recorded in `~/.config/mahjong-skills/manifest.json`:

- Upgrades replace matching owned copies.
- Any pre-existing unowned skill directory is left untouched and never claimed, even if its bytes match.
- Symlinked provider directories or skill roots are skipped safely without writing through them.
- `./run remove-skills` deletes only skill directories recorded in the manifest whose on-disk contents still match the recorded digest, and prunes only directories created by the installer.

## Rebase and review workflows

- `rebase-origin-main` resolves the remote default or an explicit base, triages conflicts, checks submodule state and pushes the feature branch with `--force-with-lease`.
- `review-pr` checks committed changes against the locked goal and records findings by reviewer and round.
- `address-review-comments` verifies findings from structured reviews, GitHub or free-form comments, records decisions by root cause and applies authorized fixes.

For chunked review, pass the same `--scope` file list or JSON manifest to both review skills. It selects whole committed files and limits where reviewers may write tests. Changing either set starts a separate review history.

## Directory layout

```text
.github/
└── pull_request_template.md          # Canonical GitHub PR body template
.mahjong/
└── repo.toml                         # Repository workflow policy (e.g., commit_style)
scripts/
└── conventional_commits.py           # Canonical conventional commit validator
skills/
├── skill-architecture.md             # This document
├── _mahjong/                         # Shared runtime support installed alongside skills
│   ├── cli_extensions/
│   │   ├── pr_format_check.py
│   │   ├── pr_goal_context.py
│   │   ├── pr_host.py
│   │   ├── pr_host_common.py
│   │   ├── review_artifact*.py       # Parse, validate and render review.md
│   │   ├── review_round_common.py    # Isolate reviewers and locate prior triage
│   │   ├── review_scope.py           # Normalize and hash files and test permissions
│   │   └── tests/
│   ├── docs/                         # Template symlinks resolve on install
│   │   ├── guides/                   # Review and response guidance, artifact formats
│   │   ├── mahjong-communication-guide.md
│   │   ├── commit-message-template.md
│   │   ├── pr-template.md
│   │   └── pull-request-template.md
│   ├── orchestration/
│   │   └── parallel-writes.md        # Coordinate file ownership across tasks
│   └── scripts/
│       ├── conventional_commits.py   # Symlink to scripts/conventional_commits.py
│       ├── repository_context.py
│       └── submodule_state.py
├── commit-and-push/
│   ├── SKILL.md
│   └── references/
│       └── commit-message-template.md
├── pr/
│   ├── SKILL.md
│   ├── references/
│   │   └── pr-template.md
│   └── scripts/
│       ├── pr_format_check.py
│       ├── pr_goal_context.py
│       └── tests/
│           └── pr_format_check_test.py
├── rebase-origin-main/
│   ├── SKILL.md
│   └── scripts/                      # Base resolution and shared Git helpers
├── review-pr/
│   ├── SKILL.md
│   ├── guide.md
│   └── scripts/                      # Full and incremental review rounds
├── address-review-comments/
│   ├── SKILL.md
│   ├── guide.md
│   ├── references/
│   └── scripts/                      # Input preparation, GitHub reviews and provenance
├── split-pr/
│   ├── SKILL.md
│   ├── guide.md
│   ├── references/
│   │   └── split-plan-format.md
│   └── scripts/
│       ├── split_plan.py
│       ├── split_plan_git.py
│       ├── split_plan_model.py
│       ├── split_plan_stack.py
│       └── tests/
├── worktree-new/
│   ├── SKILL.md
│   ├── guide.md
│   ├── references/
│   │   └── repo-profile-format.md
│   └── scripts/
│       ├── repo_inference.py
│       ├── repo_profile.py
│       ├── repo_support.py
│       ├── worktree_new.py
│       └── tests/
└── worktree-close/
    ├── SKILL.md
    ├── guide.md
    └── scripts/
        ├── worktree_remove.py
        └── tests/
tools/
├── install_skills.py
└── tests/
    └── install_skills_test.py
run                                   # Cross-provider skill installer entrypoint
```

## Portability rule

Every installed skill resolves its helper scripts and templates relative to `SKILL_DIR` (the directory containing the loaded `SKILL.md`), while always targeting the caller's current working repository (`git rev-parse --show-toplevel`). Never hardcode repository-relative script paths inside `SKILL.md`.
