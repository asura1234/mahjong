"""Run the repository's lint, unit test and coverage gates."""

import argparse
import json
import os
from pathlib import Path
import py_compile
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
POLICY = ROOT / ".mahjong"
COVERAGE = ROOT / "temp/coverage"
SUITES = (
    "tools/tests",
    "skills/pr/scripts/tests",
    "skills/worktree-new/scripts/tests",
    "skills/worktree-close/scripts/tests",
)
# Parallel tree searches contend on LLVM counters enough to trip the five-second
# worker watchdog even with one libtest thread. Keep these exact tests mandatory.
TIMED_BATCH_TESTS = (
    "batch::tests::parallel_batch_matches_sequential_identically",
    "tests::ten_game_smoke_all_matchups_with_per_step_conservation",
    "seeded_sichuan_matchups_conserve_tiles_and_beans_after_every_action",
)


def banner(step):
    print(f"\n==> {step}", flush=True)


def run(cmd, **kwargs):
    return subprocess.run(cmd, cwd=ROOT, check=True, text=True, **kwargs)


def lint_policy():
    return tomllib.loads((POLICY / "lint-policy.toml").read_text())


def coverage_policy():
    return json.loads((POLICY / "coverage-policy.json").read_text())


def build_clippy_all_targets_cmd(policy):
    cmd = ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"]
    for lint in policy["all_targets_test_allow"]:
        cmd.extend(["-A", lint])
    return cmd


def production_sources(root):
    for path in sorted(root.glob("crates/*/src/**/*.rs")):
        if path.relative_to(root).parts[1] != "mahjong-verify":
            yield path


def check_file_lengths(root, policy):
    limits = policy["grandfathered_file_lines"]
    for path in production_sources(root):
        name = path.relative_to(root).as_posix()
        limit = limits.get(name, policy["max_file_lines"])
        with path.open("rb") as source:
            count = sum(1 for _ in source)
        if count > limit:
            raise ValueError(f"{name}: {count} lines exceeds limit of {limit}")


def lint():
    policy = lint_policy()
    banner("Rust formatting")
    run(["cargo", "fmt", "--all", "--", "--check"])
    banner("Clippy 1/2 · strict libraries and binaries")
    run(["cargo", "clippy", "--locked", "--workspace", "--lib", "--bins",
         "--", "-D", "warnings", "-D", "unfulfilled_lint_expectations"])
    banner("Clippy 2/2 · all targets with test allowances")
    run(build_clippy_all_targets_cmd(policy))
    banner("Production Rust file lengths")
    check_file_lengths(ROOT, policy)
    banner("Python syntax")
    for directory in ("tools", "skills"):
        for path in sorted((ROOT / directory).rglob("*.py")):
            if not {"__pycache__", "temp"}.intersection(path.relative_to(ROOT).parts):
                py_compile.compile(str(path), doraise=True)


def unit(args):
    if not args.python_only:
        banner("Rust workspace tests")
        cmd = ["cargo", "test", "--locked", "--workspace"]
        env = os.environ.copy()
        if args.release:
            cmd.append("--release")
        else:
            env.setdefault("CARGO_PROFILE_TEST_OPT_LEVEL", "2")
        run(cmd, env=env)
    if not args.rust_only:
        for suite in SUITES:
            banner(suite)
            run([sys.executable, "-m", "unittest", "discover", "-s", suite, "-p", "*_test.py"])


def llvm_tools():
    sysroot = Path(run(["rustc", "--print", "sysroot"], stdout=subprocess.PIPE).stdout.strip())
    version = run(["rustc", "-vV"], stdout=subprocess.PIPE).stdout
    host = re.search(r"^host: (\S+)", version, re.MULTILINE)
    if not host:
        raise ValueError("Missing host in rustc -vV output")
    directory = sysroot / "lib/rustlib" / host[1] / "bin"
    tools = []
    for name in ("llvm-profdata", "llvm-cov"):
        path = directory / (name + (".exe" if os.name == "nt" else ""))
        if not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError(f"Missing {path}. Run: rustup component add llvm-tools-preview")
        tools.append(path)
    return tools


def test_executables(output):
    binaries = set()
    for line in output.splitlines():
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            print(line)
            continue
        if (isinstance(msg, dict) and msg.get("reason") == "compiler-artifact"
                and msg["profile"]["test"] and msg["executable"]):
            binaries.add(msg["executable"])
    if not binaries:
        raise ValueError("Cargo reported no test executables")
    return sorted(binaries)


def inline_test_lines(path):
    """Match rustfmt's aligned closing brace for test modules and individual helpers."""
    lines = path.read_text().splitlines()
    excluded = set()
    for start, line in enumerate(lines):
        attr = line.split("//", 1)[0].strip()
        if start + 1 in excluded or attr not in ("#[cfg(test)]", "#[test]"):
            continue
        indent = line[:len(line) - len(line.lstrip())]
        for end in range(start + 1, len(lines)):
            item = lines[end].split("//", 1)[0].rstrip()
            if not item or not item.startswith(indent) or item[len(indent)].isspace():
                continue
            if item.endswith(("}", ";")):
                excluded.update(range(start + 1, end + 2))
                break
        else:
            raise ValueError(f"Cannot identify end of test item at {path}:{start + 1}")
    return excluded


def line_hits(lcov):
    """LCOV DA records give one execution count per physical source line."""
    files = {}
    for record in lcov.splitlines():
        if record.startswith("SF:"):
            hits = files[Path(record[3:])] = {}
        elif record.startswith("DA:"):
            number, count, *_ = record[3:].split(",")
            hits[int(number)] = int(count) > 0
    return files


def totals(covered, count):
    return {"covered": covered, "count": count, "percent": 100 * covered / count if count else 0}


