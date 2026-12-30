#!/usr/bin/env python3
"""Render the PR Goal/Non-Goals fragment and branch goal, non-goal, and origin locks."""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path
from typing import Sequence

FENCE_RE = re.compile(r"^ {0,3}(`{3,}|~{3,})")
H2_RE = re.compile(r"^## ([^\r\n]+)$")
GOAL_HEADING = "Goal"
NON_GOAL_HEADING = "Non-Goals"


def _fence_marker(line: str) -> tuple[str, int] | None:
    match = FENCE_RE.match(line)
    if match is None:
        return None
    marker = match.group(1)
    return marker[0], len(marker)


def _trim_boundary_blank_lines(text: str) -> str:
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    while lines and not lines[0].strip():
        lines.pop(0)
    while lines and not lines[-1].strip():
        lines.pop()
    return "\n".join(lines)


def split_h2_sections(text: str) -> list[tuple[str, str]]:
    """Return unfenced H2 sections while preserving each raw Markdown body."""
    sections: list[tuple[str, list[str]]] = []
    current: tuple[str, list[str]] | None = None
    fence: tuple[str, int] | None = None
    for line in text.replace("\r\n", "\n").replace("\r", "\n").splitlines(
        keepends=True
    ):
        stripped = line.rstrip("\n")
        marker = _fence_marker(stripped)
        if fence is None:
            heading = H2_RE.fullmatch(stripped)
            if heading is not None:
                current = (heading.group(1), [])
                sections.append(current)
                continue
            if marker is not None:
                fence = marker
        elif marker is not None and marker[0] == fence[0] and marker[1] >= fence[1]:
            fence = None
        if current is not None:
            current[1].append(line)
    return [(title, "".join(lines)) for title, lines in sections]


def _extract_section(text: str, heading: str, source: str) -> str:
    matches = [body for title, body in split_h2_sections(text) if title == heading]
    if not matches:
        raise ValueError(f"{source} is missing `## {heading}`")
    if len(matches) != 1:
        raise ValueError(f"{source} declares duplicate `## {heading}`")
    body = _trim_boundary_blank_lines(matches[0])
    if not body:
        raise ValueError(f"{source} has an empty `## {heading}`")
    return body


def extract_plan_section(plan_text: str, heading: str) -> str:
    return _extract_section(plan_text, heading, "plan")


def build_context(plan_texts: Sequence[str]) -> tuple[str, str]:
    if not plan_texts:
        raise ValueError("at least one plan document is required")
    goals = [extract_plan_section(text, GOAL_HEADING) for text in plan_texts]
    non_goals = [extract_plan_section(text, NON_GOAL_HEADING) for text in plan_texts]
    return "\n\n".join(goals), "\n\n".join(non_goals)


def parse_context(context_text: str) -> tuple[str, str]:
    sections = split_h2_sections(context_text)
    if [title for title, _body in sections] != [GOAL_HEADING, NON_GOAL_HEADING]:
        raise ValueError(
            f"goal context must contain only `## {GOAL_HEADING}` and `## {NON_GOAL_HEADING}` in order"
        )
    return (
        _extract_section(context_text, GOAL_HEADING, "goal context"),
        _extract_section(context_text, NON_GOAL_HEADING, "goal context"),
    )


def render_context(goal: str, non_goal: str) -> str:
    return f"## {GOAL_HEADING}\n\n{goal}\n\n## {NON_GOAL_HEADING}\n\n{non_goal}\n"


def locked_context_paths(repo_root: Path, branch: str) -> tuple[Path, Path]:
    branch_slug = re.sub(r"[^A-Za-z0-9_-]", "-", branch)
    lane_root = repo_root / "temp" / "review-pr" / branch_slug
    return lane_root / ".locked-goal", lane_root / ".locked-non-goals"


def locked_origin_path(repo_root: Path, branch: str) -> Path:
    return locked_context_paths(repo_root, branch)[0].with_name(".locked-origin")


