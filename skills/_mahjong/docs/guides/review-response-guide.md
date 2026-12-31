# Review Response Guide (Author Side)

Authors independently verify each review claim and decide how to address it.
The reviewer may propose a solution. The author owns the patch and tests, including
any alternative that better preserves the goal, behavior and surrounding contracts.
Use `address-review-comments` for execution order and the
[review artifact format](review-format.md) for the input schema.

## Guardrail: verify first, then adjudicate

Verify every finding and sync item against current HEAD before proposing a repair.

1. Read the source, tests, locked goal, non-goals, and applicable archived decisions.
   Locate older claims by symbol and context. Cite the location or commit for a
   previously valid issue resolved by a later change.
2. Assess the problem separately from the suggested solution. Before adopting a fix,
   identify the cause, owner, required outcome, invariants and regression evidence.
   Multiple reviewers can share a misreading.
3. Prefer observed code and test behavior, then authoritative documentation, then
   plans, comments, PR descriptions, commit messages and reviewer statements.
4. Only verified APPLY items authorize repairs. Check behavior-changing requests
   against a reachable input and a wrong output. Retain verified existing behavior
   without that proof. Add a useful test or flag a genuine dispute.
5. Apply the **GOAL & SCOPE GATE** to each distinct claim against `## Goal` in plan
   mode or the shared Locked Goal in PR mode. Only the developer can change the goal.
   Reject each of the following before repair design.

   | Gate | Check | Disposition |
   |---|---|---|
   | (a) | Work exceeds the goal | `scope-change` |
   | (a') | Work advances an explicit non-goal | `scope-change` |
   | (b) | The request changes the stated goal | `violates-stated-goal` |
   | (c) | Speculative robustness for an unsupported failure mode | `over-engineering` |
   | (d) | A new incremental claim concerns unchanged material unrelated to the delta | `review-scope-violation` |

A reachable wrong result can refute (c). Uncertain round provenance cannot establish
(d). Neither exception overrides (a), (a') or (b). A defect may be real and outside
the goal. Mark it `deferred` without opening an issue or altering the work.
A shortfall against the stated goal and a separate purpose in a PR still deserve
adjudication. Scope drift alone never authorizes a rewrite, revert or split.

## Authority boundaries of verification and adjudication

The author compares all claims together to deduplicate root causes, detect incompatible
requests and apply the same scope criteria. Where delegation is authorized, investigators
may gather independent evidence read-only. The author retains decisions and repairs.
Whoever gathers the evidence, the following do not change:

- **Every canonical claim gets one first-party truth assessment before adjudication**, from the closed set `SUPPORTED / CONTRADICTED / INCONCLUSIVE`, recording where the evidence was taken and the uncertainty; when evidence is unavailable, say so truthfully, and do not fill it in with guesses.
- **Evidence gathering and adjudication are two kinds of authority.** Evidence gathering only answers "what is the relationship between this atomic fact and the first-party evidence"; the goal and scope gate, disposition, conflict resolution, and repair direction belong only to main. `SUPPORTED` does not equal APPLY, and `CONTRADICTED` does not automatically equal REJECT.
- A truth assessment judges only the **problem claim**, it does not verify the reviewer's repair suggestion. APPLY likewise means only "this problem should be fixed", not "the reviewer's solution should be implemented"; the repair direction must be derived independently by main from the same first-party context, and main is responsible for it.
- **Every disposition in the ledger must carry a first-party citation** (`path:line`, a section name, or a command and its output). This is the only credential the developer can spot-check for "was it really verified" — being unable to write a citation means it was not verified, which is more direct than any process boundary.
- **Delegated subagents are read-only on the repository and Git**: they do not write business files, do not add/commit/push, do not output a disposition, and do not expand the review surface along the way. How many to delegate and how to group them is main's call, but they must not cite each other's findings.
- **Do not make repair writes before every claim is adjudicated.** Main may run retained tests or apply a saved test-only patch to verify evidence as specified in "Taking ownership of PR reviewer tests"; production edits and repairs still wait for unified adjudication.

### Bounded verification: establish the facts and the goal relationship, then rule on scope independently

Every canonical claim still needs a first-party truth assessment; REJECT is an adjudication, not a way to skip verification by title or path.
Read enough source, callers, and contracts to determine the claimed behavior, the true Owner, and whether it affects the locked goal.
A module the goal does not name may carry a necessary dependency, and the same file may contain both goal-related and unrelated code; do not partition directly by path.

Evidence gathering answers the current claim; it does not expand into exhaustive input enumeration of that subsystem, investigation of extra defects, or repair design. When evidence is insufficient, record `INCONCLUSIVE` and the gap truthfully; do not write a real defect as `CONTRADICTED` in order to reject an out-of-scope repair.
The truth of the claim and its scope are ruled on separately: `SUPPORTED + out-of-goal repair request → REJECT(scope-change)`;
only a goal-related `SUPPORTED` continues to normal adjudication, and when scope cannot yet be established, do not reject on a guess either.
A genuine product / architecture open choice still goes to `requires-developer-decision`; do not promote a known out-of-scope item to FLAG on the grounds of "technically correct".

For example, a review formatting defect may be genuine but unrelated to a scoring
change. A shared helper that returns the wrong score is relevant even if unnamed
in the goal. Report a broken review tool separately from product defects.

## Input sanitation and the sync list

For a production chunk, pass the same `--scope` file list / manifest to `prepare_review_input.py`.
Structured inputs must carry its matching scope hash; branch artifacts and different chunks cannot
be merged. The declared whole files, under the locked production-review Goal, are the author-side
admission boundary: an existing defect in a chunk file is not rejected merely for being absent from
the branch diff. Gate (d) remains closed after Round 1, using the prior chunk snapshot and author delta.
Free-form scoped input has known file membership but no round provenance, so gate (d) remains
undecidable and must be recorded as such. Triage and remediation stay in the chunk namespace and
exact file allowlist; ordinary branch mode is unchanged.

- `address-review-comments` must first use `prepare_review_input.py` to validate the mode and target identity of all explicit review files, and read only the two fixed sections after sanitation. **Review sources are not limited to this repo's review skills**: free-form text such as GitHub reviews, pasted comments, or any prompt is equally valid input (`--free-form-file` + explicit `--mode`); the adjudication discipline does not depend on who wrote the review. Free-form input lacks round provenance and SCOPE_HASH, so it **must not** be judged `review-scope-violation`, and its goal must also be given explicitly by the caller, not inferred from the diff or the PR description; the other verification and classification gates apply as usual. Prior-round reconciliation, the exploration area, the verdict, and the preamble do not take part in author adjudication; the source label keeps lane, round, file, and finding id as provenance.
- Always triage the `Sync Checklist (CONSISTENCY drift, non-blocking)`. Correct verified
  in-scope wording, naming and documentation drift as APPLY-SAFE. Use the same
  disposition rules for other items. Sync alone never triggers a round.
- Start the `triage.md` preamble with `**Mode**: plan` or `**Mode**: pr`.
  A chunk ledger adds `**Scope Hash**: <SCOPE_HASH>` immediately below it.
  Keep these ledgers in `temp/address-review-comments/<branch_slug>/scopes/<SCOPE_HASH>/<run>/`.
  Branch ledgers go under `temp/address-review-comments/<branch_slug>/<run>/`.

## Disposition classification (each finding gets exactly one disposition)

Choose the disposition first. Each maps to exactly one action. Consult
[goal relevance](code-review-guide.md#goal-relevance-admission), the applicable
review dimension, archived decisions and the current task's explicit scope.
Keep evidence and source IDs even when several lanes refer to one cause.

| Action | Dispositions |
|---|---|
| `APPLY` | `valid-issue`, `partial`, `strengthen-with-test` |
| `REJECT` | `over-engineering`, `robustness-not-in-goal`, `claim-not-true`, `already-addressed`, `scope-change`, `violates-stated-goal`, `review-scope-violation`, `contradicts-archived-decision` |
| `FLAG` | `behavior-change-unverified`, `conflicting`, `requires-developer-decision`, a challenge to the factual premise of an archived decision |
| `HOUSEKEEPING` | `duplicate-root-cause`, `implementation-detail` |

Record canonical claims under their outcome. `WITHDRAWN` records a withdrawal in
the provenance table when applicable. Keep internal consolidation separate from
these outcomes. Each ledger is specific to a run.

### Automatic repair (APPLY — plan/pr land by default)

For an accepted issue, derive the smallest fix that preserves invariants.
Document whether the original proposal fits, needs changes or should be replaced.

- **APPLY-SAFE** covers verified, behavior-preserving changes such as clarifying
  a comment or adding a regression test. Use `strengthen-with-test` for a real
  coverage gap when current behavior is correct.
- **APPLY-BEHAVIOR** requires evidence of a reachable incorrect outcome. Fix the
  root cause of a `valid-issue`. Use `partial` when the problem holds but the
  suggested change would overreach, treat only a symptom, or violate a contract.
  If the safe choice depends on product or architecture judgment, escalate it.

### REJECT and FLAG

Give each rejection a compact entry with the claim, source lane, reason and
first-party citation. Give each flag full evidence, available choices, impact
and the decision needed. Neither action authorizes a code change.

- `claim-not-true` needs contradictory evidence. `already-addressed` points to
  the present implementation or plan text that already handles the issue.
- `over-engineering` includes `robustness-not-in-goal`. See dimension 8 for
  unnecessary fallback paths and speculative abstractions.
- `scope-change` quotes the locked goal and explains why the repair falls
  outside it. Retain `SUPPORTED` plus `deferred` for a real out-of-scope issue.
  Apply `violates-stated-goal` and `review-scope-violation` as specified above.
- `contradicts-archived-decision` cites the settled decision. If evidence
  overturns its factual premise, flag the challenge for the developer.
- `behavior-change-unverified` applies when a reviewer insists on changing
  manually verified behavior without proof and a test alone cannot settle it.
- `conflicting` covers mutually exclusive guidance. Present both sides.
- `requires-developer-decision` covers open product or architecture choices,
  including a "goal wider than origin" finding. Preserve both original texts.

### Internal consolidation (HOUSEKEEPING — recorded in the ledger only, not in the developer-decision section)

- `duplicate-root-cause` links every source to one canonical claim and action.
- `implementation-detail` covers plan details left to the implementer and code
  preferences with no actionable review dimension.

## Cross-lane adjudication

Verifying a single comment is only the foundation. With multiple lanes in parallel, the real author value lies between lanes:

- **Deduplicate by root cause**: when the same root cause is caught by multiple lanes, merge them into one adjudication and record the corroborating lanes; do not change the same problem twice, and do not list it twice in the report.
- **Recognize conflicts**: lane A wants X, lane B wants ¬X (or gives incompatible directions on the same spot) → escalate as `conflicting`, do not take sides privately.
- **Block scope expansion and over-engineering**: when a reviewer oversteps and pushes the plan/PR toward "bigger, more complete, more defensive", the author is the gate — **REJECT (recorded, not adopted)** as scope-change / over-engineering (not silent compliance), rather than accepting by default comments that "look more thorough".
- **Corroboration ≠ truth**: agreement across lanes is no reason to skip verification (shared misreadings exist), but agreement can weight investigation priority and confidence in valid-issue.

## Taking ownership of PR reviewer tests

Reviewer probes arrive as saved test-only patches in ignored round artifacts and may also remain in the working tree, including green probes
with no finding. Workspace selection follows [Parallel writes](../../orchestration/parallel-writes.md#reviews-and-investigations);
handoff follows the [probe test lifecycle](code-review-guide.md#probe-test-lifecycle).

Inventory each patch, its test paths/cases, claim or "no finding", command and red/green result. Also identify any reviewer additions still
in the working tree; distinguish them from owner changes before touching them. Red output alone neither proves the expectation correct nor
requires adopting the test. Independently reconcile the assertion with first-party behavior and the goal. To verify a claim, main may run retained
tests or apply a saved test-only patch, narrowly using the owner's agreed build outputs. Preserve other writers' changes.
This evidence step permits no production edits, assertion weakening or repair before unified adjudication.

The author chooses whether to adopt/rewrite each probe or leave its patch unadopted, recording the choice and reason in triage.md. Apply
[code-review-guide "Never pad coverage with a tautology"](code-review-guide.md#verification-boundary-prove-behavior-suspicions-with-tests-do-not-run-quality-gates)
and "Probe test naming and ownership" to adopted tests. For APPLY, prove the root cause fixed using the original probe or an independently
justified replacement regression, narrowly confirming red turns green. Never manufacture green by deleting valid assertions, skipping tests or
mocking out the behavior; a wrong assertion needs first-party evidence and a triage explanation. Leaving the original patch unadopted does not
remove this repair-evidence obligation.

Every probe ends in one of these recorded states:

- **adopted**, committed green as a normal test or integrated into an existing test;
- **unadopted**, saved with its assertion, output and reason in ignored evidence; record whether test additions remain for further verification.

This applies to green probes, non-APPLY claims and probes with no finding as well. A red FLAG probe stays unadopted evidence for the developer;
committing it red or rewriting it to choose behavior would decide for them. A probe's disposition cannot manufacture green for an admitted
APPLY problem, and scoped runs never adopt a patch outside the chunk's test allowlist.

PR mode uses `commit-and-push` for adopted tests together with the repair, or alone when there is no APPLY. Check explicit hunks and new files,
prove adopted tests entered the commit and same-name remote branch. Report retained uncommitted probes separately. `--no-commit-and-push` leaves adopted tests
explicitly awaiting commit. Keep required patch evidence in ignored artifacts.

## Landing and boundaries (principles)

> The concrete execution steps (repair by group, run verification, commit-and-push per group, recheck the worktree) are in the pseudocode of the `address-review-comments` skill; this section only sets principles.

- Land only verified APPLY classes; the author fixes the finding's **root cause**, not the reviewer's literal patch. Reviewer and author may both judge from their own context; the follow-up review accepts the patch's evidence, goal, and invariants, not whether the author obeyed the earlier suggestion.
- **FLAG classes are never landed automatically** — their disposition belongs to the developer, and the author neither adopts nor rejects them on the developer's behalf.
- Landing any repair must not reactivate items already FLAGged (or consolidated), introduce new internal conflicts, or needlessly enlarge the change surface (minimal change).
- Follow `commit-and-push` for authorized per-group delivery unless
  `--no-commit-and-push` is set. Use an explicit `<branch>:<branch>` refspec to
  `origin`. Respect the protected-branch guard and verify the remote tip.
