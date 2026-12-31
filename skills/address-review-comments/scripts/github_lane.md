# GitHub lane resolution

Run only from [Pass 0a](../SKILL.md#pass-0a--branch-github-lane-only) in
branch PR mode. Skip this procedure for `--scope`, explicit review files,
free-form files and plans. The GitHub lane is branch-only.

1. Use the PR number supplied by `--pr`. Otherwise look up the current branch
   and require exactly one open PR. Stop if resolution fails.

   ```sh
   python3 "$SKILL_DIR/../_mahjong/cli_extensions/pr_host.py" find --branch "$BRANCH"
   ```

2. With the resolved number, fetch both inline comments and outstanding review
   bodies. Check the exit code before reading JSON.

   ```sh
   python3 "$SKILL_DIR/scripts/github_review_lane.py" fetch --pr "$PR"
   ```

3. Handle the returned status before reading any round-specific fields.

   | Status | Action |
   |---|---|
   | `head-moved` | Discard the snapshot and fetch again. Stop if HEAD keeps moving. |
   | `no-comments` | Skip GitHub. With `--github` return zero claims without writing or posting triage. Otherwise continue with local lanes. |
   | `created` or `reused` | Use the returned `roundDir`, `source`, `reviewExists`, `anchor` and `head`. |
   | Other or missing | Stop and report the unexpected response. |

4. Stop when both `roundIsCurrentHead` and `cleanReviewAtHead` are false.
   The review does not cover the current tree. When `triaged` is true,
   handle the round like `no-comments`. A clean review on the current HEAD
   can leave an older unfinished round that still needs adjudication.
5. If `reviewExists` is false, read `source.md` and `source.json` from the
   selected round. Transcribe both streams into `review.md` following the
   [GitHub lane transcription specification](../references/github-lane-transcription.md).
   Reused rounds retain `baseRef` and `baseSha` in `source.json`.
   Stop if the required metadata is missing. Preserve the original anchor.
6. Pass `--review-file <roundDir>/review.md --mode pr` to the sanitizer.
   With `--github` use this file alone. Otherwise include compatible local
   branch lanes, excluding stale GitHub rounds. Continue with the normal
   verification and adjudication passes. Retain the round directory for
   authorized replies and ledger publication.
