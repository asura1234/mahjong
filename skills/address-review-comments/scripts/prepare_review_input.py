#!/usr/bin/env python3
"""Validate and sanitize one or more review.md files, keeping only the two sections the author can act on."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Mapping, Sequence

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from review_lane_core import LaneError, check_run_path, local_branch, review_key
from review_lane_rounds import scoped_reviews


REPO_ROOT = Path(
    subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    or Path.cwd()
).resolve()
sys.path.insert(0, str(SCRIPT_DIR.parents[1] / "_mahjong"))

from cli_extensions.review_artifact import (  # noqa: E402
    SUBSTANTIVE_HEADING,
    SYNC_HEADING,
    ReviewArtifact,
    ReviewArtifactError,
    ReviewMode,
    atomic_write,
    parse_review_artifact,
    validate_compatible,
)
from cli_extensions.review_scope import ReviewScopeError, load_review_scope  # noqa: E402


_PREPARATION_PREFIX = "<!-- address-review-comments-preparation-v1 "
_PREPARATION_SUFFIX = " -->"


def preparation_identity_line(
    mode: str,
    input_kind: str,
    target: Mapping[str, str],
) -> str:
    """Serialize the canonical mode, input kind and validated target for author triage."""
    encoded = json.dumps(
        {"mode": mode, "input_kind": input_kind, "target": dict(target)},
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    )
    return f"{_PREPARATION_PREFIX}{encoded}{_PREPARATION_SUFFIX}"


PreparationError = ReviewArtifactError

# A free-form review has no lane/round identity; all of them hang under this prefix, so they never collide with structured lanes.
FREE_FORM_LANE_PREFIX = "external:"
_VALID_MODES = ("plan", "pr")
_REVISION_DECORATED_REF = re.compile(
    r"^(?P<ref>.+) @ (?P<revision>[0-9a-f]{7,64})$"
)


@dataclass(frozen=True)
class PreparedReviewInput:
    mode: ReviewMode
    input_kind: str
    target: Mapping[str, str]
    review_files: tuple[Path, ...]
    content: str


def _validate_provenance_path(path: Path) -> None:
    if any(char in str(path) for char in ("\r", "\n", "\0")):
        raise PreparationError("review source path must not contain CR, LF or NUL")


def _dedupe_paths(review_files: Sequence[Path]) -> tuple[Path, ...]:
    result: list[Path] = []
    seen: set[Path] = set()
    for raw_path in review_files:
        _validate_provenance_path(raw_path)
        path = raw_path.expanduser().resolve()
        _validate_provenance_path(path)
        if path in seen:
            continue
        if not path.is_file():
            raise PreparationError(f"review file does not exist: {path}")
        seen.add(path)
        result.append(path)
    return tuple(result)


def _review_ref(value: str, field: str) -> str:
    match = _REVISION_DECORATED_REF.fullmatch(value)
    if match is None:
        raise PreparationError(
            f"structured PR {field} must be '<ref> @ <short-sha>': {value}"
        )
    normalized_ref = match.group("ref").strip()
    if not normalized_ref:
        raise PreparationError(
            f"structured PR {field} must be '<ref> @ <short-sha>': {value}"
        )
    return normalized_ref


def _normalize_structured_target(
    mode: ReviewMode, target: Mapping[str, str]
) -> dict[str, str]:
    if mode != "pr":
        return dict(target)
    normalized = {
        "branch": _review_ref(target["branch"], "branch"),
        "base": _review_ref(target["base"], "base"),
        "plan": "n/a" if target["plan"] == "None" else target["plan"],
        "locked_goal": target["locked_goal"],
    }
    if "scope_hash" in target:
        normalized.update(scope_hash=target["scope_hash"], scope_file=target["scope_file"])
    return normalized


@dataclass(frozen=True)
class _SourceBlock:
    artifact: ReviewArtifact
    is_free_form: bool


def _source_tag(block: _SourceBlock) -> str:
    artifact = block.artifact
    finding_ids = ",".join(artifact.finding_ids) if artifact.finding_ids else "none"
    # Free-form input cannot establish incremental round provenance.
    round_label = "n/a" if block.is_free_form else str(artifact.round_number)
    return (
        f"> **Source**: mode={artifact.mode} | lane={artifact.lane} | "
        f"round={round_label} | file={artifact.path} | "
        f"finding-ids={finding_ids}"
    )


def _free_form_label(path: Path, label: str | None) -> str:
    resolved = label if label else path.stem
    if any(char in resolved for char in ("\r", "\n", "\0")):
        raise PreparationError("free-form source label must not contain CR, LF or NUL")
    return resolved


def _fence(text: str) -> str:
    """Pick a fence longer than the longest run of consecutive backticks in the body, so the body cannot escape."""
    longest = 0
    current = 0
    for char in text:
        current = current + 1 if char == "`" else 0
        longest = max(longest, current)
    return "`" * max(3, longest + 1)


def _quarantine(text: str) -> str:
    """Wrap the free-form body in a code fence.

    The original text is external input and may contain `## ` headings, including the two fixed
    headings this script promises. Concatenating it directly would forge extra H2s and break the
    "exactly two sections" output contract; downstream splitting by the fixed headings would then read
    the body into the wrong section. Content inside the fence is no longer treated as Markdown structure.
    """
    fence = _fence(text)
    return f"{fence}markdown\n{text}\n{fence}"


def _load_free_form(
    path: Path, mode: ReviewMode, label: str | None
) -> ReviewArtifact:
    """Wrap arbitrary review text into an artifact; the structure is not parsed, and the whole original text becomes the substantive section."""
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError as error:
        # UnicodeDecodeError is a ValueError, not an OSError; without conversion it would bypass
        # main()'s unified error handling and surface as a raw traceback.
        raise PreparationError(
            f"free-form review is not UTF-8 text: {path}"
        ) from error
    if not text.strip():
        raise PreparationError(f"free-form review is empty: {path}")
    return ReviewArtifact(
        path=path,
        mode=mode,
        round_number=0,
        lane=f"{FREE_FORM_LANE_PREFIX}{_free_form_label(path, label)}",
        target={},
        substantive=_quarantine(text.strip()),
        sync="",
        finding_ids=(),
        previous_summary=None,
        verdict="",
        text=text,
        headings=(),
    )


def _render(
    blocks: Sequence[_SourceBlock],
    mode: ReviewMode,
    input_kind: str,
    target: Mapping[str, str],
) -> str:
    identity_target = {} if input_kind == "free-form" and "scope_hash" not in target else target
    lines = [
        preparation_identity_line(mode, input_kind, identity_target),
        "",
        SUBSTANTIVE_HEADING,
        "",
    ]
    for block in blocks:
        lines.extend([_source_tag(block), "", block.artifact.substantive, ""])
    lines.extend([SYNC_HEADING, ""])
    for block in blocks:
        lines.extend([_source_tag(block), "", block.artifact.sync, ""])
    return "\n".join(lines).rstrip() + "\n"


def prepare_review_input(
    review_files: Sequence[Path] | None = None,
    free_form_files: Sequence[Path] | None = None,
    mode: str | None = None,
    labels: Sequence[str] | None = None,
    scope_file: Path | None = None,
) -> PreparedReviewInput:
    """Validate and sanitize review input, producing two-section sanitized Markdown.

    Structured review.md still goes through the original fail-closed parsing and compatibility
    validation; a free-form review (GitHub review, pasted comments, any prompt) is not parsed for
    structure, but its mode must be declared explicitly, because adjudication relies on it to choose
    the guide and landing rules.
    """
    structured_paths = _dedupe_paths(review_files or [])
    free_form_paths = _dedupe_paths(free_form_files or [])
    if not structured_paths and not free_form_paths:
        raise PreparationError(
            "provide at least one --review-file or --free-form-file"
        )
    if mode is not None and mode not in _VALID_MODES:
        raise PreparationError(
            f"unknown review mode: {mode} (choose {'/'.join(_VALID_MODES)})"
        )

    # The free-form mode must be declared explicitly by the caller, mixed input included: deriving it
    # from the structured artifact would let a mismatch like "pasted PR comments + plan review artifact"
    # silently produce mode=plan, and adjudication would then pick the wrong guide and landing rules.
    if free_form_paths and mode is None:
        raise PreparationError(
            "free-form review requires explicit --mode "
            "plan|pr"
        )

    try:
        structured = tuple(parse_review_artifact(path) for path in structured_paths)
    except ReviewArtifactError as error:
        raise PreparationError(
            f"{error}. For legacy reviews, "
            "use --free-form-file <path> --mode plan|pr"
        ) from error
    if structured:
        validate_compatible(structured)
        resolved_mode = structured[0].mode
        if mode is not None and mode != resolved_mode:
            raise PreparationError(
                f"--mode {mode} conflicts with review file mode {resolved_mode}"
            )
        target = _normalize_structured_target(
            resolved_mode, structured[0].target
        )
    else:
        if mode is None:
            raise PreparationError(
                "free-form review requires explicit --mode "
                "plan|pr"
            )
        resolved_mode = mode
        target = {}

    if scope_file is not None:
        if resolved_mode != "pr":
            raise PreparationError("--scope accepts pr mode only")
        try:
            scope = load_review_scope(scope_file, REPO_ROOT)
        except (ReviewScopeError, OSError, UnicodeError) as error:
            raise PreparationError(str(error)) from error
        if structured and target.get("scope_hash") != scope.scope_hash:
            raise PreparationError("--scope does not match structured review (scope mismatch or branch mode)")
        if not structured:
            target["scope_file"] = str(scope_file)
        target.update(
            scope_hash=scope.scope_hash,
            scope_files=json.dumps(list(scope.files), ensure_ascii=False),
            scope_test_files=json.dumps(list(scope.test_files), ensure_ascii=False),
        )
    elif "scope_hash" in target:
        raise PreparationError("chunk review requires the same --scope file list or manifest")

    label_list = list(labels or [])
    if label_list and len(label_list) != len(free_form_paths):
        raise PreparationError(
            f"--label count ({len(label_list)}) differs from --free-form-file count "
            f"({len(free_form_paths)})"
        )
    free_form = tuple(
        _load_free_form(
            path,
            resolved_mode,
            label_list[index] if label_list else None,
        )
        for index, path in enumerate(free_form_paths)
    )
    blocks = tuple(
        _SourceBlock(artifact, is_free_form=False) for artifact in structured
    ) + tuple(_SourceBlock(artifact, is_free_form=True) for artifact in free_form)
    input_kind = (
        "mixed"
        if structured and free_form
        else ("structured" if structured else "free-form")
    )

    # The lane is the unique identifier of provenance, so it must also be unique across structured and free-form.
    seen_lanes: set[str] = set()
    for block in blocks:
        lane = block.artifact.lane
        if not block.is_free_form and lane.startswith(FREE_FORM_LANE_PREFIX):
            raise PreparationError(
                f"structured review lane uses reserved prefix "
                f"{FREE_FORM_LANE_PREFIX}: {lane}"
            )
        if lane in seen_lanes:
            raise PreparationError(f"duplicate review lane: {lane}")
        seen_lanes.add(lane)

    return PreparedReviewInput(
        mode=resolved_mode,
        input_kind=input_kind,
        target=target,
        review_files=structured_paths + free_form_paths,
        content=_render(blocks, resolved_mode, input_kind, target),
    )


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--review-file",
        action="append",
        type=Path,
        default=[],
        help="Structured review.md to sanitize; may be passed multiple times",
    )
    parser.add_argument(
        "--free-form-file",
        action="append",
        type=Path,
        default=[],
        help="Review text in any format (GitHub review, pasted comments, prompt); may be passed multiple times",
    )
    parser.add_argument(
        "--mode",
        choices=_VALID_MODES,
        help="Required for free-form input; must match when used together with structured review files",
    )
    parser.add_argument(
        "--label",
        action="append",
        default=[],
        help="Source label for free-form input (e.g. copilot / codex / a person's name), matched in order; defaults to the file name",
    )
    output = parser.add_mutually_exclusive_group(required=True)
    output.add_argument("--output", type=Path, help="Explicit sanitized output path")
    output.add_argument("--start-run", action="store_true", help="Create an isolated timestamped run and write sanitized.md")
    parser.add_argument("--scope", type=Path, metavar="FILE_LIST|chunk.json",
                        help="Same file list or chunk manifest used by review-pr (pr mode only)")
    parser.add_argument("--round", metavar="latest|N",
                        help="Discover a scoped round per lane, without explicit input files")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = _build_parser().parse_args(argv)
    try:
        if args.round is not None:
            if args.scope is None or args.review_file or args.free_form_file or args.mode == "plan":
                raise PreparationError("--round requires --scope in PR mode without explicit review files")
            scope = load_review_scope(args.scope, REPO_ROOT)
            args.review_file = scoped_reviews(REPO_ROOT, local_branch(REPO_ROOT), scope.scope_hash, args.round)
        prepared = prepare_review_input(
            args.review_file,
            args.free_form_file,
            args.mode,
            args.label,
            args.scope,
        )
        scope_hash = prepared.target.get("scope_hash")
        if args.round is not None and scope_hash != scope.scope_hash:
            raise PreparationError("scope changed during discovery")
        if args.start_run:
            branch = local_branch(REPO_ROOT)
            if prepared.mode == "pr" and prepared.target.get("branch", branch) != branch:
                raise PreparationError("review branch differs from the local branch")
            root = REPO_ROOT / "temp" / "address-review-comments" / review_key(branch, scope_hash)
            output = root / datetime.now().strftime("%Y%m%d-%H%M%S") / "sanitized.md"
        else:
            output = args.output.expanduser().resolve()
        check_run_path(output, REPO_ROOT, scope_hash)
        if output in prepared.review_files:
            raise PreparationError("output must not overwrite input review file")
        if args.scope is not None and output == args.scope.expanduser().resolve():
            raise PreparationError("output must not overwrite input scope manifest")
        if args.start_run:
            output.parent.mkdir(parents=True, exist_ok=False)
        atomic_write(output, prepared.content)
    except (PreparationError, ReviewScopeError, LaneError, UnicodeError, OSError) as error:
        sys.stderr.write(f"prepare-review-input error: {error}\n")
        return 2
    sys.stdout.write(f"{output}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
