#!/usr/bin/env python3
"""Fence scanning for review.md and text normalization for comparing header values across lanes."""

from __future__ import annotations

import re
import sys
from pathlib import Path


SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from review_artifact_types import FENCE_RE, ReviewArtifactError


def _fence_scan(text: str, path: Path | None) -> list[tuple[int, int, str]]:
    """Walk the whole text by fence state and return `(line number, start offset, raw line)` for every line outside a fence.

    There is exactly one fence rule: line enumeration takes the line text and heading lookup takes
    the byte offset, but "which lines are outside a fence" must be the same judgment. Once two state
    machines drift apart, the same body yields contradictory structural conclusions.
    """
    result: list[tuple[int, int, str]] = []
    fence_character: str | None = None
    fence_length = 0
    offset = 0
    for index, line in enumerate(text.splitlines(keepends=True)):
        match = FENCE_RE.match(line)
        if match is not None:
            marker = match.group("fence")
            if fence_character is None:
                fence_character = marker[0]
                fence_length = len(marker)
            elif marker[0] == fence_character and len(marker) >= fence_length:
                fence_character = None
                fence_length = 0
        elif fence_character is None:
            result.append((index, offset, line))
        offset += len(line)
    if fence_character is not None:
        suffix = f": {path}" if path is not None else ""
        raise ReviewArtifactError(f"unclosed fenced code block in review file{suffix}")
    return result


def outside_fence_lines(text: str, path: Path | None = None) -> list[tuple[int, str]]:
    return [(index, line.rstrip("\r\n")) for index, _, line in _fence_scan(text, path)]


_LIST_MARKER_RE = re.compile(r"^[ \t]*[-*+][ \t]+", re.MULTILINE)
# Preserve layout-insensitive comparison for scripts without inter-word spaces.
_CJK = "\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff"
_CJK_PUNCT = "\u3000-\u303f\uff01-\uff60\uffe0-\uffe6"
_CJK_ANY = _CJK + _CJK_PUNCT
_CJK_LINE_JOIN_RE = re.compile(rf"(?<=[{_CJK_ANY}])\s+(?=[{_CJK_ANY}])|(?<=[{_CJK_PUNCT}])\s+|\s+(?=[{_CJK_PUNCT}])")
_WHITESPACE_RE = re.compile(r"\s+")
# Backtick spans follow CommonMark's code span rule: N opening backticks, closed by the run of
# **exactly N**. Both lookarounds are required: `(?!`)` stops "closing on the front half of a longer
# run", `(?<!`)` stops the back half. Without the latter, a span delimited by 1 backtick that contains
# an inner `` (CommonMark allows it: a span of N backticks may contain runs whose length is not N)
# closes early there, and the remaining half falls back into prose where its meaningful spaces are erased.
_BACKTICK_SPAN_RE = re.compile(r"(?<!`)(`+)(?s:.*?)(?<!`)\1(?!`)")


def _normalized_for_comparison(value: str) -> str:
    """Ignore prose layout and list markers, preserving wording and literal whitespace."""
    segments = _split_literals(value)
    rendered: list[str] = []
    for index, (is_literal, text) in enumerate(segments):
        if is_literal:
            rendered.append(text)
            continue
        prose = _normalize_prose(text)
        # Ignore layout around code spans. Preserve the exact text inside them.
        if index > 0:
            prose = prose.lstrip()
        if index < len(segments) - 1:
            prose = prose.rstrip()
        rendered.append(prose)
    return "".join(rendered).strip()


def _split_literals(value: str) -> list[tuple[bool, str]]:
    # Shares fence boundaries with structural parsing; fenced bodies must not go through prose
    # whitespace normalization either.
    segments: list[tuple[bool, str]] = []
    prose: list[str] = []
    cursor = 0
    for _, offset, line in _fence_scan(value, None):
        if cursor < offset:
            segments.extend(_split_inline_literals("".join(prose)))
            prose.clear()
            segments.append((True, value[cursor:offset]))
        prose.append(line)
        cursor = offset + len(line)
    segments.extend(_split_inline_literals("".join(prose)))
    if cursor < len(value):
        segments.append((True, value[cursor:]))
    return segments


def _split_inline_literals(value: str) -> list[tuple[bool, str]]:
    segments: list[tuple[bool, str]] = []
    cursor = 0
    for match in _BACKTICK_SPAN_RE.finditer(value):
        segments.append((False, value[cursor : match.start()]))
        segments.append((True, match.group(0)))
        cursor = match.end()
    segments.append((False, value[cursor:]))
    return segments


def _normalize_prose(part: str) -> str:
    joined = _CJK_LINE_JOIN_RE.sub("", _LIST_MARKER_RE.sub("", part))
    return _WHITESPACE_RE.sub(" ", joined)
