# Review PR guide

Use the [Code Review Guide](../_mahjong/docs/guides/code-review-guide.md) for the nine
dimensions, severity and admission criteria. The [Review Format](../_mahjong/docs/guides/review-format.md)
defines the English artifact. [SKILL.md](SKILL.md) gives the execution order.

## Work in the author's checkout

Resolve helpers relative to the installed skill. Read the target repository's conventions,
test commands and applicable architecture contracts in the author's feature worktree.
Follow [Parallel writes](../_mahjong/orchestration/parallel-writes.md#reviews-and-investigations)
for ownership and build access, including delegated work. Keep reports, logs and patches
in the ignored round directory. Never create a review checkout or run a repository gate.
The target's `.mahjong/repo.toml` can describe an author or CI gate. It grants no review
permission to run that command or assume a particular language, framework or harness.

## Keep one viewpoint per lane

Use a stable, distinct `--reviewer <lane>` for each parallel reviewer. Read only that
lane's `PREV_REVIEWS`. The author reconciles independent reports by location and root cause.

A bare call can continue a single default-family lane. An in-flight directory without
`review.md` sends a concurrent bare call to the next available lane, such as `default-2`.
A numbered lane with existing history continues incrementally. Multiple completed lanes
or a completed named lane make a bare call ambiguous. Use the exact prior lane for
continuation. A named lane resumes an unfinished round, so never share a name between
active reviewers. Changing `--devils-advocate` preserves the lane and round history.

## Protect the locked goal

The branch slug replaces every character outside `[A-Za-z0-9_-]` with `-`.
`temp/review-pr/<branch_slug>/` contains `.locked-goal`, `.locked-non-goals` and optional
`.locked-origin`. The author prepares them with `_mahjong/cli_extensions/pr_goal_context.py`.
Keep them directly under the branch for every target. The prologue uses
`require_ignored_artifacts` before writing. Stop on tracked or unignored state.
Leave lock contents and the target's ignore policy unchanged.

A linked plan supplies the exact `## Goal` and `## Non-Goals` and optional
`## Archived Decisions`. Stop if either required value differs from the locks.
Without a plan, use the developer's recorded goal and non-goals. Never infer them
from code, commit messages or the PR description. Compare the goal with the originating
request when available. If the goal exceeds that request, quote both and leave the
decision to the developer. Only first-party evidence invalidating a decision's premise
warrants a premise challenge. Keep the settled decision in force pending a ruling.

Exclude `plans/**` and `docs/plans/**` from the branch snapshot, delta, findings, sync,
and single-purpose assessment. Read an explicitly linked plan only as review context.
A branch diff consisting solely of plan changes has no code to review.

Before investigating, delegating, testing or writing a finding, identify a requirement
or necessary invariant under the locked goal and explain the concrete consequence.
For an independent out-of-goal branch change, dimension 6 alone identifies its purpose,
cumulative size across commits and affected paths. Record `XS` / `S` in the sync checklist
without requiring a split. For `M` or larger, recommend `split-pr` in Possible Fix and
use the split verdict when it alone warrants abandonment. Never split or revert as reviewer.

## Whole-file chunks and incremental rounds

In branch mode Round 1 checks the entire committed non-plan diff across all nine
dimensions. Read eligible touched files in full. Use direct callers and contracts to
judge impact. Record unfinished areas explicitly under `## Areas Explored This Round`.

`--scope <FILE_LIST|chunk.json>` selects complete committed files, including code unchanged
from the base. The locked assignment must cover the whole chunk. Pass the same manifest
to `address-review-comments`. A line list, a JSON array and a JSON object with `files`
and optional `test_files` all go through `load_review_scope(path, repo)`. The sorted,
deduplicated repository paths and exact probe permissions determine `SCOPE_HASH`.
Paths in `test_files` join `files`. Omission infers dedicated `*_test` files, while
`test_files: []` forbids all test writes even if test files are reviewed.

Scope state lives in `temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/<reviewer>/`.
`SCOPE_FILE` points to the canonical `scope.json` in the hash directory shared by lanes.
Each `round-NN/scope-snapshot.json` (`SCOPE_SNAPSHOT`) stores file modes and whole UTF-8
contents read from pinned Git blobs. A missing declared probe has no committed contents.
Round 1 needs at least one present file and all files outside the allowlist. Read the
snapshot in full across all nine dimensions. Cite only chunk paths in findings and sync.
Outside files are read-only evidence. For dimension 6 check the assignment boundary.
Historical chunk content does not establish a second PR purpose.

Round 2+ compares the last completed snapshot in this lane to the current snapshot.
`scope_patch(previous, current)` produces a per-file `DIFF_DELTA` including deletions,
mode changes and committed probes. An unchanged rebase or dirty probe produces no
content delta. A missing or corrupt scope snapshot stops review. Never substitute
a branch diff or another lane's history. Branch rounds compare non-plan diff snapshots.

In either mode, restrict incremental work to four sources.

1. Recheck goal relevance and reconcile unresolved prior findings.
2. Review newly introduced changes in the eligible delta.
3. Check contract failures or regressions directly caused by the delta.
4. Finish coverage explicitly left open in Round 1.

Keep original titles and source IDs for open issues. Do not rescan covered unchanged
code. An empty delta still requires reconciliation. Round count alone never justifies
escalating the verdict.

## Write behavioral suspicion as a test first, then as a finding

Only runtime claims in dimensions 2, 3 and 7 permit reviewer test writes. Establish the
locked requirement, concrete consequence, reachable input and round eligibility first.
For all other dimensions, use source evidence without proof markers. Check the actual
contract and callers before assuming existing behavior is wrong.

### Focused tests

Agree exact writable test paths and intended cases with the author. Check for existing
probes and obtain exclusive access before writing. Restrict every scoped write to
`SCOPE_TEST_FILES`. If it is `none`, stay read-only. A missing test harness connection
gives no authority to edit production modules, configuration, dependencies or build files.
Never change source to force a failure, delete another probe or weaken an assertion.

Use a dedicated test file and add only your own cases. Choose names describing behavior,
without a model, lane, round or date. Reuse a suitable existing case. Prefer an assertion
that a plausible bug would break. A mock repeating its own configuration proves nothing.
Review added tautological tests under dimension 9 using source evidence.

Use the target's documented narrow runner. For a Python unittest module, for example,
`python3 -m unittest discover -s <test-dir> -p "<module>_test.py" -k <case>`
can select one case. Verify it actually ran against the reviewed commit. A setup failure,
a dirty implementation or a filter selecting zero cases cannot prove the claim.

### Isolated reproduction

For behavior observable only in the application, use the target's documented isolated
acceptance harness at the reviewed head with disposable data and agreed build outputs.
Prefer the author's matching build. Verify the starting state and reproduce the exact
operation. Never use live accounts, shared data or a developer session. Respect harness
refusals. If isolation or the exact build is unavailable, record the limitation.
Keep a report with steps, expected and actual results and trace or screenshot paths in
the round directory. Stop every session you started even on failure. Remove only your
own disposable runtime resources and preserve evidence and shared outputs.

### Proof and handoff

A failing assertion or observed failing step establishes a finding only when the
expectation is grounded in the contract. Begin Evidence with the applicable marker.

- `PROVEN: <test name> @ <relative test path> — <failed assertion>`
- `PROVEN: <case/step> @ <relative report path> — <expected vs observed>`

Cite the root cause. For a bug include a reproduction, a concrete repair and the
regression expectation. A passing run withdraws that suspicion. Record green cases in
`Areas Explored This Round` under `Tests Run`. Leave no red probe without a finding.
If neither route can verify a credible suspicion, start Evidence with `UNPROVEN` and
state the impact conditionally. This alone cannot block Ready, trigger another round
or justify changing verified behavior.

Save a patch containing only your additions, including new test files, with the commands
and red or green output in ignored round artifacts. Identify retained files and cases
for the author. Preserve other writers' work. The author reruns the evidence and decides
whether each probe is `adopted` or `unadopted`. See the
[probe lifecycle](../_mahjong/docs/guides/code-review-guide.md#probe-test-lifecycle).

## Author decisions

Read all entries in `TRIAGE_LEDGER` for PR mode under this branch or exact scope,
oldest first by modification time. Each ledger covers a single run. Never mix in task,
plan, branch-wide or other chunk decisions for a scoped review. The latest disposition
for the same location and semantic cause wins.

- `APPLY` requires independent verification of the repair after checking relevance.
- `REJECT` stands unless new evidence invalidates the stated premise.
- `FLAG` stays with the developer. Avoid duplicating a decision awaiting a ruling.
- `HOUSEKEEPING` records internal consolidation. Follow the canonical claim.

The [response guide](../_mahjong/docs/guides/review-response-guide.md) governs author
triage. No disposition expands the goal, chunk or incremental boundary.

## Delegation and independent coverage

Where available and authorized, assign a few narrow dimension groups within a lane.
In a full review also use one independent fresh-eyes pass. Supply identical committed
content, locked goal, non-goals, decisions, assignment and verification limits. Withhold
the checklist and prior findings from fresh eyes so they can challenge assumptions
independently. They still read the entire behavioral proof section above. Each helper
returns raw candidates. The main reviewer verifies claims against source, consolidates
overlap, closes helpers and writes one report. Incremental help stays within the delta
and open items. Never repeat full fan-out on unchanged material.

`--devils-advocate` actively seeks counterexamples. Test the strongest counterargument
with equal care. Keep the same scope, proof criteria and readiness rules.

## Report and deliver

Keep findings anonymous, specific and evidence-based. Leave severity internal to the
verdict. Use `None.` for empty sections. Keep the full reconciliation and explored areas
in `review.md`. Run `review_artifact.py render-response` from the target root, adding
`--scope "$SCOPE_FILE"` for chunks. Validation checks the scope hash, title, sections,
reconciliation and verdict. The renderer preserves the header, omits exploration and
replaces the reconciliation table with its summary. Return stdout verbatim.

Follow the [Mahjong communication guide](../_mahjong/docs/mahjong-communication-guide.md#verdicts-and-results)
for authorized handoff with the reviewed head, artifact path and any scope identity.
