"""Exercise the documented English templates and both sides of the chunk boundary."""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

CLI = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(CLI))
import review_artifact as artifact
import review_round_common as rounds
import review_scope as scopes


class ReviewArtifactTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.path = self.root / "review.md"
        self.manifest = self.root / "chunk.json"
        self.manifest.write_text('{"files":["scoring.py"],"test_files":["scoring_test.py"]}')
        self.scope = scopes.load_review_scope(self.manifest, self.root)
        guide = (CLI.parent / "docs/guides/review-format.md").read_text(encoding="utf-8")
        self.code, _, self.plan, self.empty, self.finding = re.findall(
            r"```markdown\n(.*?)```", guide, re.DOTALL
        )
        self.scoped = self.code.replace(
            "**Reviewer**:",
            f"**Scope Hash**: {self.scope.scope_hash}\n**Scope File**: scope.json\n**Reviewer**:",
        )

    def parse(self, text):
        self.path.write_text(text, encoding="utf-8")
        return artifact.parse_review_artifact(self.path)

    def render(self, output, scope):
        return subprocess.run(
            [sys.executable, str(CLI / "review_artifact.py"), "render-response",
             "--review-file", str(self.path), "--scope", str(scope), "--output", str(output)],
            cwd=self.root, text=True, capture_output=True,
        )

    def test_cli_preserves_scope_and_rejects_mismatch_before_writing(self):
        output = self.root / "chat-response.md"
        self.parse(self.scoped)
        run = self.render(output, self.manifest)
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = re.sub(r"## Areas Explored This Round.*?(?=## Code Readiness)", "", self.scoped, flags=re.S)
        self.assertEqual(run.stdout, expected)
        self.assertEqual(output.read_bytes(), expected.encode())
        self.manifest.write_text('{"files":["scoring.py"],"test_files":[]}')
        failure = self.render(output, self.manifest)
        self.assertEqual(failure.returncode, 2)
        self.assertIn("Scope Hash", failure.stderr)
        self.assertEqual(output.read_bytes(), expected.encode())

    def test_round_two_summarizes_previous_findings_and_preserves_proof(self):
        for template, mode in [(self.code, "pr"), (self.plan, "plan")]:
            second = template.replace("Round 1", "Round 2").replace("None.", self.empty.strip(), 1)
            review = self.parse(second)
            self.assertEqual(review.mode, mode)
            self.assertEqual(review.previous_summary, artifact.EMPTY_PREVIOUS_SUMMARY)
            self.assertNotIn("| Source |", artifact.render_chat_response(review))
        row = "| 1 | R1-2 | Score | disputed | see new finding 1 |\n"
        table = self.empty.split("> Summary:")[0] + row + "\n> Summary: R1-2 disputed, see new finding 1."
        text = self.code.replace("Round 1", "Round 2").replace("None.", table, 1)
        text = text.replace("None.", self.finding.strip(), 1).replace("Verdict**: Ready", "Verdict**: Not Ready")
        review = self.parse(text)
        self.assertEqual(review.finding_ids, ("1",))
        self.assertEqual(review.verdict, "Not Ready")
        response = artifact.render_chat_response(review)
        self.assertIn("PROVEN: test_winning_hand", response)
        self.assertNotIn(row, response)
        self.assertIn(review.previous_summary, response)
        with self.assertRaises(artifact.ReviewArtifactError):
            self.parse(text.replace("| disputed |", "| unknown |"))

    def test_mixed_scopes_and_incomplete_scope_headers_fail(self):
        branch = self.parse(self.code.replace("rules", "branch"))
        chunk = self.parse(self.scoped)
        other = self.parse(self.scoped.replace("rules", "other").replace(self.scope.scope_hash, "0" * 64))
        for pair in [(branch, chunk), (chunk, branch), (chunk, other), (chunk, chunk)]:
            with self.assertRaises(artifact.ReviewArtifactError):
                artifact.validate_compatible(pair)
        for invalid in [
            self.scoped.replace("**Scope File**: scope.json\n", ""),
            self.scoped.replace(self.scope.scope_hash, "bad"),
            self.code.replace("**Verdict**: Ready", "**Verdict**: Unknown"),
            self.plan.replace("**Reviewer**:", "**Scope File**: scope.json\n**Reviewer**:"),
        ]:
            with self.assertRaises(artifact.ReviewArtifactError):
                self.parse(invalid)

    def test_locked_goal_keeps_literals_but_allows_wrapping_between_lanes(self):
        text = self.code.replace("winning hand.", "winning `a  b` hand.")
        first = self.parse(text)
        wrapped = text.replace("rules", "other").replace("Score a", "Score\n- a")
        artifact.validate_compatible([first, self.parse(wrapped)])
        with self.assertRaises(artifact.ReviewArtifactError):
            artifact.validate_compatible([first, self.parse(wrapped.replace("a  b", "a b"))])

    def test_file_list_and_json_share_one_canonical_hash(self):
        expected = b'{"files":["scoring.py","scoring_test.py"],"test_files":["scoring_test.py"]}'
        self.assertEqual(self.scope.scope_hash, hashlib.sha256(expected).hexdigest())
        for text in [
            f"# files\nscoring_test.py\n./scoring.py\n{self.root}/scoring.py\n",
            '["scoring_test.py","scoring.py"]',
        ]:
            self.manifest.write_text(text)
            self.assertEqual(scopes.load_review_scope(self.manifest, self.root), self.scope)
            self.parse(self.scoped)
            self.assertEqual(self.render(self.root / "response.md", self.manifest).returncode, 0)
        self.scope.write(self.manifest)
        self.assertEqual(scopes.load_review_scope(self.manifest, self.root), self.scope)

    def test_scope_excludes_unsafe_paths_and_production_writes(self):
        (self.root / "linked").symlink_to(self.root)
        for name in ["../x", ".git/config", "docs/plans/x", "temp/x", "linked/x", "x,y"]:
            self.manifest.write_text(name)
            with self.subTest(name=name), self.assertRaises(scopes.ReviewScopeError):
                scopes.load_review_scope(self.manifest, self.root)
        self.manifest.write_text('{"files":["scoring.py"],"test_files":["scoring.py"]}')
        with self.assertRaises(scopes.ReviewScopeError):
            scopes.load_review_scope(self.manifest, self.root)

    def test_snapshots_use_only_pinned_files_and_validate_history(self):
        def git(*args):
            return subprocess.check_output(["git", *args], cwd=self.root, text=True).strip()

        git("init", "-q", "-b", "feature")
        source = self.root / "scoring.py"
        source.write_text("old\n")
        (self.root / "unrelated").write_text("outside\n")
        git("add", "scoring.py", "unrelated")
        git("-c", "user.name=Test", "-c", "user.email=t@example.test", "commit", "-qm", "initial")
        head = git("rev-parse", "HEAD")
        source.write_text("changed\n")
        (self.root / "scoring_test.py").write_text("uncommitted probe\n")
        before = scopes.snapshot_scope(self.scope, self.root, head)
        self.assertIsNone(before["files"]["scoring_test.py"])
        self.assertEqual(before["files"]["scoring.py"]["text"], "old\n")
        self.assertNotIn("unrelated", before["files"])
        git("-c", "user.name=Test", "-c", "user.email=t@example.test", "commit", "-qam", "change")
        after = scopes.snapshot_scope(self.scope, self.root, git("rev-parse", "HEAD"))
        self.assertIn("-old\n+changed\n", scopes.scope_patch(before, after))
        snapshot = self.root / "scope-snapshot.json"
        snapshot.write_text(json.dumps(before))
        self.assertEqual(scopes.load_scope_snapshot(snapshot, self.scope), before)
        before["files"]["unrelated"] = None
        snapshot.write_text(json.dumps(before))
        with self.assertRaises(scopes.ReviewScopeError):
            scopes.load_scope_snapshot(snapshot, self.scope)

    def test_triage_discovery_stays_in_the_requested_mode_and_namespace(self):
        namespace = "feature/scopes/" + self.scope.scope_hash
        root = self.root / "temp/address-review-comments"
        for key, mode in [("feature", "pr"), (namespace, "pr"), (namespace, "plan"),
                          ("feature/scopes/" + "0" * 64, "pr"), ("__task__", "pr")]:
            path = root / key / mode / "triage.md"
            path.parent.mkdir(parents=True)
            path.write_text(f"**Mode**: {mode}\n")
        with patch.object(rounds, "REPO_ROOT", self.root):
            self.assertEqual(rounds.triage_ledgers(namespace, "pr"), [root / namespace / "pr/triage.md"])
            self.assertEqual(rounds.triage_ledgers("feature", "pr"), [root / "feature/pr/triage.md"])
            self.assertEqual(rounds.triage_ledgers("__task__", "pr"), [])
