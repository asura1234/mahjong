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


def run(cmd, *, check=True, **kwargs):
    return subprocess.run(cmd, cwd=ROOT, check=check, text=True, **kwargs)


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


# Keep literals atomic. Match chars only with a closing quote so lifetimes
# such as 'static and labels never consume the rest of the item.
RUST_TOKEN = re.compile(
    r'(?P<space>\s+)|(?P<comment>//[^\n]*|/\*)'
    r'|[bc]?r(?P<hashes>\#*)".*?"(?P=hashes)|[bc]?"(?:\\.|[^"\\])*"'
    r"|b?'(?:\\(?:x[\da-fA-F]{2}|u\{[\da-fA-F_]+\}|.)|[^'\\\n])'"
    r'|(?:r#)?\w+|::|=>|->|.', re.DOTALL,
)
BLOCK_MARK = re.compile(r'/\*|\*/')


def rust_tokens(source):
    """Return token text, physical line numbers and matched delimiter indices."""
    tokens, lines, stack, pairs = [], [], [], {}
    pos, line = 0, 1
    while pos < len(source):
        match = RUST_TOKEN.match(source, pos)
        token = match[0]
        end = match.end()
        if token == "/*":
            depth = 1
            for mark in BLOCK_MARK.finditer(source, end):
                depth += 1 if mark[0] == "/*" else -1
                if not depth:
                    end = mark.end()
                    break
            else:
                raise ValueError(f"Unclosed block comment on line {line}")
        if match["comment"]:
            if source.startswith(("//!", "/*!"), pos):
                token = "//!"
            elif re.match(r"///(?!/)|/\*\*(?![*/])", source[pos:pos + 4]):
                token = "///"
            else:
                token = ""
        if token and not match["space"]:
            if token in ("(", "[", "{"):
                stack.append(len(tokens))
            elif token in (")", "]", "}"):
                pairs[stack.pop()] = len(tokens)
            tokens.append(token)
            lines.append(line)
        line += source.count("\n", pos, end)
        pos = end
    return tokens, lines, pairs


def cfg_requires_test(pred):
    """A conjunction needs one test-only term, a disjunction needs all."""
    if pred == ["test"]:
        return True
    if pred[:2] not in (["all", "("], ["any", "("]):
        return False
    args = []
    start, depth = 2, 0
    for i in range(start, len(pred)):
        if depth == 0 and pred[i] in (",", ")"):
            if i > start:
                args.append(cfg_requires_test(pred[start:i]))
            start = i + 1
        depth += (pred[i] == "(") - (pred[i] == ")")
    return any(args) if pred[0] == "all" else all(args)


def test_attribute(attr):
    if attr[:2] == ["cfg", "("]:
        return cfg_requires_test(attr[2:-2] if attr[-2] == "," else attr[2:-1])
    return "".join(attr) in ("test", "core::prelude::v1::test", "std::prelude::v1::test")


def item_end(tokens, pairs, i, limit, *, type_fields=False, in_match=False):
    """Stop at one attributed declaration, statement, field or match arm."""
    if i < limit and tokens[i] == "pub":
        i += 1
        if i < limit and tokens[i] == "(":
            i = pairs[i] + 1
    if i + 2 < limit and tokens[i] == "'" and tokens[i + 2] == ":":
        i += 3  # labeled block or loop
    if i + 1 < limit and tokens[i] == "const" and tokens[i + 1] in ("fn", "unsafe", "extern"):
        i += 1
    while i < limit and tokens[i] in ("async", "unsafe", "move", "extern"):
        i += 1
        if i < limit and tokens[i].startswith('"'):
            i += 1  # extern "ABI" fn
    if i >= limit:
        return limit - 1

    head = tokens[i]
    declaration = head in ("fn", "struct", "enum", "trait", "impl", "type", "union")
    # These bindings end at a semicolon even with a block or closure initializer.
    const_block = head == "const" and i + 1 < limit and tokens[i + 1] == "{"
    binding = head in ("let", "static", "const") and not const_block
    block = const_block or head in ("if", "while", "for", "match", "loop", "{")
    parameters = head == "|"
    if parameters:
        i += 1
    where_clause = False
    angles = 0
    while i < limit:
        token = tokens[i]
        if in_match and token == "=>" and not angles:
            return item_end(tokens, pairs, i + 1, limit)
        if token == "|":
            parameters = False
        if declaration and token == "where":
            where_clause = True
        if token == ";" or (token == "," and not (binding or parameters or angles or where_clause)):
            return i
        # Expressions use ::<...> for generic arguments. A bare < is a comparison.
        if token == "<" and (declaration or type_fields or angles or tokens[i - 1] == "::"):
            angles += 1
        if token == ">" and angles:
            angles -= 1
        if i in pairs:
            opening = i
            i = pairs[i]
            if token == "{" and not (binding or angles):
                following = tokens[i + 1] if i + 1 < limit else None
                # Only a match pattern can have a guard. A braced macro can
                # end a statement without a semicolon before the next if.
                guard = (following == "if" and not (block or declaration)
                         and tokens[opening - 1] != "!")
                if (following in ("=", ".") or (head == "if" and following == "else")
                        or (in_match and (following == "=>" or guard))):
                    i += 1
                    continue
                return i + 1 if following in (";", ",") else i
        i += 1
    return limit - 1


