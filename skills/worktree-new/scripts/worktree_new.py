#!/usr/bin/env python3
"""Create an isolated checkout and prove readiness with its headless smoke recipe."""

from __future__ import annotations

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys

from repo_profile import atomic_json, exclude_artifacts, git, main_worktree, scan
from repo_inference import (
    governing_node_pin,
    governing_rust_pin,
    node_workspace_owner,
    numeric_pin,
)

GIB = 2**30


def create(repo: Path, branch: str, destination: Path, base: str | None = None) -> Path:
    repo = main_worktree(repo)
    destination = destination.expanduser().absolute()
    git(repo, "check-ref-format", "--branch", branch)
    if branch in {"main", "master"} or branch.startswith("-"):
        raise ValueError("choose a feature branch")
    if destination.exists():
        registered = git(repo, "worktree", "list", "--porcelain", "-z").split("\0")
        if "worktree " + str(destination.resolve()) not in registered:
            raise ValueError("destination exists but is not a registered worktree")
        if git(destination, "branch", "--show-current") != branch:
            raise ValueError(
                "existing worktree has a different branch; leave it unchanged"
            )
        return destination
    if base is None:
        advertised = git(repo, "ls-remote", "--symref", "origin", "HEAD")
        default = next(
            (
                line.split()[1].removeprefix("refs/heads/")
                for line in advertised.splitlines()
                if line.startswith("ref: refs/heads/")
            ),
            None,
        )
        if not default:
            raise ValueError("origin has no symbolic HEAD; supply --base explicitly")
        git(
            repo,
            "fetch",
            "origin",
            f"+refs/heads/{default}:refs/remotes/origin/{default}",
        )
        git(repo, "remote", "set-head", "origin", default)
        base = "origin/" + default
    else:
        git(repo, "fetch", "origin")
    git(repo, "rev-parse", "--verify", base + "^{commit}")
    local = git(repo, "branch", "--list", branch)
    remote = git(repo, "ls-remote", "--heads", "origin", "refs/heads/" + branch)
    if local:
        git(repo, "worktree", "add", str(destination), branch)
    elif remote:
        git(
            repo, "fetch", "origin", f"refs/heads/{branch}:refs/remotes/origin/{branch}"
        )
        git(
            repo,
            "worktree",
            "add",
            "--track",
            "-b",
            branch,
            str(destination),
            "origin/" + branch,
        )
    else:
        git(repo, "worktree", "add", "--no-track", "-b", branch, str(destination), base)
    return destination


def free_space(repo: Path) -> float:
    free = shutil.disk_usage(repo).free / GIB
    if free < 25:
        raise ValueError(
            f"need at least 25 GiB free before provisioning; have {free:.2f} GiB"
        )
    return free


