#!/usr/bin/env python3
"""Prepare a review lane for the target repository without changing its code or Git state.

Review the committed non-plan diff against --base (origin's symbolic default if omitted).
With --scope <FILE_LIST|chunk.json>, snapshot whole files from the pinned commit instead.
Branch locks stay in temp/review-pr/<branch_slug>/ for both targets. Scoped state lives
under temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/<reviewer>/.

Emit KEY=VALUE lines for the workflow in SKILL.md, with repository-relative paths.
A round is complete when review.md exists. Named lanes resume interrupted rounds.
Bare calls atomically claim a free default-family lane. Only completed rounds in
the same lane supply PREV_REVIEWS and the comparison snapshot for DIFF_DELTA.

Exit 0 on success, 1 for failed prerequisites or snapshots, 2 for invalid arguments.
"""

import argparse
import difflib
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path


# Resolve installed helpers independently of the repository being reviewed.
SHARED = Path(__file__).resolve().parents[2] / "_mahjong"
sys.path.insert(0, str(SHARED / "cli_extensions"))
sys.path.insert(0, str(SHARED / "scripts"))

from pr_goal_context import build_context  # noqa: E402
from repository_context import default_base, ensure_feature_branch, require_ignored_artifacts  # noqa: E402
from review_artifact import atomic_write  # noqa: E402
from review_round_common import (  # noqa: E402
    REPO_ROOT,
    bare_call_ambiguous_lanes,
    claim_bare_round,
    git,
    lanes_with_history,
    rel,
    triage_ledgers,
)
from review_scope import (  # noqa: E402
    ReviewScopeError,
    load_review_scope,
    load_scope_snapshot,
    scope_patch,
    snapshot_scope,
)

LOCKED_GOAL_NAME = ".locked-goal"
LOCKED_NON_GOALS_NAME = ".locked-non-goals"
LOCKED_ORIGIN_NAME = ".locked-origin"


class LockedContextError(ValueError):
    """Locked review Goal/Non-Goals are missing, blank, or disagree with the plan."""


@dataclass(frozen=True)
class LockedReviewContext:
    goal: str
    non_goals: str
    goal_file: Path
    non_goals_file: Path
    # Legacy locks may predate origin recording.
    origin_file: Path | None = None


def read_required_goal_and_non_goals(lane_root: Path) -> LockedReviewContext:
    """Require both nonblank locks at the branch root."""
    goal_file = lane_root / LOCKED_GOAL_NAME
    non_goals_file = lane_root / LOCKED_NON_GOALS_NAME
    values: dict[Path, str] = {}
    missing: list[str] = []
    for path in (goal_file, non_goals_file):
        value = path.read_text(encoding="utf-8").strip("\n") if path.is_file() else ""
        if value.strip():
            values[path] = value
        else:
            missing.append(rel(path))
    if missing:
        raise LockedContextError("Missing or blank locked context: " + ", ".join(missing))
    return LockedReviewContext(
        goal=values[goal_file],
        non_goals=values[non_goals_file],
        goal_file=goal_file,
        non_goals_file=non_goals_file,
        origin_file=_nonblank_file(lane_root / LOCKED_ORIGIN_NAME),
    )


def _nonblank_file(path: Path) -> Path | None:
    if path.is_file() and path.read_text(encoding="utf-8").strip():
        return path
    return None


def require_exact_plan_match(context: LockedReviewContext, plan: Path) -> None:
    goal, non_goals = build_context([plan.read_text(encoding="utf-8")])
    mismatched = [
        label
        for label, locked, planned in (
            ("Goal", context.goal, goal),
            ("Non-Goals", context.non_goals, non_goals),
        )
        if locked != planned
    ]
    if mismatched:
        raise LockedContextError(
            "Locked " + ", ".join(mismatched) + f" does not match plan {rel(plan)}. Never overwrite a lock."
        )


def load_locked_review_context(lane_root: Path, plan: Path | None) -> LockedReviewContext:
    context = read_required_goal_and_non_goals(lane_root)
    if plan is not None:
        require_exact_plan_match(context, plan)
    return context


