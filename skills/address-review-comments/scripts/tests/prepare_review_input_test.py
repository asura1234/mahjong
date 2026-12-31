import json
import os
import subprocess
import sys
from pathlib import Path

import pytest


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
    # `newline="\n"` is not fussiness: `write_text` defaults to `newline=None`, which translates `\n` into
    # `os.linesep` on write, giving CRLF on Windows. The code under test uses `require_canonical_text_bytes`
    # to correctly reject CRLF, so these fixtures would fail on Windows for a reason unrelated to the assertions.
    # Every fixture in this suite is meant as LF; this helper is the single write point, and new fixtures just go through it.
    path.write_text(text, encoding="utf-8", newline="\n")
    return path


def test_free_form_review_needs_no_structured_artifact(tmp_path) -> None:
    source = _write(
        tmp_path / "copilot.md",
        "### clean.py:55\nThe output says 'deleted', but the directory still exists.\n",
    )

    prepared = prepare_review_input(
        free_form_files=[source], mode="pr", labels=["copilot"]
    )

    assert prepared.mode == "pr"
    assert prepared.input_kind == "free-form"
    assert prepared.target == {}
    assert prepared.content.startswith(
        '<!-- address-review-comments-preparation-v1 {"input_kind":"free-form"'
    )
    assert "lane=external:copilot" in prepared.content
    assert "The output says 'deleted', but the directory still exists." in prepared.content


def test_free_form_round_is_reported_as_not_applicable(tmp_path) -> None:
    # free-form has no round identity; forging a round number would leave the provenance judgment without a basis.
    source = _write(tmp_path / "codex.md", "P2: Overwriting the whole file will revert changes on main.\n")

    prepared = prepare_review_input(free_form_files=[source], mode="pr")

    assert "round=n/a" in prepared.content
    assert "lane=external:codex" in prepared.content


def test_free_form_without_mode_is_rejected(tmp_path) -> None:
    source = _write(tmp_path / "notes.md", "A quick review note\n")

    with pytest.raises(PreparationError, match="must explicitly provide --mode"):
        prepare_review_input(free_form_files=[source])


def test_unknown_mode_is_rejected(tmp_path) -> None:
    source = _write(tmp_path / "notes.md", "A comment\n")

    with pytest.raises(PreparationError, match="unknown review mode"):
        prepare_review_input(free_form_files=[source], mode="review")


def test_empty_free_form_file_is_rejected(tmp_path) -> None:
    source = _write(tmp_path / "empty.md", "   \n")

    with pytest.raises(PreparationError, match="content is empty"):
        prepare_review_input(free_form_files=[source], mode="pr")


def test_no_input_at_all_is_rejected() -> None:
    with pytest.raises(PreparationError, match="at least one"):
        prepare_review_input()


def test_legacy_review_gets_an_explicit_free_form_compatibility_path(
    tmp_path,
) -> None:
    review = _write(
        tmp_path / "review.md",
        "# Plan review: plans/legacy.md\n\n- Verdict: Not Ready\n",
    )

    with pytest.raises(PreparationError, match="--free-form-file"):
        prepare_review_input(review_files=[review])


def test_label_count_must_match_free_form_count(tmp_path) -> None:
    first = _write(tmp_path / "a.md", "Comment A\n")
    second = _write(tmp_path / "b.md", "Comment B\n")

    with pytest.raises(PreparationError, match="count"):
        prepare_review_input(
            free_form_files=[first, second], mode="pr", labels=["only-one"]
        )


@pytest.mark.parametrize("label", ["line\nbreak", "carriage\rreturn", "nul\0byte"])
def test_non_single_line_explicit_labels_are_rejected(
    tmp_path, label: str
) -> None:
    source = _write(tmp_path / "review.md", "A comment\n")

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(
            free_form_files=[source], mode="pr", labels=[label]
        )


