"""Root ./run CLI: setup, build, local Web/Electron launch, and isolated session control."""

from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
QA_CLI_BUNDLE = ROOT / "packages" / "qa-harness" / "dist" / "cli.mjs"


def _load_qa_cli():
    qa_path = Path(__file__).resolve().parent / "qa_cli.py"
    spec = importlib.util.spec_from_file_location("mahjong_run_qa_cli", qa_path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load QA CLI module at {qa_path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


_QA_CLI = _load_qa_cli()
normalize_target = _QA_CLI.normalize_target


def _resolve_electron_binary(root: Path) -> str | None:
    candidates = (
        root / "apps" / "electron" / "node_modules" / ".bin" / "electron",
        root / "node_modules" / ".bin" / "electron",
    )
    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)
    return shutil.which("electron")


def _probe_version(argv: list[str]) -> tuple[bool, str]:
    try:
        done = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True, check=True)
        line = (done.stdout.strip() or done.stderr.strip()).splitlines()[0]
        return True, line
    except (OSError, subprocess.CalledProcessError, IndexError) as exc:
        return False, str(exc)


def _emit_setup_step_failure(
    args: argparse.Namespace,
    step: list[str],
    returncode: int,
    detail: str,
    checks: dict[str, dict[str, object]],
) -> int:
    if args.json:
        print(
            json.dumps(
                {
                    "ok": False,
                    "failed_step": step,
                    "returncode": returncode,
                    "error": detail,
                    "checks": checks,
                },
                indent=2,
            )
        )
    else:
        print(f"Setup step failed ({' '.join(step)}): {detail}", file=sys.stderr)
    return returncode if returncode != 0 else 1


def _cmd_setup(args: argparse.Namespace) -> int:
    checks: dict[str, dict[str, object]] = {}
    tools = {
        "cargo": ["cargo", "--version"],
        "rustc": ["rustc", "--version"],
        "rustup": ["rustup", "--version"],
        "wasm_pack": ["wasm-pack", "--version"],
        "node": ["node", "--version"],
        "pnpm": ["pnpm", "--version"],
    }
    missing: list[str] = []
    for name, argv in tools.items():
        ok, info = _probe_version(argv)
        checks[name] = {"ok": ok, "detail": info}
        if not ok:
            missing.append(name)

    if missing:
        payload = {"ok": False, "missing": missing, "checks": checks}
        if args.json:
            print(json.dumps(payload, indent=2))
        else:
            print(f"Setup failed: missing required tools: {', '.join(missing)}", file=sys.stderr)
        return 1

    if not args.check_only:
        steps = [
            ["rustup", "target", "add", "wasm32-unknown-unknown"],
            ["pnpm", "install", "--frozen-lockfile"],
            ["node", str(ROOT / "scripts" / "build-wasm.mjs")],
            ["pnpm", "run", "build:qa-harness"],
            ["pnpm", "run", "build:web"],
            ["pnpm", "run", "build:electron"],
        ]
        for step in steps:
            try:
                res = subprocess.run(step, cwd=ROOT, stdout=sys.stderr)
            except OSError as exc:
                return _emit_setup_step_failure(args, step, 1, str(exc), checks)
            if res.returncode != 0:
                return _emit_setup_step_failure(
                    args,
                    step,
                    res.returncode,
                    f"command exited with status {res.returncode}",
                    checks,
                )

    electron_bin = _resolve_electron_binary(ROOT)
    checks["electron_binary"] = {
        "ok": electron_bin is not None,
        "detail": electron_bin or str(ROOT / "apps" / "electron" / "node_modules" / ".bin" / "electron"),
    }
    checks["qa_harness_bundle"] = {"ok": QA_CLI_BUNDLE.is_file(), "detail": str(QA_CLI_BUNDLE)}
    pw_ok, pw_detail = _probe_version(
        ["pnpm", "--filter", "@mahjong/qa-harness", "exec", "playwright", "--version"]
    )
    checks["playwright"] = {"ok": pw_ok, "detail": pw_detail}

    all_ok = all(bool(item["ok"]) for item in checks.values())
    if args.json:
        print(json.dumps({"ok": all_ok, "checks": checks}, indent=2))
    else:
        for name, item in checks.items():
            mark = "OK" if item["ok"] else "MISSING"
            print(f"[{mark}] {name}: {item['detail']}")
    return 0 if all_ok else 1


