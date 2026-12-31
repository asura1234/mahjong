---
name: review-pr
description: Review a PR, the current branch, or a fixed whole-file chunk with --scope. Use for initial code review and incremental re-review. Check the locked goal, prove behavior concerns with focused tests or isolated reproduction, reconcile earlier findings in the same reviewer lane, and render a validated English review.
---

Resolve `SKILL_DIR` to the directory containing this file. Run commands from the root of
the target repository in the author's feature worktree. Use [guide.md](guide.md) for
review principles, [Code Review Guide](../_mahjong/docs/guides/code-review-guide.md) for the
nine dimensions and [Mahjong communication guide](../_mahjong/docs/mahjong-communication-guide.md#verdicts-and-results)
for authorized delivery.

```text
INPUT $ARGUMENTS =
  [--base <ref>] [--reviewer <lane>] [--devils-advocate] [--plan <plan-file>]
  [--scope <FILE_LIST|chunk.json>]

DEFAULT base = origin's symbolic HEAD, resolved locally. Never guess a default or fetch.
DEFAULT reviewer = an unambiguous default-family lane selected by the prologue.
DEFAULT target = committed branch diff against base, excluding plans/** and docs/plans/**.

--scope <FILE_LIST|chunk.json> replaces the diff with a fixed set of whole committed files.
The locked Goal must authorize review of the entire chunk. No branch changes are required.
Both modes require a named feature branch, a resolvable base and branch-level locks.

FILE_LIST is UTF-8, one path per line. Ignore blank lines and lines starting with #.
JSON accepts an array of paths or an object such as
  {"files":["src/example.rs"],"test_files":["src/example_test.rs"]}
Use literal repository-relative paths regardless of manifest location. Absolute paths
inside the target are accepted. Exclude .git, temp, plans, docs/plans, directories,
symlinks, binary files, parent traversals and patterns. Use ordinary UTF-8 files.
Omitting test_files infers dedicated *_test files in files (.rs .py .ts .tsx .js .jsx).
Explicit test_files join the chunk. An explicit [] prohibits all reviewer test writes.
Round 1 requires at least one committed file and every file outside the probe allowlist.
The sorted unique file set and exact write allowlist determine SCOPE_HASH. Changing
either starts a separate full review. Reuse the manifest and lane for later rounds.

========== 1. VERIFICATION BOUNDARY ==========
Read guide.md "Write behavioral suspicion as a test first, then as a finding" before testing.
Apply these permissions to every reviewer and delegated task.

MAY:
  - Read source, contracts, tests and Git history. Write ignored artifacts for this review.
  - For dimensions 2 / 3 / 7 only, agree exact paths with the author, then create dedicated
    test files or add your own cases. Run a focused test or an authorized isolated
    reproduction of a specific claim at the reviewed commit. Confirm the case ran.
  - In scope mode write only the exact SCOPE_TEST_FILES paths for probes.
    SCOPE_TEST_FILES=none means no test writes. Reading a dependency grants no write access.

MUST NOT:
  - Edit production files, inline tests in production files, config, build wiring, docs or plans.
  - Edit the implementation to force a failure, weaken assertions or overwrite another probe.
  - Write Git state, stage, commit, switch branches, stash, rebase or create worktrees.
  - Run fixers, repository-wide gates, builds, full suites or live end-to-end checks.
  - Touch live accounts, shared data or developer sessions.

========== 2. DETERMINISTIC PROLOGUE ==========
Read($SKILL_DIR/../_mahjong/orchestration/parallel-writes.md) completely.
Confirm the requested branch and HEAD. Run with the supplied options only:
  python3 "$SKILL_DIR/scripts/review_round.py" \
    [--base <ref>] [--reviewer <lane>] [--devils-advocate] [--plan <plan-file>] \
    [--scope <FILE_LIST|chunk.json>]

IF a bare call fails because multiple or named lanes exist:
  IF the developer identified a lane or requested the previous lane recorded in this chat:
    Match that value exactly against the lanes listed in FAIL and rerun with --reviewer <lane>.
  IF no exact match: relay the failure, request the exact lane and STOP.
IF any other failure or retry fails:
  Relay the error and STOP. For missing, blank or mismatched locks, have the author
  prepare the branch context with $SKILL_DIR/../_mahjong/cli_extensions/pr_goal_context.py.
  Never create, overwrite or infer locks, drop --plan or fall back from --scope to branch.

Capture KEY=VALUE output as data, splitting at the first equals sign:
  ROUND, MODE, POSTURE, REVIEWER, BRANCH, BASE, HEAD, STATE_DIR,
  DIFF_SNAPSHOT, DIFF_DELTA, PREV_REVIEWS, PLAN, LOCKED_GOAL_FILE,
  LOCKED_NON_GOALS_FILE, LOCKED_ORIGIN_FILE, TRIAGE_LEDGER and each NOTE.
  For --scope also capture TARGET_KIND=scope, SCOPE_HASH, SCOPE_FILE,
  SCOPE_SNAPSHOT and SCOPE_TEST_FILES. Otherwise set TARGET_KIND=branch.
  ROUND_DIR is the parent of DIFF_SNAPSHOT, under STATE_DIR/round-NN/.

IF NOTE reports uncommitted changes:
  Tell the developer this review covers committed code only. Dirty files and reviewer
  probes stay outside the snapshots and the author's delta until committed.
IF MODE == full AND the target requires prior user-visible verification:
  Check the author's main-path evidence against the reviewed head and target environment.
  If required evidence is missing, report the prerequisite to the author and STOP.

For scope reviews STATE_DIR = temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/<reviewer>/.
SCOPE_FILE is the canonical scope.json shared by these lanes. SCOPE_SNAPSHOT pins the commit,
file contents and modes. DIFF_SNAPSHOT represents all committed lines in the chunk.
Round 2+ DIFF_DELTA compares files with this lane's previous completed snapshot, including
deletions and adopted tests. Missing or corrupt scope history stops the review.
For branch reviews STATE_DIR = temp/review-pr/<branch_slug>/<reviewer>/.
Both targets exclude plans/** and docs/plans/** from findings, sync and dimension 6.

========== 3. LOAD LOCKED CONTEXT ==========
Read($SKILL_DIR/guide.md) completely.
Read($SKILL_DIR/../_mahjong/docs/guides/code-review-guide.md) completely.
Read applicable target architecture and test conventions.
Read LOCKED_GOAL_FILE and LOCKED_NON_GOALS_FILE verbatim.
IF PLAN != none:
  Read PLAN for its matching ## Goal and ## Non-Goals and optional ## Archived Decisions.
  Keep the plan outside code review. Never rewrite the assignment or a settled decision.
IF LOCKED_ORIGIN_FILE != none: read it verbatim.
On Round 1 and when the delta adds files, compare goal and changes to the recorded request
and linked plan under dimension 6. If neither exists, record "origin not recorded" in exploration.
Only new evidence disproving a settled premise warrants a brief challenge for the developer.

IF TARGET_KIND == scope:
  Read SCOPE_FILE. Constrain findings and sync to its files. Dependencies are read-only context.
  IF MODE == full: read SCOPE_SNAPSHOT completely, including unchanged historical code.
  ELSE: use DIFF_DELTA and consult SCOPE_SNAPSHOT only for eligible items.
ELSE:
  Use DIFF_SNAPSHOT and committed source at HEAD for the applicable round boundary.

Before investigating, probing, delegating or reporting, identify the locked requirement
or necessary invariant and the concrete consequence. Record both briefly in Impact.
Limit independent out-of-goal changes to dimension 6 classification. In scope mode check
the assigned boundary. Historical chunk contents are never a new PR purpose.

IF TRIAGE_LEDGER != none:
  Read every listed PR ledger oldest first. Use only this branch or this exact scope.
  For each location and root cause, honor the latest decision.
    APPLY -> recheck relevance and verify the fix.
    REJECT -> reopen only with new evidence disproving its premise.
    FLAG -> leave the decision to the developer. Avoid duplicating consolidated claims.

========== 4. POSTURE ==========
IF POSTURE == devils-advocate:
  Seek counterexamples and test the strongest counterargument with equal rigor.
  Keep the same proof standard, scope, MODE and REVIEWER.
ELSE: use standard posture.

========== 5. MODE = full ==========
IF MODE == full:
  Read($SKILL_DIR/../review-pr/scripts/full_review.md) completely and execute its procedure.
  Its GOTO REPORT continues at section 7 below.

========== 6. MODE = incremental ==========
IF MODE == incremental:
  Read every PREV_REVIEWS file in this lane only.
  IF DIFF_DELTA == none: report missing comparison evidence and STOP.
  Read DIFF_DELTA. An empty delta still requires reconciliation.

  CLOSED WORLD:
    After checking goal relevance, cover only unresolved prior findings, changes introduced
    by this delta, their direct contract consequences and explicitly unfinished Round 1 areas.
    For chunks use only the author's committed per-file delta and keep probes in SCOPE_TEST_FILES.
    Do not rescan covered unchanged code or dispatch another full or fresh-eyes review.

  FOR EACH open prior finding:
    Verify against current committed source, the delta and author evidence.
    Record one status under ## Previous Findings Reconciliation.
    Closed: satisfactory | rejected | withdrawn
    Open: partially-addressed | not-addressed | disputed
    Withdraw your own out-of-goal claim or accept a justified scope rejection as rejected.
    For an open item cite "see new finding N" and restate the same title and root cause
    with current evidence and the suffix (carried from R<round>-<index>).

  Review eligible changes with full rigor. Reassess each incidental purpose cumulatively.
  Close removed slices and move slices reduced to XS or S to the sync checklist.
  If delegation is available and authorized, limit help to the same eligible items,
  proof rules and exclusive test paths. Verify, deduplicate and close all helpers.

========== 7. REPORT ==========
REPORT:
  Read($SKILL_DIR/../_mahjong/docs/guides/review-format.md) completely.
  Write $ROUND_DIR/review.md using its Code Review template and exact five H2s.
  Use BRANCH @ HEAD, BASE as emitted, None for an absent plan and the verbatim Locked Goal.
  For scopes insert both fields immediately before **Reviewer**:
    **Scope Hash**: <SCOPE_HASH>
    **Scope File**: <SCOPE_FILE>
  Omit both for branch reviews. Use None. for empty sections and Round 1 reconciliation.
  For Round 2+ use the exact table and one final summary even with zero previous findings.

  Put SUBSTANTIVE findings under ## New Findings and Recommendations.
  For dimensions 2 / 3 / 7 begin Evidence with PROVEN: and the required test or report
  citation, or UNPROVEN and conditional impact. Other dimensions have no proof marker.
  Omit per-finding severity, disposition, agent names and priorities.
  Put CONSISTENCY drift and dimension 6 XS / S slices under
  ## Sync Checklist (CONSISTENCY drift, non-blocking).
  Record coverage, probes and ruled-out candidates under ## Areas Explored This Round.

  Under ## Code Readiness choose one verdict and give the Convergence Trend.
    Ready -> coverage complete and all blocking issues closed.
    Not Ready -> a substantive issue can be repaired locally, regardless of round count.
    Abandon (dimension 6: multi-purpose, split with split-pr) -> an independent purpose
      of size M or larger alone warrants abandonment. Recommend split-pr in Possible Fix.
    Abandon -> a fundamental issue prevents local repair, including when a split also applies.
  Sync and UNPROVEN alone never block Ready. Report tooling blockers separately.
  Never claim Ready with incomplete coverage. Check the reviewed head before delivery.

========== 8. DETERMINISTIC RESPONSE GATE ==========
IF TARGET_KIND == scope: append --scope "$SCOPE_FILE" to the following command.
Run from the target repository root:
  python3 "$SKILL_DIR/../_mahjong/cli_extensions/review_artifact.py" render-response \
    --review-file "$ROUND_DIR/review.md" --output "$ROUND_DIR/chat-response.md"

IF exit != 0:
  With exit 2, correct the artifact or scope mismatch and rerun with the original scope.
  Stop on unresolved errors. Never report a verdict before validation.

Return stdout verbatim. It must equal chat-response.md, with no preface or extra links.
Use only authorized delivery channels for the separate handoff. Leave adoption, merging
and closing the PR to the developer.
STOP.
```