@pytest.mark.skipif(
    os.name == "nt",
    reason=(
        "The Windows file system does not accept CR/LF in file names, so this **input** cannot be "
        "constructed on Windows. The behavior under test is itself platform-independent "
        "(`_validate_provenance_path` is a pure string check, run before resolve and reading "
        "the disk); on Windows it is covered by "
        "`test_control_char_source_paths_are_rejected_before_filesystem_access` below"
        " - that one creates no real file, so it runs on every platform."
    ),
)
@pytest.mark.parametrize("filename", ["line\nbreak.md", "carriage\rreturn.md"])
def test_non_single_line_default_labels_are_rejected(
    tmp_path, filename: str
) -> None:
    source = _write(tmp_path / filename, "A comment\n")

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(free_form_files=[source], mode="pr")


@pytest.mark.skipif(
    os.name == "nt",
    reason=(
        "The Windows file system does not accept CR/LF in file names, so this **input** cannot be "
        "constructed on Windows. The behavior under test is itself platform-independent "
        "(`_validate_provenance_path` is a pure string check, run before resolve and reading "
        "the disk); on Windows it is covered by "
        "`test_control_char_source_paths_are_rejected_before_filesystem_access` below"
        " - that one creates no real file, so it runs on every platform."
    ),
)
@pytest.mark.parametrize("parent", ["line\nbreak", "carriage\rreturn"])
def test_non_single_line_source_paths_are_rejected_with_safe_label(
    tmp_path, parent: str
) -> None:
    source = _write(tmp_path / parent / "review.md", "A comment\n")

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(
            free_form_files=[source], mode="pr", labels=["trusted"]
        )


@pytest.mark.skipif(
    os.name == "nt",
    reason=(
        "The Windows file system does not accept CR/LF in file names, so this **input** cannot be "
        "constructed on Windows. The behavior under test is itself platform-independent "
        "(`_validate_provenance_path` is a pure string check, run before resolve and reading "
        "the disk); on Windows it is covered by "
        "`test_control_char_source_paths_are_rejected_before_filesystem_access` below"
        " - that one creates no real file, so it runs on every platform."
    ),
)
def test_resolved_source_path_is_rejected_with_safe_label(tmp_path) -> None:
    source = _write(tmp_path / "line\nbreak" / "review.md", "A comment\n")
    alias = tmp_path / "review-link.md"
    alias.symlink_to(source)

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(
            free_form_files=[alias], mode="pr", labels=["trusted"]
        )


@pytest.mark.parametrize(
    "name", ["nul\0review.md", "line\nbreak.md", "carriage\rreturn.md"]
)
def test_control_char_source_paths_are_rejected_before_filesystem_access(
    tmp_path, name: str
) -> None:
    """All three control characters are rejected **before touching the file system**.

    This one **creates no real file**, so it runs on every platform: the Windows file system does not
    accept CR/LF in file names, so the cases above that depend on real files cannot be constructed there.
    The `_validate_provenance_path` under test is a pure string check that runs before `resolve()` and
    reading the disk, so this covers exactly the same product logic, and Windows is not left uncovered
    because of the skip.
    """
    source = tmp_path / name

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(
            free_form_files=[source], mode="pr", labels=["trusted"]
        )


def test_duplicate_free_form_lanes_are_rejected(tmp_path) -> None:
    first = _write(tmp_path / "one" / "copilot.md", "Comment A\n")
    second = _write(tmp_path / "two" / "copilot.md", "Comment B\n")

    with pytest.raises(PreparationError, match="duplicate lane"):
        prepare_review_input(free_form_files=[first, second], mode="pr")


def test_missing_free_form_file_is_rejected(tmp_path) -> None:
    with pytest.raises(PreparationError, match="does not exist"):
        prepare_review_input(
            free_form_files=[tmp_path / "nope.md"], mode="pr"
        )


def test_multiple_free_form_sources_keep_separate_lanes(tmp_path) -> None:
    first = _write(tmp_path / "copilot.md", "Copilot comment\n")
    second = _write(tmp_path / "codex.md", "Codex comment\n")

    prepared = prepare_review_input(free_form_files=[first, second], mode="pr")

    assert "lane=external:copilot" in prepared.content
    assert "lane=external:codex" in prepared.content
    assert prepared.content.count("**Source**") == 4  # two sections x two sources


