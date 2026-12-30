"""Unit tests for the PR format checker and goal-context lock contract."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from pr_format_check import (  # noqa: E402
    check_body,
    check_title,
    parse_body_template,
    parse_title_types,
    run,
)
from cli_extensions.pr_goal_context import (  # noqa: E402
    build_context,
    extract_plan_section,
    locked_context_paths,
    locked_origin_path,
    prepare_context,
)

TEMPLATE_PATH = Path(__file__).resolve().parents[2] / "references" / "pr-template.md"
BODY_TEMPLATE_PATH = (
    Path(__file__).resolve().parents[4] / ".github" / "pull_request_template.md"
)
GATE_EVIDENCE = "- [x] gate-and-fix — PASS, head `0123abc`, report `temp/gate-and-fix/b/round-1.md`"
E2E_EVIDENCE = "- [x] e2e-test — GREEN, head `0123abc`, report `temp/e2e/runs/run/report.md`"


def valid_body() -> str:
    return "\n".join(
        [
            "## Summary",
            "",
            "- **Main change**: Validate PR workflow formatting and verification evidence",
            "",
            "## Goal",
            "",
            "Unify workflow validation",
            "",
            "## Non-Goals",
            "",
            "None",
            "",
            "## Changes",
            "",
            "- Unify PR template and validator",
            "",
            "## Verification",
            "",
            E2E_EVIDENCE,
            GATE_EVIDENCE,
            "- [x] `python3 -m unittest`: passed",
            "",
            "## Screenshots / GIFs",
            "",
            "No UI changes",
            "",
            "## Additional Notes",
            "",
            "None",
        ]
    )


def valid_draft_body() -> str:
    return (
        valid_body()
        .replace(
            f"{E2E_EVIDENCE}\n{GATE_EVIDENCE}\n- [x] `python3 -m unittest`: passed",
            "- [ ] e2e-test — pending\n- [ ] gate-and-fix — pending",
        )
        .replace(
            "## Additional Notes\n\nNone",
            "## Additional Notes\n\nGates are not configured yet; verification will follow.",
        )
    )


class PrFormatCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.template_text = TEMPLATE_PATH.read_text(encoding="utf-8")
        self.title_types = parse_title_types(self.template_text)
        self.sections, self.placeholders, self.boxes = parse_body_template(
            BODY_TEMPLATE_PATH.read_text(encoding="utf-8")
        )

    def check(self, body: str, phase: str = "final") -> list[str]:
        return check_body(body, self.sections, self.placeholders, self.boxes, phase=phase)

    def test_template_declares_types_and_sections(self) -> None:
        self.assertIn("feat", self.title_types)
        self.assertIn("infra", self.title_types)
        self.assertEqual(
            self.sections,
            [
                "Summary",
                "Goal",
                "Non-Goals",
                "Changes",
                "Verification",
                "Screenshots / GIFs",
                "Additional Notes",
            ],
        )

    def test_valid_title_and_body_pass(self) -> None:
        self.assertEqual(check_title("[infra] unify workflow validation", self.title_types), [])
        self.assertEqual(self.check(valid_body()), [])

    def test_draft_phase_allows_only_scoped_pending_items(self) -> None:
        body = valid_draft_body()
        self.assertEqual(self.check(body, phase="draft"), [])

        final_problems = self.check(body)
        self.assertTrue(any("unchecked boxes" in problem for problem in final_problems))

        draft_problems = self.check(valid_body(), phase="draft")
        self.assertTrue(any("needs at least one pending item" in problem for problem in draft_problems))

        malformed_pending_test = body.replace(
            "- [ ] e2e-test — pending\n- [ ] gate-and-fix — pending",
            "- [ ]e2e-test — pending\n- [ ]gate-and-fix — pending",
        )
        draft_problems = self.check(malformed_pending_test, phase="draft")
        self.assertTrue(any("needs at least one pending item" in problem for problem in draft_problems))

        half_proven = body.replace("- [ ] gate-and-fix — pending", GATE_EVIDENCE)
        self.assertEqual(self.check(half_proven, phase="draft"), [])

        unchecked_summary = body.replace(
            "- **Main change**: Validate PR workflow formatting and verification evidence",
            "- [ ] Summary pending",
        )
        draft_problems = self.check(unchecked_summary, phase="draft")
        self.assertTrue(
            any("section `Summary` contains unchecked" in problem for problem in draft_problems)
        )

    def test_title_rejects_unknown_type_and_bad_shape(self) -> None:
        self.assertTrue(check_title("infra: description", self.title_types))
        self.assertTrue(check_title("[nope] description", self.title_types))
        self.assertTrue(check_title("[feat]", self.title_types))
        self.assertTrue(check_title(" [feat] description ", self.title_types))

    def test_body_rejects_missing_or_reordered_sections(self) -> None:
        body = valid_body().replace("## Additional Notes", "## Notes")
        problems = self.check(body)
        self.assertTrue(any("H2 sections" in problem for problem in problems))

    def test_body_rejects_missing_required_sections(self) -> None:
        body = valid_body().replace("## Screenshots / GIFs\n\nNo UI changes\n\n", "")
        problems = self.check(body)
        self.assertTrue(any("H2 sections" in problem for problem in problems))

    def test_body_rejects_unchecked_boxes_and_empty_verification(self) -> None:
        body = valid_body().replace(
            "- [x] `python3 -m unittest`: passed", "- [ ] `python3 -m unittest`: not run"
        )
        problems = self.check(body)
        self.assertTrue(any("unchecked" in problem for problem in problems))

        body = valid_body().replace(
            f"{E2E_EVIDENCE}\n{GATE_EVIDENCE}\n- [x] `python3 -m unittest`: passed",
            "Manually checked",
        )
        problems = self.check(body)
        self.assertTrue(any("at least one checked item" in problem for problem in problems))

    def test_template_verification_boxes_are_required(self) -> None:
        self.assertEqual(self.boxes, ["e2e-test", "gate-and-fix"])

        problems = self.check(valid_body().replace(f"{GATE_EVIDENCE}\n", ""))
        self.assertTrue(any("exactly one `gate-and-fix` box" in problem for problem in problems))

        problems = self.check(
            valid_body().replace(GATE_EVIDENCE, f"{GATE_EVIDENCE}\n{GATE_EVIDENCE}")
        )
        self.assertTrue(any("exactly one `gate-and-fix` box" in problem for problem in problems))

    def test_checked_template_box_needs_head_and_report(self) -> None:
        for unproven in (
            "- [x] gate-and-fix",
            "- [x] gate-and-fix — PASS, report `temp/gate-and-fix/b/round-1.md`",
            "- [x] gate-and-fix — PASS, head `0123abc`",
        ):
            problems = self.check(valid_body().replace(GATE_EVIDENCE, unproven))
            self.assertTrue(
                any("checked `gate-and-fix` box must cite" in problem for problem in problems),
                unproven,
            )

    def test_writing_guidance_names_only_template_sections(self) -> None:
        guidance = [
            line.removeprefix("### ")
            for line in self.template_text.split("# PR Description", 1)[1].splitlines()
            if line.startswith("### ")
        ]
        self.assertEqual(guidance, self.sections)
        self.assertNotIn("\n## ", self.template_text.split("# PR Description", 1)[1])

    def test_body_rejects_comments(self) -> None:
        problems = self.check(valid_body().replace("No UI changes", "<!-- pending -->"))
        self.assertTrue(any("HTML comments" in problem for problem in problems))

    def test_placeholders_are_derived_from_the_template(self) -> None:
        self.assertIn("[List changes grouped by theme; do not list file names]", self.placeholders)
        self.assertIn("[What this PR is meant to achieve]", self.placeholders)
        self.assertIn('[What is explicitly out of scope; write "None" if none]', self.placeholders)

        for placeholder in self.placeholders:
            problems = self.check(valid_body().replace("No UI changes", placeholder))
            self.assertTrue(
                any("placeholder left in place" in problem for problem in problems),
                f"template placeholder was not blocked: {placeholder}",
            )

    def test_fenced_code_does_not_trigger_checks(self) -> None:
        body = valid_body().replace(
            "No UI changes",
            "\n".join(
                [
                    "```markdown",
                    "- [ ] Example code block",
                    "- [What this PR is meant to achieve]",
                    "<!-- comment -->",
                    "```",
                    "See example above.",
                ]
            ),
        )
        self.assertEqual(self.check(body), [])

    def test_run_validates_against_real_template(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            body_path = Path(directory) / "body.md"
            context_path = Path(directory) / "goal-context.md"
            locked_goal_path = Path(directory) / ".locked-goal"
            body_path.write_text(valid_body(), encoding="utf-8")
            context_path.write_text(
                "## Goal\n\nUnify workflow validation\n\n## Non-Goals\n\nNone\n",
                encoding="utf-8",
            )
            locked_goal_path.write_text("Unify workflow validation\n", encoding="utf-8")
            self.assertEqual(
                run(
                    TEMPLATE_PATH,
                    "[infra] unify workflow validation",
                    body_path,
                    goal_context_path=context_path,
                    locked_goal_path=locked_goal_path,
                ),
                [],
            )

            body_path.write_text(valid_draft_body(), encoding="utf-8")
            self.assertEqual(
                run(
                    TEMPLATE_PATH,
                    "[infra] unify workflow validation",
                    body_path,
                    goal_context_path=context_path,
                    locked_goal_path=locked_goal_path,
                    phase="draft",
                ),
                [],
            )

    def test_plan_context_appends_verbatim_sections_in_argument_order(self) -> None:
        first = "\n".join(
            [
                "# A",
                "",
                "## Goal",
                "",
                "First goal.  ",
                "- Preserve **Markdown**.",
                "",
                "## Non-Goals",
                "",
                "- Do not change A.",
                "",
                "## Implementation",
                "",
                "Details.",
                "",
            ]
        )
        second = """# B

