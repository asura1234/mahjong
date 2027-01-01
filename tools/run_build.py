"""Build engine, WASM bindings, Web app, Electron app, or all targets."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
BUILDABLE_TARGETS = ("engine", "wasm", "web", "electron", "all")
UNSCAFFOLDED_TARGETS = ("windows", "android", "ios")


def _build_engine(debug: bool) -> int:
    cmd = ["cargo", "build", "--locked"]
    if not debug:
        cmd.append("--release")
    cmd.extend(["--workspace", "--message-format=json-render-diagnostics"])
    env = os.environ.copy()
    env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
    result = subprocess.run(cmd, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
    if result.returncode:
        return result.returncode
    for line in result.stdout.splitlines():
        message = json.loads(line)
        target = message.get("target", {})
        if (
            message.get("reason") == "compiler-artifact"
            and target.get("name") == "mahjong-bench"
            and "bin" in target["kind"]
            and message.get("executable")
        ):
            print(message["executable"])
            return 0
    print("Build failed: Cargo reported no mahjong-bench executable", file=sys.stderr)
    return 1


def _run_cmd(argv: list[str]) -> int:
    result = subprocess.run(argv, cwd=ROOT)
    return result.returncode


def _ensure_wasm(force: bool = False) -> int:
    web_wasm = ROOT / "packages" / "engine-bridge" / "wasm" / "web" / "mahjong_bindings_bg.wasm"
    node_wasm = ROOT / "packages" / "engine-bridge" / "wasm" / "nodejs" / "mahjong_bindings_bg.wasm"
    if not force and web_wasm.is_file() and node_wasm.is_file():
        return 0
    return _run_cmd(["node", str(ROOT / "scripts" / "build-wasm.mjs")])


def _build_web() -> int:
    rc = _ensure_wasm(force=False)
    if rc:
        return rc
    rc = _run_cmd(["pnpm", "run", "build:web"])
    if rc:
        return rc
    return _run_cmd(["pnpm", "run", "build:qa-harness"])


def _build_electron() -> int:
    rc = _ensure_wasm(force=False)
    if rc:
        return rc
    rc = _run_cmd(["pnpm", "run", "build:electron"])
    if rc:
        return rc
    return _run_cmd(["pnpm", "run", "build:qa-harness"])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="./run build",
        description=__doc__,
        allow_abbrev=False,
        epilog=(
            "Examples:\n"
            "  ./run build                 # build headless Rust engine (release)\n"
            "  ./run build engine --debug  # build Rust engine in debug profile\n"
            "  ./run build wasm            # compile web + nodejs WASM bundles\n"
            "  ./run build web             # build local Web app + qa-harness\n"
            "  ./run build electron        # build macOS Electron app + qa-harness\n"
            "  ./run build all             # build engine, wasm, web, and electron"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "target",
        nargs="?",
        choices=(*BUILDABLE_TARGETS, *UNSCAFFOLDED_TARGETS),
        help="Target to build (default: engine). macos is accepted via ./run start or electron.",
    )
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument("--debug", action="store_true", help="Use Cargo debug profile.")
    profile.add_argument("--release", action="store_true", help="Use Cargo release profile (default).")
    args = parser.parse_args(argv)

    if args.target in UNSCAFFOLDED_TARGETS:
        parser.error(
            f"{args.target} is not scaffolded yet. Buildable targets: {', '.join(BUILDABLE_TARGETS)}."
        )

    target = args.target or "engine"
    if target == "engine":
        return _build_engine(debug=args.debug)
    if target == "wasm":
        return _ensure_wasm(force=True)
    if target == "web":
        return _build_web()
    if target == "electron":
        return _build_electron()
    for step in (
        lambda: _build_engine(debug=args.debug),
        lambda: _ensure_wasm(force=True),
        _build_web,
        _build_electron,
    ):
        rc = step()
        if rc:
            return rc
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except OSError as exc:
        sys.exit(f"Build failed: {exc}")