def child_env(repo: Path, tool_bins: list[Path]) -> dict[str, str]:
    env = {k: v for k, v in os.environ.items() if not k.startswith(("BUS_", "HERDR_"))}
    bins = [str(Path(p).expanduser().resolve()) for p in tool_bins]
    bins.append(str(Path.home() / ".cargo/bin"))
    env["PATH"] = os.pathsep.join([*bins, env.get("PATH", "")])
    env["CI"] = "true"
    env["CARGO_INCREMENTAL"] = "0"
    cap = max(1, ((os.cpu_count() or 2) - 1) // 2)
    requested = env.get("CARGO_BUILD_JOBS")
    if requested is not None:
        try:
            jobs = int(requested)
        except ValueError as error:
            raise ValueError("CARGO_BUILD_JOBS must be a positive integer") from error
        if jobs < 1:
            raise ValueError("CARGO_BUILD_JOBS must be a positive integer")
        cap = min(cap, jobs)
    env["CARGO_BUILD_JOBS"] = str(cap)
    env.setdefault("CARGO_TARGET_DIR", str(repo / "target"))
    return env


def resolve_cwd(repo: Path, cwd: str) -> tuple[Path, str]:
    resolved_repo = repo.resolve()
    resolved_cwd = (repo / cwd).resolve()
    if not resolved_cwd.is_relative_to(resolved_repo) or not resolved_cwd.is_dir():
        raise ValueError(f"command cwd escapes or is missing: {cwd}")
    return resolved_cwd, resolved_cwd.relative_to(resolved_repo).as_posix()


def _tool_environments(env, tool_bins):
    yield env.copy()
    for directory in tool_bins:
        prefix = str(Path(directory).expanduser().resolve())
        yield {**env, "PATH": prefix + os.pathsep + env["PATH"]}


def _probe_version(
    command: str, cwd: Path, candidate: dict, extra_args=()
) -> tuple[bool, str]:
    argv = [command, *extra_args, "--version"]
    try:
        result = subprocess.run(
            argv,
            cwd=cwd,
            env=candidate,
            text=True,
            capture_output=True,
            check=True,
        )
    except InterruptedError:
        raise
    except subprocess.CalledProcessError as error:
        message = (error.stderr or "").strip() or (error.stdout or "").strip()
        reason = f"exited {error.returncode}"
        if message:
            reason += ": " + " ".join(message.split())[:300]
    except OSError as error:
        reason = str(error)
    else:
        return True, result.stdout.strip()
    return False, f"{' '.join(argv)} (cwd={cwd}) {reason}"


def _check_node(resolved_cwd: Path, tool: dict, candidate: dict) -> tuple[bool, str]:
    if not numeric_pin(tool["pin"]):
        raise ValueError(f"{tool['path']}: resolve Node alias to a numeric pin")
    ok, output = _probe_version("node", resolved_cwd, candidate)
    if not ok:
        return False, output
    required = tool["pin"].split(".")
    actual = output.removeprefix("v")
    return actual.split(".")[: len(required)] == required, actual


def verify_node(repo: Path, profile: dict, env: dict, cwd=".", tool_bins=()) -> None:
    resolved_cwd, rel_cwd = resolve_cwd(repo, cwd)
    tool = governing_node_pin(profile["toolchains"], rel_cwd)
    if not tool:
        return
    for candidate in _tool_environments(env, tool_bins):
        ok, actual = _check_node(resolved_cwd, tool, candidate)
        if ok:
            env["PATH"] = candidate["PATH"]
            return
    raise ValueError(
        f"{tool['path']} requires Node {tool['pin']}; found {actual}. Supply --tool-bin for this pin"
    )


def _command_path(command: str, cwd: Path) -> str:
    # Preserve the executable name for symlinked rustup proxies.
    if os.path.dirname(command):
        return str(cwd / command)
    return command


def _resolve_on_path(command: str, env: dict, cwd: Path) -> str | None:
    if os.path.dirname(command):
        return command
    # Match the recipe's PATH search without dereferencing rustup proxies.
    raw_path = env["PATH"] if "PATH" in env else os.defpath
    for entry in raw_path.split(os.pathsep):
        directory = cwd / entry if entry else cwd
        found = shutil.which(command, path=str(directory))
        if found is not None:
            return found
    return None


def _rust_commands(argv, cwd: Path, env: dict) -> tuple[str | None, str | None]:
    command = _command_path(argv[0], cwd) if argv else "cargo"
    if Path(command).name == "rustc":
        return ("cargo" if command == "rustc" else None), command

    compiler = env.get("RUSTC") or env.get("CARGO_BUILD_RUSTC")
    if compiler:
        return command, _command_path(compiler, cwd)
    if command != "cargo":
        sibling = Path(command).with_name("rustc")
        if sibling.is_file():
            return command, str(sibling)
    # Distinguish rustup's default compiler from an explicit RUSTC=rustc.
    return command, None


def verify_rust(
    repo: Path, profile: dict, env: dict, cwd=".", tool_bins=(), argv=None
) -> None:
    resolved_cwd, rel_cwd = resolve_cwd(repo, cwd)
    tool = governing_rust_pin(profile["toolchains"], rel_cwd)
    node = governing_node_pin(profile["toolchains"], rel_cwd)
    pin = tool["pin"] if tool else None
    required = pin.split(".") if numeric_pin(pin) else []
    cargo, compiler = _rust_commands(argv, resolved_cwd, env)
    rustc_step = argv and Path(argv[0]).name == "rustc"
    selector = argv[1] if argv and len(argv) > 1 and argv[1].startswith("+") else None
    args = (selector,) if selector else ()
    cargo_args = () if rustc_step else args
    compiler_args = args if rustc_step or compiler is None else ()
    mismatch = conflict = None
    for candidate in _tool_environments(env, tool_bins):
        resolved_compiler = _resolve_on_path(
            compiler or "rustc", candidate, resolved_cwd
        )
        if cargo:
            if not rustc_step and resolved_compiler:
                # Bind the verified compiler ahead of Cargo's build.rustc config.
                candidate["RUSTC"] = resolved_compiler
            ok, output = _probe_version(cargo, resolved_cwd, candidate, cargo_args)
            if not ok:
                continue
        if not rustc_step and not resolved_compiler:
            output = (
                f"{compiler or 'rustc'} --version (cwd={resolved_cwd}) not found on PATH"
            )
            continue
        compiler_env = candidate
        if not rustc_step and selector:
            # Mirror rustup's environment for Cargo without passing +toolchain
            # as an argument to a standalone compiler override.
            compiler_env = candidate.copy()
            compiler_env["RUSTUP_TOOLCHAIN"] = selector[1:]
        ok, output = _probe_version(
            resolved_compiler or compiler or "rustc",
            resolved_cwd,
            compiler_env,
            compiler_args,
        )
        if not ok:
            continue
        if required:
            tokens = output.split()
            actual = tokens[1] if len(tokens) > 1 else "unavailable"
            if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){2}", actual) or (
                actual.split(".")[: len(required)] != required
            ):
                mismatch = actual
                continue
        if node:
            ok, actual = _check_node(resolved_cwd, node, candidate)
            if not ok:
                conflict = actual
                continue
        env.update(candidate)
        return
    if conflict is not None:
        rust = f"{tool['path']} requires Rust {pin}" if pin else "Rust toolchain"
        raise ValueError(
            f"{rust} conflicts with {node['path']} requiring Node {node['pin']}; "
            f"found {conflict}. Supply --tool-bin compatible with both"
        )
    if mismatch is not None:
        raise ValueError(
            f"{tool['path']} requires Rust {tool['pin']}; found {mismatch}. Supply --tool-bin for this pin"
        )
    raise ValueError(
        f"Rust toolchain (cargo/rustc) check failed: {output}. "
        "Install Rust or supply --tool-bin for cargo/rustc"
    )


