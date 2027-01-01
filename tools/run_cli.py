"""Root ./run CLI: setup, build, local Web/Electron launch, and isolated session control."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
QA_CLI_BUNDLE = ROOT / "packages" / "qa-harness" / "dist" / "cli.mjs"


def normalize_target(raw: str) -> str:
    lowered = raw.strip().lower()
    if lowered == "web":
        return "web"
    if lowered in ("electron", "macos"):
        return "electron"
    raise ValueError(f"Unsupported target: {raw} (expected web, electron, or macos)")


def _probe_version(argv: list[str]) -> tuple[bool, str]:
    try:
        done = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True, check=True)
        line = (done.stdout.strip() or done.stderr.strip()).splitlines()[0]
        return True, line
    except (OSError, subprocess.CalledProcessError, IndexError) as exc:
        return False, str(exc)


def _cmd_setup(args: argparse.Namespace) -> int:
    checks: dict[str, dict[str, object]] = {}
    tools = {
        "cargo": ["cargo", "--version"],
        "rustc": ["rustc", "--version"],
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
            res = subprocess.run(step, cwd=ROOT)
            if res.returncode != 0 and step == ["pnpm", "install", "--frozen-lockfile"]:
                res = subprocess.run(["pnpm", "install"], cwd=ROOT)
            if res.returncode != 0:
                return res.returncode

    electron_bin = ROOT / "apps" / "electron" / "node_modules" / ".bin" / "electron"
    if not electron_bin.exists():
        electron_bin = ROOT / "node_modules" / ".bin" / "electron"
    checks["electron_binary"] = {"ok": electron_bin.exists(), "detail": str(electron_bin)}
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
    if QA_CLI_BUNDLE.is_file():
        return 0
    return subprocess.run(["pnpm", "run", "build:qa-harness"], cwd=ROOT).returncode


def _ensure_target_built(target: str) -> int:
    if target == "web":
        if not (ROOT / "apps" / "web" / "dist" / "index.html").is_file():
            rc = subprocess.run([sys.executable, "-I", str(ROOT / "tools" / "run_build.py"), "web"], cwd=ROOT).returncode
            if rc:
                return rc
    else:
        if not (ROOT / "apps" / "electron" / "dist" / "main.mjs").is_file():
            rc = subprocess.run(
                [sys.executable, "-I", str(ROOT / "tools" / "run_build.py"), "electron"], cwd=ROOT
            ).returncode
            if rc:
                return rc
    return _ensure_qa_bundle()


def _invoke_qa(argv: list[str]) -> int:
    rc = _ensure_qa_bundle()
    if rc:
        return rc
    env = os.environ.copy()
    env["MAHJONG_REPO_ROOT"] = str(ROOT)
    return subprocess.run(["node", str(QA_CLI_BUNDLE), *argv], cwd=ROOT, env=env).returncode


def _cmd_web(args: argparse.Namespace) -> int:
    if not (ROOT / "packages" / "engine-bridge" / "wasm" / "web" / "mahjong_bindings_bg.wasm").is_file():
        rc = subprocess.run(["node", str(ROOT / "scripts" / "build-wasm.mjs")], cwd=ROOT).returncode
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
    electron_bin = (
        shutil.which("electron")
        or str(ROOT / "apps" / "electron" / "node_modules" / ".bin" / "electron")
    )
    cmd = [electron_bin, str(ROOT / "apps" / "electron" / "dist" / "main.mjs")]
    if args.viewport:
        cmd.extend(["--viewport", args.viewport])
    if args.dpr is not None:
        cmd.extend(["--dpr", str(args.dpr)])
    if args.profile:
        cmd.extend(["--profile", args.profile])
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
        qa_argv.extend(["--session", args.session])
    if args.profile:
        qa_argv.extend(["--profile", args.profile])
    if args.keep_profile:
        qa_argv.append("--keep-profile")
    if args.viewport:
        qa_argv.extend(["--viewport", args.viewport])
    if args.dpr is not None:
        qa_argv.extend(["--dpr", str(args.dpr)])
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
    qa_argv = ["logs", args.session_id]
    pairs = [
        ("--level", args.level),
        ("--min-level", args.min_level),
        ("--source", args.source),
        ("--category", args.category),
        ("--grep", args.grep),
        ("--since", args.since),
        ("--tail", str(args.tail) if args.tail is not None else None),
        ("--limit", str(args.limit) if args.limit is not None else None),
    ]
    for flag, value in pairs:
        if value is not None:
            qa_argv.extend([flag, value])
    if args.follow:
        qa_argv.append("--follow")
    if args.json:
        qa_argv.append("--json")
    return _invoke_qa(qa_argv)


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

    p_web = sub.add_parser("web", help="Launch local interactive Web app via Vite dev server.")
    p_web.add_argument("--port", type=int, help="Optional dev server port.")
    p_web.add_argument("--viewport", help="Hint viewport <WxH> (unused by Vite server, accepted for parity).")
    p_web.add_argument("--dpr", type=float, help="Optional DPR hint.")
    p_web.add_argument("--profile", help="Optional profile path.")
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

    p_logs = sub.add_parser("logs", help="Read and filter a session's universal NDJSON event log.")
    p_logs.add_argument("session_id", help="Session ID whose events.ndjson to inspect.")
    p_logs.add_argument("--level", choices=("debug", "info", "warn", "error"), help="Exact log level.")
    p_logs.add_argument("--min-level", choices=("debug", "info", "warn", "error"), help="Minimum log level.")
    p_logs.add_argument("--source", help="Comma-separated sources (renderer,worker,main,preload,utility,engine,browser-console,pageerror,cli).")
    p_logs.add_argument("--category", help="Exact category match.")
    p_logs.add_argument("--grep", help="Substring or regex filter on category/message/data.")
    p_logs.add_argument("--since", help="Filter from seq number, duration (30s/5m/1h), or ISO timestamp.")
    p_logs.add_argument("--tail", type=int, help="Keep only the last N matching entries.")
    p_logs.add_argument("--limit", type=int, help="Cap returned entries to N.")
    p_logs.add_argument("--follow", action="store_true", help="Stream new matching entries until interrupted.")
    p_logs.add_argument("--json", action="store_true", help="Emit raw NDJSON lines instead of concise text.")
    p_logs.set_defaults(func=_cmd_logs)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    sys.exit(main())
