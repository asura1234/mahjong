"""Tests for shared review artifact validation and deterministic chat rendering."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "cli_extensions" / "review_artifact.py"


def _previous_round(round_number: int) -> str:
    if round_number == 1:
        return "None."
    return """| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|
| 1 | R1-1 | previous issue | satisfactory | fixed |

> Summary: R1-1 satisfactory."""


EMPTY_PREVIOUS_ROUND = """| # | Source | Issue | Status | Evidence / Resolution |
|---|------|------|----------|-------------|

> Summary: No previous findings to reconcile."""


def _plan_review(round_number: int = 2) -> str:
    return f"""# Review Round {round_number} — Plan Review

**Plan**: docs/plans/demo.md
**Reviewer**: default
**Posture**: standard
**Date**: 2026-07-23

## Previous Findings Reconciliation

{_previous_round(round_number)}

## New Findings and Recommendations

### 1. PLAN_FINDING
- **Location**: plan location
- **Observation**: plan observation
- **Evidence**: plan evidence
- **Impact**: plan impact
- **Possible Fix / Options**: plan fix

## Sync Checklist (CONSISTENCY drift, non-blocking)

- PLAN_SYNC

## Areas Explored This Round

- PLAN_EXPLORATION_NOISE

## Plan Readiness

- **Verdict**: Not Ready
- **Suggested Status**: review-plan-in-progress
- **Convergence Trend**: R1 1 → R2 1
"""


def _pr_review(round_number: int = 2) -> str:
    return f"""# Review Round {round_number} — Code Review

**Branch**: feature/demo @ abc1234
**Base**: origin/master @ def5678
**Plan (if any)**: docs/plans/demo.md
**Locked Goal**: Fix only the demo behavior.
**Reviewer**: default
**Posture**: standard
**Date**: 2026-07-23

## Previous Findings Reconciliation

{_previous_round(round_number)}

## New Findings and Recommendations

### 1. PR_FINDING
- **Location**: src/demo.py:1
- **Dimension**: 4. Correctness
- **Observation**: PR_OBSERVATION
- **Evidence**: PR_EVIDENCE
- **Impact**: PR_IMPACT
- **Possible Fix**: PR_FIX

```text
## Areas Explored This Round
FENCED_HEADING_MUST_SURVIVE
```

## Sync Checklist (CONSISTENCY drift, non-blocking)

- PR_SYNC

## Areas Explored This Round

- PR_EXPLORATION_NOISE

## Code Readiness

- **Verdict**: Not Ready
- **Convergence Trend**: R1 1 → R2 1
"""


def _run_cli(review: Path, output: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            sys.executable,
            str(SCRIPT),
            "render-response",
            "--review-file",
            str(review),
            "--output",
            str(output),
        ],
        capture_output=True,
        text=True,
    )


def _write(path: Path, content: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    return path


class _TempDirTestCase(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def tmp_path(self, name: str) -> Path:
        path = self.root / name
        path.mkdir()
        return path


class DeterministicRenderingTests(_TempDirTestCase):
    def test_all_modes_preserve_developer_context_and_collapse_only_bookkeeping(self) -> None:
        cases = [
            (
                "plan",
                _plan_review(),
                "**Plan**: docs/plans/demo.md",
                "PLAN_FINDING",
                "PLAN_SYNC",
                "- **Verdict**: Not Ready",
            ),
            (
                "pr",
                _pr_review(),
                "**Plan (if any)**: docs/plans/demo.md",
                "PR_FINDING",
                "PR_SYNC",
                "- **Verdict**: Not Ready",
            ),
        ]
        for name, content, context, finding, sync, verdict in cases:
            with self.subTest(mode=name):
                review = _write(self.tmp_path(name) / "round-02" / "review.md", content)
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 0, result.stderr)
                rendered = output.read_text()
                self.assertEqual(result.stdout, rendered)
                for expected in (
                    context,
                    finding,
                    sync,
                    verdict,
                    "> Summary: R1-1 satisfactory.",
                ):
                    self.assertIn(expected, rendered)
                self.assertNotIn("| R1-1 |", rendered)
                self.assertNotIn("previous issue", rendered)
                self.assertNotIn("EXPLORATION_NOISE", rendered)

    def test_pr_round_two_matches_exact_golden_response(self) -> None:
        review = _write(self.root / "round-02" / "review.md", _pr_review())
        output = review.with_name("chat-response.md")

        result = _run_cli(review, output)

        expected = """# Review Round 2 — Code Review

