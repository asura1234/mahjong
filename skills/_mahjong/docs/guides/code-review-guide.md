# Code Review Guide

Review committed code against the locked goal. In branch mode use `git diff <base>...HEAD`
excluding `plans/**` and `docs/plans/**`. Resolve an explicit base or origin's symbolic
default with the shared repository context. Never guess a default branch.
Check the contracts, callers, tests and architecture relevant to the change, from module
boundaries down to individual types and functions. Apply the language conventions of
the target project.

## Review context: existing behavior is a verified baseline

Treat verified behavior and recorded design decisions as evidence. A clean review is
a valid result. Before asking for a behavior change, show a reachable input and an
incorrect result. For dimensions 2, 3 and 7 write and run a focused test, or reproduce
the problem in an isolated instance built from the reviewed commit. A passing test
withdraws the suspicion for that input. Leave exhaustive timing combinations to QA.

Read `.locked-goal` and `.locked-non-goals` at branch level. If a plan is supplied,
compare them with its `## Goal` and `## Non-Goals` verbatim. Stop on a missing lock
or mismatch and have the author prepare the context with `pr_goal_context.py`.
Only the developer can change those commitments. Never infer them from the diff,
commits or PR description. Check for implementation drift from archived decisions.
If new facts invalidate a settled premise, report a brief premise challenge for the
developer. Keep the original decision in force until the developer rules.

## Review scope

`review-pr --scope <FILE_LIST|chunk.json>` selects a whole-file chunk.
In Round 1, review the complete committed contents of its files across all nine
dimensions against the locked assignment. Read dependencies only for evidence.
Findings must refer to chunk files. For dimension 6, check the assignment boundary.
Existing code in the chunk does not constitute another PR purpose to size or split.
Exclude unrelated branch changes.

In Round 2 and beyond, review only unresolved items, the author's per-file delta
since this lane's last review, its direct consequences and coverage explicitly
left unfinished in Round 1. Dimensions 2, 3 and 7 need failing probes restricted
to the chunk's dedicated test allowlist or equivalent isolated reproduction
evidence. Other dimensions are read-only.

Use the same manifest and hash on both sides. Read only the assigned lane's rounds
under `temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/`. A plain file list has one
path per line, with blank lines and comment lines ignored. JSON can be an array of
paths or an object with `files` and optional `test_files`. The latter defaults to
dedicated `*_test` paths in `files`. An explicit empty array permits no probes.
An explicit test path becomes part of the chunk and may be absent on the first
commit. Require every other file and at least one committed file in Round 1.
Use `SCOPE_SNAPSHOT` from this lane to compare later committed file contents.
Stop on missing or corrupt history. Never fall back to the branch diff.
The full format and manifest rules are in review-pr/SKILL.md.

All changes under `docs/plans/**` are excluded from code review scope: they do not enter the diff snapshot / delta, the touched-file
set, findings, the sync list, or the PR single-purpose judgment. The linked plan may still be read explicitly via `review-pr --plan`, but only as
input for the locked goal, non-goals, and archived decisions; the reviewer does not review, comment on, or request corrections to the plan file
itself. If there are no other committed changes after excluding `docs/plans/**`, there is no code to review.

Review is premised on "goal-relevance admission" and is not limited to changed lines in the diff. Reading touched files, direct callers, and contract dependencies serves to judge the owner, invariants, and impact of the goal-related implementation; it does not thereby grant general audit authority over the whole file or module.

For example:
- the diff adds a new method to a service, but that service already has 30 public methods with responsibilities spanning three domains → suggest splitting
- the diff modifies state management in some store/state layer, but it carries computation that belongs to the business logic layer → suggest pushing it down
- the diff adds a parallel state manager, but an existing store already has a similar mechanism → reinventing the wheel

Being in a touched module alone gives no reason to request changes.

## Goal-relevance admission

**Before** chasing a candidate, writing a probe, delegating an investigation, or outputting a finding or sync item, first establish from first-party context:
which locked-goal requirement it relates to, or which dependency / invariant that feature requires; and what concrete consequence not handling it would have for that requirement.
Note both briefly in the candidate's Impact. The same applies to architecture, maintainability, logging, and wording sync; structural problems are not required to fabricate a runtime reproduction.

