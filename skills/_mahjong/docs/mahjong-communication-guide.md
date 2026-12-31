# Mahjong communication guide

Send a message once when it changes what the recipient can do, decide or verify.
Use the channel and recipients specified in the assignment. The workflow applies
across agent providers and does not require a particular messaging service.

## Who needs the message

| Recipient | What to send |
|---|---|
| Developer | Product decisions, changes to the locked goal, authorization gaps and results |
| Coordinator | Completed assignments, dependencies, blockers, missing owners and unresolved conflicts |
| Author | Review results, probe evidence, exact failing inputs and proposed edits |
| Reviewer or verifier | The current head, required scope, readiness for another pass and access to evidence |
| Shared file or resource owner | Requested paths, intended work, access grants and releases |

If the assignment routes communication through a coordinator, use that route.
Otherwise coordinate shared work directly with the named owners. Never publish
internal review artifacts or send external messages without authorization.

## Peer coordination

For parallel writing, use [Parallel writes](../orchestration/parallel-writes.md).
Resolve file ownership and build access before editing or running shared checks.
For a handoff, include the task or PR, repository and branch, exact commit, verified
environment, evidence path and next action. Verify the prerequisite before reporting
that someone else can proceed.

For example, an author handing off a scoring fix can identify the new head, the
failing hand in the saved probe, the focused command that now passes and the
specific test path available for independent verification. For a chunk, include
the scope hash and the canonical manifest path. Keep reviewer lanes independent.

### Verdicts and results

Route each result to the PR owner and coordinator together where supported.
If the assignment has a single completion channel, use it once. Deduplicate
recipients and avoid forwarding a second copy. Use the task identifier until a
PR exists. Include the exact head and evidence path in the same message.

- Reviewers use the verdict spelling in [review format](guides/review-format.md),
  including the special split verdict. Link the round's `review.md`.
- Verifiers report `VERIFIED` only for a check that actually exercised the required
  behavior. Identify the selected tests, environment and evidence.
- Gate results use `PASS` or `FAIL` with the command and first actionable failure.
  A blocked run needs an explanation of the missing prerequisite.

A new push or rebase changes the evidence needed. Never repeat an earlier
verdict as if it applied to a different head. Keep detailed review text in the
artifact, with the skill's deterministic response in its designated chat.

## Blockers and decisions

Escalate once you establish that you cannot proceed independently. Identify
the blocked action, exact failure, what you tried, what would unblock it and
the next action you will take. Keep working on independent items where possible.

The coordinator handles ownership disputes, unavailable peers, dependency and
integration changes, and conflicting verification results. Bring a developer
decision to the designated channel when an issue requires a new product choice,
a change to a locked goal, a disputed FLAG, or authority for an external or
destructive operation. State the options and consequences. Use a hard-blocker
marker such as `[waiting-on-you]` only if the workflow supports it and work
actually requires that decision.

## Replies and delivery

Reply in the original thread with the information requested. Distinguish a
confirmed delivery from a queued request. Check the receipt and follow the
provider's recovery instructions before retrying a failed send. If a peer has
been replaced, let the coordinator update the roster.

Use an interrupt only when continuing would cause damage or invalidate the
work. Send changed constraints as steering and routine requests through the
normal queue where supported. Record ordinary progress in the task log.
Avoid acknowledgements, repeated status, restating the brief and duplicate
finals. After a restart, recover the current assignment and last confirmed
state before resuming.

## Coordinator checklist

- Send the ownership map, exact base, verification criteria and artifact paths.
- Track decisions and blockers. Respect an active worker's isolation and use
  its reported evidence instead of inspecting its terminal.
- Report material transitions once. Include unresolved dependencies and make
  clear which head each result covers.
- Keep messages short, in English and free of secrets or unrelated local details.
  Write plain sentences and let the communication channel identify the sender.