## Goal

Second goal.

```text
## Inside fence is not a section
```

## Non-Goals

- Do not change B.
"""
        goal, non_goal = build_context([first, second])
        self.assertEqual(
            goal,
            "First goal.  \n- Preserve **Markdown**.\n\nSecond goal.\n\n```text\n## Inside fence is not a section\n```",
        )
        self.assertEqual(non_goal, "- Do not change A.\n\n- Do not change B.")

    def test_plan_context_rejects_missing_duplicate_or_empty_sections(self) -> None:
        with self.assertRaisesRegex(ValueError, "missing.*Non-Goals"):
            build_context(["## Goal\n\nHas goal\n"])
        with self.assertRaisesRegex(ValueError, "duplicate.*Goal"):
            build_context(["## Goal\n\nOne\n\n## Goal\n\nTwo\n\n## Non-Goals\n\nNone\n"])
        with self.assertRaisesRegex(ValueError, "empty.*Goal"):
            extract_plan_section("## Goal\n\n## Non-Goals\n\nNone\n", "Goal")

    def test_prepare_context_writes_fragment_and_review_lock(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            plan_a = root / "a.md"
            plan_b = root / "b.md"
            output = root / "pr-goal-context.md"
            plan_a.write_text("## Goal\n\nGoal A\n\n## Non-Goals\n\nNon-goal A\n", encoding="utf-8")
            plan_b.write_text("## Goal\n\nGoal B\n\n## Non-Goals\n\nNon-goal B\n", encoding="utf-8")

            locked = prepare_context(
                branch="feat/a/b",
                output_path=output,
                repo_root=root,
                plan_paths=[plan_a, plan_b],
            )

            self.assertEqual(
                output.read_text(encoding="utf-8"),
                "## Goal\n\nGoal A\n\nGoal B\n\n## Non-Goals\n\nNon-goal A\n\nNon-goal B\n",
            )
            self.assertEqual(locked, root / "temp/review-pr/feat-a-b/.locked-goal")
            self.assertEqual(locked.read_text(encoding="utf-8"), "Goal A\n\nGoal B\n")
            self.assertEqual(
                (root / "temp/review-pr/feat-a-b/.locked-non-goals").read_text(encoding="utf-8"),
                "Non-goal A\n\nNon-goal B\n",
            )
            self.assertEqual(
                locked_origin_path(root, "feat/a/b").read_text(encoding="utf-8"),
                output.read_text(encoding="utf-8"),
            )

    def test_prepare_context_uses_authored_goal_with_origin(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            goal = root / "goal.md"
            non_goal = root / "non-goal.md"
            output = root / "pr-goal-context.md"
            origin = root / "origin.md"
            goal.write_text("Port commit-and-push and pr skills.\n", encoding="utf-8")
            non_goal.write_text("None\n", encoding="utf-8")
            origin.write_text("\nDeveloper request: port these two skills.\n\n", encoding="utf-8")

            locked = prepare_context(
                branch="infra/pr-skill",
                output_path=output,
                repo_root=root,
                goal_path=goal,
                non_goal_path=non_goal,
                origin_path=origin,
            )

            self.assertEqual(
                output.read_text(encoding="utf-8"),
                "## Goal\n\nPort commit-and-push and pr skills.\n\n## Non-Goals\n\nNone\n",
            )
            self.assertEqual(locked.read_text(encoding="utf-8"), "Port commit-and-push and pr skills.\n")
            self.assertEqual(
                locked_context_paths(root, "infra/pr-skill")[1].read_text(encoding="utf-8"),
                "None\n",
            )
            self.assertEqual(
                locked_origin_path(root, "infra/pr-skill").read_text(encoding="utf-8"),
                "Developer request: port these two skills.\n",
            )

    def test_prepare_context_rejects_authored_goal_without_origin(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            goal = root / "goal.md"
            non_goal = root / "non-goal.md"
            blank = root / "blank.md"
            goal.write_text("Goal\n", encoding="utf-8")
            non_goal.write_text("None\n", encoding="utf-8")
            blank.write_text(" \n", encoding="utf-8")
            for origin, message in ((None, "--origin-file"), (blank, "origin must not be empty")):
                with self.subTest(origin=str(origin) if origin else None), self.assertRaisesRegex(
                    ValueError, message
                ):
                    prepare_context(
                        branch="feat/table",
                        output_path=root / "pr-goal-context.md",
                        repo_root=root,
                        goal_path=goal,
                        non_goal_path=non_goal,
                        origin_path=origin,
                    )

    def test_relock_requires_appended_developer_ruling(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            plan, goal, non_goal, origin, replaced = (
                root / name for name in ("p.md", "g.md", "n.md", "o.md", "r.md")
            )
            plan.write_text("## Goal\n\nFix export.\n\n## Non-Goals\n\nDo not change codecs.\n", encoding="utf-8")
            kw = dict(branch="feat/export", output_path=root / "ctx.md", repo_root=root)
            prepare_context(plan_paths=[plan], **kw)
            goal_lock, non_goal_lock = locked_context_paths(root, "feat/export")
            origin_lock = locked_origin_path(root, "feat/export")
            goal.write_text("Fix export and add codec selection.\n", encoding="utf-8")
            non_goal.write_text("None\n", encoding="utf-8")
            replaced.write_text("Totally different origin\n", encoding="utf-8")

            with self.assertRaisesRegex(ValueError, "append-only"):
                prepare_context(goal_path=goal, non_goal_path=non_goal, origin_path=replaced, **kw)

            for origin_path in (None, origin_lock):
                with self.assertRaisesRegex(ValueError, "appending the developer ruling"):
                    prepare_context(goal_path=goal, non_goal_path=non_goal, origin_path=origin_path, **kw)

            origin.write_text(
                origin_lock.read_text(encoding="utf-8")
                + "\nQuestion: May this PR also add codec selection?\n"
                + "Developer: Yes, include codec selection in this PR.\n",
                encoding="utf-8",
            )
            prepare_context(goal_path=goal, non_goal_path=non_goal, origin_path=origin, **kw)

            with self.assertRaisesRegex(ValueError, "pr --relock"):
                prepare_context(plan_paths=[plan], **kw)
            self.assertEqual(goal_lock.read_text(encoding="utf-8"), "Fix export and add codec selection.\n")
            self.assertEqual(non_goal_lock.read_text(encoding="utf-8"), "None\n")

    def test_run_rejects_pr_or_lock_drift_from_prepared_context(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            body_path = root / "body.md"
            context_path = root / "goal-context.md"
            locked_goal_path = root / ".locked-goal"
            context_path.write_text(
                "## Goal\n\nOriginal goal\n\n## Non-Goals\n\n- No extensions\n",
                encoding="utf-8",
            )
            locked_goal_path.write_text("Original goal\n", encoding="utf-8")

            body_path.write_text(valid_body(), encoding="utf-8")
            problems = run(
                TEMPLATE_PATH,
                "[infra] unify workflow validation",
                body_path,
                goal_context_path=context_path,
                locked_goal_path=locked_goal_path,
            )
            self.assertTrue(any("`Goal`" in item and "prepared context" in item for item in problems))
            self.assertTrue(any("`Non-Goals`" in item and "prepared context" in item for item in problems))

            body_path.write_text(
                valid_body().replace("Unify workflow validation", "Original goal").replace("\nNone\n", "\n- No extensions\n", 1),
                encoding="utf-8",
            )
            locked_goal_path.write_text("Modified goal\n", encoding="utf-8")
            problems = run(
                TEMPLATE_PATH,
                "[infra] unify workflow validation",
                body_path,
                goal_context_path=context_path,
                locked_goal_path=locked_goal_path,
            )
            self.assertTrue(any("locked goal" in item for item in problems))


if __name__ == "__main__":
    unittest.main()