**Goal relevance intersects with the round boundary**: diff coverage, the delta, unclosed prior-round findings, prior APPLYs, and incomplete coverage
cannot expand the locked goal. A file having been changed, a small fix, a red test, or multi-lane agreement each provide only their own facts and cannot supply goal authorization.
Paths are not the admission rule: a shared helper not named by the goal may still be chased if it genuinely breaks a contract the feature requires; an unrelated defect in the same file may not.

Dimension 6 is the only scope-visibility exception to goal-relevance admission: identify each out-of-goal change slice against the locked goal, verifying only its
paths / hunks, independent purpose, cumulative implementation and validation cost, and blast radius, without turning it into a correctness, architecture, or quality review of the second purpose's internals.
Changes for the same incidental purpose across commits / deltas are measured together and cannot be split into multiple `XS` to evade sizing. `XS` / `S` slices are allowed to stay with the main PR under the
Good Samaritan rule, written into the sync list as CONSISTENCY drift; `M` and larger slices are written into new issues as
SUBSTANTIVE findings, whose possible fix explicitly recommends the developer invoke `split-pr`, and they yield the split Abandon verdict
(see "Three verdicts"). An incidental fix having blocked the main goal
is strong evidence supporting Good Samaritan, but not a necessary condition, and it does not change the size thresholds. None of these comments rewrites the locked goal,
nor grants the reviewer permission to keep chasing or to demand fixes to out-of-goal code.
Keep unrelated observations in the file-only Areas Explored This Round, if needed.
They cannot affect readiness, author work or future rounds. Report tooling failures
separately. Incomplete coverage cannot yield Ready.

An incremental round first rechecks goal relevance of unclosed items: apart from dimension 6, your own out-of-scope findings are recorded as `withdrawn`; accepting the author's
scope rejection is recorded as `rejected`. Prior-round dimension 6 issues are re-sized by the current cumulative slice: split out / deleted → `satisfactory`;
shrunk to `XS` / `S` → close the prior SUBSTANTIVE item and record the current drift in the sync list; only if still `M` or above is it carried forward, re-raised, and the split Abandon stands.
A prior APPLY does not modify the goal, nor does it make another failing input in an unrelated subsystem eligible for reopening; only new evidence of actual goal impact or
an explicit scope change by the developer may bring it back into consideration, and it must still satisfy the round boundary. After closing out-of-scope items, recompute the conclusion from the remaining qualifying items and real coverage;
"reviewed only the incidental fix and found nothing" cannot count as completed goal-related coverage.

## Three verdicts

| Verdict | Meaning |
|---|---|
| `Ready` | Due coverage is complete and all blocking findings are closed. |
| `Not Ready` | An in-scope substantive issue remains and can be addressed locally. |
| `Abandon` | The current approach cannot be merged as proposed. |

Use the exact PR variant `Abandon (dimension 6: multi-purpose, split with split-pr)`
when a separate purpose of size `M` or larger is the sole reason for abandonment.
If another reason also applies, use plain `Abandon`. A split requires the developer's
decision and `split-pr`.

A prior item closes when its root cause is fixed (`satisfactory`), the author's
evidence establishes `rejected`, or the reviewer records `withdrawn` with evidence.
An `UNPROVEN` behavior concern or a sync item alone neither prevents Ready nor
triggers another round. Other dimensions require first-party evidence and no
proof marker. Having no new findings cannot substitute for complete coverage.

## Convergence: SUBSTANTIVE vs CONSISTENCY

Review the full branch diff or complete chunk in Round 1. From Round 2 on, review
only unresolved findings, the new delta, its direct consequences, and coverage
explicitly recorded as unfinished in Round 1. Never reopen reviewed, unchanged code
to look for more issues. Keep the original source number and location across rounds.
A locally fixable issue stays Not Ready regardless of the number of rounds.