def module_directory(path, *, is_root=False):
    if is_root or path.name == "mod.rs":
        return path.parent
    return path.with_suffix("")


def attributes(tokens, pairs, i, limit):
    """Read consecutive inner and outer attributes, including Rust doc comments."""
    first = i
    inner_test = outer_test = False
    override = None
    while i < limit:
        if tokens[i] in ("///", "//!"):
            if tokens[i] == "//!":
                first = i + 1
            i += 1
            continue
        inner = tokens[i:i + 3] == ["#", "!", "["]
        if not inner and tokens[i:i + 2] != ["#", "["]:
            break
        bracket = i + 2 if inner else i + 1
        attr = tokens[bracket + 1:pairs[bracket]]
        i = pairs[bracket] + 1
        if inner:
            inner_test |= test_attribute(attr)
            first = i
        elif test_attribute(attr):
            outer_test = True
        elif attr[:2] == ["path", "="]:
            literal = attr[2]
            override = (literal.split('"', 1)[1].rsplit('"', 1)[0]
                        if literal.startswith("r") else json.loads(literal))
    return first, i, inner_test, outer_test, override


def scan_rust(path, module_dir):
    """Collect test-only spans and external module edges, including in inline modules."""
    source = path.read_text()
    tokens, lines, pairs = rust_tokens(source)
    excluded, modules = set(), []

    def has_arms(start, limit):
        # The scrutinee can itself contain blocks, including nested matches.
        i = start
        while i < limit:
            if tokens[i] == "=>":
                return True
            i = pairs.get(i, i) + 1
        return False

    def visit(start, limit, directory, inherited=False, type_fields=False, in_match=False):
        i = start
        end = start - 1
        declaration = None
        pending_matches = 0
        while i < limit:
            first, i, inner, outer, override = attributes(tokens, pairs, i, limit)
            if inner:
                inherited = True
                lo = lines[start - 1] if start else 1
                hi = lines[limit] if limit < len(lines) else source.count("\n") + 1
                excluded.update(range(lo, hi + 1))
            if i >= limit:
                break
            if outer and not inherited:
                end = item_end(tokens, pairs, i, limit, type_fields=type_fields, in_match=in_match)
                excluded.update(range(lines[first], lines[end] + 1))
            test_only = inherited or i <= end
            if tokens[i] == "pub" and i + 1 < limit:
                i += 1
                if tokens[i] == "(":
                    i = pairs[i] + 1
            if tokens[i] in ("struct", "enum", "union", "fn"):
                declaration = tokens[i]
            elif tokens[i] == "match":
                pending_matches += 1
            elif tokens[i] == ";":
                declaration = None
                pending_matches = 0
            elif i + 2 < limit and tokens[i] == "mod" and tokens[i + 2] in (";", "{"):
                name = tokens[i + 1].removeprefix("r#")
                i += 2
                base = directory if start else path.parent
                if tokens[i] == "{":
                    child = base / override if override else directory / name
                    visit(i + 1, pairs[i], child, test_only)
                    i = pairs[i]
                else:
                    child = directory / (name + ".rs")
                    if override:
                        child = base / override
                    elif not child.is_file():
                        child = directory / name / "mod.rs"
                    child = Path(os.path.normpath(child))
                    modules.append((child, child.parent if override else directory / name, test_only))
            elif i in pairs:
                # A declaration contains field types, a struct literal contains expressions.
                fields = type_fields or declaration in ("struct", "enum", "union") or (
                    declaration == "fn" and tokens[i] == "(")
                arms = (pending_matches > 0 and tokens[i] == "{" and tokens[i - 1] != "!"
                        and has_arms(i + 1, pairs[i]))
                if arms:
                    pending_matches -= 1
                visit(i + 1, pairs[i], directory, test_only, fields, in_match=arms)
                if tokens[i] == "{":
                    declaration = None
                i = pairs[i]
            i += 1

        return inherited

    inner_test = visit(0, len(tokens), module_dir)
    return excluded, modules, inner_test


def inline_test_lines(path):
    return scan_rust(path, module_directory(path))[0]


