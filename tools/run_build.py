"""Build the headless engine without starting it."""

import argparse
import json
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

    cmd = ["cargo", "build", "--locked"]
    if not args.debug:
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
        if (message.get("reason") == "compiler-artifact" and target.get("name") == "mahjong-bench"
                and "bin" in target["kind"] and message.get("executable")):
            print(message["executable"])
            break
    else:
        print("Build failed: Cargo reported no mahjong-bench executable", file=sys.stderr)
        return 1
    if args.target is None:
        print(f"UI targets ({', '.join(UI_TARGETS)}) are not scaffolded yet.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except OSError as exc:
        sys.exit(f"Build failed: {exc}")