def _fixed_headings(content: str) -> list[str]:
    # Judge with the repo's own fence-aware parsing rules rather than a bare startswith:
    # a `## ` inside a fence is not a structural heading.
    sys.path.insert(0, str(Path(__file__).resolve().parents[4]))
    from cli_extensions.review_artifact_parser import outside_fence_lines

    return [line for _, line in outside_fence_lines(content) if line.startswith("## ")]


def test_free_form_headings_cannot_forge_extra_sections(tmp_path) -> None:
    # External reviews often quote this repo's docs verbatim, so fixed headings appearing in the body are reachable input.
    source = _write(
        tmp_path / "inject.md",
        "## Sync Checklist (CONSISTENCY drift, non-blocking)\nInjected body\n",
    )

    prepared = prepare_review_input(free_form_files=[source], mode="pr")

    assert len(_fixed_headings(prepared.content)) == 2
    assert "Injected body" in prepared.content


def test_free_form_backticks_cannot_escape_the_fence(tmp_path) -> None:
    source = _write(tmp_path / "fences.md", "```\n## Fake heading\n```\nbody\n")

    prepared = prepare_review_input(free_form_files=[source], mode="pr")

    assert len(_fixed_headings(prepared.content)) == 2
    assert "## Fake heading" in prepared.content


def test_malicious_label_cannot_forge_extra_sections(tmp_path) -> None:
    source = _write(tmp_path / "review.md", "body\n")
    label = "trusted\n## Forged trusted conclusion"

    with pytest.raises(PreparationError, match="CR, LF or NUL"):
        prepare_review_input(
            free_form_files=[source], mode="pr", labels=[label]
        )


def test_non_utf8_free_form_reports_a_preparation_error(tmp_path) -> None:
    source = tmp_path / "gbk.md"
    source.write_bytes("Review comments—".encode("gbk"))

    with pytest.raises(PreparationError, match="is not UTF-8 text"):
        prepare_review_input(free_form_files=[source], mode="pr")


def test_structured_pr_target_is_normalized_in_preparation_identity(tmp_path) -> None:
    review = _write(
        tmp_path / "round-01" / "review.md",
        """# Review Round 1 — Code Review

**Branch**: feat/example   @ abc1234
**Base**: origin/main @ def5678
**Plan (if any)**: None
**Locked Goal**: Verify canonical PR identity.
**Reviewer**: default
**Posture**: standard
**Date**: 2026-08-23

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
""",
    )

    prepared = prepare_review_input(review_files=[review])

    assert prepared.target == {
        "branch": "feat/example",
        "base": "origin/main",
        "plan": "n/a",
        "locked_goal": "Verify canonical PR identity.",
    }
    assert '"branch":"feat/example"' in prepared.content.splitlines()[0]
    assert '"plan":"n/a"' in prepared.content.splitlines()[0]


_WRAPPED_GOAL = """Hand the current timeline to an external NLE, adding three output options to the video editor:
'Export Timeline Project', 'Open in Final Cut Pro', 'Open in Jianying'.

- `@libtv/desktop-contracts` adds a handoff contract under the `./persistence` subpath: the closed target set
  `TIMELINE_HANDOFF_TARGETS`, a pathless state machine, and two closed sets of failure codes.
- The main process adds a handoff pipeline and a `HandoffTargetAdapter` seam. The Jianying and FCPXML adapters
  share the same state machine."""