- Put SUBSTANTIVE findings in `New Findings and Recommendations`. For behavior
  claims in dimensions 2, 3 and 7, only proven issues block readiness.
- Put CONSISTENCY drift in `Sync Checklist (CONSISTENCY drift, non-blocking)`.
  Include wording, comments, names, documentation and dimension 6 `XS` or `S` slices.

Read every entry in `TRIAGE_LEDGER` for the same mode and branch or exact chunk,
oldest first. Ledgers cover individual runs. The latest decision for a location and
root cause wins. Verify APPLY fixes. Respect REJECT unless new evidence warrants
a premise challenge. Leave FLAG with the developer. Avoid duplicating consolidated
items. Reviewers read their own round history only. The author combines evidence
from independent lanes.

## Clean Architecture principles

Use the target repository's architecture documents, actual imports, callers and
tests to identify owners and dependency direction. Keep interfaces narrow, avoid
speculative abstractions and preserve failure causes at the responsible boundary.

- The full checkpoints and severity for over-engineering, excessive fallback, and branch proliferation all belong to [dimension 8: Over-engineering and branch proliferation](#8-over-engineering-and-branch-proliferation). The architecture dimension only judges owner, layering, boundaries, and dependency direction, and does not report the same root cause as dimension 8.
- Concrete DRY findings likewise belong to dimension 8.
- The architecture principles that "require removal" (defensive fallback, superfluous abstraction, pre-built extension points, deprecation transition periods) land in code review as dimension 8's "remove the superfluous path" direction, and never produce an "add a fallback" finding.

## Review dimensions

Keep dead-code inventory, lint checks and item-by-item plan acceptance in their
own workflows. Record each root cause under a single dimension.

### 1. Architecture and design

This dimension only reviews owner, layering, module boundaries, and dependency direction. Technology choice belongs to plan review; duplicate methods, duplicate behavior paths, and unnecessary complexity within the same owner belong to dimension 8, and the same root cause must not be reported twice. Only when a duplicate mechanism also breaks an owner or module boundary is that boundary root cause reported under this dimension.

Checkpoints:
- whether new units sit in the correct architecture layer (business logic / state / view / infrastructure)
- whether module boundaries are broken (against actual imports and call sites, and the repository's architecture sources of truth)
- **whether visibility is minimized** — whether new symbols are narrowed to the smallest scope that satisfies current callers
- whether dependency direction is correct

Internal severity
- business logic placed in the view/state layer and not simply movable → **Abandon**
- circular dependency → **Abandon**
- breaking an existing module boundary → **Abandon**
- a public symbol that can be narrowed to module-internal → **Not Ready**
- a trend of module responsibility bloat → **Not Ready**

### 2. Correctness

Checkpoints:
- empty-value handling: `None` / `Option` / `Result` / empty collections
- boundary conditions: off-by-one, empty input, oversized input, concurrency
- state management: whether transitions are complete, whether illegal states exist
- resource management: whether streams, connections, subscriptions, child processes, PTYs, and file handles are released correctly
- error handling: whether errors are silently swallowed
- concurrency safety: race conditions, async/thread safety

A correctness finding that would **change existing runtime behavior** must follow "Review context: existing behavior is a verified baseline" — give a reachable input + wrong output proving the current behavior is actually wrong. **The preferred form of proof is writing a test and running it red** (see "Verification boundary"), recording the test name + test file relative path + the observed failure as evidence; if you cannot get a red run, or it only turns red by changing the implementation, withdraw the suspicion and do not make it a behavior-changing finding; if only a real running app shows it, prefer proving it with an isolated application run, otherwise mark it `UNPROVEN` per "Verification boundary".

Internal severity
- certainly causes a crash or data loss → **Abandon**
- a race condition that may cause intermittent crashes → **Abandon**
- incomplete boundary conditions that do not affect the main flow → **Not Ready**
- error handling could be more precise → **Not Ready**

### 3. Security

Checkpoints:
- hard-coded keys, tokens, passwords
- SQL/command injection, XSS
- sensitive information stored in plaintext
- unnecessary permission requests
- sensitive information in log output

Internal severity
- any security vulnerability → **Abandon**

### 4. Log coverage

Use the module's logging conventions to reconstruct user operations, key state changes,
results across boundaries and the causes of failures.

Principles:
- Each business event is recorded once by the single responsible layer closest to its owner; layers along a call chain must not record the same fact repeatedly.
- Log density is determined by the information value of the event, not by function length, entries, exits, returns, or branch count.
- If control flow can only be understood through a mass of play-by-play logs, simplify the control flow first rather than adding logs.
- A recoverable external failure must keep its cause and necessary context at its responsibility boundary; an internal invariant violation must fail fast and must not be logged and then continued.
- Pure computation, simple reads, and pure presentation produce no routine logs.

Internal severity
- a key business event or recoverable failure lacks diagnosable evidence → **Not Ready**
- the same event recorded repeatedly by multiple layers, or logs degenerated into a function play-by-play → **Not Ready**
- an impossible state logged as an error and then execution continues, instead of failing fast → **Not Ready**
- the original `cause` / source error discarded when raising a new error → **Not Ready**

### 5. Naming and comment quality

Function names, type names, and field names are documentation in themselves. Names should be descriptive enough that a reader knows what something is, what it does, what it accepts, and what it returns without reading a comment. Any comment that only describes "what this is", "what it does", "what the parameters are", or "what it returns" — when the name already expresses this — is redundant and should be deleted. This rule applies to functions, types, fields, and the parameter/return sections of doc comments / docstrings.

**Redundant comment examples:**

```rust
// Checks whether the element is selected
fn is_element_selected(element_id: &str) -> bool
```
```rust
// Set of currently selected element IDs
selected_element_ids: HashSet<String>
```

**There are only three legitimate reasons for a comment to exist:**
1. **Design decision** — explains why this approach was chosen over a more obvious one; the comment must be self-explanatory and cannot merely cite a decision number in a plan
2. **Domain knowledge** — business rules or industry conventions that a reader without engineering context cannot infer from the code
3. **Pitfalls and warnings** — non-obvious side effects, timing dependencies, platform behavior differences; things you only know after getting burned

Code comments must not depend on plan-file context. Plans may be archived, deleted, or rewritten after execution; code lives on. Comments like `// Decision 11 / 14: ...`, `// per plan Q2=B ...`, `// Phase 3 ...` shift the cost of understanding onto external documents; review should require them to be rewritten as a complete reason.

```rust
// The kernel may deliver a PTY read of zero bytes before the child exits; treating it
// as EOF here drops the child's final output. Only `waitpid` reporting exit is the real
// end of the stream, so keep draining until then.     ← pitfalls and warnings
```

Criterion: after reading the comment, look at the name again; if the comment provides no information beyond the name, it is redundant.

Repository convention: all new comments are written in **English**.

**Spelling must be correct**: English words in function names, parameter names, type names, and variable names must be spelled correctly. Common mistakes such as `recieve` → `receive`, `seperate` → `separate`, `occured` → `occurred`, `lenght` → `length`.

Internal severity
- redundant comments (including parameter/return doc sections) → **Not Ready**
- comments that only cite a plan decision number, issue number, or option code name without explaining the reason next to the code → **Not Ready**
- spelling mistakes → **Not Ready**

### 6. PR single purpose

The PR's single purpose is defined by the locked goal and is not re-derived from the diff, commits, or PR description. First split the committed diff, with
`docs/plans/**` excluded, into two kinds: changes that serve the locked goal and its necessary dependencies / invariants, and out-of-goal change slices that can be
independently reviewed, merged, and reverted. Tests, docs, necessary refactors, or direct invariant fixes are not a second purpose as long as they genuinely serve the
locked goal; conversely, code being useful, tests passing, or living in the same file cannot turn an independent purpose into an in-goal one.

Every out-of-goal slice must become a review comment, but dimension 6 reviews only its scope identity and size, not the internal quality of the second purpose:

- Assess understanding, implementation, review, and validation cost plus risk / blast radius using the target project's size scale (XS/S for small local work, M or larger for independent changes requiring material implementation or validation); LOC and file count are only signals.
- The same incidental purpose is assessed cumulatively across commits, files, and later deltas; it cannot be artificially split into several small slices.
- `XS` / `S` → write into the Sync Checklist, one line stating path:line, the out-of-goal purpose, the size tier, and evidence of its disagreement with the locked goal.
  This is a small fix Good Samaritan allows to stay with the main task; especially applicable when it once blocked the main goal,
  but "once blocked" is not a necessary condition. The comment only records scope drift; it does not require deletion or splitting and does not block Ready.
- `M` and above → write into New Findings and Recommendations, with internal severity **Abandon**; the Possible Fix recommends the developer
  invoke `split-pr` to split that purpose into an independent PR. The reviewer does not invoke the skill, move commits, or rewrite the locked goal.

An `M`-or-larger slice yields `Abandon (dimension 6: multi-purpose, split with split-pr)`: the PR is not merged as is, and splitting is the fix.
`XS` / `S` slices never yield Abandon. When another dimension independently yields Abandon, the verdict is plain `Abandon`.

Compare the goal with the originating plan or `.locked-origin` when available.
If the goal includes work the developer never requested, quote both texts in a
"goal wider than origin" finding. Hold Ready until the developer confirms or narrows
the goal. Re-lock via `pr --relock` with the question and verbatim ruling appended
to the origin. Size independent changes outside both texts as above.

### 7. Bug (unanticipated edge cases)

A bug is not a correctness problem (correctness is covered by unit tests), but **an unhandled, unanticipated edge case that causes the system to partially or completely fail**. Such problems usually occur at the user interaction layer: the code logic itself is right on the normal path, but under specific conditions the user ends up in an unrecoverable state.

Typical patterns:
- **Dead-end navigation** — a key or action moves to a view, but that view has no way back, no escape key, no exit mechanism of any kind; the user is trapped
- **Undismissable popup/modal** — a dialog or overlay appears, but there is no close action, clicking outside does nothing, Escape does nothing
- **Deadlock state** — the state machine reaches a state with no outgoing edges, and the user cannot trigger any action to recover to the normal flow
- **Irreversible destructive operation** — the user triggers a delete/reset with no confirmation prompt and no undo mechanism
- **Input loss** — the user edited content, and a resize, detach/reattach, or accidental navigation loses all input with no way to recover it

Inspection method:
- do a mental walkthrough of navigation, popups, and state transitions added or modified in the diff
- ask: "What can the user do in this state? If the answer is 'nothing', it's a bug"
- check that every new view/popup has an exit path
- check that every state of the state machine has at least one outgoing edge

A bug is "an unanticipated edge case causing failure", not a supposition. The mental walkthrough must land on a **concrete operation sequence that reaches the state** — if the walkthrough cannot produce a real path there, or the test written for it does not run red, it is a suspicion that cannot be proven under "Review context: existing behavior is a verified baseline": withdraw it if green; if only a real running app shows it, prefer proving it with an isolated application run, otherwise mark it `UNPROVEN` per "Verification boundary"; neither a green run nor an unproven suspicion becomes a behavior-changing Bug finding.

**Do not chain "combos" to "find something".** Code review assists development; it does not take over QA. A Bug finding should be a failure that occurs naturally in normal use; **deliberately orchestrated, order-dependent multi-step operation combinations built to force a failure** (such as "close A → drag to the edge in state B → reopen A → undo") should be suppressed — leave such deliberate multi-step timing combinations to the QA process; the reviewer must not invent them. The more deliberately orchestrated an operation chain is and the more it depends on a specific trigger order, the more likely it is the reviewer's imagination rather than something users will actually hit.

Reporting requirements (TDD principle):

When a bug is found, the review agent must provide all three of the following:
1. **Reproduction test** — actually write the test and run it narrowly to red (see "Verification boundary"), recording the test name + test file relative path + the observed failing assertion in the evidence. Hand off the test and result per "Probe test lifecycle". If you cannot get a red run, it is not a Bug finding
2. **Fix suggestion** — a concrete fix (which file to change, how, and why this way)
3. **Regression test** — how the test should turn green after the fix (the assertions expected to pass)

If the bug involves a user interaction flow (navigation, popups, state transitions), suggest unit tests covering the state machine/logic layer to verify the fix.

Internal severity
- the user is trapped and must force-quit the app → **Abandon**
- a destructive operation with no confirmation and no way to reverse it → **Abandon**
- an edge case that degrades functionality but has an alternative path → **Not Ready**

### 8. Over-engineering and branch proliferation

The goal is one strong, stable, unique happy path. The reviewer must stay skeptical of the current implementation and require every piece of complexity to prove that it serves the current locked goal, instead of treating complexity as robustness.

Principles:
- Choose the simplest form that correctly satisfies the current contract; the burden of proof for complexity lies with the implementer.
- One behavior has one owner, one source of truth, and one main path; duplicate abstractions, parallel state, and dual implementations must converge.
- Actively search for existing methods, services, helpers, and behavior paths with the same purpose. If the purpose is the same, reuse the existing capability; do not rebuild a copy under a new name.
- If the old capability serves a narrower scenario but the old and new needs share the same semantics, invariants, and reasons to change, upgrade or generalize the existing single owner
  so the old and new callers use it together; do not keep the old dedicated implementation and add a "new version" alongside it.
- Implementations that are only superficially similar in code but differ in semantics or reasons to change are not forcibly merged; generalization must reduce current duplication, not build a future framework.
- Two methods, condition chains, or transformation pipelines that do the same thing are duplicate paths even if they live in the same file, have different names, or each has only one caller;
  the reviewer should point out the single reusable owner and the direction of convergence.
- Abstractions, branches, fallbacks, retries, optional values, configuration items, and extension points must be backed by current, reachable, verifiable requirements.
- An edge case enters the main implementation only when it belongs to the current contract and occurs naturally; do not add special cases or local optimizations one by one for speculative scenarios.
- Degrading the post-failure state is allowed only when it still has clear value to the user; internal invariant violations and unrecoverable failures should fail fast at the single responsibility boundary.
- Temporary multiple paths must be explicitly named, have an owner and a deletion condition, and be removable as a whole; otherwise they must not coexist.
- This dimension only requires removing or converging complexity; it must not add defensive paths in the name of robustness.

Internal severity
- duplicate methods, duplicate paths, or unnecessary complexity that can be locally deleted / generalized / reused → **Not Ready**
- the same purpose has already formed parallel owners, dual implementations, or branch systems that cannot be locally converged → **Abandon**

### 9. Other

This only takes problems that satisfy goal-relevance admission, genuinely affect delivery, but cannot reasonably be placed under dimensions 1–8. When using this dimension, the observation or impact
must explain why none of the existing dimensions applies; if it is merely a naming preference, a style nit, plan completeness, a quality-gate responsibility, or an out-of-goal code observation
outside dimension 6, discard it outright; it cannot be stuffed into "Other".

Test quality belongs here when added tests violate "Never pad coverage with a tautology" below. This is a source-based judgment of assertions,
not the gate's numerical coverage check, and is therefore admitted despite the quality-gate exclusion above. It is a SUBSTANTIVE finding.

Internal severity
- an added tautological test with no meaningful behavioral protection → **Not Ready**
- a substantive problem locally fixable within the current diff → **Not Ready**
- a fundamental problem with first-party evidence that it cannot be locally salvaged → **Abandon**


## Guardrails

1. Understand the goal, the current implementation and its callers before accepting an explanation.
2. Verify claims about quantities, ordering, lifecycle and guarantees against code and tests.
3. Follow calls to their definitions. Quote file paths and line numbers for evidence.
4. Report uncertainty explicitly. Distinguish factual violations from preferences.
5. Limit writes to authorized test probes for dimensions 2, 3 and 7.
6. Prefer observed behavior and tests, then architecture contracts and official documentation,
   then statements in plans, PRs, commits and comments.
7. Explain the concrete impact and propose a fix where useful.
8. Keep reviewer lanes independent. Never read another lane's reviews or round artifacts.
9. Review implementation drift against the plan. Leave the plan unchanged.
10. Verify claimed commands exist and select the intended tests. A successful command
    selecting zero tests supplies no coverage evidence.

## Calibrating the adversarial posture (--devils-advocate)

Try to falsify each design assumption. Look for untested boundaries, unreachable
transitions, unreleased resources, hidden coupling and simpler alternatives.
Check your strongest counterargument against actual source and tests with the
same rigor. In a clean review, record what you challenged and how in the file-only
exploration section. The same scope, severity and proof rules apply.

## Verification boundary: prove behavior suspicions with tests, do not run quality gates

Use tests for runtime claims in dimensions 2, 3 and 7 only. All other dimensions
are read-only. Establish goal relevance and applicable round scope before writing.

### Do

- Add a focused case to an authorized dedicated test file. Preserve existing assertions.
- Use the repository's narrow test runner. For example, use
  `python3 -m unittest discover -s <test-dir> -p "<module>_test.py" -k <case>`
  for Python or `cargo test <case>` in an applicable Rust package.
- Inspect source, Git history and dependencies read-only. Confirm the test ran.

**Never pad coverage with a tautology.** A test added to meet a coverage threshold must assert observable behavior that a plausible bug would break:
**would this test fail if the line it covers were wrong?** A tautological test has assertions that cannot fail for any implementation of the behavior
under test, so it only executes lines. Asserting a value the test itself just set, recomputing the expected value with the same code under test
(asserting production with production), mirroring the implementation step by step, `assert!(true)`, accepting whatever the code currently outputs as a
snapshot without an independent judging oracle, or calling a function purely to touch lines does not count. Asserting the harness's own output, a
just-configured mock, or the same behavior under a different wrapper does not count as proof. Asserting only that a call did not panic or returned
`Ok` does not count when the behavior has observable output. If coverage cannot be met honestly, write a real behavioral test, delete dead or
unreachable code in an authorized authoring step, or report the gap. Preserve
the repository's coverage floor and exclusions.

**Review added tests against this rule.** Flag a tautology under dimension 9 with the test path and the assertion that cannot detect a plausible bug;
a green run or increased line coverage is not evidence of behavioral protection. This is a source-based test-quality finding, not a claim that
production behavior is wrong, so it does not require a red production-behavior probe. Apply goal-relevance admission and the current round boundary as
usual.

### Do not

- **Change any non-test file**: production code, configuration, build scripts, docs, and plan files are never touched. Adjusting the implementation to make a test go red is manufacturing your own evidence; the hypothesis does not stand.
- **Git write operations**: `add` / `commit` / `checkout` / `stash` / `rebase` are all forbidden. Hand off probe evidence per the lifecycle below.
- **Run quality gates or full suites**. Leave repository-wide lint, builds,
  coverage, formatting checks and live end-to-end suites to the author and CI.
  Use only focused tests and authorized isolated reproductions.

### Probe test naming and ownership

- The file name describes the module under test and the specific behavior/scenario, following the directory and suffix conventions of nearby tests; when a suitable file already exists and there is no parallel
  writer, prefer adding cases to it. Case names describe the input condition and expected behavior, so a maintainer who doesn't know the reviewer can understand them.
- Never put model names, reviewer/lane, dimension group, round, date, or temporary numbers into test file names, module names, or case names.
  For example, use `scoring_test.py` and `test_counts_the_winning_tile_once`.
  Names must match the actual assertions; do not invent behavior to fit the example.
- Parallel isolation relies on explicit file write ownership: the same main agent assigns non-overlapping test files before dispatch; an independent lane first checks
  existing probes in the working tree and does not contend when there is already a writer. When an independent file is needed, refine the name by a different real scenario, without a lane
  suffix or random number. When a test for the same behavior already exists, reuse and verify it; do not create a synonymous duplicate case.
- The mapping between lane, round, source, and test path is written only in this lane's review artifact; it does not pollute long-term test naming,
  and no new persistent ownership file is created.

### Probe test lifecycle

Workspace selection follows [Parallel writes](../../orchestration/parallel-writes.md#reviews-and-investigations).
Tell the author the exact test paths and intended cases before writing, and agree exclusive access to shared test files,
then run focused tests using the owner's agreed build outputs. Save a patch of only your additions (including untracked test files),
commands and red/green output in ignored round artifacts. Reviewers may leave their probe tests in the author's worktree for the author to run;
handoff does not require removing them or leaving the tree clean. Report the retained paths and cases, preserving every writer's work.
The author independently verifies the evidence and decides whether to adopt, rewrite or leave a probe unadopted.
Accordingly:

- **Do not overwrite another lane's probe.** Follow the explicit file write ownership from the previous section; when changing an existing test file, only add or remove your own cases, never others'.
- **Changing existing test files has a cost**: existing tests are part of the author's verified baseline. Deleting or weakening an existing assertion is not a review action; it is changing the baseline — only adding cases is allowed. If an existing assertion is wrong, report it with first-party evidence for the author to adjudicate and correct.
- **A green probe is not a finding.** If it runs green after writing, the current behavior is correct for that input: withdraw that suspicion and open no finding in any dimension for it. Record its saved patch and result in review.md "Areas Explored This Round / Tests Run" (this round's exploration areas / tests run); the author decides whether to adopt it.
- **Never leave a red test without a finding.** A red run must become a finding in the corresponding dimension, explaining which line holds the root cause.

### Proof and recording

Prefer a focused failing test. For interactions observable only in the application,
use an isolated instance at the reviewed commit with disposable data. Record the
steps, expected and actual behavior, and a relative report path with supporting
screenshots or traces. Avoid live accounts and shared data.

Start Evidence with `PROVEN: <test name> @ <relative test path> — <failed assertion>`
or `PROVEN: <case/step> @ <relative report path> — <expected vs observed>`.
Include source citations, the expected value and the actual result. Leave long
runner output in ignored round artifacts.

If neither route can prove a credible suspicion, use `UNPROVEN` and state impact
conditionally. This never justifies changing verified behavior or starting a round
on its own. A passing probe retires that suspicion. The author reruns focused
verification after repairs and follows the target's gate policy.

## Nitpicking versus real findings

The review agent must distinguish nitpicking from real findings. The severity mapping is defined by this guide; the review agent must not escalate or downgrade it on its own.

**The following is nitpicking (ignore or omit):**
- suggesting a replacement name when the current name is already descriptive enough
- suggesting optional logs, comments, docstrings
- proposing a tiny refactor that affects correctness neither when done nor when skipped
- suggesting error handling / empty-value fallback / fallback for a scenario that cannot happen, or whose failure is app-fatal (no meaningful degradation path) — the former should fail fast in place (`panic!` / `unreachable!` / an error returned at the owner), the latter should be allowed to crash at a reasonable boundary; demanding local fallback is reverse over-defense (note: when you find **existing** fallback of this kind, the direction is the opposite — make it a dimension 8 finding requiring removal)
- in branch mode, commenting on code the diff does not touch when no architecture issue is involved;
  in scope mode, commenting outside the declared chunk or outside a later round's closed delta boundary

**The following is not nitpicking (must be acted on):**
- any item in this guide's 9 review dimensions whose severity maps to Abandon
- broken tests or API mismatches
- correctness bugs
- security vulnerabilities
- severity mappings explicitly defined in this guide's 9 review dimensions

**Key principles:**
- This guide's severity mapping is final — do not escalate style preferences to Abandon, and do not downgrade Abandon criteria to Not Ready
- If a finding cannot map to dimensions 1–8, first verify it against dimension 9's strict admission; if it still does not qualify, it is nitpicking

## Output format

Use the [review artifact format](review-format.md) verbatim. Each finding gives
Location, Dimension, Observation, Evidence, Impact and an optional Possible Fix.
A bug needs a reproduction, proposed repair and regression test. Keep severity
internal until selecting the single verdict in Code Readiness. Never attach a
disposition, priority or severity label to a finding. Include the convergence trend
and render the developer response using the shared CLI.