def production_summary(root, export, hits, policy):
    # LLVM's summary counts overlapping functions separately and includes test code.
    # Use its file list, then recompute unique line totals after removing test items.
    sources = set(production_sources(root))
    files = {}
    crates = {}
    for entry in export["data"][0]["files"]:
        path = Path(entry["filename"])
        if path not in sources or re.search(policy["exclude_filename_regex"], path.as_posix()):
            continue
        if path not in hits or (not hits[path] and entry["summary"]["lines"]["count"]):
            raise ValueError(f"Missing LCOV records for {path}")
        relative = path.relative_to(root)
        excluded = inline_test_lines(path)
        lines = [hit for line, hit in hits[path].items() if line not in excluded]
        covered = sum(lines)
        files[relative.as_posix()] = totals(covered, len(lines))
        crate = relative.parts[1]
        row = crates.get(crate, totals(0, 0))
        crates[crate] = totals(row["covered"] + covered, row["count"] + len(lines))
    aggregate = totals(sum(row["covered"] for row in crates.values()),
                       sum(row["count"] for row in crates.values()))
    if not aggregate["count"]:
        raise ValueError("LLVM reported no production Rust lines")
    return {"files": files, "crates": crates, "total": aggregate}


def check_threshold(summary, policy):
    total = summary["total"]
    floor = policy["rust_line_percent"]
    if total["covered"] * 100 < floor * total["count"]:
        raise ValueError(f"Production Rust line coverage is below the {floor}% floor")


def coverage():
    policy = coverage_policy()
    profdata, cov = llvm_tools()
    raw = COVERAGE / "profraw"
    raw.mkdir(parents=True, exist_ok=True)
    for pattern in ("*.profraw", "*.profdata"):
        for path in COVERAGE.rglob(pattern):
            path.unlink()
    summary_path = COVERAGE / "summary.json"
    summary_path.unlink(missing_ok=True)
    banner("Watchdog-sensitive parallel batches · release tests without LLVM counters")
    run(["cargo", "test", "--locked", "--release", "-p", "mahjong-runner", "-p",
         "mahjong-verify", "--lib", "--test", "dod_1000_games", "--", "--exact",
         *TIMED_BATCH_TESTS])
    banner("Instrumented Rust workspace tests")
    env = dict(os.environ, RUSTFLAGS="-C instrument-coverage", CARGO_PROFILE_TEST_OPT_LEVEL="2",
               CARGO_TARGET_DIR=str(COVERAGE / "target"),
               LLVM_PROFILE_FILE=str(raw / "mahjong-%p-%m.profraw"))
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    skip = [arg for name in TIMED_BATCH_TESTS for arg in ("--skip", name)]
    result = run(["cargo", "test", "--locked", "--workspace", "--no-fail-fast",
                  "--message-format=json-render-diagnostics", "--", "--exact", *skip],
                 env=env, stdout=subprocess.PIPE)
    binaries = test_executables(result.stdout)
    profiles = sorted(raw.glob("*.profraw"))
    if not profiles:
        raise ValueError(f"No LLVM profiles under {raw}")
    banner(f"Merging {len(profiles)} profiles and analyzing {len(binaries)} test executables")
    merged = COVERAGE / "merged.profdata"
    run([profdata, "merge", "-sparse", *profiles, "-o", merged])
    options = [*(f"--object={binary}" for binary in binaries), f"--instr-profile={merged}",
               "--ignore-filename-regex=" + policy["exclude_filename_regex"],
               "--sources", *production_sources(ROOT)]
    with (COVERAGE / "llvm-report.txt").open("w") as report:
        run([cov, "report", *options], stdout=report)
    export = run([cov, "export", "--summary-only", *options], stdout=subprocess.PIPE).stdout
    (COVERAGE / "llvm-summary.json").write_text(export)
    lcov = run([cov, "export", "--format=lcov", "--skip-functions", *options],
               stdout=subprocess.PIPE).stdout
    summary = production_summary(ROOT, json.loads(export), line_hits(lcov), policy)
    summary_path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    banner("Rust production line coverage")
    print(f"{'Crate':25} {'Covered':>8} {'Lines':>8} {'Coverage':>9}")
    for name, row in [*sorted(summary["crates"].items()), ("Total", summary["total"])]:
        print(f"{name:25} {row['covered']:8} {row['count']:8} {row['percent']:8.2f}%")
    print(summary_path)
    check_threshold(summary, policy)


def main():
    parser = argparse.ArgumentParser(
        prog="./test", description=__doc__,
        epilog="Examples: ./test lint  |  ./test unit --release  |  ./test coverage",
    )
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("lint", help="Check formatting, Clippy, file lengths and Python syntax.",
                        epilog="Example: ./test lint")
    tests = commands.add_parser("unit", help="Run workspace and Python tests.",
                                epilog="Examples: ./test unit  |  ./test unit --rust-only --release")
    selection = tests.add_mutually_exclusive_group()
    selection.add_argument("--rust-only", action="store_true", help="Skip Python.")
    selection.add_argument("--python-only", action="store_true", help="Skip Rust.")
    tests.add_argument("--release", action="store_true", help="Run Rust tests in release mode.")
    commands.add_parser("coverage", help="Measure production Rust line coverage with rustc's LLVM.",
                        epilog="Example: ./test coverage")
    args = parser.parse_args()
    if args.command == "lint":
        lint()
    elif args.command == "unit":
        unit(args)
    else:
        coverage()


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as exc:
        if exc.stdout:
            print(exc.stdout, file=sys.stderr)
        sys.exit(exc.returncode)
    except (OSError, ValueError, py_compile.PyCompileError) as exc:
        sys.exit(f"error: {exc}")