def target_roots(crate):
    """Resolve Cargo target paths, including name-only explicit binaries."""
    manifest = crate / "Cargo.toml"
    config = tomllib.loads(manifest.read_text()) if manifest.is_file() else {}
    package = config.get("package", {})
    src = crate / "src"
    roots = set()
    if "lib" in config or package.get("autolib", True):
        roots.add(crate / config.get("lib", {}).get("path", "src/lib.rs"))

    # Explicit entries can use conventional paths even with autobins disabled.
    defaults = {path.stem: path for path in (src / "bin").glob("*.rs")}
    defaults.update({path.parent.name: path for path in (src / "bin").glob("*/main.rs")})
    if (src / "main.rs").is_file():
        defaults[package.get("name")] = src / "main.rs"
    for binary in config.get("bin", []):
        default = defaults.pop(binary["name"], None)
        if "path" in binary:
            roots.add(crate / binary["path"])
        elif default:
            roots.add(default)
    if package.get("autobins", True):
        roots.update(defaults.values())
    return {Path(os.path.normpath(path)) for path in roots if path.is_file()}


def coverage_sources(root, policy):
    """Apply checkout-relative policy and propagate test scope through mod declarations."""
    crates = {crate for crate in (root / "crates").glob("*")
              if crate.is_dir() and crate.name != "mahjong-verify"}
    roots = {path for crate in crates for path in target_roots(crate) if crate in path.parents}
    available = set(production_sources(root)) | roots
    scans = {}

    def discover(path, directory=None):
        if path in scans:
            return
        if directory is None or path in roots:
            directory = module_directory(path, is_root=path in roots)
        scans[path] = scan_rust(path, directory)
        for child, child_dir, _ in scans[path][1]:
            if child in available or (not crates.isdisjoint(child.parents) and child.is_file()):
                discover(child, child_dir)

    # Start with crate roots so #[path] overrides determine the directory
    # for child modules. Also cover standalone sources without a known root.
    for path in sorted(roots) + sorted(available - roots):
        discover(path)

    def reachable(starts, blocked, *, production):
        seen = set()
        pending = list(starts)
        while pending:
            path = pending.pop()
            if path in seen or path in blocked or path not in scans:
                continue
            seen.add(path)
            pending.extend(child for child, _, test in scans[path][1] if not (production and test))
        return seen

    # A test import cannot override a production owner, even several edges down.
    inner_test = {path for path, (_, _, inner) in scans.items() if inner}
    prod_reachable = reachable(roots, inner_test, production=True)
    test_targets = {child for _, modules, _ in scans.values() for child, _, test in modules if test}
    test_only = reachable(inner_test | test_targets, prod_reachable, production=False)
    exclude = re.compile(policy["exclude_filename_regex"])
    return {path: lines for path, (lines, _, _) in scans.items()
            if path not in test_only and not exclude.search(f"/{path.relative_to(root).as_posix()}")}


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


def production_summary(root, export, hits, policy, sources=None):
    # LLVM's summary counts overlapping functions separately and includes test code.
    # Use its file list, then recompute unique line totals after removing test items.
    if sources is None:
        sources = coverage_sources(root, policy)
    files = {}
    crates = {}
    for entry in export["data"][0]["files"]:
        path = Path(entry["filename"])
        if path not in sources:
            continue
        if path not in hits or (not hits[path] and entry["summary"]["lines"]["count"]):
            raise ValueError(f"Missing LCOV records for {path}")
        relative = path.relative_to(root)
        excluded = sources[path]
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


def check_batch_results(output):
    results = re.findall(r"^test (\S+) \.\.\. (.+)$", output, re.MULTILINE)
    expected = [(name, "ok") for name in TIMED_BATCH_TESTS]
    if sorted(results) != sorted(expected):
        raise ValueError(f"Expected each mandatory release test to pass exactly once: "
                         f"{TIMED_BATCH_TESTS}, got {results}")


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
    release = run(["cargo", "test", "--locked", "--release", "-p", "mahjong-runner", "-p",
                   "mahjong-verify", "--lib", "--test", "dod_1000_games", "--", "--exact",
                   *TIMED_BATCH_TESTS], stdout=subprocess.PIPE, check=False)
    print(release.stdout, end="", flush=True)
    check_batch_results(release.stdout)
    release.check_returncode()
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
    sources = coverage_sources(ROOT, policy)
    options = [*(f"--object={binary}" for binary in binaries), f"--instr-profile={merged}",
               "--sources", *sources]
    with (COVERAGE / "llvm-report.txt").open("w") as report:
        run([cov, "report", *options], stdout=report)
    export = run([cov, "export", "--summary-only", *options], stdout=subprocess.PIPE).stdout
    (COVERAGE / "llvm-summary.json").write_text(export)
    lcov = run([cov, "export", "--format=lcov", "--skip-functions", *options],
               stdout=subprocess.PIPE).stdout
    summary = production_summary(ROOT, json.loads(export), line_hits(lcov), policy, sources)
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
