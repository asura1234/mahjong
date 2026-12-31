# Review Artifact Format

This document is the shared format source of truth for `review.md`, covering the plan review and PR code review modes. Final artifacts must be agent-anonymous; findings state only verifiable facts and carry no severity or disposition label.

## Shared output discipline

- The chat response equals `review.md` with the file-only bookkeeping removed; do not add greetings, an overall assessment, or a follow-up question before or after it.
- After writing `review.md`, both modes must run `python3 cli_extensions/review_artifact.py render-response`; the script fully validates the artifact, condenses the Round 2+ reconciliation table into its existing summary sentence, deletes `Areas Explored This Round`, and generates the only `chat-response.md`. The chat response equals that file verbatim and is no longer converted by hand by the agent.
- A section with no content contains only `None.`, without any account of how candidate issues were ruled out.
- An unresolved prior-round item keeps its original source number in the reconciliation table and is restated in full, with current evidence, under this round's `New Findings and Recommendations`; the same root cause must not be reopened under a new title.
- In Round 2+, when the prior round had no finding, the reconciliation table keeps only the fixed header and separator, and the summary must be exactly `> Summary: No previous findings to reconcile.`; when the table has data rows, that fixed empty summary must not be used. This rule is the same for the plan and PR modes.
- Reconciliation state semantics are fixed: `satisfactory` = the root cause is resolved; `rejected` = the author rejected it with evidence and the reasoning holds; `withdrawn` = the reviewer withdrew a false positive; `partially-addressed` = changed but the root cause remains; `not-addressed` = not handled and no valid reason; `disputed` = the author rejected it but the reasoning is insufficient, awaiting developer adjudication. The last three remain open.
- A finding is structured as location / observation / evidence / impact / optional remediation. A PR finding additionally names a code-review dimension.
- Disposition or severity labels such as `blocking`, `recommend adopting`, `critical`, `high`, `medium`, `low` must not be written on a finding. Severity is used only for the mode's final verdict.

## Fixed actionable sections

Artifacts of both modes must contain exactly the following two headings, in template order, so author-side tooling can extract them deterministically:

```markdown
## New Findings and Recommendations

## Sync Checklist (CONSISTENCY drift, non-blocking)
```

`New Findings and Recommendations` holds only SUBSTANTIVE findings that change the delivered result; with no finding, its body must be exactly `None.`.
`Sync Checklist` normally holds only wording, naming, comment, or documentation drift that does not change the delivered result; PR code review additionally allows dimension 6
`XS` / `S` out-of-goal code slices as scope drift. With no drift, its body must be exactly `None.`. These two sections must not be renamed, merged,
reordered, or omitted.

## Plan-review round format

The artifact is written to `temp/review-plan/<branch_slug>/<plan_basename>/<reviewer>/round-NN/review.md`. The reviewer is read-only over the plan; archived decisions serve only as the consistency baseline and are not re-evaluated within a round.

```markdown
# Review Round <N> — Plan Review

**Plan**: <plans/xxx.md>
**Reviewer**: <reviewer lane>
**Posture**: standard | devils-advocate
**Date**: <YYYY-MM-DD>

## Previous Findings Reconciliation

<!-- Round 1 writes `None.`. From Round 2 onward the file keeps the complete table; the chat response keeps only the summary sentence below.
     If the prior round had no finding, follow the shared empty-ledger rule in "Shared output discipline". -->

| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|
| 1 | R<round>-<index> | <summary> | satisfactory / rejected / withdrawn / partially-addressed / not-addressed / disputed | <diff hunk / path:line / author rationale; open items say `see new finding N`> |

> Summary: <group source identifiers by reconciliation state; point open items to the corresponding new finding>.

## New Findings and Recommendations

### <number. title><!-- append `(carried from R<round>-<index>)` when carrying a prior finding -->
- **Location**: <plan section / exact location>
- **Observation**: <fact>
- **Evidence**: <plan text / source / cross-reference, each with path:line>
- **Impact**: <what happens to the executing agent if left unresolved>
- **Possible Fix / Options**: (optional) <direct replacement text or options>

<!-- With no SUBSTANTIVE finding, write only `None.`. -->

## Sync Checklist (CONSISTENCY drift, non-blocking)

- <location → location: a point where wording for the same intent is out of sync, one per line> | None.

## Areas Explored This Round

<!-- File-only bookkeeping; not part of the chat response. Round 2+ records only prior-round reconciliation and direct consequences of this round's diff. -->

- **Source Files Read**: <paths>
- **Test Scenarios Checked**: <scenarios>
- **Tasks Walked Through**: <task ids / unique names>
- **Candidates Ruled Out**: <one terse line | None>

## Plan Readiness

- **Verdict**: Ready | Not Ready | Abandon
- **Suggested Status**: review-plan-complete | review-plan-in-progress | abandoned
- **Convergence Trend**: <only the count and scope trend of `New Findings and Recommendations`; Round 1 uses `First round`>
```

