"""Standalone QA/gesture/logs/report CLI dispatcher (plugs cleanly into tools/test_cli.py)."""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
from typing import Callable

ROOT = Path(__file__).resolve().parents[1]
QA_CLI_BUNDLE = ROOT / "packages" / "qa-harness" / "dist" / "cli.mjs"

QA_SUBCOMMANDS = (
    "load",
    "inspect",
    "audit-text",
    "tap",
    "swap",
    "move",
    "split",
    "merge",
    "discard",
    "swipe-discard",
    "drag-cancel",
    "drag-interrupt",
    "press-over-overlay",
    "draw-gesture",
    "skip-animation",
    "action",
    "navigate",
    "setup",
    "undo",
    "setting",
    "locale",
    "viewport",
    "view-mode",
    "clock",
    "network",
    "screenshot",
    "logs",
    "report",
    "regression",
)


def normalize_session_argv(argv: list[str]) -> list[str]:
    """Allow --session <id> (or --session=<id>) before OR after a QA subcommand."""
    session_tokens: list[str] = []
    rest: list[str] = []
    i = 0
    seen_subcommand = False
    while i < len(argv):
        tok = argv[i]
        if not seen_subcommand:
            if tok == "--session" and i + 1 < len(argv):
                session_tokens.extend(["--session", argv[i + 1]])
                i += 2
                continue
            if tok.startswith("--session="):
                session_tokens.append(tok)
                i += 1
                continue
            if not tok.startswith("-"):
                seen_subcommand = True
        rest.append(tok)
        i += 1
    if session_tokens and rest and rest[0] in QA_SUBCOMMANDS:
        return [rest[0], *session_tokens, *rest[1:]]
    return argv


def normalize_target(raw: str) -> str:
    lowered = raw.strip().lower()
    if lowered == "web":
        return "web"
    if lowered in ("electron", "macos"):
        return "electron"
    raise ValueError(f"Unsupported target: {raw} (expected web, electron, or macos)")


def resolve_caller_path(raw: str) -> str:
    path = Path(raw)
    if path.is_absolute():
        return raw
    return str((Path.cwd() / path).resolve())