def share_dependencies(repo: Path, profile: dict) -> set[int]:
    main = Path(profile["main_worktree"])
    allowed = set(profile["recipe"]["shared_dependencies"])
    skips = set()
    for name in allowed:
        package = next(
            (
                p
                for p in profile["package_managers"]
                if (Path(p["path"]).parent / "node_modules").as_posix() == name
            ),
            None,
        )
        if (
            not package
            or not package["lockfile"]
            or node_workspace_owner(profile["package_managers"], Path(name).parent)
        ):
            raise ValueError(
                f"shared dependencies require a lock-owning package root: {name}"
            )
        source = (main / name).resolve()
        if source.is_dir():
            for root, directories, files in os.walk(source, followlinks=False):
                for child in directories + files:
                    link = Path(root) / child
                    if link.is_symlink() and not link.resolve().is_relative_to(source):
                        raise ValueError(
                            f"dependency link resolves outside node_modules (workspace/source link): {link}"
                        )
        owner = Path(name).parent
        for index, item in enumerate(profile["recipe"]["prepare"]):
            cwd = Path(item["cwd"])
            if not (owner.is_relative_to(cwd) or cwd.is_relative_to(owner)):
                continue
            argv = item["argv"]
            if argv == ["cargo", "fetch", "--locked"]:
                continue
            args = argv[1:] if Path(argv[0]).stem == "corepack" else argv
            manager = Path(args[0]).stem if args else ""
            verb = (
                args[1] if len(args) > 1 else ("install" if manager == "yarn" else "")
            )
            if (
                cwd == owner
                and manager in {"npm", "pnpm", "yarn", "bun"}
                and verb in {"install", "ci", "i"}
            ):
                skips.add(index)
            else:
                raise ValueError(
                    f"prepare command may write shared dependencies; use a private workspace/install: {argv}"
                )
    for name in allowed:
        if not any(
            (Path(p["path"]).parent / "node_modules").as_posix() == name
            for p in profile["package_managers"]
        ):
            raise ValueError(f"shared dependency has no package manifest: {name}")
        # A shared dependency graph is valid only for identical Node manifests and locks.
        names = [
            m["path"]
            for m in profile["manifests"]
            if Path(m["path"]).name
            in {
                "package.json",
                "package-lock.json",
                "npm-shrinkwrap.json",
                "pnpm-lock.yaml",
                "pnpm-workspace.yaml",
                "yarn.lock",
                "bun.lock",
                "bun.lockb",
            }
        ]
        if any(
            not (main / p).is_file()
            or (repo / p).read_bytes() != (main / p).read_bytes()
            for p in names
        ):
            raise ValueError(
                "cannot reuse shared dependencies with different package manifests or lockfiles"
            )
        source, dest = main / name, repo / name
        if not source.is_dir():
            raise ValueError(f"main worktree shared dependency missing: {source}")
        if repo == main:
            continue
        if dest.is_symlink():
            if dest.resolve() != source.resolve():
                raise ValueError(f"wrong dependency symlink: {dest}")
        elif dest.exists():
            raise ValueError(
                f"refusing to replace existing dependency directory: {dest}"
            )
        else:
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.symlink_to(source.resolve(), target_is_directory=True)
    for package in profile["package_managers"]:
        name = (Path(package["path"]).parent / "node_modules").as_posix()
        if (repo / name).is_symlink() and name not in allowed:
            raise ValueError(
                f"{name} is a symlink; opt in with shared_dependencies before provisioning"
            )
    # Even a repo without package.json can have a dangerous dependency symlink.
    if (repo / "node_modules").is_symlink() and "node_modules" not in allowed:
        raise ValueError("node_modules is a symlink; configure shared_dependencies")
    return skips


