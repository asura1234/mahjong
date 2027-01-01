"""Build the headless engine without starting it."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
UI_TARGETS = ("web", "macos", "windows", "android", "ios")


def main(argv=None):
    parser = argparse.ArgumentParser(
        prog="./run build", description=__doc__, allow_abbrev=False,
        epilog="Examples: ./run build  |  ./run build engine --debug",
    )
    parser.add_argument("target", nargs="?", choices=("engine", *UI_TARGETS),
                        help="Only engine (the default) is currently buildable.")
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument("--debug", action="store_true", help="Use the debug profile.")
    profile.add_argument("--release", action="store_true", help="Use release mode (default).")
    args = parser.parse_args(argv)
    if args.target in UI_TARGETS:
        parser.error(f"{args.target} is not scaffolded yet. Only engine is currently buildable.")

    target = ROOT / "target"
    cmd = ["cargo", "build", "--locked"]
    if not args.debug:
        cmd.append("--release")
    cmd.append("--workspace")
    result = subprocess.run(cmd, cwd=ROOT, env=dict(os.environ, CARGO_TARGET_DIR=str(target)))
    if result.returncode:
        return result.returncode
    binary = "mahjong-bench.exe" if os.name == "nt" else "mahjong-bench"
    print(target / ("debug" if args.debug else "release") / binary)
    if args.target is None:
        print(f"UI targets ({', '.join(UI_TARGETS)}) are not scaffolded yet.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except OSError as exc:
        sys.exit(f"Build failed: {exc}")
