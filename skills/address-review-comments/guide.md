# GitHub review lane judgment

Use this guide for branch PRs in Pass 0a. A GitHub review describes a PR diff.
A whole-file chunk has its own manifest and history, so a GitHub lane cannot
provide scoped evidence. Apply the shared [Review Response Guide](../_mahjong/docs/guides/review-response-guide.md)
to all claims after transcription.

## Round identity

Group inline comments and outstanding review bodies by their anchor commit.
A rerun on the same commit can add or edit findings. Compare IDs, update
timestamps, anchored positions and content digests. Pair `original_commit_id`
with `original_line` when available. GitHub's current `line` can move after
a push even when the original comment is unchanged. Thread replies carry
`in_reply_to_id` and are excluded so an author's own reply cannot open a round.

Select the anchor with the latest activity across both streams. Inline updates
use `updated_at` or `created_at`. The review-body timestamp is `submitted_at`.
An edited body on an older anchor can therefore be missed if another anchor has
later activity. On the selected anchor the digest still detects body changes.

Record per-item digests in `source.json`. Exclude unchanged items from completed
rounds on that anchor. Preserve unfinished items and reopen edited ones. With
older ID-only records compare the original batch's digest. Removing an item
alone should reuse the completed round without reposting its remaining items.

## Coverage and verdict

Discard `head-moved` results. A push between the two HEAD reads invalidates
the fetched snapshot. When the latest comment anchor is older than HEAD,
distinguish a clean re-review from missing coverage. `cleanReviewAtHead`
requires a review event at HEAD and no outstanding group there. Unfinished
older comments still need an author decision.

The `reviews` command excludes the author and reports `headHasReview`
separately from `pendingReviewers`. A reviewer covering at least two distinct
commits is recurring. `coveredAtHead` requires an actual review on HEAD and
no recurring reviewer behind. An empty pending list alone proves nothing.
The `verdict` command checks the latest relevant review on HEAD, ordered by
submission time and then review ID. A posted ledger records the author's
decision. A reviewer's approval is a separate signal.

Check both inline comments and review bodies. Even with zero inline comments,
a body can contain findings under `Suppressed comments (N)`, `Previously missed (N)`
or `Open (N)`. Use the script's classification in this order.

1. Ignore withdrawn `DISMISSED` reviews. Keep `CHANGES_REQUESTED` even with
   an empty body. Preserve findings despite an approval heading.
2. Empty `COMMENTED` events carry no verdict. Human `APPROVED` reviews can
   stand on state alone unless the body contains conflicting verdict markers.
3. For machine verdicts inspect all unfenced headings, including headings below
   a review overview. Require a complete `🟢 Approval recommended` or
   `Approval recommended` heading and no conflicting verdict. Treat
   `🟡 Changes recommended`, `🔵 Needs a closer look`, unknown verdicts and
   conflicts as outstanding. Quoted examples in code blocks have no authority.

Transcribe outstanding rounds with `Not Ready`. Repeated claims can reappear
as new findings in later rounds. Recheck their evidence against the current
tree and consult prior decisions for the same target.

## Delivery and completion

The local branch controls the directory slug even if the remote branch name
differs. Require a checked-out branch and a single safe lane name. Reserve
`scopes` for chunk storage. Use the original round directory for every write.

With authorization, reply to the individual inline threads and post the complete
ledger as a separate PR comment. The thread keeps each decision with its claim.
The ledger preserves the cross-lane reasoning. A successful reply records its
URL in `replied.json` to avoid duplicates on retry. Only successful ledger
publication writes `triaged.json`. A missing, malformed or URL-less marker
leaves the round unfinished. A transcribed `review.md` alone cannot prove
verification, repair or delivery.

Before posting, check for credentials and local paths, including GitHub tokens,
home-relative paths, temporary directories, file URIs, drive paths and network
shares. Use repository-relative citations. Stop on a leak or an oversized
ledger. Do not auto-redact or truncate the REJECT and FLAG entries. Seek a
safe publication decision from the developer.

## Per-lane unique claim count

Count each canonical root once after deduplication. A claim raised by one lane
increments that lane's unique count. A claim shared across lanes increments
only the total. Count all dispositions, including rejections. This measures
overlap between perspectives independently of the author's ruling.
