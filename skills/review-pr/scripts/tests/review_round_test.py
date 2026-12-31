"""Direct prologue tests for review-pr's two locked Goal/Non-Goals inputs."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from review_round import (  # noqa: E402
    LockedContextError,
    load_locked_review_context,
)
from review_scope import ReviewScopeError, load_review_scope  # noqa: E402


SCRIPT = Path(__file__).resolve().parents[1] / "review_round.py"


PLAN = """# Example

## Goal

Deliver room coordination.
- Keep **Markdown**.

## Non-Goals

- Keep the harness unchanged.
"""


class LockedReviewContextTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.lane_root = self.root / "temp" / "review-pr" / "feat-room"
        self.lane_root.mkdir(parents=True)
        self.plan = self.root / "plan.md"
        self.plan.write_text(PLAN, encoding="utf-8")

    def write_locks(self, goal: str | None, non_goals: str | None) -> None:
        for name, value in ((".locked-goal", goal), (".locked-non-goals", non_goals)):
            path = self.lane_root / name
            if value is None:
                path.unlink(missing_ok=True)
            else:
                path.write_text(value, encoding="utf-8")

    def test_planless_review_reads_both_locks(self) -> None:
        self.write_locks("One goal\n", "None\n")
        context = load_locked_review_context(self.lane_root, None)
        self.assertEqual((context.goal, context.non_goals), ("One goal", "None"))
        self.assertEqual(context.goal_file, self.lane_root / ".locked-goal")
        self.assertEqual(context.non_goals_file, self.lane_root / ".locked-non-goals")

    def test_origin_lock_is_reported_only_when_recorded(self) -> None:
        self.write_locks("One goal\n", "None\n")
        self.assertIsNone(load_locked_review_context(self.lane_root, None).origin_file)
        (self.lane_root / ".locked-origin").write_text(" \n", encoding="utf-8")
        self.assertIsNone(load_locked_review_context(self.lane_root, None).origin_file)
        (self.lane_root / ".locked-origin").write_text("Fix three telemetry issues\n", encoding="utf-8")
        self.assertEqual(
            load_locked_review_context(self.lane_root, None).origin_file,
            self.lane_root / ".locked-origin",
        )

    def test_missing_goal_lock_fails_closed(self) -> None:
        self.write_locks(None, "None\n")
        with self.assertRaisesRegex(LockedContextError, r"\.locked-goal"):
            load_locked_review_context(self.lane_root, None)

    def test_missing_non_goals_lock_fails_closed(self) -> None:
        self.write_locks("One goal\n", None)
        with self.assertRaisesRegex(LockedContextError, r"\.locked-non-goals"):
            load_locked_review_context(self.lane_root, None)

    def test_blank_locks_fail_closed(self) -> None:
        for goal, non_goals, expected in (
            (" \n", "None\n", r"\.locked-goal"),
            ("One goal\n", "\n\t\n", r"\.locked-non-goals"),
        ):
            with self.subTest(expected=expected):
                self.write_locks(goal, non_goals)
                with self.assertRaisesRegex(LockedContextError, expected):
                    load_locked_review_context(self.lane_root, None)

    def test_plan_bound_review_accepts_exact_matching_locks(self) -> None:
        self.write_locks(
            "Deliver room coordination.\n- Keep **Markdown**.\n",
            "- Keep the harness unchanged.\n",
        )
        context = load_locked_review_context(self.lane_root, self.plan)
        self.assertEqual(context.goal, "Deliver room coordination.\n- Keep **Markdown**.")
        self.assertEqual(context.non_goals, "- Keep the harness unchanged.")

    def test_plan_goal_mismatch_fails_closed(self) -> None:
        self.write_locks("Another goal\n", "- Keep the harness unchanged.\n")
        with self.assertRaisesRegex(LockedContextError, "Goal.*does not match"):
            load_locked_review_context(self.lane_root, self.plan)

    def test_plan_non_goals_mismatch_fails_closed(self) -> None:
        self.write_locks("Deliver room coordination.\n- Keep **Markdown**.\n", "None\n")
        with self.assertRaisesRegex(LockedContextError, "Non-Goals.*does not match"):
            load_locked_review_context(self.lane_root, self.plan)

    def test_plan_without_required_sections_fails_closed(self) -> None:
        self.write_locks("One goal\n", "None\n")
        self.plan.write_text("## Goal\n\nOne goal\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Non-Goals"):
            load_locked_review_context(self.lane_root, self.plan)


class ScopeRoundTests(unittest.TestCase):
    """Exercise the documented entry point against real, isolated committed Git trees."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.run_command("git", "init", "-b", "main")
        (self.root / ".git/info/exclude").write_text("temp/\n")
        self.run_command("git", "config", "user.name", "Review Test")
        self.run_command("git", "config", "user.email", "review-test@example.com")
        (self.root / "source.py").write_text("first = 1\nsecond = 2\nthird = 3\n")
        (self.root / "source_test.py").write_text("def test_source(): pass\n")
        (self.root / "other.py").write_text("outside = 1\n")
        self.commit("source.py", "source_test.py", "other.py")
        self.run_command("git", "switch", "-c", "feat/chunk")
        locks = self.root / "temp/review-pr/feat-chunk"
        locks.mkdir(parents=True)
        (locks / ".locked-goal").write_text("Review all code in the production chunk.\n")
        (locks / ".locked-non-goals").write_text("None\n")
        self.manifest = self.root / "chunk.json"
        self.manifest.write_text(json.dumps({"files": ["source.py"], "test_files": ["source_test.py"]}))

    def run_command(self, *args: str) -> subprocess.CompletedProcess:
        result = subprocess.run(args, cwd=self.root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def commit(self, *paths: str) -> None:
        self.run_command("git", "add", "--", *paths)
        self.run_command("git", "commit", "-m", "fixture")

    def prologue(self, *args: str, success: bool = True) -> tuple[subprocess.CompletedProcess, dict[str, str]]:
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "--base", "main", "--scope", str(self.manifest), *args],
            cwd=self.root, capture_output=True, text=True,
        )
        if success:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result, dict(line.split("=", 1) for line in result.stdout.splitlines() if "=" in line)

    def finish(self, output: dict[str, str]) -> None:
        (self.root / output["STATE_DIR"] / f"round-{int(output['ROUND']):02d}" / "review.md").write_text("completed review\n")

    def test_round_one_reads_unchanged_whole_committed_files(self) -> None:
        (self.root / "source.py").write_text("dirty source\n")
        _, output = self.prologue("--reviewer", "test")
        self.assertEqual(output["MODE"], "full")
        self.assertEqual(output["TARGET_KIND"], "scope")
        scope = load_review_scope(self.manifest, self.root)
        state = f"temp/review-pr/feat-chunk/scopes/{scope.scope_hash}"
        self.assertEqual(output["SCOPE_HASH"], scope.scope_hash)
        self.assertEqual(output["STATE_DIR"], f"{state}/test")
        self.assertEqual(output["SCOPE_FILE"], f"{state}/scope.json")
        self.assertEqual(json.loads((self.root / output["SCOPE_FILE"]).read_text()), scope.manifest)
        self.assertEqual(output["SCOPE_SNAPSHOT"], f"{state}/test/round-01/scope-snapshot.json")
        snapshot = json.loads((self.root / output["SCOPE_SNAPSHOT"]).read_text())
        self.assertEqual(snapshot["head"], self.run_command("git", "rev-parse", "HEAD").stdout.strip())
        self.assertEqual(snapshot["files"]["source.py"]["text"], "first = 1\nsecond = 2\nthird = 3\n")
        self.assertEqual(output["DIFF_DELTA"], "none")
        self.assertEqual(output["LOCKED_GOAL_FILE"], "temp/review-pr/feat-chunk/.locked-goal")
        self.assertEqual(output["LOCKED_NON_GOALS_FILE"], "temp/review-pr/feat-chunk/.locked-non-goals")
        patch = (self.root / output["DIFF_SNAPSHOT"]).read_text()
        self.assertIn("+first = 1\n+second = 2\n+third = 3", patch)
        self.assertIn("source_test.py", patch)
        self.assertNotIn("dirty source", patch)
        self.assertNotIn("other.py", patch)
        self.assertEqual(output["SCOPE_TEST_FILES"], "source_test.py")

    def test_scoped_review_renders_with_canonical_manifest_only(self) -> None:
        _, first = self.prologue("--reviewer", "rules")
        self.finish(first)
        _, output = self.prologue("--reviewer", "rules", "--devils-advocate")
        directory = (self.root / output["SCOPE_SNAPSHOT"]).parent
        review = directory / "review.md"
        response = directory / "chat-response.md"
        review.write_text(f"""# Review Round {output['ROUND']} — Code Review

**Branch**: {output['BRANCH']} @ {output['HEAD']}
**Base**: {output['BASE']}
**Plan (if any)**: None
**Locked Goal**: {(self.root / output['LOCKED_GOAL_FILE']).read_text().strip()}
**Scope Hash**: {output['SCOPE_HASH']}
**Scope File**: {output['SCOPE_FILE']}
**Reviewer**: {output['REVIEWER']}
**Posture**: {output['POSTURE']}
**Date**: 2026-12-31

## Previous Findings Reconciliation

| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|

> Summary: No previous findings to reconcile.

## New Findings and Recommendations

None.

## Sync Checklist (CONSISTENCY drift, non-blocking)

None.

## Areas Explored This Round

- Source Files Read: source.py
- Tests Run: None.
- Dimensions Covered: 1-9
- Candidates Ruled Out: None.

## Code Readiness

- **Verdict**: Ready
- **Convergence Trend**: No new findings and no changes.
""", encoding="utf-8")
        command = [
            sys.executable, str(SCRIPT.parents[2] / "_mahjong/cli_extensions/review_artifact.py"),
            "render-response", "--review-file", str(review), "--output", str(response), "--scope",
        ]
        rendered = self.run_command(*command, output["SCOPE_FILE"]).stdout
        self.assertEqual(rendered, response.read_text(encoding="utf-8"))
        self.assertIn(f"**Scope Hash**: {output['SCOPE_HASH']}", rendered)
        self.assertIn(f"**Scope File**: {output['SCOPE_FILE']}", rendered)
        self.assertIn("> Summary: No previous findings to reconcile.", rendered)
        self.assertNotIn("| # | Source |", rendered)
        self.assertNotIn("## Areas Explored This Round", rendered)
        self.manifest.write_text("other.py\n")
        mismatch = subprocess.run([*command, str(self.manifest)], cwd=self.root, capture_output=True, text=True)
        self.assertEqual(mismatch.returncode, 2)
        self.assertIn("Scope Hash", mismatch.stderr)
        self.assertEqual(response.read_text(encoding="utf-8"), rendered)

    def test_prologue_prints_origin_lock(self) -> None:
        _, output = self.prologue("--reviewer", "test")
        self.assertEqual(output["LOCKED_ORIGIN_FILE"], "none")
        (self.root / "temp/review-pr/feat-chunk/.locked-origin").write_text("Review this chunk\n")
        _, output = self.prologue("--reviewer", "other")
        self.assertEqual(output["LOCKED_ORIGIN_FILE"], "temp/review-pr/feat-chunk/.locked-origin")

    def test_round_two_uses_only_chunk_delta_and_prior_lane(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        (self.root / "source.py").write_text("first = 1\nsecond = 20\nthird = 3\n")
        (self.root / "other.py").write_text("outside = 2\n")
        self.commit("source.py", "other.py")
        _, second = self.prologue("--reviewer", "test", "--devils-advocate")
        self.assertEqual(second["MODE"], "incremental")
        self.assertEqual(second["ROUND"], "2")
        self.assertIn("test/round-01/review.md", second["PREV_REVIEWS"])
        patch = (self.root / second["DIFF_DELTA"]).read_text()
        self.assertIn("-second = 2\n+second = 20", patch)
        self.assertNotIn("source_test.py", patch)
        self.assertNotIn("other.py", patch)

    def test_dirty_reviewer_probe_does_not_become_author_delta(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        (self.root / "source_test.py").write_text("def test_source(): assert False\n")
        _, second = self.prologue("--reviewer", "test")
        self.assertEqual((self.root / second["DIFF_DELTA"]).read_text(), "")

    def test_committed_mode_change_is_visible_without_a_content_change(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        self.run_command("git", "update-index", "--chmod=+x", "source.py")
        self.run_command("git", "commit", "-m", "make source executable")
        _, second = self.prologue("--reviewer", "test")
        patch = (self.root / second["DIFF_DELTA"]).read_text()
        self.assertIn("old mode 100644\nnew mode 100755", patch)
        self.assertNotIn("source_test.py", patch)

    def test_new_declared_probe_enters_delta_only_when_adopted(self) -> None:
        self.manifest.write_text(json.dumps({"files": ["source.py"], "test_files": ["new_test.py"]}))
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        (self.root / "new_test.py").write_text("def test_regression(): pass\n")
        _, dirty = self.prologue("--reviewer", "test")
        self.assertEqual((self.root / dirty["DIFF_DELTA"]).read_text(), "")
        self.commit("new_test.py")
        _, adopted = self.prologue("--reviewer", "test")
        self.assertIn("+def test_regression()", (self.root / adopted["DIFF_DELTA"]).read_text())

    def test_deletion_keeps_fixed_target_and_reports_delta(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        self.run_command("git", "rm", "source.py")
        self.run_command("git", "commit", "-m", "delete fixture")
        _, second = self.prologue("--reviewer", "test")
        self.assertEqual(second["SCOPE_HASH"], first["SCOPE_HASH"])
        self.assertIn("deleted file mode", (self.root / second["DIFF_DELTA"]).read_text())

    def test_entire_chunk_deletion_is_still_an_incremental_delta(self) -> None:
        self.manifest.write_text("source.py\n")
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        self.run_command("git", "rm", "source.py")
        self.run_command("git", "commit", "-m", "delete whole chunk")
        _, second = self.prologue("--reviewer", "test")
        self.assertEqual(second["MODE"], "incremental")
        self.assertIn("-first = 1", (self.root / second["DIFF_DELTA"]).read_text())

    def test_rebase_with_identical_chunk_is_empty_delta(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        self.run_command("git", "commit", "--allow-empty", "-m", "different head")
        _, second = self.prologue("--reviewer", "test")
        self.assertNotEqual(first["HEAD"], second["HEAD"])
        self.assertEqual((self.root / second["DIFF_DELTA"]).read_text(), "")

    def test_scope_and_lanes_and_branch_history_are_isolated(self) -> None:
        branch_history = self.root / "temp/review-pr/feat-chunk/test/round-01"
        branch_history.mkdir(parents=True)
        (branch_history / "review.md").write_text("branch review")
        _, first = self.prologue("--reviewer", "test")
        self.assertEqual(first["MODE"], "full")
        self.finish(first)
        _, other_lane = self.prologue("--reviewer", "other")
        self.assertEqual(other_lane["MODE"], "full")
        self.manifest.write_text("other.py\n")
        _, other_chunk = self.prologue("--reviewer", "test")
        self.assertEqual(other_chunk["MODE"], "full")
        self.assertNotEqual(other_chunk["SCOPE_HASH"], first["SCOPE_HASH"])

    def test_bare_round_continuation_and_named_lane_ambiguity(self) -> None:
        _, first = self.prologue()
        self.finish(first)
        _, second = self.prologue()
        self.assertEqual(second["MODE"], "incremental")
        self.finish(second)
        _, named = self.prologue("--reviewer", "named")
        self.finish(named)
        result, _ = self.prologue(success=False)
        self.assertEqual(result.returncode, 1)
        self.assertIn("lane", result.stdout)

    def test_chunk_ledgers_do_not_mix_with_branch_or_other_chunks(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        root = self.root / "temp/address-review-comments/feat-chunk"
        chunk = f"scopes/{first['SCOPE_HASH']}"
        for index, suffix in enumerate(("branch", f"{chunk}/z", "scopes/other/two", f"{chunk}/a", f"{chunk}/plan")):
            ledger = root / suffix / "triage.md"
            ledger.parent.mkdir(parents=True)
            mode = "plan" if suffix.endswith("/plan") else "pr"
            header = f"**Mode**: {mode}\n"
            if suffix.startswith("scopes/") and mode == "pr":
                header += f"**Scope Hash**: {suffix.split('/')[1]}\n"
            ledger.write_text(header + "\n## APPLY\nNone.\n")
            os.utime(ledger, (100 + index, 100 + index))
        _, current = self.prologue("--reviewer", "test")
        self.assertEqual(current["TRIAGE_LEDGER"].split(","), [
            f"temp/address-review-comments/feat-chunk/{chunk}/{run}/triage.md" for run in ("z", "a")
        ])

    def test_bare_missing_history_cannot_start_a_different_lane_on_retry(self) -> None:
        _, first = self.prologue()
        self.finish(first)
        (self.root / first["SCOPE_SNAPSHOT"]).unlink()
        for _ in range(2):
            result, _ = self.prologue(success=False)
            self.assertEqual(result.returncode, 1)
            self.assertIn("previous scope snapshot", result.stdout)

    def test_missing_incremental_snapshot_fails_closed(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        (self.root / first["SCOPE_SNAPSHOT"]).unlink()
        result, _ = self.prologue("--reviewer", "test", success=False)
        self.assertEqual(result.returncode, 1)
        self.assertIn("previous scope snapshot", result.stdout)

    def test_corrupt_incremental_snapshot_fails_without_traceback(self) -> None:
        _, first = self.prologue("--reviewer", "test")
        self.finish(first)
        (self.root / first["SCOPE_SNAPSHOT"]).write_text('{"head":"' + "a" * 40 + '","files":[]}')
        result, _ = self.prologue("--reviewer", "test", success=False)
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("Traceback", result.stderr)
        self.assertIn("previous scope snapshot", result.stdout)

    def test_missing_source_and_plan_targets_fail(self) -> None:
        for value in ("missing.py\n", "plans/example.md\n"):
            self.manifest.write_text(value)
            result, _ = self.prologue("--reviewer", "test", success=False)
            self.assertNotEqual(result.returncode, 0)

    def test_canonical_manifest_identity_and_test_write_allowlist(self) -> None:
        first = load_review_scope(self.manifest, self.root)
        self.manifest.write_text("# same chunk\nsource_test.py\n./source.py\nsource.py\n")
        second = load_review_scope(self.manifest, self.root)
        self.assertEqual(first.scope_hash, second.scope_hash)
        self.manifest.write_text(json.dumps({"files": ["source.py"], "test_files": []}))
        self.assertNotEqual(first.scope_hash, load_review_scope(self.manifest, self.root).scope_hash)

    def test_explicit_empty_allowlist_preserves_test_coverage_but_forbids_writes(self) -> None:
        files = ["source.py", "source_test.py"]
        self.manifest.write_text(json.dumps(files))
        _, inferred = self.prologue("--reviewer", "same")
        self.finish(inferred)
        self.assertEqual(inferred["SCOPE_TEST_FILES"], "source_test.py")
        self.manifest.write_text(json.dumps({"files": files, "test_files": []}))
        _, readonly = self.prologue("--reviewer", "same")
        self.assertEqual(readonly["MODE"], "full")
        self.assertEqual(readonly["SCOPE_TEST_FILES"], "none")
        self.assertNotEqual(inferred["SCOPE_HASH"], readonly["SCOPE_HASH"])
        self.assertIn("source_test.py", (self.root / readonly["DIFF_SNAPSHOT"]).read_text())

    def test_explicit_allowlist_disables_inference_for_other_test_files(self) -> None:
        self.manifest.write_text(json.dumps({
            "files": ["source.py", "source_test.py"],
            "test_files": ["second_test.ts", "first_test.rs", "first_test.rs"],
        }))
        _, output = self.prologue()
        self.assertEqual(output["SCOPE_TEST_FILES"], "first_test.rs,second_test.ts")
        manifest = json.loads((self.root / output["SCOPE_FILE"]).read_text())
        self.assertEqual(manifest["files"], ["first_test.rs", "second_test.ts", "source.py", "source_test.py"])
        self.assertEqual(manifest["test_files"], ["first_test.rs", "second_test.ts"])

    def test_round_one_requires_present_content_and_every_non_probe_file(self) -> None:
        for files in (["absent_test.py"], ["source.py", "absent.py"]):
            with self.subTest(files=files):
                self.manifest.write_text(json.dumps(files))
                result, _ = self.prologue(success=False)
                self.assertEqual(result.returncode, 1)
                self.assertIn("HEAD", result.stdout)

    def test_third_round_compares_with_last_completed_snapshot(self) -> None:
        _, first = self.prologue("--reviewer", "check")
        self.finish(first)
        (self.root / "source.py").write_text("second = 20\n")
        self.commit("source.py")
        _, second = self.prologue("--reviewer", "check")
        self.finish(second)
        (self.root / "source.py").write_text("second = 30\n")
        self.commit("source.py")
        _, third = self.prologue("--reviewer", "check")
        self.assertEqual(third["ROUND"], "3")
        self.assertEqual(third["PREV_REVIEWS"].split(","), [
            f"{first['STATE_DIR']}/round-{n:02d}/review.md" for n in (1, 2)
        ])
        self.assertIn("-second = 20\n+second = 30", (self.root / third["DIFF_DELTA"]).read_text())

    def test_invalid_paths_and_production_probe_permissions_fail(self) -> None:
        for value in (
            {"files": []}, {"files": ["../source.py"]}, {"files": ["source.py"], "test_files": ["source.py"]},
            {"files": ["source.py"], "test_files": ["docs_test.md"]},
            {"files": ["source.py"], "extra": []}, {"files": ["temp/probe_test.py"]},
            {"files": ["docs/plans/example.md"]},
        ):
            with self.subTest(value=value):
                self.manifest.write_text(json.dumps(value))
                with self.assertRaises(ReviewScopeError):
                    load_review_scope(self.manifest, self.root)

    def test_symlink_and_binary_targets_fail(self) -> None:
        alias = self.root / "alias.py"
        alias.symlink_to(self.root / "source.py")
        self.manifest.write_text("alias.py\n")
        result, _ = self.prologue("--reviewer", "test", success=False)
        self.assertNotEqual(result.returncode, 0)
        (self.root / "binary.bin").write_bytes(b"a\0b")
        self.commit("binary.bin")
        self.manifest.write_text("binary.bin\n")
        result, _ = self.prologue("--reviewer", "test", success=False)
        self.assertEqual(result.returncode, 1)
        self.assertIn("binary", result.stdout)


if __name__ == "__main__":
    unittest.main()