def prepare_context(
    *,
    branch: str,
    output_path: Path,
    repo_root: Path,
    plan_paths: Sequence[Path] = (),
    goal_path: Path | None = None,
    non_goal_path: Path | None = None,
    origin_path: Path | None = None,
) -> Path:
    if not branch or branch in {"main", "master"}:
        raise ValueError("a named feature branch other than main/master is required")
    authored = goal_path is not None or non_goal_path is not None
    if authored and plan_paths:
        raise ValueError("authored goal/non-goal files cannot be combined with --plan")

    if plan_paths:
        goal, non_goal = build_context(
            [path.read_text(encoding="utf-8") for path in plan_paths]
        )
    else:
        if goal_path is None or non_goal_path is None:
            raise ValueError(
                "both --goal-file and --non-goal-file are required when no --plan is given"
            )
        goal = _trim_boundary_blank_lines(goal_path.read_text(encoding="utf-8"))
        non_goal = _trim_boundary_blank_lines(non_goal_path.read_text(encoding="utf-8"))
        if not goal or not non_goal:
            raise ValueError("authored goal and non-goals must not be empty")

    locked_goal_path, locked_non_goals_path = locked_context_paths(repo_root, branch)
    origin_file = locked_origin_path(repo_root, branch)
    recorded = (
        _trim_boundary_blank_lines(origin_file.read_text(encoding="utf-8"))
        if origin_file.is_file()
        else ""
    )
    if origin_path is not None:
        origin = _trim_boundary_blank_lines(origin_path.read_text(encoding="utf-8"))
        if not origin:
            raise ValueError("origin must not be empty")
        # The recorded origin holds the developer's original words; a re-lock may only append
        # to it (e.g., an explicit ruling to widen scope), never replace it.
        if recorded and not origin.startswith(recorded):
            raise ValueError(
                "origin is append-only: new --origin-file must start with the recorded .locked-origin"
            )
    elif recorded:
        origin = recorded
    elif plan_paths:
        origin = _trim_boundary_blank_lines(render_context(goal, non_goal))
    elif _same_as_locked(locked_goal_path, goal) and _same_as_locked(
        locked_non_goals_path, non_goal
    ):
        # A legacy lock written before origins were recorded can still be reused unchanged.
        origin = ""
    else:
        raise ValueError(
            "--origin-file (verbatim developer request or issue text) is required without a plan; never infer from diff or commits"
        )

    # A changed lock requires an explicit developer ruling appended to .locked-origin, and a
    # subsequent plan rerun must never silently undo that ruling.
    if not (
        _same_as_locked(locked_goal_path, goal)
        and _same_as_locked(locked_non_goals_path, non_goal)
    ) and locked_goal_path.is_file():
        if plan_paths:
            raise ValueError(
                "existing lock differs from plan; locks may only change via developer ruling (pr --relock)"
            )
        if origin == recorded:
            raise ValueError(
                "changing a lock requires appending the developer ruling (question and verbatim answer) to .locked-origin"
            )

    output_path.parent.mkdir(parents=True, exist_ok=True)
    locked_goal_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(render_context(goal, non_goal), encoding="utf-8")
    locked_goal_path.write_text(f"{goal}\n", encoding="utf-8")
    locked_non_goals_path.write_text(f"{non_goal}\n", encoding="utf-8")
    if origin:
        origin_file.write_text(f"{origin}\n", encoding="utf-8")
    return locked_goal_path


def _same_as_locked(path: Path, value: str) -> bool:
    return (
        path.is_file()
        and _trim_boundary_blank_lines(path.read_text(encoding="utf-8")) == value
    )


def _relative(path: Path, root: Path) -> str:
    try:
        return str(path.resolve().relative_to(root.resolve()))
    except ValueError:
        return str(path.resolve())


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Prepare exact PR Goal/Non-Goals context and branch goal/non-goal/origin locks"
    )
    parser.add_argument("--branch", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--plan", type=Path, action="append", default=[])
    parser.add_argument("--goal-file", type=Path)
    parser.add_argument("--non-goal-file", type=Path)
    parser.add_argument("--origin-file", type=Path)
    args = parser.parse_args(argv)
    try:
        repo_root = Path(
            subprocess.run(
                ["git", "rev-parse", "--show-toplevel"],
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip()
        ).resolve()
        locked_goal_path = prepare_context(
            branch=args.branch,
            output_path=args.output,
            repo_root=repo_root,
            plan_paths=args.plan,
            goal_path=args.goal_file,
            non_goal_path=args.non_goal_file,
            origin_path=args.origin_file,
        )
    except (OSError, UnicodeError, ValueError, subprocess.SubprocessError) as error:
        print(f"pr goal context failed: {error}", file=sys.stderr)
        return 1
    _, locked_non_goals_path = locked_context_paths(repo_root, args.branch)
    print(f"GOAL_CONTEXT_FILE={_relative(args.output, repo_root)}")
    print(f"LOCKED_GOAL_FILE={_relative(locked_goal_path, repo_root)}")
    print(f"LOCKED_NON_GOALS_FILE={_relative(locked_non_goals_path, repo_root)}")
    origin_file = locked_origin_path(repo_root, args.branch)
    print(
        f"LOCKED_ORIGIN_FILE={_relative(origin_file, repo_root) if origin_file.is_file() else 'none'}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