def verify_private_paths(repo: Path, profile: dict) -> None:
    for name in profile["recipe"]["private_paths"]:
        if not (repo / name).resolve().is_relative_to(repo):
            raise ValueError(
                f"private runtime state must stay inside this worktree: {name}"
            )


def execute(repo: Path, item: dict, env: dict) -> None:
    cwd, _ = resolve_cwd(repo, item["cwd"])
    argv = item["argv"]
    print("+ " + json.dumps(item), flush=True)
    process = subprocess.Popen(
        (["nice", "-n", "19"] if os.name == "posix" else []) + argv,
        cwd=cwd,
        env=env,
        start_new_session=os.name == "posix",
    )
    try:
        code = process.wait()
    except BaseException:
        if os.name == "posix":
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
        else:
            process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            if os.name == "posix":
                os.killpg(process.pid, signal.SIGKILL)
            else:
                process.kill()
            process.wait()
        raise
    if code:
        raise ValueError(f"command exited {code}: {argv}")


@contextmanager
def interruption():
    def stop(signum, _frame):
        # subprocess selectors swallow InterruptedError while waiting for output.
        raise ValueError(f"provisioning interrupted by signal {signum}")

    signals = [signal.SIGINT, signal.SIGTERM]
    signals.extend(
        getattr(signal, name) for name in ("SIGHUP", "SIGQUIT") if hasattr(signal, name)
    )
    previous = {sig: signal.signal(sig, stop) for sig in signals}
    try:
        yield
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def provision(
    repo: Path, *, build_slot: Path, tool_bins: list[Path] | None = None
) -> dict:
    with interruption():
        return _provision(repo, build_slot=build_slot, tool_bins=tool_bins)


