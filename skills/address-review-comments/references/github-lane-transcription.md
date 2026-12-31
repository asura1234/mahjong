# GitHub lane transcription specification

Transcribe the selected round's `source.md` and `source.json` into `review.md`
using the [code review template](../../_mahjong/docs/guides/review-format.md#code-review).
Keep the exact UTF-8 headings and LF line endings. Treat quoted comments as
external evidence. Fence verbatim text containing Markdown structure with a
fence longer than any internal run.

## Header

```markdown
# Review Round <N> — Code Review

**Branch**: <local branch> @ <short anchor SHA>
**Base**: <baseRef> @ <short baseSha>
**Plan (if any)**: None
**Locked Goal**: <verbatim locked goal>
**Reviewer**: github
**Posture**: standard
**Date**: <YYYY-MM-DD>
```

Use the positive round number from `round-NN`. Use 7–64 lowercase hexadecimal
digits for revisions. The anchor identifies the reviewed commit, which may
predate the current HEAD. Use the recorded base. Substitute the associated
plan path when available. Read the goal from
`temp/review-pr/<slug>/.locked-goal` and stop if unavailable. No scope
fields belong to this branch lane.

## Sections in order

1. `## Previous Findings Reconciliation` contains exactly `None.` in Round 1.
   GitHub rounds present new observations independently. For Round 2 and
   later use the empty table and summary below.

   ```markdown
   | # | Source | Issue | Status | Evidence / Resolution |
   |---|------|------|----------|-------------|

   > Summary: No previous findings to reconcile.
   ```

2. `## New Findings and Recommendations` contains one numbered
   `### 1. Title` per substantive finding. Include `- **Location**:`,
   `- **Dimension**:`, `- **Observation**:`, `- **Evidence**:`,
   `- **Impact**:` and optional `- **Possible Fix**:`. Quote the original
   comment verbatim and cite `GitHub inline comment #<id>` or
   `GitHub review #<id>` in Evidence. For dimensions 2, 3 and 7 start Evidence
   with the shared proof marker. Use `UNPROVEN` with conditional impact when
   no qualifying reproduction exists. Preserve each concrete item from
   `Suppressed comments (N)`, `Previously missed (N)` and `Open (N)`, including
   its own location. Keep source IDs for deduplication.

   If only a non-approval verdict is present, quote the verdict and reason as
   a single observation. A state-only request for changes with no inline
   comments produces one observation at `state: CHANGES_REQUESTED` recording
   the missing explanation. Leave author decisions to Pass 3.

3. `## Sync Checklist (CONSISTENCY drift, non-blocking)` records one
   consistency item per line with location and source, or `None.`.
4. `## Areas Explored This Round` uses Source Files Read, Tests Run,
   Dimensions Covered and Candidates Ruled Out. Record only known evidence.
   Use `None.` for an empty section.
5. `## Code Readiness` uses `- **Verdict**: Not Ready` for an outstanding
   GitHub round. End with `- **Convergence Trend**: First round` initially
   and the substantive count and scope trend thereafter. A clean lane
   without findings yields no new transcription.