def _add_session_flags(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--session", help="Target session ID (required when >1 session is active).")
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON output.")


def register_logs_subparser(
    subparsers: argparse._SubParsersAction,
    func: Callable[[argparse.Namespace], int],
) -> argparse.ArgumentParser:
    p = subparsers.add_parser("logs", help="Query/filter universal session NDJSON logs.")
    p.add_argument("session_id", nargs="?", help="Optional session ID (defaults to sole active session).")
    p.add_argument("--level", choices=("debug", "info", "warn", "error"), help="Exact log level.")
    p.add_argument("--min-level", choices=("debug", "info", "warn", "error"), help="Minimum log level.")
    p.add_argument(
        "--source",
        help="Comma-separated sources (renderer,worker,main,preload,utility,engine,browser-console,pageerror,cli).",
    )
    p.add_argument("--category", help="Exact category match.")
    p.add_argument("--grep", help="Substring or regex filter on category/message/data.")
    p.add_argument("--since", help="Seq number, duration (30s/5m/1h), or ISO timestamp.")
    p.add_argument("--tail", type=int, help="Keep only the last N matching entries.")
    p.add_argument("--limit", type=int, help="Cap returned entries to N.")
    p.add_argument("--follow", action="store_true", help="Stream new matching entries until interrupted.")
    _add_session_flags(p)
    p.set_defaults(qa_command="logs", func=func)
    return p


def build_logs_qa_argv(args: argparse.Namespace) -> list[str]:
    out = ["logs"]
    if getattr(args, "session", None):
        out.append(f"--session={args.session}")
    if getattr(args, "json", False):
        out.append("--json")
    if getattr(args, "session_id", None):
        out.append(args.session_id)
    for flag, attr in (
        ("--level", "level"),
        ("--min-level", "min_level"),
        ("--source", "source"),
        ("--category", "category"),
        ("--grep", "grep"),
        ("--since", "since"),
    ):
        val = getattr(args, attr, None)
        if val is not None:
            out.append(f"{flag}={val}")
    if args.tail is not None:
        out.append(f"--tail={args.tail}")
    if args.limit is not None:
        out.append(f"--limit={args.limit}")
    if args.follow:
        out.append("--follow")
    return out


def build_qa_argv(args: argparse.Namespace) -> list[str]:
    cmd: str = args.qa_command
    if cmd == "logs":
        return build_logs_qa_argv(args)

    out = [cmd]
    if getattr(args, "session", None):
        out.append(f"--session={args.session}")
    if getattr(args, "json", False):
        out.append("--json")

    if cmd == "load":
        if args.fixture:
            out.append(args.fixture)
        if args.seed is not None:
            out.append(f"--seed={args.seed}")
        if args.preset:
            out.append(f"--preset={args.preset}")
        if args.position:
            out.append(f"--position={resolve_caller_path(args.position)}")
    elif cmd == "inspect":
        if args.include_text:
            out.append("--include-text")
    elif cmd == "tap":
        out.append(args.tile)
    elif cmd == "swap":
        out.extend([args.i, args.j])
    elif cmd == "move":
        out.extend([args.i, args.target])
    elif cmd == "split":
        out.append(args.gap_index)
    elif cmd == "discard":
        out.append(args.tile)
        if getattr(args, "gesture", None):
            out.append(f"--gesture={args.gesture}")
    elif cmd == "swipe-discard":
        out.append(args.tile)
    elif cmd == "drag-cancel":
        out.append(args.tile)
        if args.to:
            out.append(f"--to={args.to}")
    elif cmd == "drag-interrupt":
        out.extend([args.tile, f"--by={args.by}"])
    elif cmd == "press-over-overlay":
        out.extend([args.control, f"--release-on-tile={args.release_on_tile}"])
    elif cmd in ("draw-gesture", "skip-animation"):
        out.append(args.mode)
    elif cmd == "action":
        out.append(args.action_id)
    elif cmd == "navigate":
        out.append(args.route)
    elif cmd == "setup":
        if args.preset:
            out.append(f"--preset={args.preset}")
        if args.search is not None:
            out.append(f"--search={args.search}")
        if args.start:
            out.append("--start")
    elif cmd == "setting":
        out.extend([args.key, args.value, f"--panel={args.panel}"])
    elif cmd == "locale":
        out.append(args.code)
    elif cmd == "viewport":
        out.append(args.size)
        if args.dpr is not None:
            out.append(f"--dpr={args.dpr}")
    elif cmd == "view-mode":
        out.append(args.mode)
    elif cmd == "clock":
        out.extend([args.sub, str(args.ms)])
    elif cmd == "network":
        out.append(args.state)
    elif cmd == "screenshot":
        if args.out:
            out.append(f"--out={resolve_caller_path(args.out)}")
    elif cmd == "report":
        resolved_inputs = [resolve_caller_path(p) for p in args.inputs]
        out.extend(["--inputs", *resolved_inputs, f"--out={resolve_caller_path(args.out)}"])
    elif cmd == "regression":
        out.append(f"--target={normalize_target(args.target)}")
        if args.case:
            out.append(f"--case={args.case}")
        if args.out_dir:
            out.append(f"--out-dir={resolve_caller_path(args.out_dir)}")
    return out


def ensure_qa_bundle(*, root: Path | None = None, bundle: Path | None = None) -> int:
    target_root = ROOT if root is None else root
    target_bundle = QA_CLI_BUNDLE if bundle is None else bundle
    if target_bundle.is_file():
        return 0
    return subprocess.run(
        ["pnpm", "run", "build:qa-harness"],
        cwd=target_root,
        stdout=sys.stderr,
    ).returncode


def invoke_qa_cli(
    qa_argv: list[str],
    *,
    root: Path | None = None,
    bundle: Path | None = None,
) -> int:
    target_root = ROOT if root is None else root
    target_bundle = QA_CLI_BUNDLE if bundle is None else bundle
    rc = ensure_qa_bundle(root=target_root, bundle=target_bundle)
    if rc:
        return rc
    env = os.environ.copy()
    env["MAHJONG_REPO_ROOT"] = str(target_root)
    return subprocess.run(["node", str(target_bundle), *qa_argv], cwd=target_root, env=env).returncode


def dispatch_qa_args(args: argparse.Namespace) -> int:
    qa_argv = build_qa_argv(args)
    return invoke_qa_cli(qa_argv, root=ROOT, bundle=QA_CLI_BUNDLE)


def register_qa_subcommands(subparsers: argparse._SubParsersAction) -> None:
    p = subparsers.add_parser("load", help="Load a deterministic QA fixture or SavedPosition JSONL.")
    p.add_argument("fixture", nargs="?", help="Fixture ID (one of the 11 bot:qa fixtures).")
    p.add_argument("--seed", type=int, help="Optional deterministic seed override.")
    p.add_argument("--preset", help="Optional preset ID override (e.g. for multi-ruleset-smoke).")
    p.add_argument("--position", help="Path to a SavedPosition JSONL file.")
    _add_session_flags(p)
    p.set_defaults(qa_command="load", func=dispatch_qa_args)

    p = subparsers.add_parser("inspect", help="Inspect strictly player-visible state and Canvas hit targets.")
    p.add_argument("--include-text", action="store_true", help="Include visible DOM and Canvas text.")
    _add_session_flags(p)
    p.set_defaults(qa_command="inspect", func=dispatch_qa_args)

    p = subparsers.add_parser("audit-text", help="Scan visible rendered text for forbidden copy.")
    _add_session_flags(p)
    p.set_defaults(qa_command="audit-text", func=dispatch_qa_args)

    p = subparsers.add_parser("tap", help="Single-tap tile i or 'drawn' (exchange selection or raise).")
    p.add_argument("tile", help="1-based tile index or 'drawn'.")
    _add_session_flags(p)
    p.set_defaults(qa_command="tap", func=dispatch_qa_args)

    p = subparsers.add_parser("swap", help="Swap tiles i and j via real Canvas timed pointer drags.")
    p.add_argument("i", help="Source 1-based tile index or 'drawn'.")
    p.add_argument("j", help="Destination 1-based tile index or 'drawn'.")
    _add_session_flags(p)
    p.set_defaults(qa_command="swap", func=dispatch_qa_args)

    p = subparsers.add_parser("move", help="Drag tile i to explicit visual row:slot (0=lower, 1=upper).")
    p.add_argument("i", help="1-based tile index or 'drawn'.")
    p.add_argument("target", help="Target row:slot (e.g. 1:0 or 0:3).")
    _add_session_flags(p)
    p.set_defaults(qa_command="move", func=dispatch_qa_args)

    p = subparsers.add_parser("split", help="Split 1-row hand into 2 rows at gap_index.")
    p.add_argument("gap_index", nargs="?", default="", help="Optional 1-based split seam index.")
    _add_session_flags(p)
    p.set_defaults(qa_command="split", func=dispatch_qa_args)

    p = subparsers.add_parser("merge", help="Merge a 2-row hand back into 1 row.")
    _add_session_flags(p)
    p.set_defaults(qa_command="merge", func=dispatch_qa_args)

    p = subparsers.add_parser("discard", help="Discard tile i or 'drawn' via tap-raise+tap or upward swipe.")
    p.add_argument("tile", help="1-based tile index or 'drawn'.")
    p.add_argument("--gesture", choices=("tap", "swipe"), default="tap", help="Discard gesture (tap or swipe).")
    _add_session_flags(p)
    p.set_defaults(qa_command="discard", func=dispatch_qa_args)

    p = subparsers.add_parser("swipe-discard", help="Discard tile i or 'drawn' via upward Canvas swipe drag.")
    p.add_argument("tile", help="1-based tile index or 'drawn'.")
    _add_session_flags(p)
    p.set_defaults(qa_command="swipe-discard", func=dispatch_qa_args)

    p = subparsers.add_parser("drag-cancel", help="Start a real drag and cancel cleanly via Escape.")
    p.add_argument("tile", help="1-based tile index or 'drawn'.")
    p.add_argument("--to", default="above-hand", help="Destination (row:slot, above-hand, outside).")
    _add_session_flags(p)
    p.set_defaults(qa_command="drag-cancel", func=dispatch_qa_args)

    p = subparsers.add_parser("drag-interrupt", help="Interrupt an active drag via menu/settings/backdrop/blur/expiry/undo.")
    p.add_argument("tile", help="1-based tile index or 'drawn'.")
    p.add_argument("--by", required=True, choices=("menu", "settings", "backdrop", "blur", "expiry", "undo"))
    _add_session_flags(p)
    p.set_defaults(qa_command="drag-interrupt", func=dispatch_qa_args)

    p = subparsers.add_parser("press-over-overlay", help="Press on an overlay control and release over tile i.")
    p.add_argument("control", help="Overlay control data-testid.")
    p.add_argument("--release-on-tile", required=True, help="1-based tile index.")
    _add_session_flags(p)
    p.set_defaults(qa_command="press-over-overlay", func=dispatch_qa_args)

    p = subparsers.add_parser("draw-gesture", help="Exercise draw gesture (drag|backdrop|escape|cancel|multi-finger).")
    p.add_argument("mode", help="Gesture mode.")
    _add_session_flags(p)
    p.set_defaults(qa_command="draw-gesture", func=dispatch_qa_args)

    p = subparsers.add_parser("skip-animation", help="Skip active opening/win animation via click or escape.")
    p.add_argument("mode", choices=("click", "escape"), help="Skip trigger.")
    _add_session_flags(p)
    p.set_defaults(qa_command="skip-animation", func=dispatch_qa_args)

    p = subparsers.add_parser("action", help="Click a visible HUD action button (chi|pong|kong|win|pass|draw|...).")
    p.add_argument("action_id", help="Action identifier or button testid.")
    _add_session_flags(p)
    p.set_defaults(qa_command="action", func=dispatch_qa_args)

    p = subparsers.add_parser("navigate", help="Navigate via visible UI buttons (home|setup|replay|settings|rules).")
    p.add_argument("route", choices=("home", "setup", "replay", "settings", "rules"))
    _add_session_flags(p)
    p.set_defaults(qa_command="navigate", func=dispatch_qa_args)

    p = subparsers.add_parser("setup", help="Drive Match Setup screen (search/preset/start).")
    p.add_argument("--preset", help="Preset ID to select.")
    p.add_argument("--search", help="Search query string.")
    p.add_argument("--start", action="store_true", help="Click start match after configuring.")
    _add_session_flags(p)
    p.set_defaults(qa_command="setup", func=dispatch_qa_args)

    p = subparsers.add_parser("undo", help="Click the visible HUD 悔棋 button.")
    _add_session_flags(p)
    p.set_defaults(qa_command="undo", func=dispatch_qa_args)

    p = subparsers.add_parser("setting", help="Update a game or table setting via Settings modal.")
    p.add_argument("key", help="Setting key (discardTimerSeconds|responseTimerSeconds|promptsEnabled|tileFaceStyle|feltColor|tileBackColor|locale).")
    p.add_argument("value", help="New setting value.")
    p.add_argument("--panel", choices=("game", "table"), default="game")
    _add_session_flags(p)
    p.set_defaults(qa_command="setting", func=dispatch_qa_args)

    p = subparsers.add_parser("locale", help="Switch active UI locale (zh-CN|zh-TW|en|ja|ko).")
    p.add_argument("code", choices=("zh-CN", "zh-TW", "zh-Hans", "zh-Hant", "en", "ja", "ko"))
    _add_session_flags(p)
    p.set_defaults(qa_command="locale", func=dispatch_qa_args)

    p = subparsers.add_parser("viewport", help="Resize session viewport <WxH> [--dpr <scale>].")
    p.add_argument("size", help="Viewport dimensions <WxH>.")
    p.add_argument("--dpr", type=float, help="Optional DPR metadata.")
    _add_session_flags(p)
    p.set_defaults(qa_command="viewport", func=dispatch_qa_args)

    p = subparsers.add_parser("view-mode", help="Toggle between player seat view and developer god view.")
    p.add_argument("mode", choices=("seat", "god"))
    _add_session_flags(p)
    p.set_defaults(qa_command="view-mode", func=dispatch_qa_args)

    p = subparsers.add_parser("clock", help="Wait wall time or deterministically advance game clock.")
    p.add_argument("sub", choices=("wait", "advance"))
    p.add_argument("ms", type=int, help="Duration in milliseconds.")
    _add_session_flags(p)
    p.set_defaults(qa_command="clock", func=dispatch_qa_args)

    p = subparsers.add_parser("network", help="Toggle browser/Electron offline or online state.")
    p.add_argument("state", choices=("offline", "online"))
    _add_session_flags(p)
    p.set_defaults(qa_command="network", func=dispatch_qa_args)

    p = subparsers.add_parser("screenshot", help="Capture PNG screenshot with recent warn/error log pointers.")
    p.add_argument("--out", help="Output PNG path (default: temp/qa/shot-<ts>.png).")
    _add_session_flags(p)
    p.set_defaults(qa_command="screenshot", func=dispatch_qa_args)

    register_logs_subparser(subparsers, dispatch_qa_args)

    p = subparsers.add_parser("report", help="Merge shard JSON files into a self-contained offline HTML report.")
    p.add_argument("--inputs", nargs="+", required=True, help="One or more shard JSON paths.")
    p.add_argument("--out", required=True, help="Output HTML report path.")
    p.add_argument("--json", action="store_true", help="Emit JSON summary.")
    p.set_defaults(qa_command="report", func=dispatch_qa_args)

    p = subparsers.add_parser("regression", help="Run scripted Playwright E2E checks on web or electron/macos.")
    p.add_argument("--target", required=True, choices=("web", "electron", "macos"))
    p.add_argument("--case", help="Optional single fixture case ID.")
    p.add_argument("--out-dir", help="Optional report output directory.")
    p.add_argument("--json", action="store_true", help="Emit JSON summary.")
    p.set_defaults(qa_command="regression", func=dispatch_qa_args)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="tools/qa_cli.py",
        description="Black-box Playwright QA driver, gesture CLI, log viewer, and report builder.",
    )
    sub = parser.add_subparsers(dest="subcommand", required=True)
    register_qa_subcommands(sub)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    raw = list(sys.argv[1:] if argv is None else argv)
    args = parser.parse_args(normalize_session_argv(raw))
    return int(args.func(args))


if __name__ == "__main__":
    sys.exit(main())