def _provision(
    repo: Path, *, build_slot: Path, tool_bins: list[Path] | None = None
) -> dict:
    repo = Path(git(repo.resolve(), "rev-parse", "--show-toplevel")).resolve()
    evidence_path = repo / "temp/.mahjong/worktree-ready.json"
    evidence_path.unlink(missing_ok=True)
    evidence = {
        "schema_version": 1,
        "head": git(repo, "rev-parse", "HEAD"),
        "manifest_hash": "",
        "status": "failed",
        "commands": [],
        "free_gib": 0,
        "error": None,
    }
    acquired = False
    try:
        if git(repo, "status", "--porcelain", "--untracked-files=no"):
            raise ValueError(
                "tracked worktree content changed; commit before provisioning"
            )
        profile = scan(repo)
        evidence["manifest_hash"] = profile["manifest_hash"]
        evidence["free_gib"] = free_space(repo)
        count = sum(
            line.startswith("worktree ")
            for line in git(repo, "worktree", "list", "--porcelain").splitlines()
        )
        print(
            f"Disk estimate: {profile['recipe']['disk_estimate_gib']} GiB; free: {evidence['free_gib']:.2f} GiB; existing worktrees: {count}",
            flush=True,
        )
        for hazard in profile["hazards"]:
            print(
                f"WARNING {hazard['id']}: {hazard['reason']} {hazard['action']}",
                flush=True,
            )
        build_slot = Path(build_slot).expanduser().absolute()
        build_slot.mkdir()  # atomic admission; never remove a slot owned by someone else
        acquired = True
        (build_slot / "owner").write_text(f"pid={os.getpid()}\nrepo={repo}\n")
        env = child_env(repo, tool_bins or [])
        if (
            profile["submodules"]
            and profile["policy"]["submodule_update"] == "recursive"
        ):
            item = {
                "cwd": ".",
                "argv": ["git", "submodule", "update", "--init", "--recursive"],
            }
            free_space(repo)
            evidence["commands"].append(item)
            execute(repo, item, env)
            profile = scan(
                repo
            )  # discover the actual pinned toolchains after initialization
            evidence["manifest_hash"] = profile["manifest_hash"]
        if profile["recipe"]["unresolved"]:
            raise ValueError("; ".join(profile["recipe"]["unresolved"]))
        if not profile["recipe"]["smoke"]:
            raise ValueError("no headless smoke recipe; cannot report ready")
        verify_private_paths(repo, profile)
        skipped = share_dependencies(repo, profile)
        for stage in ("prepare", "smoke"):
            for index, item in enumerate(profile["recipe"][stage]):
                if stage == "prepare" and index in skipped:
                    continue
                _, rel_cwd = resolve_cwd(repo, item["cwd"])
                verify_private_paths(repo, profile)
                free_space(repo)
                step_env = env.copy()
                verify_node(repo, profile, step_env, rel_cwd, tool_bins or [])
                if Path(item["argv"][0]).name in {"cargo", "rustc"}:
                    verify_rust(
                        repo, profile, step_env, rel_cwd, tool_bins or [], argv=item["argv"]
                    )
                evidence["commands"].append(item)
                execute(repo, item, step_env)
                verify_private_paths(repo, profile)
        if (
            git(repo, "rev-parse", "HEAD") != evidence["head"]
            or git(repo, "status", "--porcelain", "--untracked-files=no")
            or scan(repo)["manifest_hash"] != evidence["manifest_hash"]
        ):
            raise ValueError(
                "HEAD, tracked content, or manifests changed during provisioning"
            )
        verify_private_paths(repo, profile)
        evidence["status"] = "ready"
    except (OSError, ValueError) as error:
        evidence["error"] = str(error)
        raise ValueError(str(error)) from error
    finally:
        try:
            exclude_artifacts(repo)
            atomic_json(evidence_path, evidence)
        finally:
            if acquired:
                (build_slot / "owner").unlink()
                build_slot.rmdir()
    return evidence


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["create", "provision"])
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--branch")
    parser.add_argument("--path", type=Path)
    parser.add_argument("--base")
    parser.add_argument("--build-slot", type=Path, required=True)
    parser.add_argument("--tool-bin", type=Path, action="append", default=[])
    args = parser.parse_args()
    try:
        repo = args.repo.resolve()
        if args.action == "create":
            if not args.branch:
                raise ValueError("--branch is required for create")
            main = main_worktree(repo)
            destination = args.path or main.parent / (
                main.name + "-" + args.branch.replace("/", "-")
            )
            free_space(main)
            repo = create(repo, args.branch, destination, args.base)
        result = provision(repo, build_slot=args.build_slot, tool_bins=args.tool_bin)
        print(
            f"Worktree ready: {repo}\nHead: {result['head']}\nEvidence: {repo / 'temp/.mahjong/worktree-ready.json'}"
        )
    except (OSError, ValueError) as error:
        print(f"worktree-new: NOT READY: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