Fixed criteria for the plan verdict: it is Ready when this round's `New Findings and Recommendations` is empty and every prior SUBSTANTIVE finding has been closed at the root cause; it is Not Ready when any unresolved or new SUBSTANTIVE finding exists; it is Abandon only for a multi-purpose plan, a fundamentally wrong architecture, or one that cannot be salvaged locally. The consistency list does not block and does not trigger another round on its own.

## PR code-review round format

The artifact is written to `temp/review-pr/<branch>/<reviewer>/round-NN/review.md`. The reviewer is read-only over production code, with write access limited to test files (handoff follows code-review-guide "Probe test lifecycle"); with a related plan, record its goal verbatim; without a plan, record the branch-level locked goal verbatim.

For `review-pr --scope`, use `temp/review-pr/<branch>/scopes/<SCOPE_HASH>/<reviewer>/round-NN/review.md`
and the identical PR template below. Add the following two header fields before `**Reviewer**`:
`**Scope Hash**: <64-character SCOPE_HASH>` and `**Scope File**: <canonical SCOPE_FILE>`.
Both are required together; branch artifacts omit both. They identify the whole-file chunk and its
probe allowlist, and are preserved verbatim by the deterministic renderer. Findings reference chunk
files, regardless of whether those lines appeared in the branch diff. The fixed sections, prior-round
ledger, proof evidence, verdicts, and response gate are unchanged.

```markdown
# Review Round <N> — Code Review

**Branch**: <branch> @ <short HEAD>
**Base**: <base ref> @ <short SHA>
**Plan (if any)**: <plans/xxx.md | None>
**Locked Goal**: <plan goal or branch-level `.locked-goal` verbatim; continuation lines run until the next `**key**:` or first H2>
**Reviewer**: <reviewer lane>
**Posture**: standard | devils-advocate
**Date**: <YYYY-MM-DD>

## Previous Findings Reconciliation

<!-- Round 1 writes `None.`. From Round 2 onward the file keeps the complete table; the chat response keeps only the summary sentence below.
     If the prior round had no finding, follow the shared empty-ledger rule in "Shared output discipline". -->

| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|
| 1 | R<round>-<index> | <summary> | satisfactory / rejected / withdrawn / partially-addressed / not-addressed / disputed | <delta hunk / path:line / author rationale; open items say `see new finding N`> |

> Summary: <group source identifiers by reconciliation state; point open items to the corresponding new finding>.

## New Findings and Recommendations

### <number. title><!-- append `(carried from R<round>-<index>)` when carrying a prior finding -->
- **Location**: <path:line>
- **Dimension**: <one code-review-guide dimension>
- **Observation**: <fact>
- **Evidence**: <code / mechanism / cross-reference, each with path:line>; a finding in dimension 2 / 3 / 7 marks its proof status as the first item — `PROVEN: <test name @ test file relative path> — <failed assertion>`, for a real TUI run `PROVEN: <case/step or session step @ run report relative path> — <expected vs seen>` followed by its screenshot / trace / effects paths, or `UNPROVEN`; other dimensions carry no mark
- **Impact**: <what happens at execution or runtime if left unresolved; write it conditionally when marked `UNPROVEN`>
- **Possible Fix**: (optional) <direct patch or design; a bug finding includes reproduction, fix, and regression test>

<!-- With no SUBSTANTIVE finding, write only `None.`. -->

## Sync Checklist (CONSISTENCY drift, non-blocking)

- <path:line: naming / comment / documentation drift; a dimension 6 XS/S slice also states its out-of-goal purpose, size, and evidence of how it differs from the locked goal; one per line> | None.

## Areas Explored This Round

<!-- File-only bookkeeping; not part of the chat response. Round 2+ records only prior-round reconciliation and direct consequences of this round's delta. -->

- **Source Files Read**: <paths>
- **Tests Run**: <commands and results | None>
- **Dimensions Covered**: <guide dimension numbers covered this round>
- **Candidates Ruled Out**: <one terse line | None>

## Code Readiness

- **Verdict**: Ready | Not Ready | Abandon (dimension 6: multi-purpose, split with split-pr) | Abandon
- **Convergence Trend**: <only the count and scope trend of `New Findings and Recommendations`; Round 1 uses `First round`>
```

The PR verdict semantics are defined in one place, [code-review-guide "Three verdicts"](code-review-guide.md#three-verdicts); this template only fixes the legal enum and output structure and sets no separate Ready criterion.