**Branch**: feature/demo @ abc1234
**Base**: origin/master @ def5678
**Plan (if any)**: docs/plans/demo.md
**Locked Goal**: Fix only the demo behavior.
**Reviewer**: default
**Posture**: standard
**Date**: 2026-07-23

## Previous Findings Reconciliation

> Summary: R1-1 satisfactory.

## New Findings and Recommendations

### 1. PR_FINDING
- **Location**: src/demo.py:1
- **Dimension**: 4. Correctness
- **Observation**: PR_OBSERVATION
- **Evidence**: PR_EVIDENCE
- **Impact**: PR_IMPACT
- **Possible Fix**: PR_FIX

```text
## Areas Explored This Round
FENCED_HEADING_MUST_SURVIVE
```

## Sync Checklist (CONSISTENCY drift, non-blocking)

- PR_SYNC

## Code Readiness

- **Verdict**: Not Ready
- **Convergence Trend**: R1 1 → R2 1
"""
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, expected)
        self.assertEqual(output.read_text(), expected)

    def test_pr_finding_proof_marks_render_verbatim(self) -> None:
        for name, evidence in (
            (
                "tui-run",
                "- **Evidence**: PROVEN: APP-07 step 3 @ temp/review-pr/feature-demo/default/round-02/tui/run/report.md"
                " — expected the draft kept, saw an empty composer",
            ),
            ("unproven", "- **Evidence**: UNPROVEN"),
        ):
            with self.subTest(evidence=name):
                review = _write(
                    self.tmp_path(name) / "round-02" / "review.md",
                    _pr_review().replace("- **Evidence**: PR_EVIDENCE", evidence),
                )
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn(evidence, result.stdout)

    def test_pr_split_abandon_verdict_survives_rendering(self) -> None:
        verdict = "- **Verdict**: Abandon (dimension 6: multi-purpose, split with split-pr)"
        review = _write(
            self.root / "round-02" / "review.md",
            _pr_review().replace("- **Verdict**: Not Ready", verdict),
        )
        output = review.with_name("chat-response.md")

        result = _run_cli(review, output)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(verdict, output.read_text())

    def test_round_one_keeps_canonical_no_previous_findings(self) -> None:
        review = _write(self.root / "round-01" / "review.md", _plan_review(1))
        output = review.with_name("chat-response.md")

        result = _run_cli(review, output)

        self.assertEqual(result.returncode, 0, result.stderr)
        rendered = output.read_text()
        self.assertIn("## Previous Findings Reconciliation\n\nNone.\n\n## New Findings and Recommendations", rendered)
        self.assertNotIn("PLAN_EXPLORATION_NOISE", rendered)

    def test_round_two_empty_previous_ledger_is_valid_for_all_modes(self) -> None:
        for name, content in (("plan", _plan_review()), ("pr", _pr_review())):
            with self.subTest(mode=name):
                review = _write(
                    self.tmp_path(name) / "round-02" / "review.md",
                    content.replace(_previous_round(2), EMPTY_PREVIOUS_ROUND),
                )
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 0, result.stderr)
                rendered = output.read_text()
                self.assertIn("> Summary: No previous findings to reconcile.", rendered)
                self.assertNotIn("| # | Source |", rendered)


class RenderFailureTests(_TempDirTestCase):
    def test_empty_previous_ledger_rejects_nonempty_summary(self) -> None:
        contradictory_ledger = EMPTY_PREVIOUS_ROUND.replace(
            "> Summary: No previous findings to reconcile.",
            "> Summary: R1-1 satisfactory.",
        )
        for name, content in (("plan", _plan_review()), ("pr", _pr_review())):
            with self.subTest(mode=name):
                review = _write(
                    self.tmp_path(name) / "round-02" / "review.md",
                    content.replace(_previous_round(2), contradictory_ledger),
                )
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 2)
                self.assertIn("empty reconciliation table", result.stderr)
                self.assertFalse(output.exists())

    def test_nonempty_previous_ledger_rejects_empty_summary(self) -> None:
        for name, content in (("plan", _plan_review()), ("pr", _pr_review())):
            with self.subTest(mode=name):
                review = _write(
                    self.tmp_path(name) / "round-02" / "review.md",
                    content.replace(
                        "> Summary: R1-1 satisfactory.",
                        "> Summary: No previous findings to reconcile.",
                    ),
                )
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 2)
                self.assertIn("nonempty reconciliation table", result.stderr)
                self.assertFalse(output.exists())

    def test_invalid_or_truncated_artifact_fails_without_overwriting_output(self) -> None:
        cases = [
            (
                lambda text: text.replace(
                    "\n> Summary: R1-1 satisfactory.\n",
                    "\n",
                ),
                "summary",
            ),
            (
                lambda text: text.replace(
                    "> Summary: R1-1 satisfactory.",
                    "> Summary: R1-1 satisfactory.\n\n> Summary: duplicate.",
                ),
                "summary",
            ),
            (
                lambda text: text.replace("- **Verdict**: Not Ready", ""),
                "final verdict",
            ),
            (
                lambda text: text.replace(
                    "## Areas Explored This Round\n\n- PR_EXPLORATION_NOISE\n\n",
                    "",
                ),
                "required section",
            ),
        ]
        for index, (mutation, match) in enumerate(cases):
            with self.subTest(case=index):
                review = _write(
                    self.tmp_path(f"case-{index}") / "round-02" / "review.md",
                    mutation(_pr_review()),
                )
                output = review.with_name("chat-response.md")
                output.write_text("KEEP\n")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 2)
                self.assertIn(match, result.stderr)
                self.assertEqual(output.read_text(), "KEEP\n")

    def test_output_cannot_overwrite_review_artifact(self) -> None:
        review = _write(self.root / "round-02" / "review.md", _pr_review())

        result = _run_cli(review, review)

        self.assertEqual(result.returncode, 2)
        self.assertIn("must not overwrite", result.stderr)
        self.assertEqual(review.read_text(), _pr_review())

    def test_malformed_previous_ledger_fails_without_hiding_it(self) -> None:
        cases = [
            (
                "| # | Source | Issue | Status | Evidence / Resolution |",
                "| # | malformed |",
                "header",
            ),
            (
                "|---|------|------|----------|-------------|",
                "|---|---|",
                "separator",
            ),
            (
                "| 1 | R1-1 | previous issue | satisfactory | fixed |",
                "| 1 | R1-1 | previous issue | unknown | fixed |",
                "status",
            ),
            (
                "| 1 | R1-1 | previous issue | satisfactory | fixed |",
                "| 1 | R1-1 | previous issue | satisfactory |",
                "column count",
            ),
        ]
        for index, (old, new, match) in enumerate(cases):
            with self.subTest(case=index):
                review = _write(
                    self.tmp_path(f"case-{index}") / "round-02" / "review.md",
                    _pr_review().replace(old, new),
                )
                output = review.with_name("chat-response.md")

                result = _run_cli(review, output)

                self.assertEqual(result.returncode, 2)
                self.assertIn(match, result.stderr)
                self.assertFalse(output.exists())

    def test_escaped_pipe_in_previous_ledger_cell_is_not_a_column(self) -> None:
        review = _write(
            self.root / "round-02" / "review.md",
            _pr_review().replace("fixed |", r"`plan\|pr` fixed |"),
        )
        output = review.with_name("chat-response.md")

        result = _run_cli(review, output)

        self.assertEqual(result.returncode, 0)
        self.assertIn("> Summary: R1-1 satisfactory.", output.read_text())


if __name__ == "__main__":
    unittest.main()