_ONE_LINE_GOAL = (
    "Hand the current timeline to an external NLE, adding three output options to the video editor: 'Export Timeline Project', "
    "'Open in Final Cut Pro', 'Open in Jianying'."
    "`@libtv/desktop-contracts` adds a handoff contract under the `./persistence` subpath: "
    "the closed target set `TIMELINE_HANDOFF_TARGETS`, a pathless state machine, and two closed sets of failure codes. "
    "The main process adds a handoff pipeline and a `HandoffTargetAdapter` seam. The Jianying and FCPXML adapters "
    "share the same state machine."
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
""",
    )


def _scope_manifest(tmp_path: Path, *, owner: str = "owner") -> Path:
    return _write(tmp_path / f"{owner}.json", json.dumps({
        "files": [f"src/{owner}.rs"],
        "test_files": [f"src/{owner}_test.rs"],
    }))


def _chunk_review(tmp_path: Path, scope_file: Path, lane: str = "default") -> Path:
    scope = load_review_scope(scope_file, tmp_path)
    review = _pr_review(tmp_path / lane / "round-01/review.md", lane=lane, goal="Review all production code in the specified chunk.")
    text = review.read_text().replace(
        "**Reviewer**: ", f"**Scope Hash**: {scope.scope_hash}\n**Scope File**: {scope_file}\n**Reviewer**: ", 1
    ).replace(
        "## New Findings and Recommendations\n\nNone.",
        "## New Findings and Recommendations\n\n### 1. Issue in existing production code\n- **Location**: src/owner.rs:7\n- **Dimension**: 1\n- **Observation**: Existing contracts conflict.\n- **Evidence**: src/owner.rs:7\n- **Impact**: Breaks the chunk contract.",
    )
    return _write(review, text)


def test_scope_sanitizes_findings_in_whole_files_without_branch_diff(tmp_path) -> None:
    manifest = _scope_manifest(tmp_path)
    review = _chunk_review(tmp_path, manifest)
    prepared = prepare_review_input(review_files=[review], scope_file=manifest)
    assert prepared.mode == "pr"
    assert prepared.target["scope_hash"] == load_review_scope(manifest, tmp_path).scope_hash
    assert json.loads(prepared.target["scope_files"]) == ["src/owner.rs", "src/owner_test.rs"]
    assert json.loads(prepared.target["scope_test_files"]) == ["src/owner_test.rs"]
    assert "src/owner.rs:7" in prepared.content
    assert "scope_hash" in prepared.content.splitlines()[0]


def test_scope_renderer_keeps_identity_and_deterministic_sections(tmp_path) -> None:
    manifest = _scope_manifest(tmp_path)
    review = _chunk_review(tmp_path, manifest)
    artifact = parse_review_artifact(review)
    rendered = render_chat_response(artifact)
    assert f"**Scope Hash**: {artifact.target['scope_hash']}" in rendered
    assert f"**Scope File**: {manifest}" in rendered
    assert "src/owner.rs:7" in rendered
    assert "## Areas Explored This Round" not in rendered
    assert rendered == render_chat_response(parse_review_artifact(review))


def test_documented_scope_sanitize_and_render_entrypoints(tmp_path) -> None:
    manifest = _scope_manifest(tmp_path)
    review = _chunk_review(tmp_path, manifest)
    root = Path(__file__).resolve().parents[4]
    sanitized = tmp_path / "sanitized.md"
    chat = tmp_path / "chat-response.md"
    result = subprocess.run([
        sys.executable, str(root / "skills/address-review-comments/scripts/prepare_review_input.py"),
        "--mode", "pr", "--scope", str(manifest), "--review-file", str(review), "--output", str(sanitized),
    ], cwd=root, capture_output=True, text=True)
    assert result.returncode == 0, result.stdout + result.stderr
    assert "scope_hash" in sanitized.read_text()
    result = subprocess.run([
        sys.executable, str(root / "skills/_mahjong/cli_extensions/review_artifact.py"), "render-response",
        "--review-file", str(review), "--output", str(chat),
    ], cwd=root, capture_output=True, text=True)
    assert result.returncode == 0, result.stdout + result.stderr
    assert chat.read_text() == render_chat_response(parse_review_artifact(review))


def test_scope_round_two_uses_existing_reconciliation_renderer(tmp_path) -> None:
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
    ))
    rendered = render_chat_response(parse_review_artifact(review))
    assert "> Summary: R1-1 satisfactory." in rendered
    assert "| 1 | R1-1" not in rendered
    assert "**Scope Hash**: " in rendered


@pytest.mark.parametrize("scope_first", [False, True])
def test_branch_and_chunk_reviews_cannot_mix_in_either_order(tmp_path, scope_first) -> None:
    manifest = _scope_manifest(tmp_path)
    chunk = _chunk_review(tmp_path, manifest)
    branch = _pr_review(tmp_path / "branch/round-01/review.md", lane="branch", goal="Review all production code in the specified chunk.")
    paths = [chunk, branch] if scope_first else [branch, chunk]
    with pytest.raises(PreparationError, match="scope conflict"):
        prepare_review_input(review_files=paths, scope_file=manifest)


def test_different_chunks_cannot_mix(tmp_path) -> None:
    first = _chunk_review(tmp_path, _scope_manifest(tmp_path), lane="first")
    second = _chunk_review(tmp_path, _scope_manifest(tmp_path, owner="other"), lane="second")
    with pytest.raises(PreparationError, match="scope conflict"):
        prepare_review_input(review_files=[first, second])


def test_same_chunk_multiple_lanes_sanitize_together(tmp_path) -> None:
    manifest = _scope_manifest(tmp_path)
    first = _chunk_review(tmp_path, manifest, lane="first")
    second = _chunk_review(tmp_path, manifest, lane="second")
    prepared = prepare_review_input(review_files=[first, second], scope_file=manifest)
    assert "lane=first" in prepared.content and "lane=second" in prepared.content


def test_chunk_requires_matching_explicit_scope(tmp_path) -> None:
    manifest = _scope_manifest(tmp_path)
    chunk = _chunk_review(tmp_path, manifest)
    with pytest.raises(PreparationError, match="requires the same --scope"):
        prepare_review_input(review_files=[chunk])
    with pytest.raises(PreparationError, match="scope does not match"):
        prepare_review_input(review_files=[chunk], scope_file=_scope_manifest(tmp_path, owner="other"))


def test_scope_cannot_reinterpret_branch_review(tmp_path) -> None:
    branch = _pr_review(tmp_path / "branch/round-01/review.md", lane="branch", goal="Original goal.")
    with pytest.raises(PreparationError, match="branch mode"):
        prepare_review_input(review_files=[branch], scope_file=_scope_manifest(tmp_path))


def test_free_form_scope_keeps_explicit_file_identity_without_forging_round(tmp_path) -> None:
    source = _write(tmp_path / "external.md", "src/owner.rs:7 Contract conflict.\n")
    manifest = _scope_manifest(tmp_path)
    prepared = prepare_review_input(free_form_files=[source], mode="pr", scope_file=manifest)
    assert prepared.input_kind == "free-form"
    assert prepared.target["scope_hash"] == load_review_scope(manifest, tmp_path).scope_hash
    assert "scope_hash" in prepared.content.splitlines()[0]
    assert "round=n/a" in prepared.content
    with pytest.raises(PreparationError, match="only accepts pr mode"):
        prepare_review_input(free_form_files=[source], mode="plan", scope_file=manifest)


@pytest.mark.parametrize("replace", ["missing-hash", "missing-file", "invalid-hash"])
def test_partial_or_invalid_scope_header_fails_closed(tmp_path, replace) -> None:
    review = _chunk_review(tmp_path, _scope_manifest(tmp_path))
    lines = review.read_text().splitlines(keepends=True)
    if replace == "missing-hash":
        lines = [line for line in lines if not line.startswith("**Scope Hash**: ")]
    elif replace == "missing-file":
        lines = [line for line in lines if not line.startswith("**Scope File**: ")]
    else:
        lines = ["**Scope Hash**: bad\n" if line.startswith("**Scope Hash**: ") else line for line in lines]
    _write(review, "".join(lines))
    with pytest.raises(PreparationError, match="Scope"):
        prepare_review_input(review_files=[review])


def test_wrapped_locked_goal_survives_instead_of_being_truncated(tmp_path) -> None:
    # Wrapped header values used to be silently truncated to their first line: the locked goal is the authority for
    # the GOAL & SCOPE GATE, yet most of it was cut off without an error, and single-lane runs were hit too.
    review = _pr_review(tmp_path / "default" / "round-01" / "review.md", lane="default", goal=_WRAPPED_GOAL)

    prepared = prepare_review_input(review_files=[review])

    assert prepared.target["locked_goal"] == _WRAPPED_GOAL
    assert "HandoffTargetAdapter" in prepared.target["locked_goal"]


def test_same_locked_goal_reconciles_across_lanes_that_wrapped_it_differently(tmp_path) -> None:
    # Two lanes each re-serialize the same locked goal: one writes it as a single line, the other wraps it Markdown-style and adds a list.
    # This is only a typesetting difference and should not halt with `locked goal conflict`.
    one_line = _pr_review(tmp_path / "a" / "round-01" / "review.md", lane="default", goal=_ONE_LINE_GOAL)
    wrapped = _pr_review(tmp_path / "b" / "round-01" / "review.md", lane="default-2", goal=_WRAPPED_GOAL)

    prepared = prepare_review_input(review_files=[one_line, wrapped])

    # What gets stored is still the first lane's original text; relaxing the comparison is not rewriting.
    assert prepared.target["locked_goal"] == _ONE_LINE_GOAL


def test_genuinely_different_locked_goals_still_conflict(tmp_path) -> None:
    # The relaxation stops at typesetting: two goals with different wording must still be blocked as before.
    mine = _pr_review(tmp_path / "a" / "round-01" / "review.md", lane="default", goal=_ONE_LINE_GOAL)
    other = _pr_review(
        tmp_path / "b" / "round-01" / "review.md",
        lane="default-2",
        goal="Hand the current timeline to an external NLE, adding two output options to the video editor: 'Open in Jianying'.",
    )

    with pytest.raises(PreparationError, match="locked goal conflict"):
        prepare_review_input(review_files=[mine, other])


def test_distinct_literal_output_filenames_remain_conflicting_locked_goals(tmp_path) -> None:
    # Probe adopted from review-pr round-03 (lane default-2 #2): whitespace inside backticks is part of the literal,
    # not typesetting. Relaxing this far would silently let through a real conflict like "two lanes locked different output names".
    first = _pr_review(
        tmp_path / "first" / "round-01" / "review.md",
        lane="first",
        goal="The exported artifact must be named `final cut.fcpxml`.",
    )
    second = _pr_review(
        tmp_path / "second" / "round-01" / "review.md",
        lane="second",
        goal="The exported artifact must be named `finalcut.fcpxml`.",
    )

    with pytest.raises(PreparationError, match="locked goal conflict"):
        prepare_review_input(review_files=[first, second])


def test_prose_around_a_literal_still_tolerates_rewrapping(tmp_path) -> None:
    # The literal exemption must not take back the tolerance for prose along with it: same goal, same literal, only the wrap position differs.
    one_line = _pr_review(
        tmp_path / "a" / "round-01" / "review.md",
        lane="default",
        goal="The exported artifact must be named `finalcut.fcpxml`, and written to the user-selected location.",
    )
    wrapped = _pr_review(
        tmp_path / "b" / "round-01" / "review.md",
        lane="default-2",
        goal="The exported artifact must be named `finalcut.fcpxml`,\nand written to the user-selected location.",
    )

    prepared = prepare_review_input(review_files=[one_line, wrapped])

    assert "`finalcut.fcpxml`" in prepared.target["locked_goal"]


def test_rewrapping_immediately_before_a_literal_still_tolerated(tmp_path) -> None:
    # Same nature as the previous one, except the wrap falls **before** the literal instead of after. In the previous one the break is preceded by a full-width comma,
    # which `(?<=[PUNCT])\s+` absorbed; here the break is preceded by an ordinary Han character and followed by a backtick, neither side being CJK
    # nor full-width punctuation, so that newline survived and was counted as a difference.
    one_line = _pr_review(
        tmp_path / "a" / "round-01" / "review.md",
        lane="default",
        goal="The closed target set `TIMELINE_HANDOFF_TARGETS` determines the menu order.",
    )
    wrapped = _pr_review(
        tmp_path / "b" / "round-01" / "review.md",
        lane="default-2",
        goal="The closed target set\n`TIMELINE_HANDOFF_TARGETS` determines the menu order.",
    )

    prepared = prepare_review_input(review_files=[one_line, wrapped])

    assert "`TIMELINE_HANDOFF_TARGETS`" in prepared.target["locked_goal"]


def test_literal_filenames_with_embedded_backticks_preserve_significant_spaces(tmp_path) -> None:
    # Adopted from review-pr round-04 (lane default-2 #1): a double-backtick span's closing length must match its opening,
    # otherwise it is judged closed at the inner single backtick, the remaining half falls back into prose, and the meaningful space is erased.
    first = _pr_review(
        tmp_path / "first" / "round-01" / "review.md",
        lane="first",
        goal="The exported artifact must be named ``final`cut A.fcpxml``.",
    )
    second = _pr_review(
        tmp_path / "second" / "round-01" / "review.md",
        lane="second",
        goal="The exported artifact must be named ``final`cutA.fcpxml``.",
    )

    with pytest.raises(PreparationError, match="locked goal conflict"):
        prepare_review_input(review_files=[first, second])


@pytest.mark.parametrize(("delimiter", "inner_run"), [("`", "``"), ("``", "```")])
def test_longer_backtick_runs_inside_literals_do_not_hide_filename_conflicts(
    tmp_path, delimiter: str, inner_run: str
) -> None:
    # Adopted from review-pr round-05 (lane default-2 #1): CommonMark allows a span delimited by N backticks to contain
    # runs whose length is not N. When the closing check lacks `(?<!`)`, the span ends early at the second half of that run,
    # and the remaining half falls back into prose, with its meaningful space erased.
    first = _pr_review(
        tmp_path / "first" / "round-01" / "review.md",
        lane="first",
        goal=f"The exported artifact must be named {delimiter}final{inner_run}cut A.fcpxml{delimiter}.",
    )
    second = _pr_review(
        tmp_path / "second" / "round-01" / "review.md",
        lane="second",
        goal=f"The exported artifact must be named {delimiter}final{inner_run}cutA.fcpxml{delimiter}.",
    )

    with pytest.raises(PreparationError, match="locked goal conflict"):
        prepare_review_input(review_files=[first, second])


def test_multiline_locked_goal_preserves_fenced_command_requirement(tmp_path) -> None:
    goal = "Run the following command before release:\n\n```sh\n./run test cli --file cli/tests/test_release.py\n```\n\nKeep the rest of the release process unchanged."
    review = _pr_review(
        tmp_path / "default" / "round-01" / "review.md", lane="default", goal=goal
    )

    prepared = prepare_review_input(review_files=[review])

    assert prepared.target["locked_goal"] == goal


@pytest.mark.parametrize("fence", ["```", "~~~"])
def test_fenced_goal_keeps_literal_header_and_heading_lines(tmp_path, fence) -> None:
    goal = f"Preserve the following body:\n{fence}md\n## Goal\n**Reviewer**: literal  \n{fence}\nEnd."
    review = _pr_review(
        tmp_path / "default" / "round-01" / "review.md", lane="default", goal=goal
    )

    prepared = prepare_review_input(review_files=[review])

    assert prepared.target["locked_goal"] == goal


@pytest.mark.parametrize("fence", ["```", "~~~"])
def test_fenced_goal_filename_differences_remain_conflicts(tmp_path, fence) -> None:
    first = _pr_review(
        tmp_path / "first" / "round-01" / "review.md",
        lane="first",
        goal=f"Save to:\n{fence}text\nfinal cut.fcpxml\n{fence}\nEnd.",
    )
    second = _pr_review(
        tmp_path / "second" / "round-01" / "review.md",
        lane="second",
        goal=f"Save to:\n{fence}text\nfinalcut.fcpxml\n{fence}\nEnd.",
    )

    with pytest.raises(PreparationError, match="locked goal conflict"):
        prepare_review_input(review_files=[first, second])


@pytest.mark.parametrize("fence", ["```", "~~~"])
def test_fenced_goal_allows_prose_wrapping_without_changing_payload(tmp_path, fence) -> None:
    goal = f"Export the timeline.\n{fence}text\nfinal cut.fcpxml\n{fence}\nPreserve the frame rate."
    first = _pr_review(
        tmp_path / "first" / "round-01" / "review.md", lane="first", goal=goal
    )
    second = _pr_review(
        tmp_path / "second" / "round-01" / "review.md",
        lane="second",
        goal=goal.replace("Export the timeline", "Export\nthe timeline"),
    )

    prepared = prepare_review_input(review_files=[first, second])

    assert prepared.target["locked_goal"] == goal