def _ensure_qa_bundle() -> int:
    return int(_QA_CLI.ensure_qa_bundle(root=ROOT, bundle=QA_CLI_BUNDLE))


def _ensure_target_built(target: str) -> int:
    if target == "web":
        if not (ROOT / "apps" / "web" / "dist" / "index.html").is_file():
            rc = subprocess.run(
                [sys.executable, "-I", str(ROOT / "tools" / "run_build.py"), "web"],
                cwd=ROOT,
                stdout=sys.stderr,
            ).returncode
            if rc:
                return rc
    else:
        if not (ROOT / "apps" / "electron" / "dist" / "main.mjs").is_file():
            rc = subprocess.run(
                [sys.executable, "-I", str(ROOT / "tools" / "run_build.py"), "electron"],
                cwd=ROOT,
                stdout=sys.stderr,
            ).returncode
            if rc:
                return rc
    return _ensure_qa_bundle()


def _invoke_qa(argv: list[str]) -> int:
    return int(_QA_CLI.invoke_qa_cli(argv, root=ROOT, bundle=QA_CLI_BUNDLE))


def _cmd_web(args: argparse.Namespace) -> int:
    if not (ROOT / "packages" / "engine-bridge" / "wasm" / "web" / "mahjong_bindings_bg.wasm").is_file():
        rc = subprocess.run(
            ["node", str(ROOT / "scripts" / "build-wasm.mjs")],
            cwd=ROOT,
            stdout=sys.stderr,
        ).returncode
        if rc:
            return rc
    cmd = ["pnpm", "--filter", "@mahjong/web", "dev"]
    if args.port is not None:
        cmd.extend(["--", "--port", str(args.port)])
    return subprocess.run(cmd, cwd=ROOT).returncode


def _cmd_electron(args: argparse.Namespace) -> int:
    rc = _ensure_target_built("electron")
    if rc:
        return rc
    electron_bin = _resolve_electron_binary(ROOT)
    if electron_bin is None:
        print(
            "Electron binary not found in workspace node_modules or PATH; run ./run setup first.",
            file=sys.stderr,
        )
        return 1
    cmd = [electron_bin, str(ROOT / "apps" / "electron" / "dist" / "main.mjs")]
    if args.viewport:
        cmd.extend(["--viewport", args.viewport])
    if args.dpr is not None:
        cmd.extend(["--dpr", str(args.dpr)])
    if args.profile:
        cmd.extend(["--profile", _QA_CLI.resolve_caller_path(args.profile)])
    if args.fixture:
        cmd.extend(["--fixture", args.fixture])
    if args.seed is not None:
        cmd.extend(["--seed", str(args.seed)])
    return subprocess.run(cmd, cwd=ROOT).returncode


def _cmd_start(args: argparse.Namespace) -> int:
    try:
        target = normalize_target(args.target)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 2
    rc = _ensure_target_built(target)
    if rc:
        return rc
    qa_argv = ["start", target]
    if args.session:
        qa_argv.append(f"--session={args.session}")
    if args.profile:
        qa_argv.append(f"--profile={_QA_CLI.resolve_caller_path(args.profile)}")
    if args.keep_profile:
        qa_argv.append("--keep-profile")
    if args.viewport:
        qa_argv.append(f"--viewport={args.viewport}")
    if args.dpr is not None:
        qa_argv.append(f"--dpr={args.dpr}")
    if args.headed:
        qa_argv.append("--headed")
    if args.json:
        qa_argv.append("--json")
    return _invoke_qa(qa_argv)


def _cmd_list(args: argparse.Namespace) -> int:
    qa_argv = ["list"]
    if args.json:
        qa_argv.append("--json")
    return _invoke_qa(qa_argv)