def resolve_commit(ref: str) -> str:
    result = git("rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}")
    if result.returncode:
        raise ValueError(f"Cannot resolve commit: {ref}")
    return result.stdout.strip()


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", metavar="REF")
    parser.add_argument("--reviewer", metavar="LANE")
    parser.add_argument("--devils-advocate", action="store_true")
    parser.add_argument("--plan", type=Path)
    parser.add_argument("--scope", type=Path, metavar="FILE_LIST|chunk.json",
                        help="review whole committed files and restrict probes to the test allowlist")
    try:
        args = parser.parse_args(argv[1:])
    except SystemExit as error:
        return error.code

    default_lane = args.reviewer is None
    reviewer: str | None = None
    if not default_lane:
        reviewer = re.sub(r"[^A-Za-z0-9_-]", "-", args.reviewer)
        if not reviewer:
            print(
                "error: --reviewer requires a nonempty lane name",
                file=sys.stderr,
            )
            return 2

    plan_path = args.plan
    if plan_path is not None and not plan_path.is_file():
        print(f"error: --plan {plan_path} not found", file=sys.stderr)
        return 2

    scope = None
    if args.scope is not None:
        try:
            scope = load_review_scope(args.scope, REPO_ROOT)
        except (ReviewScopeError, OSError, UnicodeError) as error:
            print(f"error: {error}", file=sys.stderr)
            return 2

    branch = git("branch", "--show-current").stdout.strip()
    branch_slug = re.sub(r"[^A-Za-z0-9_-]", "-", branch)
    branch_root = REPO_ROOT / "temp" / "review-pr" / branch_slug
    key = f"{branch_slug}/scopes/{scope.scope_hash}" if scope else branch_slug
    lane_root = REPO_ROOT / "temp" / "review-pr" / key
    try:
        ensure_feature_branch(REPO_ROOT, branch)
        base = default_base(REPO_ROOT, args.base)
        # Pin both ends before reading content so a moving ref cannot relabel the review.
        base_commit = resolve_commit(base)
        head = resolve_commit("HEAD")
        require_ignored_artifacts(REPO_ROOT, [
            branch_root.parent,
            branch_root / LOCKED_GOAL_NAME,
            branch_root / LOCKED_NON_GOALS_NAME,
            branch_root / LOCKED_ORIGIN_NAME,
            lane_root,
        ])
        if scope is None:
            diff_proc = git(
                "diff", f"{base_commit}...{head}", "--", ".",
                ":(exclude)plans/**", ":(exclude)docs/plans/**",
            )
            if diff_proc.returncode:
                raise ValueError(f"git diff {base}...HEAD failed: {diff_proc.stderr.strip()}")
            diff_text = diff_proc.stdout
            if not diff_text.strip():
                raise ValueError(f"git diff {base}...HEAD has no committed changes outside plans")
        else:
            snapshot = snapshot_scope(scope, REPO_ROOT, head)
            diff_text = scope_patch(None, snapshot)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"FAIL\n- {error}")
        return 1

    try:
        locked = load_locked_review_context(branch_root, plan_path)
    except (ValueError, OSError) as error:
        print(f"FAIL\n- {error}")
        print(
            "  Ask the author to prepare both locks with _mahjong/cli_extensions/pr_goal_context.py "
            "(--plan or --goal-file, --non-goal-file and --origin-file). "
            "Never infer them from the diff, commits or PR description."
        )
        return 1

    notes: list[str] = []
    if git("status", "--porcelain").stdout.strip():
        notes.append("Uncommitted working-tree changes are excluded from the review.")

    if default_lane:
        prior_lanes = lanes_with_history(lane_root)
        if bare_call_ambiguous_lanes(prior_lanes):
            print("FAIL")
            print("- Multiple or named reviewer lanes exist. Specify --reviewer <lane> to continue your own lane:")
            for lane in prior_lanes:
                print(f"  - {lane}")
            return 1
        reviewer, current, completed = claim_bare_round(lane_root)
        notes.append(f"Automatically selected lane '{reviewer}'. Use --reviewer for stable parallel reviews.")
        state_dir = lane_root / reviewer
    else:
        state_dir = lane_root / reviewer
        state_dir.mkdir(parents=True, exist_ok=True)
        round_dirs = sorted(d for d in state_dir.glob("round-*") if d.is_dir())
        completed = [d for d in round_dirs if (d / "review.md").is_file()]
        aborted = [d for d in round_dirs if not (d / "review.md").is_file()]
        if aborted:
            current = aborted[-1]
            notes.append(f"Resuming unfinished round {current.name}")
        else:
            current = state_dir / f"round-{len(completed) + 1:02d}"
            current.mkdir(exist_ok=True)
    # Lexical order diverges from chronological order after round-99.
    completed.sort(key=lambda directory: int(directory.name.split("-")[1]))
    round_n = int(current.name.split("-")[1])

    delta_path: Path | None = None
    try:
        delta_text = None
        if scope is not None:
            if completed:
                previous = load_scope_snapshot(completed[-1] / "scope-snapshot.json", scope)
                delta_text = scope_patch(previous, snapshot)
            else:
                if not any(entry is not None for entry in snapshot["files"].values()):
                    raise ReviewScopeError("scope has no committed files at HEAD")
                missing = [p for p, entry in snapshot["files"].items() if entry is None and p not in scope.test_files]
                if missing:
                    raise ReviewScopeError("missing Round 1 scope files at HEAD: " + ", ".join(missing))
            # Concurrent lanes share this manifest. Readers must see a complete document.
            atomic_write(lane_root / "scope.json", json.dumps(scope.manifest, ensure_ascii=False, indent=2) + "\n")
            atomic_write(current / "scope-snapshot.json", json.dumps(snapshot, ensure_ascii=False, indent=2) + "\n")
        elif completed:
            prev_snapshot = completed[-1] / "diff-snapshot.patch"
            if prev_snapshot.is_file():
                delta_text = "".join(difflib.unified_diff(
                    prev_snapshot.read_text(encoding="utf-8").splitlines(keepends=True),
                    diff_text.splitlines(keepends=True),
                    fromfile=f"{completed[-1].name}/diff-snapshot.patch",
                    tofile=f"{current.name}/diff-snapshot.patch",
                ))
            else:
                notes.append(f"{completed[-1].name} lacks diff-snapshot.patch. No branch delta available.")
        atomic_write(current / "diff-snapshot.patch", diff_text)
        if delta_text is not None:
            delta_path = current / "diff-delta.patch"
            atomic_write(delta_path, delta_text)
            if not delta_text:
                notes.append("No committed changes to this target since the last review.")
    except (ValueError, OSError) as error:
        # A failed history check must not send the next bare call to a fresh lane.
        if default_lane and not any(current.iterdir()):
            current.rmdir()
        print(f"FAIL\n- {error}")
        return 1

    base_sha = git("rev-parse", "--short=7", base_commit).stdout.strip()
    head_sha = git("rev-parse", "--short=7", head).stdout.strip()

    print(f"ROUND={round_n}")
    # An interrupted round may have a number without any completed history.
    print(f"MODE={'incremental' if completed else 'full'}")
    print(f"POSTURE={'devils-advocate' if args.devils_advocate else 'standard'}")
    print(f"REVIEWER={reviewer}")
    print(f"BRANCH={branch}")
    print(f"BASE={base} @ {base_sha}")
    print(f"HEAD={head_sha}")
    print(f"STATE_DIR={rel(state_dir)}")
    print(f"DIFF_SNAPSHOT={rel(current / 'diff-snapshot.patch')}")
    print(f"DIFF_DELTA={rel(delta_path) if delta_path else 'none'}")
    prev_reviews = ",".join(rel(d / "review.md") for d in completed)
    print(f"PREV_REVIEWS={prev_reviews if prev_reviews else 'none'}")
    print(f"PLAN={rel(plan_path) if plan_path else 'none'}")
    print(f"LOCKED_GOAL_FILE={rel(locked.goal_file)}")
    print(f"LOCKED_NON_GOALS_FILE={rel(locked.non_goals_file)}")
    print(f"LOCKED_ORIGIN_FILE={rel(locked.origin_file) if locked.origin_file else 'none'}")
    if scope is not None:
        print("TARGET_KIND=scope")
        print(f"SCOPE_HASH={scope.scope_hash}")
        print(f"SCOPE_FILE={rel(lane_root / 'scope.json')}")
        print(f"SCOPE_SNAPSHOT={rel(current / 'scope-snapshot.json')}")
        print(f"SCOPE_TEST_FILES={','.join(scope.test_files) if scope.test_files else 'none'}")
    triage = triage_ledgers(key, "pr")
    print(f"TRIAGE_LEDGER={','.join(rel(t) for t in triage) if triage else 'none'}")
    for note in notes:
        print(f"NOTE={note}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
