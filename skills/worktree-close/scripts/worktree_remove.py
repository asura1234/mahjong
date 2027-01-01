#!/usr/bin/env python3
"""Check saved launch directories, then optionally remove a Git worktree."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time


UNREACHABLE = {
    "control_unavailable", "transport_error", "coordinator_unavailable",
    "response_timeout", "coordinator_timeout", "bus_down",
}
NEXT = (
    "Finish non-destructive cleanup, report the final result, and ask the orchestrator "
    "to delete those agents, then remove the worktree from an unaffected session."
)
VALID_SESSION_ID = re.compile(r"^[A-Za-z0-9._-]+$")
STOP_SCRIPT_TIMEOUT_SECONDS = 15
SIGTERM_WAIT_SECONDS = 1.0
SIGKILL_WAIT_SECONDS = 0.5
POLL_INTERVAL_SECONDS = 0.05


def absolute_path(value: str) -> Path:
    if not isinstance(value, str) or not value.strip() or "\0" in value:
        raise ValueError("launch and worktree paths must be nonempty absolute paths")
    path = Path(value)
    if not path.is_absolute():
        raise ValueError(f"expected an absolute path: {value!r}")
    return path.resolve()


def same_directory(left: Path, right: Path) -> bool:
    if left == right:
        return True
    try:
        return left.samefile(right)
    except FileNotFoundError:
        return False


def inside(directory: Path, target: Path) -> bool:
    # resolve() follows symlinks but can preserve aliases on case-insensitive volumes.
    # Walk existing ancestors too: a saved launch directory may already be missing.
    return any(same_directory(ancestor, target) for ancestor in (directory, *directory.parents))


def live_holders(repo: Path, target: Path) -> list[tuple[int, str, Path]]:
    """Read the current roster; every retained agent holds its saved launch cwd."""
    try:
        done = subprocess.run(
            ["bus", "state"], cwd=repo, capture_output=True, text=True, timeout=15,
        )
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        print(f"WARNING: Bus is unreachable ({exc}); continuing with existing worktree checks.",
              file=sys.stderr)
        return []

    try:
        state = json.loads(done.stdout)
    except json.JSONDecodeError as exc:
        raise ValueError("bus state returned invalid JSON; refusing removal") from exc
    if not isinstance(state, dict) or type(state.get("ok")) is not bool:
        raise ValueError("bus state has no valid ok field; refusing removal")
    if not state["ok"]:
        error = state.get("error")
        if isinstance(error, dict) and error.get("code") in UNREACHABLE:
            print(f"WARNING: Bus is unreachable ({error['code']}); "
                  "continuing with existing worktree checks.", file=sys.stderr)
            return []
        raise ValueError(f"bus state failed: {error!r}; refusing removal")
    if done.returncode != 0:
        raise ValueError("bus state reported success with a nonzero exit; refusing removal")
    result = state.get("result")
    if not isinstance(result, dict) or not isinstance(result.get("agents"), list):
        raise ValueError("bus state has no valid result.agents roster; refusing removal")

    holders = []
    seen = set()
    for agent in result["agents"]:
        if not isinstance(agent, dict):
            raise ValueError("bus state contains an invalid agent; refusing removal")
        agent_id, name = agent.get("id"), agent.get("name")
        if (type(agent_id) is not int or agent_id <= 0 or agent_id in seen
                or not isinstance(name, str) or not name.strip()):
            raise ValueError("bus state contains invalid or duplicate agent identity; refusing removal")
        seen.add(agent_id)
        # The CLI serializes the saved Agent.cwd as `cwd`, not `pwd`.
        cwd = absolute_path(agent.get("cwd"))
        if inside(cwd, target):
            holders.append((agent_id, name, cwd))
    return sorted(holders)


def _is_pid_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except PermissionError:
        return True
    except OSError:
        return False


def _safe_sessions_dir(target: Path) -> Path | None:
    temp_dir = target / "temp"
    if not temp_dir.exists() or temp_dir.is_symlink() or not temp_dir.is_dir():
        return None
    if not temp_dir.resolve().is_relative_to(target):
        return None
    sessions_dir = temp_dir / "sessions"
    if not sessions_dir.exists() or sessions_dir.is_symlink() or not sessions_dir.is_dir():
        return None
    if not sessions_dir.resolve().is_relative_to(target):
        return None
    return sessions_dir


def _live_run_sessions(target: Path) -> list[tuple[str, list[int]]]:
    sessions_dir = _safe_sessions_dir(target)
    if sessions_dir is None:
        return []
    resolved_sessions_dir = sessions_dir.resolve()
    live: list[tuple[str, list[int]]] = []
    try:
        entries = sorted(sessions_dir.iterdir())
    except OSError:
        return []
    for entry in entries:
        if entry.is_symlink() or not entry.is_dir():
            continue
        resolved_entry = entry.resolve()
        if not resolved_entry.is_relative_to(resolved_sessions_dir):
            continue
        meta_file = entry / "session.json"
        if meta_file.is_symlink() or not meta_file.is_file():
            continue
        if not meta_file.resolve().is_relative_to(resolved_entry):
            continue
        try:
            data = json.loads(meta_file.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        if not isinstance(data, dict):
            continue
        session_id = data.get("session_id")
        if not isinstance(session_id, str) or not session_id:
            continue
        live_pids: list[int] = []
        for key in ("pid", "app_pid"):
            val = data.get(key)
            if type(val) is int and val > 0 and val not in live_pids and _is_pid_alive(val):
                live_pids.append(val)
        if live_pids:
            live.append((session_id, live_pids))
    return live


def _wait_for_pids_exit(pids: list[int], timeout_seconds: float) -> list[int]:
    deadline = time.monotonic() + timeout_seconds
    remaining = [pid for pid in pids if _is_pid_alive(pid)]
    while remaining and time.monotonic() < deadline:
        time.sleep(POLL_INTERVAL_SECONDS)
        remaining = [pid for pid in remaining if _is_pid_alive(pid)]
    return remaining


def _terminate_pids(pids: list[int]) -> None:
    remaining = [pid for pid in pids if _is_pid_alive(pid)]
    if not remaining:
        return
    for pid in remaining:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    remaining = _wait_for_pids_exit(remaining, SIGTERM_WAIT_SECONDS)
    if not remaining:
        return
    for pid in remaining:
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
    _wait_for_pids_exit(remaining, SIGKILL_WAIT_SECONDS)


def _cleanup_worktree_sessions(target: Path) -> None:
    run_script = target / "run"
    can_run_script = (
        run_script.is_file()
        and not run_script.is_symlink()
        and run_script.resolve().is_relative_to(target)
        and os.access(run_script, os.X_OK)
    )
    for session_id, pids in _live_run_sessions(target):
        if (
            can_run_script
            and VALID_SESSION_ID.match(session_id)
            and not session_id.startswith("-")
        ):
            try:
                subprocess.run(
                    [str(run_script), "stop", session_id],
                    cwd=target,
                    check=False,
                    timeout=STOP_SCRIPT_TIMEOUT_SECONDS,
                )
            except (OSError, subprocess.TimeoutExpired):
                pass
        _terminate_pids(pids)


def _ensure_removable_worktree(repo: Path, target: Path, *, force: bool) -> None:
    listed = subprocess.run(
        ["git", "-C", str(repo), "worktree", "list", "--porcelain"],
        cwd=repo,
        capture_output=True,
        text=True,
        timeout=15,
    )
    if listed.returncode != 0:
        raise RuntimeError(f"git worktree list failed: {listed.stderr.strip()}")

    matched = False
    locked = False
    current_path: Path | None = None
    current_locked = False
    for line in [*listed.stdout.splitlines(), ""]:
        if not line.strip():
            if current_path is not None and same_directory(current_path, target):
                matched = True
                locked = current_locked
                break
            current_path = None
            current_locked = False
        elif line.startswith("worktree "):
            current_path = Path(line[len("worktree "):]).resolve()
        elif line.startswith("locked"):
            current_locked = True

    if not matched:
        raise ValueError(f"Refusing to remove {target}: not a registered worktree of {repo}.")
    if locked:
        raise ValueError(f"Refusing to remove {target}: worktree is locked.")
    if not force:
        status = subprocess.run(
            ["git", "-C", str(target), "status", "--porcelain"],
            cwd=repo,
            capture_output=True,
            text=True,
            timeout=15,
        )
        if status.returncode != 0:
            raise RuntimeError(f"git status failed in {target}: {status.stderr.strip()}")
        if status.stdout.strip():
            raise ValueError(
                f"Refusing to remove {target}: worktree has uncommitted or untracked changes "
                "(re-run with --force only after explicit user confirmation)."
            )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, help="absolute main checkout path")
    parser.add_argument("--worktree", required=True, help="absolute target worktree path")
    parser.add_argument("--session-cwd", required=True, help="saved launch cwd, never a tool/shell cwd")
    parser.add_argument("--check", action="store_true", help="check without removing anything")
    parser.add_argument("--force", action="store_true", help="pass one --force to Git after all guards")
    args = parser.parse_args()
    try:
        repo = absolute_path(args.repo)
        target = absolute_path(args.worktree)
        session = absolute_path(args.session_cwd)
        if same_directory(target, repo):
            raise ValueError("Cannot remove the main worktree.")
        holders = live_holders(repo, target)
        if holders:
            names = "\n".join(f"  {name} ({agent_id}): {cwd}" for agent_id, name, cwd in holders)
            raise ValueError(f"Refusing to remove {target}: live Bus agents have launch directories "
                             f"inside it:\n{names}\n{NEXT}")
        if inside(session, target):
            raise ValueError(f"Refusing to remove {target}: it contains this agent session's launch "
                             f"directory ({session}). {NEXT}")
        if args.check:
            live_sessions = _live_run_sessions(target)
            if live_sessions:
                desc = ", ".join(
                    f"{sid} (pid {','.join(str(p) for p in pids)})"
                    for sid, pids in live_sessions
                )
                print(
                    f"NOTE: {len(live_sessions)} active ./run session(s) inside {target} "
                    f"will be stopped before removal: {desc}",
                    file=sys.stderr,
                )
            print(f"Launch-directory guard passed: {target}")
            return 0
        _ensure_removable_worktree(repo, target, force=args.force)
        _cleanup_worktree_sessions(target)
        command = ["git", "-C", str(repo), "worktree", "remove"]
        if args.force:
            command.append("--force")
        done = subprocess.run([*command, str(target)], cwd=repo, check=False)
        return 0 if done.returncode == 0 else 1
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