def _cmd_stop(args: argparse.Namespace) -> int:
    qa_argv = ["stop", args.session_id]
    if args.json:
        qa_argv.append("--json")
    return _invoke_qa(qa_argv)


def _cmd_logs(args: argparse.Namespace) -> int:
    return _invoke_qa(_QA_CLI.build_logs_qa_argv(args))


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="./run",
        description=(
            "Mahjong workspace launcher: setup toolchains/deps, build engine/WASM/Web/Electron, "
            "launch local interactive apps, manage isolated parallel QA sessions, and install skills."
        ),
        epilog=(
            "Additional direct commands:\n"
            "  ./run build [engine|wasm|web|electron|all] [--debug|--release]\n"
            "  ./run install-skills [--yes] | remove-skills [--yes] | skills-status\n\n"
            "Examples:\n"
            "  ./run setup\n"
            "  ./run build all\n"
            "  ./run web\n"
            "  ./run electron --viewport 1440x900 --dpr 2\n"
            "  ./run start web --session smoke-web --json\n"
            "  ./run start macos --session smoke-electron --viewport 1440x900 --json\n"
            "  ./run list --json\n"
            "  ./run logs smoke-web --min-level warn --tail 50 --json\n"
            "  ./run stop smoke-web --json"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_setup = sub.add_parser("setup", help="Provision and verify Rust + TS toolchains, deps, WASM, and apps.")
    p_setup.add_argument("--check-only", action="store_true", help="Verify toolchains and artifacts without installing.")
    p_setup.add_argument("--json", action="store_true", help="Emit JSON summary.")
    p_setup.set_defaults(func=_cmd_setup)

    p_web = sub.add_parser(
        "web",
        help="Launch local interactive Web app via Vite dev server (use './run start web --headed' for isolated profile/viewport/DPR).",
    )
    p_web.add_argument("--port", type=int, help="Optional dev server port.")
    p_web.set_defaults(func=_cmd_web)

    p_el = sub.add_parser("electron", help="Launch local interactive macOS Electron app.")
    p_el.add_argument("--viewport", default="1440x900", help="Window content size <WxH> (default: 1440x900).")
    p_el.add_argument("--dpr", type=float, help="Force device scale factor.")
    p_el.add_argument("--profile", help="Isolated Electron userData profile directory.")
    p_el.add_argument("--fixture", help="Optional initial QA fixture ID.")
    p_el.add_argument("--seed", type=int, help="Optional deterministic seed.")
    p_el.set_defaults(func=_cmd_electron)

    p_start = sub.add_parser("start", help="Start an isolated parallel session (web, electron, or macos alias).")
    p_start.add_argument("target", choices=("web", "electron", "macos"), help="Runtime target (macos aliases electron).")
    p_start.add_argument("--session", help="Explicit session ID (default: auto-generated).")
    p_start.add_argument("--profile", help="Custom profile directory (default: temp/sessions/<id>/profile).")
    p_start.add_argument("--keep-profile", action="store_true", help="Retain profile directory on stop.")
    p_start.add_argument("--viewport", default="1440x900", help="Viewport size <WxH> (default: 1440x900).")
    p_start.add_argument("--dpr", type=float, default=2.0, help="Device scale factor (default: 2).")
    p_start.add_argument("--headed", action="store_true", help="Show foreground window/browser instead of background.")
    p_start.add_argument("--json", action="store_true", help="Emit machine-readable session JSON.")
    p_start.set_defaults(func=_cmd_start)

    p_list = sub.add_parser("list", help="List currently running isolated sessions.")
    p_list.add_argument("--json", action="store_true", help="Emit machine-readable JSON.")
    p_list.set_defaults(func=_cmd_list)

    p_stop = sub.add_parser("stop", help="Stop one isolated session by ID without affecting siblings.")
    p_stop.add_argument("session_id", help="Session ID to stop.")
    p_stop.add_argument("--json", action="store_true", help="Emit machine-readable JSON.")
    p_stop.set_defaults(func=_cmd_stop)

    _QA_CLI.register_logs_subparser(sub, _cmd_logs)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    sys.exit(main())
