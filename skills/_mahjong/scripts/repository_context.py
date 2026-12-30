#!/usr/bin/env python3
"""Target repository context, branch protection, and policy reader shared by installed workflow skills."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Sequence

POLICY_FILES = (".mahjong/repo.toml", ".bus/repo.toml")
POLICY_KEYS = {"commit_style", "gate_command", "require_exact_head_gate"}


def git(repo: Path, *args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(repo), *args], text=True, capture_output=True
    )
    if result.returncode:
        raise ValueError(result.stderr.strip() or f"git {' '.join(args)} failed")
    return result.stdout.strip()


def repository_root(path: Path | None = None) -> Path:
    return Path(git(path or Path.cwd(), "rev-parse", "--show-toplevel")).resolve()


def read_policy(repo: Path) -> dict:
    """Read repository workflow policy from .mahjong/repo.toml (or .bus/repo.toml fallback)."""
    policy: dict[str, object] = {
        "commit_style": None,
        "gate_command": None,
        "require_exact_head_gate": False,
        "submodule_update": "recursive",
    }
    resolved_repo = repo.resolve()
    for relative in POLICY_FILES:
        candidate = resolved_repo / relative
        if not candidate.exists() and not candidate.is_symlink():
            continue
        if candidate.is_symlink() or not candidate.resolve().is_relative_to(resolved_repo):
            raise ValueError(f"policy file escapes checkout or is a symlink: {relative}")
        raw = tomllib.loads(candidate.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            raise ValueError(f"invalid policy table in {relative}")
        for key in POLICY_KEYS:
            if key in raw:
                policy[key] = raw[key]
        submodules = raw.get("submodules")
        if submodules is not None:
            if not isinstance(submodules, dict):
                raise ValueError(f"invalid [submodules] table in {relative}")
            if "update" in submodules:
                if submodules["update"] not in {"recursive", "none"}:
                    raise ValueError("submodules.update must be 'recursive' or 'none'")
                policy["submodule_update"] = submodules["update"]
        commit_style = policy["commit_style"]
        if commit_style is not None and (
            not isinstance(commit_style, str) or not commit_style.strip()
        ):
            raise ValueError("commit_style must be a non-empty string or null")
        gate_command = policy["gate_command"]
        if gate_command is not None and (
            not isinstance(gate_command, str) or not gate_command.strip()
        ):
            raise ValueError("gate_command must be a non-empty string or null")
        if not isinstance(policy["require_exact_head_gate"], bool):
            raise ValueError("require_exact_head_gate must be a boolean")
        return policy
    return policy


def refresh_origin_default(repo: Path) -> str:
    """Discover origin's symbolic HEAD after fetch and persist refs/remotes/origin/HEAD."""
    advertised = git(repo, "ls-remote", "--symref", "origin", "HEAD")
    names = [
        line.removeprefix("ref: refs/heads/").split("\t", 1)[0]
        for line in advertised.splitlines()
        if line.startswith("ref: refs/heads/") and line.endswith("\tHEAD")
    ]
    if len(names) != 1 or not names[0]:
        raise ValueError(
            "origin has no unambiguous symbolic default branch; pass --base without --refresh-default"
        )
    default_ref = "refs/remotes/origin/" + names[0]
    git(repo, "symbolic-ref", "refs/remotes/origin/HEAD", default_ref)
    return default_ref


def ensure_feature_branch(
    repo: Path, branch: str, default_ref: str | None = None
) -> None:
    if not branch:
        raise ValueError("a named feature branch is required")
    protected = {"main", "master"}
    if default_ref is None:
        result = subprocess.run(
            ["git", "-C", str(repo), "symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
            text=True,
            capture_output=True,
        )
        if result.returncode not in (0, 1):
            raise ValueError(result.stderr.strip() or "cannot read origin/HEAD")
        default_ref = result.stdout.strip() if result.returncode == 0 else None
    if default_ref is not None:
        if not default_ref.startswith("refs/remotes/origin/"):
            raise ValueError("origin/HEAD must point to an origin branch")
        protected.add(default_ref.removeprefix("refs/remotes/origin/"))
    if branch in protected:
        raise ValueError(f"refusing to commit to or rewrite protected branch: {branch}")


def default_base(
    repo: Path,
    base: str | None = None,
    *,
    required: bool = True,
    refreshed: str | None = None,
) -> str | None:
    """Resolve explicit base or refs/remotes/origin/HEAD to a verifiable commit ref."""
    if base is None:
        if refreshed is not None:
            base = refreshed
        else:
            try:
                base = git(repo, "symbolic-ref", "refs/remotes/origin/HEAD")
            except ValueError as error:
                if not required:
                    return None
                raise ValueError(
                    "origin default branch unavailable; run git remote set-head origin -a or pass --base"
                ) from error
        if not base.startswith("refs/remotes/origin/"):
            raise ValueError("origin/HEAD must point to an origin branch")
    git(repo, "rev-parse", "--verify", "--end-of-options", f"{base}^{{commit}}")
    return base


def require_ignored_artifacts(repo: Path, paths: Sequence[Path]) -> None:
    """Ensure workflow artifact paths stay inside the target repo and are git-ignored."""
    resolved_repo = repo.resolve()
    for path in paths:
        target = (path if path.is_absolute() else resolved_repo / path).resolve()
        if not target.is_relative_to(resolved_repo):
            raise ValueError(
                f"workflow artifact path is outside target repository: {target}"
            )
        relative = target.relative_to(resolved_repo).as_posix()
        tracked = subprocess.run(
            ["git", "-C", str(resolved_repo), "ls-files", "-z", "--", relative],
            capture_output=True,
            check=True,
        )
        if tracked.stdout:
            raise ValueError(
                f"workflow artifact path contains tracked content: {relative}"
            )
        ignored = subprocess.run(
            ["git", "-C", str(resolved_repo), "check-ignore", "--quiet", "--", relative],
            capture_output=True,
        )
        if ignored.returncode != 0:
            raise ValueError(
                f"workflow artifact path must be git-ignored before writes: {relative}"
            )


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--base", help="explicit ref or commit; defaults to origin/HEAD")
    parser.add_argument(
        "--optional-base",
        action="store_true",
        help="report null when origin has no symbolic default",
    )
    parser.add_argument(
        "--refresh-default",
        action="store_true",
        help="discover origin's current symbolic default branch after fetch",
    )
    parser.add_argument(
        "--check-branch",
        help="refuse this named branch if it is protected",
    )
    parser.add_argument("--require-ignored", type=Path, action="append", default=[])
    args = parser.parse_args(argv)
    try:
        repo = repository_root(args.repo)
        refreshed = refresh_origin_default(repo) if args.refresh_default else None
        if args.check_branch is not None:
            ensure_feature_branch(repo, args.check_branch, refreshed)
        base = default_base(
            repo,
            args.base,
            required=not args.optional_base,
            refreshed=refreshed,
        )
        require_ignored_artifacts(repo, args.require_ignored)
        base_branch = (
            base.removeprefix("refs/remotes/origin/")
            if base is not None and base.startswith("refs/remotes/origin/")
            else None
        )
        print(
            json.dumps(
                {
                    "repo": str(repo),
                    "base": base,
                    "base_branch": base_branch,
                    "base_commit": (
                        git(repo, "rev-parse", f"{base}^{{commit}}")
                        if base is not None
                        else None
                    ),
                    "policy": read_policy(repo),
                },
                ensure_ascii=False,
            )
        )
    except (OSError, ValueError) as error:
        print(f"repository context failed: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
