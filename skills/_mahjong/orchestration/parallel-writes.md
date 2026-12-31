# Parallel writes

Use this guide when separate tasks change one repository concurrently. The
coordinator gives every worker the absolute path to this guide and the relevant
ownership map. Preserve the same contract through handoffs and resumes.

## Before parallel work starts

Assign independent acceptance items and disjoint write areas. Record dependencies,
the order of integration, and who can authorize changes to the map. Workers may
subdivide only their own area when delegation is authorized. Tell every affected
owner before a new assignment takes effect.

Use a shared feature branch for independent paths when the assignment permits it.
Resolve the placeholders below before dispatch.

```text
Guide: <absolute path to skills/_mahjong/orchestration/parallel-writes.md>
Checkout / branch / immutable base: <path> / <branch> / <SHA>
Acceptance: <items and checks>
Ownership: <worker> owns <directory/** or exact files>
Shared files: <path>, <sole writer or lock owner>, <grant order>
PR peers: <task or PR>, <owner>, <verifier>, <reviewers>
Checks: <commands>, <output directories>, <device or build slot if needed>
Integration: <agent>, <merge, stack or rebase order>, <conflict owner>
Commit access: <agent or grant order>
Cleanup: <agent>, <paths>, <checkpoint>
```

## Shared files and Git operations

Before touching the same file, even across worktrees, exchange paths, heads and
intended edits. Give each shared file a sole writer or name a lock owner who
grants one writer access at a time. Use the same rule for generated files,
lockfiles and schemas. Record the holder and wait for an explicit grant.
Report completed edits and release the file before the next grant.

Serialize changes to the Git index. Name one committer or agree on an order
with the integration owner. Stage only owned paths or hunks, inspect the staged
diff and preserve other writers' changes. Avoid shared stash operations,
resets and cleanup of another owner's work. If unexpected overlap appears,
stop editing that path, preserve both versions and report the conflicting
changes to the file owner and integration owner.

## When worktrees are needed

Use separate author worktrees when heavy overlap, clean-tree checks or build
outputs prevent independent work in one checkout. Use `worktree-new` where
applicable. Record the checkout, owner, branch and immutable base. The
ownership map still applies across worktrees.

Keep writable build outputs local to the designated checkout. For a Cargo
workspace that uses a shared target, use `CARGO_TARGET_DIR=<worktree>/target`
consistently and align coverage output where appropriate. Serialize builds
sharing outputs, profiles, devices or other exclusive resources. When using
build slots, the coordinator supplies the exact paths and capacity. Acquire
a slot atomically, record its owner and expiry, and release only your own
lease on success or failure. Verify ownership before reclaiming a stale slot.

## Reviews and investigations

Use the author's existing worktree for review. Perform read-only investigations
in an existing idle checkout. Do not create scratch clones or worktrees for
review. A fix requires a separate authoring assignment. Keep probes isolated
from live systems and coordinate focused runs with the author so that gates
measure the intended committed head.

Only `review-pr` may authorize reviewer test edits. Follow the
[probe test lifecycle](../docs/guides/code-review-guide.md#probe-test-lifecycle).
For a chunk, write exclusively within `SCOPE_TEST_FILES`. If the allowlist is
empty, preserve read-only access. Before writing, agree on exclusive test paths
and check for in-progress probes. Keep logs, evidence and patches in the ignored
round directory for this reviewer and scope. Never inspect another reviewer's
round history. Hand the author exact paths and results, including retained
probes and any unresolved claims.

## Integrate deliberately

Record the strategy and dependency order before integration.

- **Merge** independent branches from a common pinned base in the agreed order.
- **Stack** dependent changes on the parent and restack after it moves or lands.
- **Rebase** onto the recorded integration target using `rebase-origin-main`,
  updating dependents only after their parent.

The integration owner performs Git operations and consults affected owners
about behavioral conflicts. Escalate unresolved ownership or goal changes
to the coordinator. Verify that integration preserved each assignment.
Run required checks and reviews against the same final head. Obtain fresh
evidence after a fix, integration or rebase changes it. Respect existing
authorization, outstanding FLAG decisions and explicit merge holds.

## For workers

Read the ownership map before editing. Request changes to it through the
coordinator. Report changed paths, head, checks, outstanding grants and blockers.
Send each new reviewable head to the assigned verifier and reviewers as directed.
Follow the [Mahjong communication guide](../docs/mahjong-communication-guide.md#verdicts-and-results)
for verdicts and evidence. Report missing or replaced peers to the coordinator.

## Clean up after integration

After the agreed checkpoint, archive required evidence outside the checkout
and verify that work is committed, published and integrated by content.
Use `worktree-close` from outside the target worktree when authorized. Retain
dirty, unpublished or still-needed worktrees. Preserve remote branches unless
deletion was requested.

Release owned leases. Remove only temporary build outputs you created and
have confirmed are inactive. Record retained paths and worktree status.
Keep other owners' outputs intact.

## Repository status reports

When assigned to monitor a PR, report meaningful transitions such as review
readiness, CI completion, conflicts, merge or an upstream change affecting
the assignment. Include the repository, PR number, exact head, status and next
action. Follow the assignment's reporting and completion instructions.
