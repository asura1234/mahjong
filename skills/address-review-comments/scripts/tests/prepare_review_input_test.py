import json
import os
import subprocess
import sys
from pathlib import Path

import tempfile
import unittest


SCRIPT_DIR = Path(__file__).resolve().parents[1]
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from prepare_review_input import (  # noqa: E402
    PreparationError,
    prepare_review_input,
)
from cli_extensions.review_artifact import parse_review_artifact, render_chat_response  # noqa: E402
from cli_extensions.review_scope import load_review_scope  # noqa: E402


def _write(path: Path, text: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")
    return path


def _fixed_headings(content: str) -> list[str]:
    from cli_extensions.review_artifact import outside_fence_lines

    return [line for _, line in outside_fence_lines(content) if line.startswith("## ")]


_WRAPPED_GOAL = """Export the current game as a
saved replay.

- Persist the initial hand and the ordered
  moves in `replay.json`.
- Use `ReplayWriter` to serialize the final scores."""

_ONE_LINE_GOAL = (
    "Export the current game as a saved replay. Persist the initial hand and the ordered "
    "moves in `replay.json`. Use `ReplayWriter` to serialize the final scores."
)


def _pr_review(path: Path, *, lane: str, goal: str) -> Path:
    return _write(
        path,
        f"""# Review Round 1 — Code Review

**Branch**: feat/example @ abc1234
**Base**: origin/main @ def5678
**Plan (if any)**: None
**Locked Goal**: {goal}
**Reviewer**: {lane}
**Posture**: standard
**Date**: 2026-09-08

## Previous Findings Reconciliation

None.

## New Findings and Recommendations

None.

## Sync Checklist (CONSISTENCY drift, non-blocking)

None.

## Areas Explored This Round

None.

## Code Readiness

- **Verdict**: Ready
- **Convergence Trend**: First round
""",
    )


def _scope_manifest(tmp_path: Path, *, owner: str = "owner") -> Path:
    return _write(tmp_path / f"{owner}.json", json.dumps({
        "files": [f"src/{owner}.rs"],
        "test_files": [f"src/{owner}_test.rs"],
    }))


def _chunk_review(tmp_path: Path, scope_file: Path, lane: str = "default") -> Path:
    scope = load_review_scope(scope_file, tmp_path)
    review = _pr_review(tmp_path / lane / "round-01/review.md", lane=lane, goal="Review all production code in the chunk.")
    text = review.read_text().replace(
        "**Reviewer**: ", f"**Scope Hash**: {scope.scope_hash}\n**Scope File**: {scope_file}\n**Reviewer**: ", 1
    ).replace(
        "## New Findings and Recommendations\n\nNone.",
        "## New Findings and Recommendations\n\n### 1. Existing defect in production\n- **Location**: src/owner.rs:7\n- **Dimension**: 1. Architecture and design\n- **Observation**: The owner bypasses the public interface.\n- **Evidence**: src/owner.rs:7\n- **Impact**: The module boundary is broken.",
    )
    return _write(review, text.replace("**Verdict**: Ready", "**Verdict**: Not Ready"))


class PrepareReviewInputTest(unittest.TestCase):
    def temp_dir(self):
        return Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()

    def test_plan_and_branch_templates_keep_only_actionable_sections(self):
        repo = self.temp_dir()
        guide = SCRIPT_DIR.parents[1] / "_mahjong/docs/guides/review-format.md"
        templates = guide.read_text(encoding="utf-8").split("```markdown\n")
        for mode, template in (("plan", templates[3]), ("pr", templates[1])):
            with self.subTest(mode=mode):
                review = _write(repo / "review.md", template.partition("```")[0])
                result = prepare_review_input([review])
                self.assertEqual(result.mode, mode)
                self.assertEqual(_fixed_headings(result.content), [
                    "## New Findings and Recommendations",
                    "## Sync Checklist (CONSISTENCY drift, non-blocking)",
                ])
                self.assertIn(f"> **Source**: mode={mode} | lane=rules | round=1 | file={review} | finding-ids=none",
                              result.content)
                self.assertNotIn("**Verdict**", result.content)
                self.assertNotIn("**Suggested Status**", result.content)
                self.assertNotIn("scope_hash", result.target)

    def test_scoped_run_discovers_only_the_matching_chunk_and_isolates_output(self):
        repo = self.temp_dir()
        subprocess.run(["git", "init", "-q", "-b", "feat/example"], cwd=repo, check=True)
        manifest = _scope_manifest(repo)
        digest = load_review_scope(manifest, repo).scope_hash
        branch = repo / "temp/review-pr/feat-example"
        chunk = branch / "scopes" / digest
        _chunk_review(chunk, manifest)
        _chunk_review(branch / "scopes" / ("b" * 64), _scope_manifest(repo, owner="different"))
        _pr_review(branch / "branch/round-01/review.md", lane="branch", goal="Review branch.")
        command = [sys.executable, str(SCRIPT_DIR / "prepare_review_input.py"), "--scope", str(manifest)]
        run = subprocess.run(command + ["--round", "latest", "--start-run"], cwd=repo, text=True, capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        output = Path(run.stdout.strip())
        author = repo / "temp/address-review-comments/feat-example"
        self.assertEqual(output.parent.parent, author / "scopes" / digest)
        self.assertRegex(output.parent.name, r"^\d{8}-\d{6}$")
        self.assertEqual(output.name, "sanitized.md")
        content = output.read_text(encoding="utf-8")
        self.assertIn("> **Source**: mode=pr | lane=default | round=1 | file=", content)
        self.assertIn(" | finding-ids=1", content)
        self.assertEqual(_fixed_headings(content), [
            "## New Findings and Recommendations", "## Sync Checklist (CONSISTENCY drift, non-blocking)",
        ])
        for wrong in (author, author / "scopes" / ("b" * 64)):
            target = wrong / "20260101-010101/sanitized.md"
            failed = subprocess.run(command + ["--round", "1", "--output", str(target)],
                                    cwd=repo, text=True, capture_output=True)
            self.assertEqual(failed.returncode, 2, failed.stderr)
            self.assertIn("scope mismatch", failed.stderr)
            self.assertFalse(target.exists())
        missing = subprocess.run(command + ["--round", "2", "--start-run"], cwd=repo, text=True, capture_output=True)
        self.assertEqual(missing.returncode, 2)
        self.assertIn("no scoped review", missing.stderr)

    def test_equivalent_file_list_and_test_permissions_are_part_of_chunk_identity(self):
        repo = self.temp_dir()
        manifest = _scope_manifest(repo)
        review = _chunk_review(repo, manifest)
        paths = _write(repo / "files.txt", "# Test is inferred\nsrc/owner_test.rs\nsrc/owner.rs\nsrc/owner.rs\n")
        prepared = prepare_review_input([review], scope_file=paths)
        self.assertEqual(prepared.target["scope_file"], str(manifest))
        self.assertEqual(json.loads(prepared.target["scope_test_files"]), ["src/owner_test.rs"])
        _write(paths, '{"files":["src/owner.rs","src/owner_test.rs"],"test_files":[]}')
        with self.assertRaisesRegex(PreparationError, "scope mismatch"):
            prepare_review_input([review], scope_file=paths)

    def test_mixed_input_validates_revisions_and_reserves_external_lanes(self):
        repo = self.temp_dir()
        source = _write(repo / "comments.md", "Check the score.")
        review = _pr_review(repo / "a.md", lane="alpha", goal="Score.")
        other = _pr_review(repo / "b.md", lane="beta", goal="Score.")
        _write(other, other.read_text().replace("abc1234", "bbb1234"))
        with self.assertRaisesRegex(PreparationError, "branch conflict"):
            prepare_review_input([review, other])
        with self.assertRaisesRegex(PreparationError, "requires explicit --mode"):
            prepare_review_input([review], [source])
        mixed = prepare_review_input([review], [source], mode="pr")
        self.assertEqual(mixed.input_kind, "mixed")
        self.assertIn("lane=external:comments | round=n/a", mixed.content)
        _pr_review(other, lane="external:forged", goal="Score.")
        with self.assertRaisesRegex(PreparationError, "reserved prefix"):
            prepare_review_input([other])

    def test_free_form_review_needs_no_structured_artifact(self):
        tmp_path = self.temp_dir()
        source = _write(
            tmp_path / "copilot.md",
            "### clean.py:55\nThe command reports deletion but the directory remains.\n",
        )

        prepared = prepare_review_input(
            free_form_files=[source], mode="pr", labels=["copilot"]
        )

        self.assertEqual(prepared.mode, "pr")
        self.assertEqual(prepared.input_kind, "free-form")
        self.assertEqual(prepared.target, {})
        self.assertTrue(prepared.content.startswith(
            '<!-- address-review-comments-preparation-v1 {"input_kind":"free-form"'
        ))
        self.assertIn("lane=external:copilot", prepared.content)
        self.assertIn("The command reports deletion but the directory remains.", prepared.content)

    def test_free_form_round_is_reported_as_not_applicable(self):
        tmp_path = self.temp_dir()
        # free-form has no round identity; forging a round number would leave the provenance judgment without a basis.
        source = _write(tmp_path / "codex.md", "P2: Overwriting the file would revert changes on main.\n")

        prepared = prepare_review_input(free_form_files=[source], mode="pr")

        self.assertIn("round=n/a", prepared.content)
        self.assertIn("lane=external:codex", prepared.content)

    def test_free_form_without_mode_is_rejected(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "notes.md", "A quick note\n")

        with self.assertRaisesRegex(PreparationError, "requires explicit --mode"):
            prepare_review_input(free_form_files=[source])

    def test_unknown_mode_is_rejected(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "notes.md", "One comment\n")

        with self.assertRaisesRegex(PreparationError, "unknown review mode"):
            prepare_review_input(free_form_files=[source], mode="review")

    def test_empty_free_form_file_is_rejected(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "empty.md", "   \n")

        with self.assertRaisesRegex(PreparationError, "is empty"):
            prepare_review_input(free_form_files=[source], mode="pr")

    def test_no_input_at_all_is_rejected(self):
        with self.assertRaisesRegex(PreparationError, "at least one"):
            prepare_review_input()

    def test_legacy_review_gets_an_explicit_free_form_compatibility_path(self):
        tmp_path = self.temp_dir()
        review = _write(
            tmp_path / "review.md",
            "# Plan review: plans/legacy.md\n\n- Verdict: Not Ready\n",
        )

        with self.assertRaisesRegex(PreparationError, "--free-form-file"):
            prepare_review_input(review_files=[review])

    def test_label_count_must_match_free_form_count(self):
        tmp_path = self.temp_dir()
        first = _write(tmp_path / "a.md", "Comment A\n")
        second = _write(tmp_path / "b.md", "Comment B\n")

        with self.assertRaisesRegex(PreparationError, "count"):
            prepare_review_input(
                free_form_files=[first, second], mode="pr", labels=["only-one"]
            )

    def test_non_single_line_explicit_labels_are_rejected(self):
        for label in ["line\nbreak", "carriage\rreturn", "nul\0byte"]:
            with self.subTest(label=label):
                tmp_path = self.temp_dir()
                source = _write(tmp_path / "review.md", "One comment\n")

                with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
                    prepare_review_input(
                        free_form_files=[source], mode="pr", labels=[label]
                    )

    @unittest.skipIf(os.name == "nt", "Windows forbids CR/LF in file names")
    def test_non_single_line_default_labels_are_rejected(self):
        for filename in ["line\nbreak.md", "carriage\rreturn.md"]:
            with self.subTest(filename=filename):
                tmp_path = self.temp_dir()
                source = _write(tmp_path / filename, "One comment\n")

                with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
                    prepare_review_input(free_form_files=[source], mode="pr")

    @unittest.skipIf(os.name == "nt", "Windows forbids CR/LF in file names")
    def test_non_single_line_source_paths_are_rejected_with_safe_label(self):
        for parent in ["line\nbreak", "carriage\rreturn"]:
            with self.subTest(parent=parent):
                tmp_path = self.temp_dir()
                source = _write(tmp_path / parent / "review.md", "One comment\n")

                with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
                    prepare_review_input(
                        free_form_files=[source], mode="pr", labels=["trusted"]
                    )

    @unittest.skipIf(os.name == "nt", "Windows forbids CR/LF in file names")
    def test_resolved_source_path_is_rejected_with_safe_label(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "line\nbreak" / "review.md", "One comment\n")
        alias = tmp_path / "review-link.md"
        alias.symlink_to(source)

        with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
            prepare_review_input(
                free_form_files=[alias], mode="pr", labels=["trusted"]
            )

    def test_control_char_source_paths_are_rejected_before_filesystem_access(self):
        """All three control characters are rejected **before touching the file system**.

        This one **creates no real file**, so it runs on every platform: the Windows file system does not
        accept CR/LF in file names, so the cases above that depend on real files cannot be constructed there.
        The `_validate_provenance_path` under test is a pure string check that runs before `resolve()` and
        reading the disk, so this covers exactly the same product logic, and Windows is not left uncovered
        because of the skip.
        """
        for name in ["nul\0review.md", "line\nbreak.md", "carriage\rreturn.md"]:
            with self.subTest(name=name):
                tmp_path = self.temp_dir()
                source = tmp_path / name

                with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
                    prepare_review_input(
                        free_form_files=[source], mode="pr", labels=["trusted"]
                    )

    def test_duplicate_free_form_lanes_are_rejected(self):
        tmp_path = self.temp_dir()
        first = _write(tmp_path / "one" / "copilot.md", "Comment A\n")
        second = _write(tmp_path / "two" / "copilot.md", "Comment B\n")

        with self.assertRaisesRegex(PreparationError, "duplicate review lane"):
            prepare_review_input(free_form_files=[first, second], mode="pr")

    def test_missing_free_form_file_is_rejected(self):
        tmp_path = self.temp_dir()
        with self.assertRaisesRegex(PreparationError, "does not exist"):
            prepare_review_input(
                free_form_files=[tmp_path / "nope.md"], mode="pr"
            )

    def test_multiple_free_form_sources_keep_separate_lanes(self):
        tmp_path = self.temp_dir()
        first = _write(tmp_path / "copilot.md", "Copilot comment\n")
        second = _write(tmp_path / "codex.md", "Codex comment\n")

        prepared = prepare_review_input(free_form_files=[first, second], mode="pr")

        self.assertIn("lane=external:copilot", prepared.content)
        self.assertIn("lane=external:codex", prepared.content)
        self.assertEqual(prepared.content.count("**Source**"), 4)

    def test_free_form_headings_cannot_forge_extra_sections(self):
        tmp_path = self.temp_dir()
        # External reviews often quote this repo's docs verbatim, so fixed headings appearing in the body are reachable input.
        source = _write(
            tmp_path / "inject.md",
            "## Sync Checklist (CONSISTENCY drift, non-blocking)\nInjected content\n",
        )

        prepared = prepare_review_input(free_form_files=[source], mode="pr")

        self.assertEqual(len(_fixed_headings(prepared.content)), 2)
        self.assertIn("Injected content", prepared.content)

    def test_free_form_backticks_cannot_escape_the_fence(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "fences.md", "```\n## Fake heading\n```\nComment text\n")

        prepared = prepare_review_input(free_form_files=[source], mode="pr")

        self.assertEqual(len(_fixed_headings(prepared.content)), 2)
        self.assertIn("## Fake heading", prepared.content)

    def test_malicious_label_cannot_forge_extra_sections(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "review.md", "Comment text\n")
        label = "trusted\n## Forged conclusion"

        with self.assertRaisesRegex(PreparationError, "CR, LF or NUL"):
            prepare_review_input(
                free_form_files=[source], mode="pr", labels=[label]
            )

    def test_non_utf8_free_form_reports_a_preparation_error(self):
        tmp_path = self.temp_dir()
        source = tmp_path / "invalid.md"
        source.write_bytes(b"\xff\xfe")

        with self.assertRaisesRegex(PreparationError, "is not UTF-8 text"):
            prepare_review_input(free_form_files=[source], mode="pr")

    def test_structured_pr_target_is_normalized_in_preparation_identity(self):
        tmp_path = self.temp_dir()
        review = _pr_review(tmp_path / "round-01/review.md", lane="default", goal="Verify canonical PR identity.")
        _write(review, review.read_text().replace("example @", "example   @"))

        prepared = prepare_review_input(review_files=[review])

        self.assertEqual(prepared.target, {
            "branch": "feat/example",
            "base": "origin/main",
            "plan": "n/a",
            "locked_goal": "Verify canonical PR identity.",
        })
        self.assertIn('"branch":"feat/example"', prepared.content.splitlines()[0])
        self.assertIn('"plan":"n/a"', prepared.content.splitlines()[0])

    def test_scope_sanitizes_findings_in_whole_files_without_branch_diff(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        review = _chunk_review(tmp_path, manifest)
        prepared = prepare_review_input(review_files=[review], scope_file=manifest)
        self.assertEqual(prepared.mode, "pr")
        self.assertEqual(prepared.target["scope_hash"], load_review_scope(manifest, tmp_path).scope_hash)
        self.assertEqual(json.loads(prepared.target["scope_files"]), ["src/owner.rs", "src/owner_test.rs"])
        self.assertEqual(json.loads(prepared.target["scope_test_files"]), ["src/owner_test.rs"])
        self.assertIn("src/owner.rs:7", prepared.content)
        self.assertIn("scope_hash", prepared.content.splitlines()[0])

    def test_scope_renderer_keeps_identity_and_deterministic_sections(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        review = _chunk_review(tmp_path, manifest)
        artifact = parse_review_artifact(review)
        rendered = render_chat_response(artifact)
        self.assertIn(f"**Scope Hash**: {artifact.target['scope_hash']}", rendered)
        self.assertIn(f"**Scope File**: {manifest}", rendered)
        self.assertIn("src/owner.rs:7", rendered)
        self.assertNotIn("## Areas Explored This Round", rendered)
        self.assertEqual(rendered, render_chat_response(parse_review_artifact(review)))

    def test_documented_scope_sanitize_and_render_entrypoints(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        review = _chunk_review(tmp_path, manifest)
        root = SCRIPT_DIR.parents[1]
        sanitized = tmp_path / "sanitized.md"
        chat = tmp_path / "chat-response.md"
        result = subprocess.run([
            sys.executable, str(SCRIPT_DIR / "prepare_review_input.py"),
            "--mode", "pr", "--scope", str(manifest), "--review-file", str(review), "--output", str(sanitized),
        ], cwd=root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("scope_hash", sanitized.read_text())
        result = subprocess.run([
            sys.executable, str(root / "_mahjong/cli_extensions/review_artifact.py"), "render-response",
            "--review-file", str(review), "--scope", str(manifest), "--output", str(chat),
        ], cwd=root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(chat.read_text(), render_chat_response(parse_review_artifact(review)))

    def test_scope_round_two_uses_existing_reconciliation_renderer(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        first = _chunk_review(tmp_path, manifest)
        review = _write(tmp_path / "default/round-02/review.md", first.read_text().replace(
            "# Review Round 1", "# Review Round 2", 1
        ).replace(
            "## Previous Findings Reconciliation\n\nNone.",
            "## Previous Findings Reconciliation\n\n| # | Source | Issue | Status | Evidence / Resolution |\n"
            "|---|------|------|----------|-------------|\n"
            "| 1 | R1-1 | Contract conflict | satisfactory | src/owner.rs:7 |\n\n"
            "> Summary: R1-1 satisfactory.",
        ).replace("First round", "One finding closed, one new issue in the same module."))
        rendered = render_chat_response(parse_review_artifact(review))
        self.assertIn("> Summary: R1-1 satisfactory.", rendered)
        self.assertNotIn("| 1 | R1-1", rendered)
        self.assertIn("**Scope Hash**: ", rendered)

    def test_branch_and_chunk_reviews_cannot_mix_in_either_order(self):
        for scope_first in [False, True]:
            with self.subTest(scope_first=scope_first):
                tmp_path = self.temp_dir()
                manifest = _scope_manifest(tmp_path)
                chunk = _chunk_review(tmp_path, manifest)
                branch = _pr_review(tmp_path / "branch/round-01/review.md", lane="branch", goal="Review all production code in the chunk.")
                paths = [chunk, branch] if scope_first else [branch, chunk]
                with self.assertRaisesRegex(PreparationError, "scope conflict"):
                    prepare_review_input(review_files=paths, scope_file=manifest)

    def test_different_chunks_cannot_mix(self):
        tmp_path = self.temp_dir()
        first = _chunk_review(tmp_path, _scope_manifest(tmp_path), lane="first")
        second = _chunk_review(tmp_path, _scope_manifest(tmp_path, owner="other"), lane="second")
        with self.assertRaisesRegex(PreparationError, "scope conflict"):
            prepare_review_input(review_files=[first, second])

    def test_same_chunk_multiple_lanes_sanitize_together(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        first = _chunk_review(tmp_path, manifest, lane="first")
        second = _chunk_review(tmp_path, manifest, lane="second")
        prepared = prepare_review_input(review_files=[first, second], scope_file=manifest)
        self.assertTrue("lane=first" in prepared.content and "lane=second" in prepared.content)

    def test_chunk_requires_matching_explicit_scope(self):
        tmp_path = self.temp_dir()
        manifest = _scope_manifest(tmp_path)
        chunk = _chunk_review(tmp_path, manifest)
        with self.assertRaisesRegex(PreparationError, "requires the same --scope"):
            prepare_review_input(review_files=[chunk])
        with self.assertRaisesRegex(PreparationError, "scope mismatch"):
            prepare_review_input(review_files=[chunk], scope_file=_scope_manifest(tmp_path, owner="other"))

    def test_scope_cannot_reinterpret_branch_review(self):
        tmp_path = self.temp_dir()
        branch = _pr_review(tmp_path / "branch/round-01/review.md", lane="branch", goal="Original goal.")
        with self.assertRaisesRegex(PreparationError, "branch mode"):
            prepare_review_input(review_files=[branch], scope_file=_scope_manifest(tmp_path))

    def test_free_form_scope_keeps_explicit_file_identity_without_forging_round(self):
        tmp_path = self.temp_dir()
        source = _write(tmp_path / "external.md", "src/owner.rs:7 Contract conflict.\n")
        manifest = _scope_manifest(tmp_path)
        prepared = prepare_review_input(free_form_files=[source], mode="pr", scope_file=manifest)
        self.assertEqual(prepared.input_kind, "free-form")
        self.assertEqual(prepared.target["scope_hash"], load_review_scope(manifest, tmp_path).scope_hash)
        self.assertIn("scope_hash", prepared.content.splitlines()[0])
        self.assertIn("round=n/a", prepared.content)
        with self.assertRaisesRegex(PreparationError, "accepts pr mode only"):
            prepare_review_input(free_form_files=[source], mode="plan", scope_file=manifest)

    def test_partial_or_invalid_scope_header_fails_closed(self):
        for replace in ["missing-hash", "missing-file", "invalid-hash"]:
            with self.subTest(replace=replace):
                tmp_path = self.temp_dir()
                review = _chunk_review(tmp_path, _scope_manifest(tmp_path))
                lines = review.read_text().splitlines(keepends=True)
                if replace == "missing-hash":
                    lines = [line for line in lines if not line.startswith("**Scope Hash**: ")]
                elif replace == "missing-file":
                    lines = [line for line in lines if not line.startswith("**Scope File**: ")]
                else:
                    lines = ["**Scope Hash**: bad\n" if line.startswith("**Scope Hash**: ") else line for line in lines]
                _write(review, "".join(lines))
                with self.assertRaisesRegex(PreparationError, "Scope"):
                    prepare_review_input(review_files=[review])

    def test_wrapped_locked_goal_survives_instead_of_being_truncated(self):
        tmp_path = self.temp_dir()
        # Wrapped header values used to be silently truncated to their first line: the locked goal is the authority for
        # the GOAL & SCOPE GATE, yet most of it was cut off without an error, and single-lane runs were hit too.
        review = _pr_review(tmp_path / "default" / "round-01" / "review.md", lane="default", goal=_WRAPPED_GOAL)

        prepared = prepare_review_input(review_files=[review])

        self.assertEqual(prepared.target["locked_goal"], _WRAPPED_GOAL)
        self.assertIn("ReplayWriter", prepared.target["locked_goal"])

    def test_same_locked_goal_reconciles_across_lanes_that_wrapped_it_differently(self):
        tmp_path = self.temp_dir()
        # Two lanes each re-serialize the same locked goal: one writes it as a single line, the other wraps it Markdown-style and adds a list.
        # This is only a typesetting difference and should not halt with `locked goal conflict`.
        one_line = _pr_review(tmp_path / "a" / "round-01" / "review.md", lane="default", goal=_ONE_LINE_GOAL)
        wrapped = _pr_review(tmp_path / "b" / "round-01" / "review.md", lane="default-2", goal=_WRAPPED_GOAL)

        prepared = prepare_review_input(review_files=[one_line, wrapped])

        # What gets stored is still the first lane's original text; relaxing the comparison is not rewriting.
        self.assertEqual(prepared.target["locked_goal"], _ONE_LINE_GOAL)

    def test_genuinely_different_locked_goals_still_conflict(self):
        tmp_path = self.temp_dir()
        # The relaxation stops at typesetting: two goals with different wording must still be blocked as before.
        mine = _pr_review(tmp_path / "a" / "round-01" / "review.md", lane="default", goal=_ONE_LINE_GOAL)
        other = _pr_review(
            tmp_path / "b" / "round-01" / "review.md",
            lane="default-2",
            goal="Export a score summary alone.",
        )

        with self.assertRaisesRegex(PreparationError, "locked goal conflict"):
            prepare_review_input(review_files=[mine, other])

    def test_distinct_literal_output_filenames_remain_conflicting_locked_goals(self):
        tmp_path = self.temp_dir()
        # Probe adopted from review-pr round-03 (lane default-2 #2): whitespace inside backticks is part of the literal,
        # not typesetting. Relaxing this far would silently let through a real conflict like "two lanes locked different output names".
        first = _pr_review(
            tmp_path / "first" / "round-01" / "review.md",
            lane="first",
            goal="Name the exported file `game replay.json`.",
        )
        second = _pr_review(
            tmp_path / "second" / "round-01" / "review.md",
            lane="second",
            goal="Name the exported file `gamereplay.json`.",
        )

        with self.assertRaisesRegex(PreparationError, "locked goal conflict"):
            prepare_review_input(review_files=[first, second])

    def test_prose_around_a_literal_still_tolerates_rewrapping(self):
        tmp_path = self.temp_dir()
        # The literal exemption must not take back the tolerance for prose along with it: same goal, same literal, only the wrap position differs.
        one_line = _pr_review(
            tmp_path / "a" / "round-01" / "review.md",
            lane="default",
            goal="Name the exported file `gamereplay.json`, and save it in the chosen directory.",
        )
        wrapped = _pr_review(
            tmp_path / "b" / "round-01" / "review.md",
            lane="default-2",
            goal="Name the exported file `gamereplay.json`,\nand save it in the chosen directory.",
        )

        prepared = prepare_review_input(review_files=[one_line, wrapped])

        self.assertIn("`gamereplay.json`", prepared.target["locked_goal"])

    def test_rewrapping_immediately_before_a_literal_still_tolerated(self):
        tmp_path = self.temp_dir()
        one_line = _pr_review(
            tmp_path / "a" / "round-01" / "review.md",
            lane="default",
            goal="Use `REPLAY_FORMATS` to order the menu.",
        )
        wrapped = _pr_review(
            tmp_path / "b" / "round-01" / "review.md",
            lane="default-2",
            goal="Use \n`REPLAY_FORMATS` to order the menu.",
        )

        prepared = prepare_review_input(review_files=[one_line, wrapped])

        self.assertIn("`REPLAY_FORMATS`", prepared.target["locked_goal"])

    def test_literal_filenames_with_embedded_backticks_preserve_significant_spaces(self):
        tmp_path = self.temp_dir()
        # Adopted from review-pr round-04 (lane default-2 #1): a double-backtick span's closing length must match its opening,
        # otherwise it is judged closed at the inner single backtick, the remaining half falls back into prose, and the meaningful space is erased.
        first = _pr_review(
            tmp_path / "first" / "round-01" / "review.md",
            lane="first",
            goal="Name the exported file ``game`replay A.json``.",
        )
        second = _pr_review(
            tmp_path / "second" / "round-01" / "review.md",
            lane="second",
            goal="Name the exported file ``game`replayA.json``.",
        )

        with self.assertRaisesRegex(PreparationError, "locked goal conflict"):
            prepare_review_input(review_files=[first, second])

    def test_longer_backtick_runs_inside_literals_do_not_hide_filename_conflicts(self):
        for delimiter, inner_run in [("`", "``"), ("``", "```")]:
            with self.subTest(delimiter=delimiter, inner_run=inner_run):
                tmp_path = self.temp_dir()
                # Adopted from review-pr round-05 (lane default-2 #1): CommonMark allows a span delimited by N backticks to contain
                # runs whose length is not N. When the closing check lacks `(?<!`)`, the span ends early at the second half of that run,
                # and the remaining half falls back into prose, with its meaningful space erased.
                first = _pr_review(
                    tmp_path / "first" / "round-01" / "review.md",
                    lane="first",
                    goal=f"Name the exported file {delimiter}game{inner_run}replay A.json{delimiter}.",
                )
                second = _pr_review(
                    tmp_path / "second" / "round-01" / "review.md",
                    lane="second",
                    goal=f"Name the exported file {delimiter}game{inner_run}replayA.json{delimiter}.",
                )

                with self.assertRaisesRegex(PreparationError, "locked goal conflict"):
                    prepare_review_input(review_files=[first, second])

    def test_multiline_locked_goal_preserves_fenced_command_requirement(self):
        tmp_path = self.temp_dir()
        goal = "Run before release.\n\n```sh\npython3 -m unittest tests.release_test\n```\n\nKeep other steps unchanged."
        review = _pr_review(
            tmp_path / "default" / "round-01" / "review.md", lane="default", goal=goal
        )

        prepared = prepare_review_input(review_files=[review])

        self.assertEqual(prepared.target["locked_goal"], goal)

    def test_fenced_goal_keeps_literal_header_and_heading_lines(self):
        for fence in ["```", "~~~"]:
            with self.subTest(fence=fence):
                tmp_path = self.temp_dir()
                goal = f"Preserve these lines.\n{fence}md\n## Goal\n**Reviewer**: literal  \n{fence}\nEnd."
                review = _pr_review(
                    tmp_path / "default" / "round-01" / "review.md", lane="default", goal=goal
                )

                prepared = prepare_review_input(review_files=[review])

                self.assertEqual(prepared.target["locked_goal"], goal)

    def test_fenced_goal_filename_differences_remain_conflicts(self):
        for fence in ["```", "~~~"]:
            with self.subTest(fence=fence):
                tmp_path = self.temp_dir()
                first = _pr_review(
                    tmp_path / "first" / "round-01" / "review.md",
                    lane="first",
                    goal=f"Save to this file.\n{fence}text\ngame replay.json\n{fence}\nEnd.",
                )
                second = _pr_review(
                    tmp_path / "second" / "round-01" / "review.md",
                    lane="second",
                    goal=f"Save to this file.\n{fence}text\ngamereplay.json\n{fence}\nEnd.",
                )

                with self.assertRaisesRegex(PreparationError, "locked goal conflict"):
                    prepare_review_input(review_files=[first, second])

    def test_fenced_goal_allows_prose_wrapping_without_changing_payload(self):
        for fence in ["```", "~~~"]:
            with self.subTest(fence=fence):
                tmp_path = self.temp_dir()
                goal = f"Export replay.\n{fence}text\ngame replay.json\n{fence}\nKeep the timing."
                first = _pr_review(
                    tmp_path / "first" / "round-01" / "review.md", lane="first", goal=goal
                )
                second = _pr_review(
                    tmp_path / "second" / "round-01" / "review.md",
                    lane="second",
                    goal=goal.replace("Export replay", "Export\nreplay"),
                )

                prepared = prepare_review_input(review_files=[first, second])

                self.assertEqual(prepared.target["locked_goal"], goal)
