"""Mechanical contract of github_review_lane: round identity, idempotency, and fail-closed before posting back.

The two things pinned here each correspond to a lesson learned in practice:
  - Idempotency must be judged by **content**. A machine review can rerun on the same commit, with the anchor
    unchanged but the comments new; comparing only the anchor treats the new round as "already fetched", and
    that round will never be dispositioned.
  - The ledger is a local artifact under temp/, while the PR is public. Block credentials and local absolute
    paths before posting, and refuse on a hit rather than auto-rewriting -- rewriting would make what gets
    posted diverge from the ledger.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import tempfile
import unittest
from unittest.mock import patch


SCRIPTS_DIR = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS_DIR))

import github_review_lane as lane  # noqa: E402
from github_review_lane import LaneError, branch_slug, round_identity  # noqa: E402


HEAD = "a" * 40
ANCHOR = "c" * 40

# The setUp stubs out lane.local_branch; to test the real one, grab it before that happens.
REAL_LOCAL_BRANCH = lane.local_branch


def _pr(head=HEAD):
    return {
        "number": 791,
        "headRefName": "feat/x",
        "headRefOid": head,
        "baseRefName": "main",
        "isDraft": False,
        "url": "https://x.invalid/791",
    }


def _mark_triaged(round_dir) -> None:
    """Mark a round as dispositioned in the exact shape `post_triage` actually writes."""
    lane.write_triaged_marker(Path(round_dir), {"pr": "791", "comment": "https://x/1"})


def _comment(cid, sha, created, body="Comment text", path="a.py", line=7, original_line=None):
    return {
        "id": cid,
        "user": {"login": "Copilot"},
        "path": path,
        "line": line,
        "original_line": original_line,
        "body": body,
        "created_at": created,
        "original_commit_id": sha,
        "commit_id": sha,
    }


def _patch_everywhere(case, name, value):
    """After the split, names like `_gh` are bound separately in several sibling modules; the stub must be
    applied to every module holding it, otherwise calls silently hit the real gh."""
    for module in (lane, *(sys.modules[m] for m in ("review_lane_core", "review_lane_rounds", "review_lane_github"))):
        if name in vars(module):
            case.enterContext(patch.object(module, name, value))


def _stub_base_revision(case):
    """tmp_path is not a git repo; the base OID and the local branch name each have dedicated test cases."""
    _patch_everywhere(case, "base_revision", lambda repo, name: (f"origin/{name}", "b" * 40))
    _patch_everywhere(case, "local_branch", lambda repo: "feat/x")


def _review_body(rid, sha, at, body, state="COMMENTED", login="Copilot"):
    """One entry of REST `pulls/<n>/reviews`: the body carries its own verdict line, and the only time is
    `submitted_at`."""
    return {"id": rid, "user": {"login": login}, "state": state, "commit_id": sha, "submitted_at": at, "body": body}


APPROVED_BODY = "### 🟢 Approval recommended\n\nNo blocking issues found."
CLOSER_LOOK_BODY = "### 🔵 Needs a closer look\n\nThe changes require final human review."
CHANGES_BODY = "### 🟡 Changes recommended\n\nThe scorer rejects a winning hand."
SUPPRESSED_BODY = (
    "### 🟡 Changes recommended\n\n"
    "<details><summary>Review details</summary>\n\n"
    "### Suppressed comments (1)\n\n"
    "**tests/scoring_test.py:207**\n"
    "* The cache check does not verify the score.\n\n"
    "- **Comments generated:** 0\n</details>"
)


def _fake_gh(case, comments, pr=None, posted=None, reviews=None, bodies=None):
    def gh(*args):
        if args[0] == "pr" and args[1] == "view":
            # The clean-rereview check in `fetch` fetches reviews once more; both field sets go through the same stub.
            if "reviews" in args[-1]:
                base = pr or _pr()
                return json.dumps({"headRefOid": base["headRefOid"], "reviews": reviews or []})
            return json.dumps(pr or _pr())
        if args[0] == "pr" and args[1] == "comment":
            if posted is not None:
                posted.append(args)
            return "https://x.invalid/791#issuecomment-1\n"
        if args[0] == "api":
            # The two endpoints must be routed separately: if the review-body path received inline comments,
            # they would be treated as bodies without a verdict line, and every test case would gain a phantom
            # round.
            return json.dumps(bodies or [] if "/reviews" in args[1] else comments)
        raise AssertionError(f"unexpected gh call: {args}")

    _patch_everywhere(case, "_gh", gh)


# Observed `ccr-overview-v2` layout: the verdict is not the first heading but one level below the title.
V2_BODY = "<!-- ccr-overview-v2 -->\n\n## Copilot review overview\n\n### {verdict}\n\nUnresolved issues remain."


def _verdict_gh(case, head, reviews):
    def gh(*args):
        if args[0] == "pr" and args[1] == "view":
            return json.dumps(
                {
                    "number": 791,
                    "headRefName": "feat/x",
                    "headRefOid": head,
                    "baseRefName": "main",
                    "isDraft": False,
                    "url": "https://x.invalid/791",
                }
            )
        if args[0] == "api":
            return json.dumps(reviews)
        raise AssertionError(args)

    _patch_everywhere(case, "_gh", gh)


def _reviews_gh(case, head, reviews):
    def gh(*args):
        if args[0] == "pr" and args[1] == "view":
            return json.dumps({"headRefOid": head, "reviews": reviews})
        raise AssertionError(args)

    _patch_everywhere(case, "_gh", gh)


def _review(login, oid, at):
    return {"author": {"login": login}, "state": "COMMENTED", "submittedAt": at, "commit": {"oid": oid}}


class GitHubReviewLaneTest(unittest.TestCase):
    def temp_dir(self):
        return Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()

    def setUp(self):
        _stub_base_revision(self)

    def test_scoped_ledgers_and_threads_never_reach_github(self):
        root = self.temp_dir()
        ledger = root / "triage.md"
        scoped = root / "temp/review-pr/feat-x/scopes" / ("a" * 64) / "github/round-01"
        scoped.mkdir(parents=True)
        calls = []
        _patch_everywhere(self, "_gh", lambda *args: calls.append(args))
        ledger.write_text("**Mode**: pr\n**Scope Hash**: " + "a" * 64 + "\n")
        with self.assertRaisesRegex(LaneError, "scoped"):
            lane.post_triage("791", ledger)
        ledger.write_text("**Mode**: pr\n")
        with self.assertRaisesRegex(LaneError, "scoped"):
            lane.post_triage("791", ledger, scoped)
        with self.assertRaisesRegex(LaneError, "scoped"):
            lane.reply_to_finding("791", "11", ledger, scoped)
        self.assertEqual(calls, [])
        self.assertEqual(list(scoped.iterdir()), [])

    def test_branch_slug_matches_review_skills(self):
        self.assertEqual(branch_slug("feat/x"), "feat-x")
        self.assertEqual(branch_slug("chore/slim_agent-skills"), "chore-slim_agent-skills")
        self.assertEqual(branch_slug(""), "_detached_")

    def test_latest_round_is_selected_and_recorded(self):
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [
                _comment(1, "old" * 13 + "o", "2026-09-17T01:00:00Z"),
                _comment(2, ANCHOR, "2026-09-17T02:00:00Z"),
                _comment(3, ANCHOR, "2026-09-17T02:00:01Z"),
            ],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["status"], "created")
        self.assertEqual(result["round"], 1)
        self.assertEqual(result["anchor"], ANCHOR)
        self.assertEqual(result["commentCount"], 2)
        self.assertEqual(result["latestAt"], "2026-09-17T02:00:01Z")
        source = Path(result["source"])
        self.assertTrue(source.is_file() and "Comment text" in source.read_text(encoding="utf-8"))

    def test_second_fetch_of_the_same_round_is_reused(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])

        first = lane.fetch("791", tmp_path, "github")
        second = lane.fetch("791", tmp_path, "github")

        self.assertTrue(first["status"] == "created" and second["status"] == "reused")
        self.assertEqual(second["round"], first["round"])

    def test_a_rereview_on_the_same_commit_opens_a_new_round(self):
        """A review rerun on the same commit: the anchor is unchanged, the comments are new.

        Comparing only the anchor would judge it "already fetched", and this round would never be dispositioned by
        anyone.
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])
        first = lane.fetch("791", tmp_path, "github")

        _fake_gh(
            self,
            [
                _comment(2, ANCHOR, "2026-09-17T02:00:00Z"),
                _comment(9, ANCHOR, "2026-09-17T03:00:00Z", body="New on rerun"),
            ],
        )
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(first["round"], 1)
        self.assertTrue(second["status"] == "created" and second["round"] == 2)

    def test_a_reresolved_line_does_not_open_a_duplicate_round(self):
        """After a push, GitHub re-resolves an inline comment's `line` against the new HEAD.

        That is not a content change: id, body, and `updated_at` are all untouched; the same finding just lands on a
        different line in the new tree. If the digest drifted along with it, a round of comments that had **already
        been adjudicated and replied to** would be reopened as a new round, and address-review-comments would then
        disposition the same findings again and post the ledger again.
        Observed: after one push, the `line` of this PR's two comments drifted from 44/212 to 47/223.
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z", line=44, original_line=44)])
        first = lane.fetch("791", tmp_path, "github")

        # Same comment; after the push `line` is re-resolved, while `original_line`, like the anchor, stays put.
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z", line=47, original_line=44)])
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(first["status"], "created")
        self.assertEqual(second["status"], "reused", "line-number drift is not a new round")
        self.assertEqual(second["round"], first["round"])

    def test_source_md_cites_the_line_in_the_anchored_commit(self):
        """The location must come from the same tree as the anchor, otherwise the heading line points to a location
        that does not exist at the anchor."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z", line=47, original_line=44, path="x.py")])

        result = lane.fetch("791", tmp_path, "github")
        source = Path(result["source"]).read_text(encoding="utf-8")

        self.assertIn("`x.py:44`", source)
        self.assertNotIn("x.py:47", source)

    def test_a_traversing_lane_name_is_refused(self):
        """The lane name is spliced directly into the artifact path, so traversal is refused -- not sanitized, since
        sanitizing would make the passed-in name diverge from the on-disk name."""
        for bad in ["../../outside", "a/b", "..", "/abs", "x\\y", "", "scopes", "name\n"]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])

                with self.assertRaisesRegex(LaneError, "lane name"):
                    lane.fetch("791", tmp_path, bad)
                self.assertTrue(not (tmp_path / "temp").exists() or not list((tmp_path / "temp").rglob("round-*")), "a refused lane must not leave any on-disk artifact")

    def test_the_default_lane_name_still_works(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["status"], "created")
        self.assertIn("/github/round-01", result["roundDir"].replace("\\", "/"))

    def test_lane_dir_uses_the_local_branch_not_the_pr_head_ref(self):
        """The artifact is used by address-review-comments' lane detection, which builds directories by local branch.

        With a fork checkout or a locally renamed branch, headRefName differs from the local branch; writing into a
        headRefName directory means writing somewhere nobody will glob, and this lane ceases to exist.
        """
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
            pr=_pr() | {"headRefName": "contributor-fork-branch"},
        )
        _patch_everywhere(self, "local_branch", lambda repo: "feat/local-name")

        result = lane.fetch("791", tmp_path, "github")

        self.assertIn("/feat-local-name/github/", result["roundDir"].replace("\\", "/"))
        self.assertNotIn("contributor-fork-branch", result["roundDir"])

    def test_detached_head_is_refused_not_silently_renamed(self):
        """A detached HEAD has no lane identity; it must not silently fall back to headRefName.

        `local_branch` is tested directly, not via fetch: the setUp is stubbing it out.
        """
        tmp_path = self.temp_dir()
        self.enterContext(patch.object(lane.subprocess, "run", return_value=lane.subprocess.CompletedProcess([], 0, "")))

        with self.assertRaisesRegex(LaneError, "local branch"):
            REAL_LOCAL_BRANCH(tmp_path)

    def test_a_clean_rereview_at_head_is_not_reported_as_unreviewed(self):
        """A reviewer can give a clean rereview on the current HEAD without any inline comments.

        At that point the inline comment group still sits on the old anchor. Looking only at `rounds` would judge
        "the reviewer has not seen this tree" and STOP, when it clearly has seen it and simply has no findings -- a
        clean rereview would then never be able to move the merge workflow forward.
        """
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
            reviews=[
                {
                    "author": {"login": "copilot"},
                    "state": "APPROVED",
                    "submittedAt": "2026-09-17T05:00:00Z",
                    "commit": {"oid": HEAD},
                }
            ],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertIs(result["roundIsCurrentHead"], False, "the inline comment group really is on the old anchor")
        self.assertIs(result["cleanReviewAtHead"], True, "but there is a clean rereview on the current HEAD")

    def test_no_review_at_head_is_not_a_clean_rereview(self):
        """With no review event at all on the current HEAD, it must not be treated as a clean rereview -- nobody has
        really looked at it."""
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
            reviews=[
                {
                    "author": {"login": "copilot"},
                    "state": "COMMENTED",
                    "submittedAt": "2026-09-17T02:00:00Z",
                    "commit": {"oid": ANCHOR},
                }
            ],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertIs(result["roundIsCurrentHead"], False)
        self.assertIs(result["cleanReviewAtHead"], False)

    def test_review_md_alone_does_not_mean_the_round_was_triaged(self):
        """`review.md` is written at transcription time, which happens **before** verification, adjudication, fixing,
        and landing.

        If the run STOPs midway on a FLAG or crashes, review.md is still there. Using it as the completion criterion
        would let a round of unadjudicated comments be treated as dispositioned and merged.
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])
        first = lane.fetch("791", tmp_path, "github")
        Path(first["roundDir"], "review.md").write_text("Transcribed, awaiting triage", encoding="utf-8")

        second = lane.fetch("791", tmp_path, "github")

        self.assertIs(second["reviewExists"], True)
        self.assertIs(second["triaged"], False, "transcribed only is not the same as dispositioned")

    def test_the_triaged_marker_is_written_only_after_a_successful_post(self):
        """A round that could not be posted is not finished; it must not leave behind a file claiming it is."""
        tmp_path = self.temp_dir()
        round_dir = tmp_path / "round-01"
        round_dir.mkdir()
        triage = tmp_path / "triage.md"

        # Post succeeds -> write the marker
        _fake_gh(self, [], posted=[])
        triage.write_text("**Mode**: pr\n\nClean ledger\n", encoding="utf-8")
        result = lane.post_triage("791", triage, round_dir)
        self.assertTrue((round_dir / lane.TRIAGED_MARKER).is_file())
        self.assertTrue(result["triagedMarker"])

        # Post fails (credential hit) -> must not leave a marker
        (round_dir / lane.TRIAGED_MARKER).unlink()
        triage.write_text("**Mode**: pr\n\nghp_" + "A" * 36 + "\n", encoding="utf-8")
        with self.assertRaises(LaneError):
            lane.post_triage("791", triage, round_dir)
        self.assertFalse((round_dir / lane.TRIAGED_MARKER).exists())

    def test_an_edit_on_an_older_anchor_is_not_ignored(self):
        """The round must be selected by **latest activity**, not by key insertion order.

        `setdefault` puts an anchor at the end only the first time it appears; appending or editing comments on the
        same anchor afterwards does not move it back. So `list(rounds)[-1]` would point at an anchor that appeared
        earlier, and new activity on the old anchor would be silently ignored -- and `content_digest` includes
        `updated_at` precisely to recognize edited comments, logic that would never even get to run.
        """
        tmp_path = self.temp_dir()
        older = _comment(1, ANCHOR, "2026-09-17T01:00:00Z")
        older["updated_at"] = "2026-09-17T09:00:00Z"  # edited, latest activity
        newer = _comment(2, "d" * 40, "2026-09-17T02:00:00Z")
        _fake_gh(self, [older, newer])

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["anchor"], ANCHOR, "should pick the group with the latest activity, not the last by insertion order")
        self.assertEqual(result["commentIds"], [1])

    def test_latest_anchor_still_picks_the_newest_round_normally(self):
        """In the regular case (each round has its own anchor, increasing timestamps) selection is unchanged."""
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [
                _comment(1, ANCHOR, "2026-09-17T01:00:00Z"),
                _comment(2, "d" * 40, "2026-09-17T02:00:00Z"),
            ],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["anchor"], "d" * 40)
        self.assertEqual(result["commentIds"], [2])

    def test_an_unusable_marker_is_not_completion_evidence(self):
        """The marker must prove itself by content: an empty file, truncated JSON, or an object missing `comment`
        does not count as finished.

        Looking only at `is_file()` would treat a half-written file as completion evidence, and that round's
        comments would from then on be subtracted from the delta.
        """
        for content in ["", "{", '{"pr": "791"}', "null", "[]"]:
            with self.subTest(content=content):
                tmp_path = self.temp_dir()
                _fake_gh(self, [_comment(1, ANCHOR, "2026-09-17T01:00:00Z")])
                r1 = lane.fetch("791", tmp_path, "github")
                Path(r1["roundDir"], lane.TRIAGED_MARKER).write_text(content, encoding="utf-8")

                self.assertIs(lane.round_is_triaged(Path(r1["roundDir"])), False)
                self.assertIs(lane.fetch("791", tmp_path, "github")["triaged"], False)

    def test_the_marker_is_written_atomically(self):
        """Write a temp file first and then `os.replace`, leaving neither a half-written file nor a temp file."""
        tmp_path = self.temp_dir()
        round_dir = tmp_path / "round-01"
        round_dir.mkdir()
        triage = tmp_path / "triage.md"
        triage.write_text("**Mode**: pr\n\nClean ledger\n", encoding="utf-8")
        _fake_gh(self, [], posted=[])

        lane.post_triage("791", triage, round_dir)

        self.assertIs(lane.round_is_triaged(round_dir), True)
        self.assertFalse(list(round_dir.glob("*.tmp")), "the temp file must already have been replaced")

    def test_round_anchored_at_an_older_head_is_reported(self):
        """Commits were pushed after the review ran -- no reviewer has seen the tree about to be merged."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])

        self.assertIs(lane.fetch("791", tmp_path, "github")["roundIsCurrentHead"], False)

    def test_round_anchored_at_current_head_is_reported(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, HEAD, "2026-09-17T02:00:00Z")])

        self.assertIs(lane.fetch("791", tmp_path, "github")["roundIsCurrentHead"], True)

    def test_no_comments_is_not_an_error(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [])

        result = lane.fetch("791", tmp_path, "github")

        self.assertTrue(result["status"] == "no-comments" and result["roundCount"] == 0)

    def test_round_identity_tracks_ids_and_latest_timestamp(self):
        identity = round_identity(
            [
                _comment(5, ANCHOR, "2026-09-17T01:00:00Z"),
                _comment(2, ANCHOR, "2026-09-17T04:00:00Z"),
            ]
        )

        self.assertEqual(identity["commentIds"], [2, 5])
        self.assertEqual(identity["latestAt"], "2026-09-17T04:00:00Z")

    def test_credentials_and_local_paths_block_the_post(self):
        for bad in [
            "token: ghp_abcdefghijklmnop0123",
            "See /Users/someone/work/repo/x.md",
            "url ssh://git@host:2222/a.git",
            "api_key = sk-xxxxxxxx",
        ]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\n{bad}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [], "on a hit, nothing must have been posted already")

    def test_every_github_token_prefix_is_blocked(self):
        """Miss one prefix and that whole class of token can be posted in the clear on a public PR."""
        for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"]:
            with self.subTest(prefix=prefix):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\n{prefix}{'A' * 36}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [])

    def test_oversized_triage_is_refused_not_truncated(self):
        """What gets truncated is exactly the trailing REJECT/FLAG, i.e. the part that most needs a record."""
        tmp_path = self.temp_dir()
        posted: list = []
        _fake_gh(self, [], posted=posted)
        triage = tmp_path / "triage.md"
        triage.write_text("x" * 70000, encoding="utf-8")

        with self.assertRaisesRegex(LaneError, "limit"):
            lane.post_triage("791", triage)
        self.assertEqual(posted, [])

    def test_empty_or_missing_triage_is_refused(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [])
        missing = tmp_path / "nope.md"
        empty = tmp_path / "empty.md"
        empty.write_text("   \n", encoding="utf-8")

        with self.assertRaisesRegex(LaneError, "does not exist"):
            lane.post_triage("791", missing)
        with self.assertRaisesRegex(LaneError, "empty"):
            lane.post_triage("791", empty)

    def test_a_clean_triage_is_posted_verbatim(self):
        tmp_path = self.temp_dir()
        posted: list = []
        _fake_gh(self, [], posted=posted)
        triage = tmp_path / "triage.md"
        triage.write_text("**Mode**: pr\n\n## APPLY\n\n- C1 ...\n", encoding="utf-8")

        result = lane.post_triage("791", triage)

        self.assertTrue(result["comment"].endswith("issuecomment-1"))
        self.assertTrue(posted and posted[0][:3] == ("pr", "comment", "791"))
        self.assertIn("--body-file", posted[0])

    def test_gh_failure_is_reported_not_swallowed(self):
        tmp_path = self.temp_dir()
        def boom(*args):
            raise LaneError("gh unavailable")

        _patch_everywhere(self, "_gh", boom)

        with self.assertRaises(LaneError):
            lane.fetch("791", tmp_path, "github")

    def test_base_revision_is_persisted(self):
        """The artifact's `**Base**` must be `<ref> @ <short-sha>`, which cannot be written if only refName is
        persisted."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")])
        result = lane.fetch("791", tmp_path, "github")

        self.assertTrue(result["baseRef"] == "origin/main" and result["baseSha"] == "b" * 40)
        recorded = json.loads((Path(result["roundDir"]) / "source.json").read_text(encoding="utf-8"))
        self.assertTrue(recorded["baseRef"] == "origin/main" and recorded["baseSha"] == "b" * 40)

    def test_a_rerun_round_renders_only_the_new_comments(self):
        """A rerun on the same commit: the new round contains only the comments added this time.

        Rendering the whole group would re-disposition and re-post every previously adjudicated finding -- the
        opposite of "disposition only the latest round".
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="Raised in round one")])
        first = lane.fetch("791", tmp_path, "github")
        # This case's premise is exactly the docstring's "previously adjudicated" -- make it concrete with the
        # disposition-complete marker. A half-finished round without the marker does not count as consumed; that has
        # its own dedicated test case.
        _mark_triaged(first["roundDir"])

        _fake_gh(
            self,
            [
                _comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="Raised in round one"),
                _comment(9, ANCHOR, "2026-09-17T03:00:00Z", body="New on rerun"),
            ],
        )
        second = lane.fetch("791", tmp_path, "github")

        body = Path(second["source"]).read_text(encoding="utf-8")
        self.assertEqual(second["round"], 2)
        self.assertIn("New on rerun", body)
        self.assertNotIn("Raised in round one", body, "previously adjudicated comments must not be replayed")

    def test_an_edited_comment_opens_a_new_round(self):
        """A comment is edited: the id is unchanged, the body changed. Comparing only the id would treat it as
        "already fetched"."""
        tmp_path = self.temp_dir()
        first_batch = [_comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="Original text")]
        _fake_gh(self, first_batch)
        lane.fetch("791", tmp_path, "github")

        edited = dict(first_batch[0], body="Edited text", updated_at="2026-09-17T05:00:00Z")
        _fake_gh(self, [edited])
        second = lane.fetch("791", tmp_path, "github")

        self.assertTrue(second["status"] == "created" and second["round"] == 2)

    def test_body_is_transcribed_verbatim(self):
        """Claiming a verbatim dump means no strip -- evidence should not be touched before it is transcribed."""
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [
                _comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="\n  Indentation matters\n\n"),
            ],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertIn("\n  Indentation matters\n", Path(result["source"]).read_text(encoding="utf-8"))

    def test_windows_paths_block_the_post(self):
        """Ledgers can contain local Windows drive paths or network shares."""
        for bad in [
            r"See C:\Users\dylan\work\repo\x.md",
            r"Path \\fileserver\share\triage.md",
        ]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\n{bad}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [])

    def test_discussing_path_patterns_is_not_a_leak(self):
        r"""The ledger must be able to discuss "path scanning" itself.

        With the path segment written as `[^\s/]+`, the line of the ledger quoting that pattern is hit by the
        pattern itself, so a ledger dispositioning a path-scanning finding could never be posted. Hit on the spot
        while dogfooding this workflow.
        """
        for talk in [
            r"Pattern `/Users/[^\s/]+/` only matches Unix home paths",
            r"Add `[A-Za-z]:\\(?:Users|home)\\` support",
        ]:
            with self.subTest(talk=talk):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\n{talk}\n", encoding="utf-8")

                result = lane.post_triage("791", triage)

                self.assertTrue(result["comment"].endswith("issuecomment-1"))
                self.assertTrue(posted, "discussing the pattern itself should not be treated as a leak")

    def test_absolute_paths_outside_home_are_blocked(self):
        """Enumerating by prefix inevitably misses some: a temporary path is `/private/var/...`, not under any
        user directory."""
        for bad in [
            "/tmp/triage.md",
            "/private/var/folders/zs/abc/T/run/x.json",
            "/opt/homebrew/bin/python3",
            "/Volumes/Data/stuff/y.md",
            r"D:\work\repo\x.md",
        ]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\nSee {bad}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [])

    def test_home_relative_paths_are_blocked(self):
        """`~/…` needs its own rule; the absolute-path rule cannot be counted on to catch it in passing.

        That rule's negative lookbehind explicitly lists `~`, so the `/repo/triage.md` segment of `~/repo/triage.md`
        can never match -- yet it still posts the local directory structure to a public PR.
        """
        for bad in [
            "~/work/mahjong/temp/triage.md",
            "~/.claude/settings.json",
        ]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\nSee {bad}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [])

    def test_local_file_urls_are_blocked(self):
        """What follows `file://` is a local path, and the absolute-path rule's lookbehind contains `/`:

        in `file:///Users/alice/x`, `/Users` is preceded by exactly `/`, so the whole thing can never match, and the
        full local path would be posted verbatim to a public PR. http(s) are remote addresses and not covered here.
        """
        for bad in [
            "file:///Users/alice/secret.md",
            "file:///tmp/run/x.json",
        ]:
            with self.subTest(bad=bad):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\nSee {bad}\n", encoding="utf-8")

                with self.assertRaisesRegex(LaneError, "credential|absolute path"):
                    lane.post_triage("791", triage)
                self.assertEqual(posted, [])

    def test_an_untriaged_round_is_not_treated_as_consumed(self):
        """A round existing does not mean it finished.

        Transcription happens before verification, adjudication, and landing; a STOP midway on a FLAG or a crash
        both leave a round directory behind. If such a half-finished round were counted as consumed, then when new
        comments arrive on the same anchor, the findings in that half-finished round would be subtracted from the
        delta -- never adjudicated, and never again appearing in any pending round.
        """
        tmp_path = self.temp_dir()
        first = _comment(1, ANCHOR, "2026-09-17T01:00:00Z", body="First round comment")
        _fake_gh(self, [first])
        r1 = lane.fetch("791", tmp_path, "github")
        Path(r1["roundDir"], "review.md").write_text("Transcribed but incomplete", encoding="utf-8")
        self.assertIs(r1["triaged"], False)

        second = _comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="Second round comment")
        _fake_gh(self, [first, second])
        r2 = lane.fetch("791", tmp_path, "github")

        source = Path(r2["source"]).read_text(encoding="utf-8")
        self.assertIn("First round comment", source, "the unadjudicated one must keep being presented")
        self.assertIn("Second round comment", source)

    def test_a_triaged_round_is_not_re_presented(self):
        """Only a dispositioned round counts as consumed -- otherwise every round would re-post the adjudicated
        findings."""
        tmp_path = self.temp_dir()
        first = _comment(1, ANCHOR, "2026-09-17T01:00:00Z", body="First round comment")
        _fake_gh(self, [first])
        r1 = lane.fetch("791", tmp_path, "github")
        _mark_triaged(r1["roundDir"])

        second = _comment(2, ANCHOR, "2026-09-17T02:00:00Z", body="Second round comment")
        _fake_gh(self, [first, second])
        r2 = lane.fetch("791", tmp_path, "github")

        source = Path(r2["source"]).read_text(encoding="utf-8")
        self.assertNotIn("First round comment", source)
        self.assertIn("Second round comment", source)

    def test_urls_and_repo_relative_paths_still_post(self):
        """A ledger normally contains URLs and repo-relative paths; treating them as leaks would mean the ledger
        could never be posted."""
        for ok in [
            "https://github.com/example/mahjong/pull/836#issuecomment-1",
            "`skills/address-review-comments/scripts/github_review_lane.py:36`",
            "temp/review-pr/chore-x/github/round-02/review.md",
            "Four sections APPLY/REJECT/FLAG/HOUSEKEEPING",
        ]:
            with self.subTest(ok=ok):
                tmp_path = self.temp_dir()
                posted: list = []
                _fake_gh(self, [], posted=posted)
                triage = tmp_path / "triage.md"
                triage.write_text(f"**Mode**: pr\n\n{ok}\n", encoding="utf-8")

                self.assertTrue(lane.post_triage("791", triage)["comment"].endswith("issuecomment-1"))
                self.assertTrue(posted)

    def test_a_body_only_review_opens_a_round(self):
        """A round whose findings live only in the review body, with not a single inline comment, must be opened as
        a round.

        Observed shape: `### 🟡 Changes recommended` + `Suppressed comments (1)` +
        `Comments generated: 0`. Reading only inline comments, this round has zero entries on the comments endpoint,
        looking exactly like "seen with no findings", so it gets waved through as a clean rereview -- when it
        actually carries a concrete finding.
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [], bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", SUPPRESSED_BODY)])

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["status"], "created")
        self.assertTrue(result["anchor"] == HEAD and result["roundIsCurrentHead"] is True)
        self.assertTrue(result["commentCount"] == 0 and result["reviewCount"] == 1)
        body = Path(result["source"]).read_text(encoding="utf-8")
        self.assertIn("Suppressed comments (1)", body, "the body must be persisted verbatim for transcription")
        self.assertIn("scoring_test.py:207", body)

    def test_a_non_approving_verdict_is_not_a_clean_review(self):
        """Neither 🔵 nor 🟡 is ready: they mean "there is more to say about this tree", not "seen with no
        findings"."""
        for verdict_body in [CLOSER_LOOK_BODY, CHANGES_BODY]:
            with self.subTest(verdict_body=verdict_body):
                tmp_path = self.temp_dir()
                _fake_gh(
                    self,
                    [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
                    reviews=[
                        {
                            "author": {"login": "copilot"},
                            "state": "COMMENTED",
                            "submittedAt": "2026-09-17T05:00:00Z",
                            "commit": {"oid": HEAD},
                        }
                    ],
                    bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", verdict_body)],
                )

                result = lane.fetch("791", tmp_path, "github")

                self.assertEqual(result["anchor"], HEAD, "the pending body is itself a round on the current HEAD")
                self.assertIs(result["cleanReviewAtHead"], False)
                self.assertEqual(result["reviewCount"], 1)

    def test_an_approving_verdict_stays_a_clean_review(self):
        """🟢 with no findings section in the body is still a clean rereview -- otherwise every clean rereview would
        open an empty pending round."""
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
            reviews=[
                {
                    "author": {"login": "copilot"},
                    "state": "COMMENTED",
                    "submittedAt": "2026-09-17T05:00:00Z",
                    "commit": {"oid": HEAD},
                }
            ],
            bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", APPROVED_BODY)],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertEqual(result["anchor"], ANCHOR, "a clean body does not make a round")
        self.assertIs(result["cleanReviewAtHead"], True)

    def test_an_approval_that_still_carries_findings_is_outstanding(self):
        """When the verdict says approve but the body still carries a findings section, the findings win -- they
        cannot be read anywhere else."""
        approved_with_findings = APPROVED_BODY + "\n\n### Suppressed comments (2)\n\n**a.py:1**"
        self.assertIs(lane.classify_review(_review_body(11, HEAD, "2026-09-17T05:00:00Z", approved_with_findings, state="APPROVED"))[
                "outstanding"
            ], True)

    def test_an_unrecognized_verdict_is_treated_as_outstanding(self):
        """An unrecognizable verdict line is always pending: the markers belong to an external bot, and treating the
        unknown as clean would silently skip an entire review round."""
        for body in [
            "### 🟣 Something entirely new\n\nComment text",  # a changed marker
            "This review has no heading.",  # no verdict line
            "### Review complete\n\nCheck the inputs again.",  # an unfamiliar verdict line
        ]:
            with self.subTest(body=body):
                self.assertIs(lane.classify_review(_review_body(11, HEAD, "2026-09-17T05:00:00Z", body))["outstanding"], True)

    def test_an_empty_or_dismissed_review_body_is_not_a_round(self):
        """An empty body is just the envelope of inline comments; `DISMISSED` is a withdrawn opinion. Neither makes a
        round."""
        for review in [
            {
                "id": 11,
                "user": {"login": "Copilot"},
                "state": "COMMENTED",
                "commit_id": HEAD,
                "submitted_at": "2026-09-17T05:00:00Z",
                "body": "",
            },
            {
                "id": 12,
                "user": {"login": "Copilot"},
                "state": "DISMISSED",
                "commit_id": HEAD,
                "submitted_at": "2026-09-17T05:00:00Z",
                "body": CHANGES_BODY,
            },
        ]:
            with self.subTest(review=review):
                self.assertIs(lane.classify_review(review)["outstanding"], False)

    def test_an_edited_review_body_opens_a_new_round(self):
        """When the body is edited, `submitted_at` does not change at all, so identity can only be recognized by the
        body itself."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [], bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY)])
        first = lane.fetch("791", tmp_path, "github")
        _mark_triaged(first["roundDir"])

        _fake_gh(
            self, [], bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY + "\n\nOne more issue.")]
        )
        second = lane.fetch("791", tmp_path, "github")

        self.assertTrue(second["status"] == "created" and second["round"] == 2)

    def test_a_triaged_body_only_round_is_not_re_presented(self):
        """A dispositioned body is not reopened: `reviewIds` must count toward the delta just like `commentIds`."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [], bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY)])
        first = lane.fetch("791", tmp_path, "github")
        _mark_triaged(first["roundDir"])

        _fake_gh(
            self,
            [],
            bodies=[
                _review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY),
                _review_body(12, HEAD, "2026-09-17T06:00:00Z", SUPPRESSED_BODY),
            ],
        )
        second = lane.fetch("791", tmp_path, "github")

        self.assertTrue(second["status"] == "created" and second["reviewIds"] == [12], "only the new body is rendered; the previously adjudicated one is not reopened")

    def test_the_digest_of_a_comment_only_round_is_unchanged(self):
        """Without review bodies the digest must be byte-for-byte identical to the old implementation.

        If it changed, the moment the upgrade lands every dispositioned round of comments on disk would, because the
        digest no longer matches, be reopened as a round, re-adjudicated, and have its ledger re-posted -- exactly
        what "the same set of comments is always the same round" is meant to prevent.
        """
        comments = [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")]
        # SHA-256 of the NUL-terminated fields 2, timestamp, a.py, 7 and "Comment text".
        self.assertEqual(lane.content_digest(comments), "8a14b9c97ce46ac5ac90ef5f6d41bdf6600e05e1d918f41220643980ba57abfb")
        self.assertEqual(lane.content_digest(comments, []), lane.content_digest(comments))

    def test_a_review_body_and_its_inline_comments_are_one_round(self):
        """Both paths of the same review merge into the same anchor group, otherwise the same review would be
        dispositioned twice."""
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(2, HEAD, "2026-09-17T05:00:00Z")],
            bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", SUPPRESSED_BODY)],
        )

        result = lane.fetch("791", tmp_path, "github")

        self.assertTrue(result["commentCount"] == 1 and result["reviewCount"] == 1)
        self.assertEqual(result["anchor"], HEAD)

    def test_a_heading_that_merely_contains_a_clean_token_is_not_clean(self):
        """A clean verdict must match the **whole line**.

        Written as "contains", all three of these lines would be judged clean -- anything happening to carry a
        clean word gets waved through, fail-closed becomes decoration, and the consequence of waving through is an
        entire round of non-approving review being silently skipped.
        """
        for heading in [
            "Disapproval recommended",
            "Not approval recommended",
            "🟢 Changes recommended",
        ]:
            with self.subTest(heading=heading):
                body = f"### {heading}\n\nComment text"
                self.assertIs(lane.review_is_clean(body), False)
                self.assertIs(lane.classify_review(_review_body(11, HEAD, "2026-09-17T05:00:00Z", body))["outstanding"], True)

    def test_the_verdict_is_read_below_a_title_heading(self):
        """The verdict line is not necessarily the first heading; looking only at the first would read every v2 body
        as its title line.

        The consequence cuts both ways: 🟡 is not recognized as a verdict (fail-closed can still catch that here),
        and 🟢 is not recognized either, so every clean rereview opens a phantom pending round.
        """
        tmp_path = self.temp_dir()
        changes = V2_BODY.format(verdict="🟡 Changes recommended")
        clean = V2_BODY.format(verdict="🟢 Approval recommended")

        self.assertEqual(lane.review_headline(changes), "🟡 Changes recommended")
        self.assertIs(lane.review_is_clean(changes), False)
        self.assertEqual(lane.review_headline(clean), "🟢 Approval recommended")
        self.assertIs(lane.review_is_clean(clean), True)

        _fake_gh(
            self,
            [_comment(2, ANCHOR, "2026-09-17T02:00:00Z")],
            reviews=[
                {
                    "author": {"login": "copilot"},
                    "state": "COMMENTED",
                    "submittedAt": "2026-09-17T05:00:00Z",
                    "commit": {"oid": HEAD},
                }
            ],
            bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", clean)],
        )
        result = lane.fetch("791", tmp_path, "github")
        self.assertIs(result["cleanReviewAtHead"], True, "a clean rereview in the v2 layout must still be recognized")

    def test_a_removed_review_body_does_not_re_present_triaged_comments(self):
        """After a body is withdrawn the digest changes, but that is not "something new"; it is "something less".

        Falling back to reopening the whole group would re-disposition, unchanged, comments that were already
        adjudicated and whose ledger was already posted.
        """
        tmp_path = self.temp_dir()
        comments = [_comment(1, HEAD, "2026-09-17T02:00:00Z"), _comment(2, HEAD, "2026-09-17T02:00:01Z")]
        _fake_gh(self, comments, bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY)])
        first = lane.fetch("791", tmp_path, "github")
        _mark_triaged(first["roundDir"])

        _fake_gh(self, comments, bodies=[])
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(second["status"], "reused", "nothing new means this round is finished")
        self.assertEqual(second["round"], first["round"])
        self.assertIs(second["triaged"], True)

    def test_an_edited_review_is_not_dropped_when_new_items_arrive(self):
        """When the delta is judged by id, a rewritten item is subtracted because its id was seen, and its new
        content never enters any round.

        Only when **both paths are empty** does it fall back to the whole group and catch it; as soon as a new
        comment arrives at the same time, the fallback does not trigger.
        """
        tmp_path = self.temp_dir()
        _fake_gh(
            self,
            [_comment(1, HEAD, "2026-09-17T02:00:00Z")],
            bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY)],
        )
        first = lane.fetch("791", tmp_path, "github")
        _mark_triaged(first["roundDir"])

        _fake_gh(
            self,
            [_comment(1, HEAD, "2026-09-17T02:00:00Z"), _comment(2, HEAD, "2026-09-17T06:00:00Z")],
            bodies=[_review_body(11, HEAD, "2026-09-17T05:00:00Z", CHANGES_BODY + "\n\nOne more issue.")],
        )
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(second["status"], "created")
        self.assertEqual(second["commentIds"], [2], "the unchanged 1 is not reopened")
        self.assertEqual(second["reviewIds"], [11], "the edited body must enter this round")

    def test_a_legacy_round_without_item_digests_still_counts_as_consumed(self):
        """Rounds persisted before this field existed have only ids. They must still be recognized by id.

        Otherwise, the moment the upgrade lands, every dispositioned item on disk would be treated as new because
        "no digest found", and the whole batch would be re-dispositioned with the ledger re-posted.
        """
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(1, HEAD, "2026-09-17T02:00:00Z")], bodies=[])
        first = lane.fetch("791", tmp_path, "github")
        source = Path(first["roundDir"]) / "source.json"
        recorded = json.loads(source.read_text(encoding="utf-8"))
        recorded.pop("itemDigests")
        source.write_text(json.dumps(recorded, ensure_ascii=False), encoding="utf-8")
        _mark_triaged(first["roundDir"])

        _fake_gh(
            self, [_comment(1, HEAD, "2026-09-17T02:00:00Z"), _comment(2, HEAD, "2026-09-17T06:00:00Z")], bodies=[]
        )
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(second["commentIds"], [2], "1 from the old round still counts as dispositioned")

    def test_an_approval_marker_inside_a_code_block_is_not_a_verdict(self):
        """`### 🟢 Approval recommended` inside a code block is a quoted literal, not this review's verdict.

        Reading it as a heading would judge a review whose verdict is 🟡 as clean and silently skip the whole
        round's findings. And this is exactly the body shape most likely to appear when a review discusses the
        verdict markers themselves -- for example while reviewing this lane's own code.
        """
        for fence in ["```", "~~~"]:
            with self.subTest(fence=fence):
                body = (
                    f"### 🟡 Changes recommended\n\nExample of a clean verdict\n\n"
                    f"{fence}\n### 🟢 Approval recommended\n{fence}\n\nMore comments follow."
                )

                self.assertEqual(lane.review_headings(body), ["🟡 Changes recommended"])
                self.assertIs(lane.review_is_clean(body), False)
                self.assertIs(lane.classify_review(_review_body(11, HEAD, "2026-09-17T05:00:00Z", body))["outstanding"], True)

    def test_a_real_verdict_after_a_code_block_is_still_read(self):
        """Skipping fences must not also swallow the real heading after the fence."""
        body = "```\ncode\n```\n\n### 🟢 Approval recommended\n\nNo issues."

        self.assertEqual(lane.review_headings(body), ["🟢 Approval recommended"])
        self.assertIs(lane.review_is_clean(body), True)

    def test_an_empty_changes_requested_review_is_outstanding(self):
        """`CHANGES_REQUESTED` is itself a blocking conclusion; an empty body does not mean no findings.

        The findings may all be in inline comments. Filtering it out as "empty body" would make a review that
        explicitly requests changes (a state only human reviewers can give) vanish entirely on this path.
        """
        review = {
            "id": 11,
            "user": {"login": "human"},
            "state": "CHANGES_REQUESTED",
            "commit_id": HEAD,
            "submitted_at": "2026-09-17T05:00:00Z",
            "body": "",
        }

        self.assertIs(lane.classify_review(review)["outstanding"], True)

    def test_an_empty_dismissed_review_is_still_not_outstanding(self):
        """Withdrawal takes precedence over everything: `DISMISSED` still does not make a round, otherwise
        withdrawal would be meaningless."""
        review = {
            "id": 11,
            "user": {"login": "human"},
            "state": "DISMISSED",
            "commit_id": HEAD,
            "submitted_at": "2026-09-17T05:00:00Z",
            "body": CHANGES_BODY,
        }

        self.assertIs(lane.classify_review(review)["outstanding"], False)

    def test_an_approval_marker_in_an_indented_code_block_is_not_a_verdict(self):
        """A code block indented by 4 spaces is code as well, not a heading.

        Blocking fences but not indentation leaves the other half of the same hole open: a review quoting sample
        verdict text still gets waved through.
        """
        body = "### 🟡 Changes recommended\n\nExample\n\n    ### 🟢 Approval recommended\n\nMore comments."

        self.assertEqual(lane.review_headings(body), ["🟡 Changes recommended"])
        self.assertIs(lane.review_is_clean(body), False)

    def test_a_hash_without_following_space_is_not_a_heading(self):
        """An ATX heading's `#` must be followed by whitespace, otherwise things like `#hashtag` would also be read
        as headings."""
        for line in ["#hashtag", "#123", "#!/bin/sh"]:
            with self.subTest(line=line):
                self.assertEqual(lane.review_headings(f"{line}\n\n### 🟢 Approval recommended"), ["🟢 Approval recommended"])

    def test_an_approved_state_contradicted_by_its_body_is_outstanding(self):
        """When the state says approve but the body says 🟡 / 🔵, the two contradict each other, and fail-closed
        classifies it as pending."""
        review = {
            "id": 11,
            "user": {"login": "x"},
            "state": "APPROVED",
            "commit_id": HEAD,
            "submitted_at": "t",
            "body": "### 🟡 Changes recommended\n\nIssues remain.",
        }

        self.assertIs(lane.classify_review(review)["outstanding"], True)

    def test_a_human_approval_with_prose_stays_clean(self):
        """Conversely, an APPROVED body must not be required to contain a clean verdict.

        Those markers are machine-review vocabulary; humans commonly write an ordinary remark when approving, and
        insisting on it would turn every human approval into a pending round.
        """
        review = {
            "id": 11,
            "user": {"login": "human"},
            "state": "APPROVED",
            "commit_id": HEAD,
            "submitted_at": "t",
            "body": "LGTM, nice cleanup.",
        }

        self.assertIs(lane.classify_review(review)["outstanding"], False)

    def test_a_changes_requested_body_with_a_green_heading_is_not_approved(self):
        """The merge gate must not look only at a green heading plus counts -- that would bypass the REST state."""
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 11,
                    "user": {"login": "x"},
                    "state": "CHANGES_REQUESTED",
                    "commit_id": HEAD,
                    "submitted_at": "t",
                    "body": "### 🟢 Approval recommended",
                }
            ],
        )

        self.assertIs(lane.head_verdict("791")["approved"], False)

    def test_a_state_only_approval_counts_as_approved(self):
        """`APPROVED` can have just a state and no body -- that is exactly the most common shape of a human
        approval."""
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 11,
                    "user": {"login": "human"},
                    "state": "APPROVED",
                    "commit_id": HEAD,
                    "submitted_at": "t",
                    "body": "",
                }
            ],
        )

        result = lane.head_verdict("791")
        self.assertTrue(result["hasReviewAtHead"] is True and result["approved"] is True)

    def test_an_empty_commented_review_is_not_an_approval(self):
        """A `COMMENTED` with an empty body is just the envelope of inline comments, not an approval.

        Judging only "no pending conclusion" would treat it as an approval -- approval needs a separate positive
        signal.
        """
        _verdict_gh(
            self,
            HEAD,
            [{"id": 11, "user": {"login": "x"}, "state": "COMMENTED", "commit_id": HEAD, "submitted_at": "t", "body": ""}],
        )

        self.assertIs(lane.head_verdict("791")["approved"], False)

    def test_a_dismissed_review_does_not_mask_the_active_verdict(self):
        """A `DISMISSED` with a body sorts last and masks the one that is actually in effect."""
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 11,
                    "user": {"login": "x"},
                    "state": "CHANGES_REQUESTED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T05:00:00Z",
                    "body": "Changes requested.",
                },
                {
                    "id": 12,
                    "user": {"login": "x"},
                    "state": "DISMISSED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T06:00:00Z",
                    "body": "### 🟢 Approval recommended",
                },
            ],
        )

        result = lane.head_verdict("791")
        self.assertTrue(result["reviewId"] == 11 and result["approved"] is False)

    def test_a_fence_is_closed_only_by_a_matching_fence(self):
        """Storing only the first three characters and checking closure with startswith would treat lines like
        ```python, and triple backticks inside a four-backtick fence, as closing, so the green heading inside the
        code block turns back into a "real verdict"."""
        for body in [
            "```python\n### 🟢 Approval recommended\n```\n\n### 🟡 Changes recommended",
            "````\n```\n### 🟢 Approval recommended\n````\n\n### 🟡 Changes recommended",
        ]:
            with self.subTest(body=body):
                self.assertEqual(lane.review_headings(body), ["🟡 Changes recommended"])
                self.assertIs(lane.review_is_clean(body), False)

    def test_conflicting_verdicts_are_not_clean(self):
        """When the body has both a real 🟡 and a 🟢 in a quoted passage, fail-closed judges it not clean."""
        self.assertIs(lane.review_is_clean("### 🟡 Changes recommended\n\n### 🟢 Approval recommended"), False)
        self.assertIs(lane.review_is_clean("### 🟢 Approval recommended"), True)

    def test_an_empty_comment_review_does_not_mask_the_verdict(self):
        """Replying to a review comment creates a new COMMENTED review with an empty body.

        It sorts last by time, so a single reply by the author masks the reviewer's real verdict (observed: verdict
        became None).
        """
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 11,
                    "user": {"login": "bot"},
                    "state": "COMMENTED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T05:00:00Z",
                    "body": "### 🟡 Changes recommended\n\nAn issue remains.",
                },
                {
                    "id": 12,
                    "user": {"login": "me"},
                    "state": "COMMENTED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T06:00:00Z",
                    "body": "",
                },
            ],
        )

        result = lane.head_verdict("791")
        self.assertEqual(result["reviewId"], 11)
        self.assertEqual(result["verdict"], "🟡 Changes recommended")

    def test_more_than_six_hashes_is_not_a_heading(self):
        """CommonMark ATX headings have at most 6 `#`; leaving it uncapped is yet another way around fail-closed."""
        self.assertEqual(lane.review_headings("####### 🟢 Approval recommended"), [])
        self.assertIs(lane.review_is_clean("####### 🟢 Approval recommended"), False)

    def test_a_structured_non_approval_verdict_under_approved_is_outstanding(self):
        """Blocking only 🟡 / 🔵 is not enough: `🟢 Changes recommended` is a structured but non-approving
        verdict."""
        review = {
            "id": 11,
            "user": {"login": "x"},
            "state": "APPROVED",
            "commit_id": HEAD,
            "submitted_at": "t",
            "body": "### 🟢 Changes recommended\n\nMore changes requested.",
        }

        self.assertIs(lane.classify_review(review)["outstanding"], True)

    def test_same_timestamp_reviews_are_ordered_by_id(self):
        """Two reviews on the same HEAD can be submitted in the same second; sorting only by time falls back to the
        REST return order."""
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 12,
                    "user": {"login": "x"},
                    "state": "COMMENTED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T05:00:00Z",
                    "body": "### 🟡 Changes recommended\n\nLater objection.",
                },
                {
                    "id": 11,
                    "user": {"login": "x"},
                    "state": "COMMENTED",
                    "commit_id": HEAD,
                    "submitted_at": "2026-09-17T05:00:00Z",
                    "body": "### 🟢 Approval recommended",
                },
            ],
        )

        result = lane.head_verdict("791")
        self.assertTrue(result["reviewId"] == 12 and result["approved"] is False)

    def test_a_verdict_only_review_reports_at_least_one_outstanding(self):
        """With only a verdict and no findings section, `findings` is 0, but it really is pending.

        Reporting 0 would let callers read a self-contradictory state of "pending, but 0 outstanding".
        """
        _verdict_gh(
            self,
            HEAD,
            [
                {
                    "id": 11,
                    "user": {"login": "x"},
                    "state": "COMMENTED",
                    "commit_id": HEAD,
                    "submitted_at": "t",
                    "body": "### 🔵 Needs a closer look\n\nHuman review requested.",
                }
            ],
        )

        result = lane.head_verdict("791")
        self.assertTrue(result["outstanding"] is True and result["outstandingFindings"] >= 1)

    def test_a_legacy_item_edited_in_place_is_re_presented(self):
        """Legacy rounds have only ids: when content under the same id was edited, recognizing by id would make the
        rewritten finding disappear forever."""
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(1, HEAD, "2026-09-17T02:00:00Z", body="Original")], bodies=[])
        first = lane.fetch("791", tmp_path, "github")
        source = Path(first["roundDir"]) / "source.json"
        recorded = json.loads(source.read_text(encoding="utf-8"))
        recorded.pop("itemDigests")
        source.write_text(json.dumps(recorded, ensure_ascii=False), encoding="utf-8")
        _mark_triaged(first["roundDir"])

        _fake_gh(self, [_comment(1, HEAD, "2026-09-17T02:00:00Z", body="Rewritten comment")], bodies=[])
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(second["status"], "created")
        self.assertEqual(second["commentIds"], [1], "the rewritten one must be reopened")

    def test_two_legacy_rounds_on_one_anchor_are_compared_separately(self):
        """Each legacy round must be compared against **its own** digest.

        If their ids were merged into one set before comparing, then as soon as one anchor has had two rounds
        (round one id 1, round two adding id 2), the union digest can never match the last round's digest, so every
        upgrade would reopen the dispositioned findings as a whole batch.
        """
        tmp_path = self.temp_dir()
        def legacy(round_dir):
            source = Path(round_dir) / "source.json"
            recorded = json.loads(source.read_text(encoding="utf-8"))
            recorded.pop("itemDigests", None)
            source.write_text(json.dumps(recorded, ensure_ascii=False), encoding="utf-8")
            _mark_triaged(round_dir)

        c1 = _comment(1, HEAD, "2026-09-17T02:00:00Z")
        c2 = _comment(2, HEAD, "2026-09-17T03:00:00Z")
        _fake_gh(self, [c1], bodies=[])
        legacy(lane.fetch("791", tmp_path, "github")["roundDir"])
        _fake_gh(self, [c1, c2], bodies=[])
        legacy(lane.fetch("791", tmp_path, "github")["roundDir"])

        # Third time: neither of the two changed, so no new round should open
        _fake_gh(self, [c1, c2, _comment(3, HEAD, "2026-09-17T04:00:00Z")], bodies=[])
        third = lane.fetch("791", tmp_path, "github")

        self.assertEqual(third["commentIds"], [3], "the unchanged 1 / 2 are not reopened")

    def test_our_own_thread_replies_do_not_open_new_rounds(self):
        """Adjudication replies are inline comments with `in_reply_to_id`.

        Not excluding them is an infinite loop: the next fetch treats the disposition the author just posted as a
        new finding and opens the next round, which after disposition gets replied to again, never converging --
        while the rule "no merge while there are unread findings" keeps blocking.
        """
        tmp_path = self.temp_dir()
        finding = _comment(1, HEAD, "2026-09-17T02:00:00Z")
        _fake_gh(self, [finding], bodies=[])
        first = lane.fetch("791", tmp_path, "github")
        _mark_triaged(first["roundDir"])

        our_reply = _comment(2, HEAD, "2026-09-17T03:00:00Z", body="Author decision: REJECT …")
        our_reply["in_reply_to_id"] = 1
        _fake_gh(self, [finding, our_reply], bodies=[])
        second = lane.fetch("791", tmp_path, "github")

        self.assertEqual(second["status"], "reused", "our own replies do not constitute a new round")

    def test_a_reply_is_not_sent_twice_after_a_midway_failure(self):
        """`triaged.json` is written only at the round's final step, so rerunning after a midway failure would resend
        replies that already succeeded."""
        tmp_path = self.temp_dir()
        sent: list = []

        def gh(*args):
            if args[0] == "api" and "-X" in args:
                sent.append(args)
                return "https://x.invalid/899#discussion_r1\n"
            raise AssertionError(args)

        _patch_everywhere(self, "_gh", gh)
        body = tmp_path / "d.md"
        body.write_text("Author decision: REJECT. See the ledger for contrary evidence.", encoding="utf-8")
        round_dir = tmp_path / "round-01"
        round_dir.mkdir()

        first = lane.reply_to_finding("899", "4051967357", body, round_dir)
        second = lane.reply_to_finding("899", "4051967357", body, round_dir)

        self.assertEqual(len(sent), 1, "a rerun must not send again")
        self.assertEqual(second["skipped"], "already-replied")
        self.assertEqual(second["reply"], first["reply"])

    def test_an_unknown_structured_verdict_blocks_a_clean_one(self):
        """Enumerating only known non-approving markers is not enough.

        An unrecognized structured verdict neither counts as a conflict nor blocks a green heading in the same body,
        so the whole round gets judged clean -- exactly the kind of thing fail-closed is meant to prevent.
        """
        for unknown in ["🟣 Something new", "⚫ Unclassified"]:
            with self.subTest(unknown=unknown):
                body = f"### {unknown}\n\n### 🟢 Approval recommended"

                self.assertIs(lane.review_is_clean(body), False)
                self.assertIs(lane.classify_review(_review_body(11, HEAD, "t", body, state="APPROVED"))["outstanding"], True)

    def test_a_body_without_any_verdict_heading_is_not_clean(self):
        """With no verdict line at all it is not clean -- clean must be **stated**, not assumed by default."""
        self.assertIs(lane.review_is_clean("## Notes\n\nNotes here."), False)

    def test_a_clean_verdict_without_an_emoji_is_still_clean(self):
        """A clean verdict is allowed without an emoji.

        Collecting verdict lines only by "the first character is a symbol" would collect nothing for
        `### Approval recommended`, so it would be judged not clean -- a clean rereview would instead open a pending
        round.
        """
        self.assertIs(lane.review_is_clean("### Approval recommended"), True)
        self.assertIs(lane.classify_review(_review_body(11, HEAD, "t", "### Approval recommended"))["outstanding"], False)

    def test_a_no_emoji_clean_verdict_is_still_blocked_by_a_conflicting_one(self):
        """Loosening what gets collected must not loosen the conflict check."""
        self.assertIs(lane.review_is_clean("### 🟡 Changes recommended\n\n### Approval recommended"), False)

    def test_a_triaged_round_does_not_make_an_unapproved_verdict_approved(self):
        """The merge gate needs **the reviewer's own conclusion**, not our marker saying we finished dispositioning.

        After a round is dispositioned the local `triaged` is true, while the reviewer may well still say
        `🔵 Needs a closer look` plus `Open (3)`. Using triaged alone as the gate would merge anyway while the
        reviewer explicitly says there are still unresolved findings.
        """
        body = "## Copilot review overview\n\n### 🔵 Needs a closer look\n\n<summary><strong>Open (3)</strong></summary>"
        _verdict_gh(self, HEAD, [_review_body(11, HEAD, "2026-09-17T05:00:00Z", body)])

        result = lane.head_verdict("791")

        self.assertIs(result["approved"], False)
        self.assertIs(result["clean"], False)
        self.assertEqual(result["outstandingFindings"], 3)

    def test_a_clean_verdict_with_nothing_open_is_approved(self):
        body = "## Copilot review overview\n\n### 🟢 Approval recommended\n\nNo blockers found."
        _verdict_gh(self, HEAD, [_review_body(11, HEAD, "2026-09-17T05:00:00Z", body)])

        self.assertIs(lane.head_verdict("791")["approved"], True)

    def test_a_clean_verdict_that_still_lists_open_items_is_not_approved(self):
        """A verdict that says approve while still listing unresolved findings is not an approval -- those findings
        cannot be read anywhere else."""
        body = "### 🟢 Approval recommended\n\n<summary><strong>Open (1)</strong></summary>"
        _verdict_gh(self, HEAD, [_review_body(11, HEAD, "2026-09-17T05:00:00Z", body)])

        result = lane.head_verdict("791")
        self.assertTrue(result["clean"] is True and result["approved"] is False)

    def test_an_approval_on_an_older_commit_does_not_approve_the_current_tree(self):
        """An approval on an older commit does not constitute approval of the tree about to be merged."""
        _verdict_gh(
            self, HEAD, [_review_body(11, ANCHOR, "2026-09-17T05:00:00Z", "### 🟢 Approval recommended\n\nNo issues.")]
        )

        result = lane.head_verdict("791")
        self.assertIs(result["hasReviewAtHead"], False)
        self.assertIs(result["approved"], False)

    def test_the_latest_review_at_head_wins(self):
        """When the same tree was reviewed twice, the latest one wins; an earlier approval must not mask later
        reservations."""
        _verdict_gh(
            self,
            HEAD,
            [
                _review_body(11, HEAD, "2026-09-17T05:00:00Z", "### 🟢 Approval recommended\n\nNo issues."),
                _review_body(12, HEAD, "2026-09-17T06:00:00Z", "### 🟡 Changes recommended\n\nNew issue."),
            ],
        )

        result = lane.head_verdict("791")
        self.assertTrue(result["reviewId"] == 12 and result["approved"] is False)

    def test_reviewer_stuck_on_an_older_commit_is_reported_pending(self):
        """The states "zero comments" and "has not seen this tree yet" are indistinguishable on the comments endpoint; review
        events carry a commit, so they can tell."""
        # codex reviewed two commits here, so it counts as "re-reviews"; being behind HEAD is what truly means
        # it has not gotten to it yet.
        _reviews_gh(
            self,
            HEAD,
            [
                _review("codex", "b" * 40, "2026-09-17T02:00:00Z"),
                _review("codex", "c" * 40, "2026-09-17T03:00:00Z"),
                _review("copilot", HEAD, "2026-09-17T04:00:00Z"),
            ],
        )

        result = lane.review_coverage("836")

        self.assertEqual(result["pendingReviewers"], ["codex"])
        self.assertIs(result["coveredAtHead"], False)

    def test_all_reviewers_at_head_is_covered(self):
        _reviews_gh(
            self,
            HEAD,
            [
                _review("copilot", HEAD, "2026-09-17T04:00:00Z"),
                _review("codex", HEAD, "2026-09-17T04:01:00Z"),
            ],
        )

        self.assertIs(lane.review_coverage("836")["coveredAtHead"], True)

    def test_a_pr_never_reviewed_is_not_reported_as_covered(self):
        """Never reviewed by anyone is not the same as "reviewed and clean" -- the repo may not have machine review
        hooked up at all."""
        _reviews_gh(self, HEAD, [])

        result = lane.review_coverage("836")

        self.assertTrue(result["everReviewed"] is False and result["coveredAtHead"] is False)

    def test_only_the_latest_review_per_reviewer_counts(self):
        _reviews_gh(
            self,
            HEAD,
            [
                _review("copilot", "c" * 40, "2026-09-17T03:00:00Z"),
                _review("copilot", HEAD, "2026-09-17T04:00:00Z"),
            ],
        )

        self.assertIs(lane.review_coverage("836")["coveredAtHead"], True)

    def test_a_reviewer_that_never_re_reviews_does_not_block(self):
        """A reviewer that has reviewed only once does not count as "has not gotten to it yet".

        Observed: Copilot re-reviews on every push, while codex reviewed once when the PR was opened and skipped all
        three subsequent pushes. Requiring "all reviewers cover the current HEAD" can never hold for this
        combination, and waiting inevitably runs into the timeout -- that is not caution, it is writing the gate as
        a deadlock.
        """
        _reviews_gh(
            self,
            HEAD,
            [
                _review("codex", "c" * 40, "2026-09-17T03:00:00Z"),
                _review("copilot", "c" * 40, "2026-09-17T03:01:00Z"),
                _review("copilot", "d" * 40, "2026-09-17T03:30:00Z"),
                _review("copilot", HEAD, "2026-09-17T04:00:00Z"),
            ],
        )

        result = lane.review_coverage("836")

        self.assertEqual(result["recurringReviewers"], ["copilot"])
        self.assertEqual(result["pendingReviewers"], [])
        self.assertIs(result["coveredAtHead"], True)
        self.assertEqual(result["reviewedOnceAt"], {"codex": "c" * 12})

    def test_a_recurring_reviewer_behind_head_still_blocks(self):
        """A reviewer proven to re-review that is behind HEAD still means "has not gotten to it yet"."""
        _reviews_gh(
            self,
            HEAD,
            [
                _review("copilot", "c" * 40, "2026-09-17T03:00:00Z"),
                _review("copilot", "d" * 40, "2026-09-17T03:30:00Z"),
            ],
        )

        result = lane.review_coverage("836")

        self.assertEqual(result["pendingReviewers"], ["copilot"])
        self.assertIs(result["coveredAtHead"], False)

    def test_a_one_shot_reviewer_behind_head_is_not_coverage(self):
        """The state "nobody needs to be waited for" is not the same as "somebody has seen this tree".

        When the only reviewer has reviewed just once and is stuck on an old commit, it does not count as recurring,
        so `pendingReviewers` is empty. Judging coverage only by "no pending" would mark a tree **never seen by any
        reviewer** as covered, and that is exactly the value the merge workflow uses to decide whether it can merge. Both
        signals are required: there really is a review event on the current HEAD, and everyone who re-reviews has
        caught up.
        """
        _reviews_gh(
            self,
            HEAD,
            [
                _review("codex", "c" * 40, "2026-09-17T03:00:00Z"),
            ],
        )

        result = lane.review_coverage("836")

        self.assertEqual(result["pendingReviewers"], [], "someone who reviewed only once should not be treated as not having gotten to it yet")
        self.assertIs(result["headHasReview"], False)
        self.assertIs(result["coveredAtHead"], False)
        self.assertIs(result["everReviewed"], True)

    def test_head_has_review_is_reported_independently(self):
        """HEAD has a review while another recurring reviewer is behind: the two signals each say their own thing."""
        _reviews_gh(
            self,
            HEAD,
            [
                _review("codex", HEAD, "2026-09-17T04:00:00Z"),
                _review("copilot", "c" * 40, "2026-09-17T03:00:00Z"),
                _review("copilot", "d" * 40, "2026-09-17T03:30:00Z"),
            ],
        )

        result = lane.review_coverage("836")

        self.assertIs(result["headHasReview"], True)
        self.assertEqual(result["pendingReviewers"], ["copilot"])
        self.assertIs(result["coveredAtHead"], False)

    def test_a_push_during_fetch_is_reported_not_guessed(self):
        """Someone pushes between fetching head and fetching comments: `roundIsCurrentHead` must not be judged from
        a stale snapshot.

        In the old order, comments came from the new state while head was a stale snapshot, so `anchor == head`
        could hold; the lane would then claim to cover the current HEAD and go on adjudicating and landing on a
        tree no reviewer had seen.
        """
        tmp_path = self.temp_dir()
        heads = [HEAD, "f" * 40]  # the HEAD read the second time has already advanced

        def gh(*args):
            if args[0] == "pr" and args[1] == "view":
                return json.dumps(_pr(heads.pop(0) if heads else "f" * 40))
            if args[0] == "api":
                return json.dumps([_comment(1, HEAD, "2026-09-17T02:00:00Z")])
            raise AssertionError(args)

        _patch_everywhere(self, "_gh", gh)

        result = lane.fetch("836", tmp_path, "github")

        self.assertEqual(result["status"], "head-moved")
        self.assertTrue(result["head"] == "f" * 40 and result["previousHead"] == HEAD)
        self.assertNotIn("roundIsCurrentHead", result, "no coverage judgment may be given when HEAD has moved")

    def test_a_stable_head_still_fetches_normally(self):
        tmp_path = self.temp_dir()
        _fake_gh(self, [_comment(1, HEAD, "2026-09-17T02:00:00Z")])

        result = lane.fetch("836", tmp_path, "github")

        self.assertTrue(result["status"] == "created" and result["roundIsCurrentHead"] is True)
