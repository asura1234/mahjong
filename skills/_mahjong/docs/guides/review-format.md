# Review artifact format

This is the shared English schema for `review.md`. Use UTF-8, LF, an em dash in the title,
ASCII colons **outside** bold field names, and the exact capitalization below.
Use a positive round number matching `round-NN` on disk. Keep the reviewer lane stable
and anonymous. Each header field occurs once. A value can span lines up to the next
unfenced field or H2. Keep lists and fenced requirements inside the locked goal intact.

## Code review

Write `temp/review-pr/<branch_slug>/<reviewer>/round-NN/review.md`.
Copy the plan's `## Goal` or the branch's `.locked-goal` verbatim. Use `None` for an absent plan.
Choose one posture and one verdict. This is a complete first-round branch example.

```markdown
# Review Round 1 — Code Review

**Branch**: feature/scoring @ abc1234
**Base**: refs/remotes/origin/main @ def5678
**Plan (if any)**: None
**Locked Goal**: Score a winning hand.
**Reviewer**: rules
**Posture**: standard
**Date**: 2026-12-31

## Previous Findings Reconciliation

None.

## New Findings and Recommendations

None.

## Sync Checklist (CONSISTENCY drift, non-blocking)

None.

## Areas Explored This Round

- Source Files Read: scoring.py
- Tests Run: None.
- Dimensions Covered: 1-9
- Candidates Ruled Out: None.

## Code Readiness

- **Verdict**: Ready
- **Convergence Trend**: First round
```

For `review-pr --scope <FILE_LIST|chunk.json>`, use
`temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/<reviewer>/round-NN/review.md`.
Insert both fields immediately before `**Reviewer**`. Omit both for branch reviews.

```markdown
**Scope Hash**: <64 lowercase hexadecimal characters from SCOPE_HASH>
**Scope File**: <canonical SCOPE_FILE path>
```

The hash covers sorted, deduplicated repository-relative files and the test write allowlist.
Use the canonical `scope.json` from the round setup. Keep all findings within those files,
even when reviewing older code absent from the branch diff. Only `SCOPE_TEST_FILES`
may receive reviewer probes. Preserve `SCOPE_SNAPSHOT` for the next round.

## Plan review

Write `temp/review-plan/<branch_slug>/<plan_basename>/<reviewer>/round-NN/review.md`.
Read the plan without modifying it. Use archived decisions as the consistency baseline.

```markdown
# Review Round 1 — Plan Review

**Plan**: docs/plans/scoring.md
**Reviewer**: rules
**Posture**: devils-advocate
**Date**: 2026-12-31

## Previous Findings Reconciliation

None.

## New Findings and Recommendations

None.

## Sync Checklist (CONSISTENCY drift, non-blocking)

None.

## Areas Explored This Round

- Source Files Read: scoring.py
- Test Scenarios Checked: winning hand
- Tasks Walked Through: 1
- Candidates Ruled Out: None.

## Plan Readiness

- **Verdict**: Ready
- **Suggested Status**: review-plan-complete
- **Convergence Trend**: First round
```

## Previous findings

Use exactly the five H2s in template order. Empty sections contain only `None.`
Round 1 always uses `None.` for reconciliation. In Round 2 and later keep the complete
table, including the exact separator and **one** final summary. With no prior findings
use this exact block.

```markdown
| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|

> Summary: No previous findings to reconcile.
```

Otherwise insert one row per prior finding. Use distinct positive row numbers,
unique source IDs (`R<round>-<index>`), a short issue, a single status and evidence.
Escape literal pipes as `\|`. Replace the empty summary with a single line such as
`> Summary: R1-1 satisfactory. R1-2 disputed, see new finding 1.`

| Status | Meaning |
|---|---|
| `satisfactory` | The author resolved the root cause. |
| `rejected` | The author's evidence justifies rejection. |
| `withdrawn` | The reviewer withdrew a false positive. |
| `partially-addressed` | Changes leave the root cause open. |
| `not-addressed` | The author gave no valid reason for leaving it open. |
| `disputed` | The rejection lacks evidence and needs a developer decision. |

For the last three statuses, cite `see new finding N` and restate the issue with
current evidence under its original source ID. Keep the same title for the same cause.

## Actionable sections and proof

Only `## New Findings and Recommendations` and
`## Sync Checklist (CONSISTENCY drift, non-blocking)` enter author triage.
The former holds SUBSTANTIVE findings. The latter lists CONSISTENCY drift one item per
line with location and the conflicting wording, naming, comment or documentation.
A dimension 6 `XS` or `S` slice also names the separate purpose, size and evidence
against the locked goal. Sync items alone never trigger another round.

```markdown
### 1. Missing score for a winning hand (carried from R1-2)
- **Location**: scoring.py:12
- **Dimension**: 2. Correctness
- **Observation**: The scorer returns zero for a completed hand.
- **Evidence**: PROVEN: test_winning_hand @ scoring_test.py — expected 8, got 0. See scoring.py:12.
- **Impact**: The winning player loses eight points.
- **Possible Fix**: Count the final tile and retain the failing case as a regression test.
```

Omit `(carried from R<round>-<index>)` for new findings. Plan findings use a plan
location, omit Dimension and use `**Possible Fix / Options**:` for optional replacement
text or options. Cite each supporting source. Include reproduction, proposed fix
and regression test for a bug. For dimensions 2, 3 and 7 start Evidence with one of

- `PROVEN: <test name> @ <relative test path> — <failed assertion>`
- `PROVEN: <case/step> @ <relative report path> — <expected vs observed>` with trace or screenshot paths
- `UNPROVEN` with conditional impact if a test or isolated run could not establish the claim

Other dimensions use source evidence without a proof marker. Keep severity and author
dispositions off individual findings. The classifications `SUBSTANTIVE` and `CONSISTENCY`
are conveyed by section. Author actions `APPLY`, `REJECT`, `FLAG` and `HOUSEKEEPING`
belong in the [response ledger](review-response-guide.md).

## Readiness and response

Posture is `standard` or `devils-advocate`. Record only the count and scope trend of
substantive findings under Convergence Trend, using `First round` initially.
For code, use [the three verdicts](code-review-guide.md#three-verdicts). The exact
strings are `Ready`, `Not Ready`, `Abandon` and, for the split-only case,
`Abandon (dimension 6: multi-purpose, split with split-pr)`.

For a plan use `Ready` / `review-plan-complete` when no substantive issue remains,
`Not Ready` / `review-plan-in-progress` for an open or new substantive issue,
or `Abandon` / `abandoned` for a multi-purpose plan, fundamentally wrong architecture
or an issue that cannot be addressed locally.

Run from the target repository root with `SHARED` pointing to `skills/_mahjong` in
the skill installation. For chunk reviews append `--scope "$SCOPE_FILE"` to check
the manifest against Scope Hash.

```sh
python3 "$SHARED/cli_extensions/review_artifact.py" render-response \
  --review-file "$ROUND_DIR/review.md" --output "$ROUND_DIR/chat-response.md"
```

On failure stop and correct the artifact. The renderer omits Areas Explored This Round
and replaces the Round 2+ table with its summary. Return `chat-response.md` verbatim
without additional commentary. Keep the full artifact for the next round.
