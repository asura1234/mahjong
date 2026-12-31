#!/usr/bin/env python3
"""Validate review.md and deterministically render the developer-readable chat response."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, Mapping


ReviewMode = Literal["plan", "pr"]

SUBSTANTIVE_HEADING = "## New Findings and Recommendations"
SYNC_HEADING = "## Sync Checklist (CONSISTENCY drift, non-blocking)"
PREVIOUS_HEADING_TITLE = "Previous Findings Reconciliation"
EXPLORATION_HEADING_TITLE = "Areas Explored This Round"
TITLE_RE = re.compile(
    r"^# Review Round (?P<round>\d+) — "
    r"(?P<label>Plan Review|Code Review)\s*$"
)
FIELD_RE = re.compile(r"^\*\*(?P<key>[^*]+)\*\*:(?P<value>.*)$")
H2_RE = re.compile(r"^## (?!#)(?P<title>.+?)\s*$")
FENCE_RE = re.compile(r"^\s*(?P<fence>`{3,}|~{3,})")
FINDING_ID_RE = re.compile(r"^###\s+(?P<id>[^\s.:]+)(?:[.:]|\s)")
VERDICT_RE = re.compile(r"^-\s+\*\*Verdict\*\*:\s*(?P<verdict>.+?)\s*$")
SUMMARY_RE = re.compile(r"^> Summary: \S.*$")
EMPTY_PREVIOUS_SUMMARY = "> Summary: No previous findings to reconcile."
PREVIOUS_TABLE_HEADER = ("#", "Source", "Issue", "Status", "Evidence / Resolution")
PREVIOUS_TABLE_SEPARATOR = ("---", "------", "------", "----------", "-------------")
PREVIOUS_STATUSES = frozenset(
    {
        "satisfactory",
        "rejected",
        "withdrawn",
        "partially-addressed",
        "not-addressed",
        "disputed",
    }
)
EXPECTED_H2_TITLES: Mapping[ReviewMode, tuple[str, ...]] = {
    "plan": (
        PREVIOUS_HEADING_TITLE,
        "New Findings and Recommendations",
        "Sync Checklist (CONSISTENCY drift, non-blocking)",
        EXPLORATION_HEADING_TITLE,
        "Plan Readiness",
    ),
    "pr": (
        PREVIOUS_HEADING_TITLE,
        "New Findings and Recommendations",
        "Sync Checklist (CONSISTENCY drift, non-blocking)",
        EXPLORATION_HEADING_TITLE,
        "Code Readiness",
    ),
}
# A multi-purpose PR gets its own Abandon spelling so an orchestrator can route it to
# split-pr instead of treating it like an unsalvageable Abandon.
PR_SPLIT_ABANDON = "Abandon (dimension 6: multi-purpose, split with split-pr)"
LEGAL_VERDICTS: Mapping[ReviewMode, set[str]] = {
    "plan": {"Ready", "Not Ready", "Abandon"},
    "pr": {"Ready", "Not Ready", "Abandon", PR_SPLIT_ABANDON},
}


class ReviewArtifactError(ValueError):
    """A review artifact is incomplete, malformed, or incompatible with another."""


@dataclass(frozen=True)
class Heading:
    title: str
    start: int
    body_start: int
    end: int


@dataclass(frozen=True)
class ReviewArtifact:
    path: Path
    mode: ReviewMode
    round_number: int
    lane: str
    target: Mapping[str, str]
    substantive: str
    sync: str
    finding_ids: tuple[str, ...]
    previous_summary: str | None
    verdict: str
    text: str
    headings: tuple[Heading, ...]
