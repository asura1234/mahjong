"""Run the repository's lint, unit test, coverage gates, and black-box QA commands."""

import argparse
from fnmatch import fnmatch
import importlib.util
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
DEFAULT_BASE_REF = "origin/main"
SUITES = (
    "tools/tests",
    "skills/pr/scripts/tests",
    "skills/worktree-new/scripts/tests",
    "skills/worktree-close/scripts/tests",
)
TS_SOURCE_EXTENSIONS = (".ts", ".tsx", ".mts", ".cts")
TS_EXCLUDED_DIRS = frozenset({
    "node_modules",
    "dist",
    "out",
    "release",
    "temp",
    "tmp",
    "coverage",
    "__tests__",
    "tests",
    "fixtures",
})
TS_TEST_EXCLUDED_DIRS = frozenset({
    "node_modules",
    "dist",
    "out",
    "release",
    "temp",
    "tmp",
    "coverage",
})
TS_CHANGE_EXTENSIONS = (
    ".ts",
    ".tsx",
    ".mts",
    ".cts",
    ".js",
    ".mjs",
    ".cjs",
    ".css",
    ".html",
)
TS_CHANGE_FILENAMES = frozenset({
    "package.json",
    "pnpm-workspace.yaml",
    "pnpm-lock.yaml",
})
TS_CHANGE_GLOBS = (
    "tsconfig*.json",
    "eslint.config.*",
    "eslint.boundaries.*",
    "knip.*",
    "vitest*.ts",
    "vitest*.mts",
    "vitest*.mjs",
)
SHARED_POLICY_FILES = frozenset({
    ".mahjong/lint-policy.toml",
    ".mahjong/coverage-policy.json",
})
RUST_EXACT_NAMES = frozenset({
    "Cargo.toml",
    "Cargo.lock",
    "clippy.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
})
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


def is_ts_test_filename(name):
    return any(
        name.endswith(f".{kind}{ext}")
        for kind in ("test", "spec")
        for ext in TS_SOURCE_EXTENSIONS
    )


def ts_production_sources(root):
    for pattern in ("apps/*/src", "packages/*/src"):
        for src_dir in sorted(root.glob(pattern)):
            if not src_dir.is_dir():
                continue
            for path in sorted(src_dir.rglob("*")):
                if not path.is_file():
                    continue
                rel = path.relative_to(root)
                if TS_EXCLUDED_DIRS.intersection(rel.parts):
                    continue
                if path.name.endswith(".d.ts") or is_ts_test_filename(path.name):
                    continue
                if path.suffix in TS_SOURCE_EXTENSIONS:
                    yield path


def ts_test_files(root):
    tests = []
    for base in ("apps", "packages"):
        base_dir = root / base
        if not base_dir.is_dir():
            continue
        for path in sorted(base_dir.rglob("*")):
            if not path.is_file():
                continue
            rel = path.relative_to(root)
            if TS_TEST_EXCLUDED_DIRS.intersection(rel.parts):
                continue
            if is_ts_test_filename(path.name):
                tests.append(path)
    return tests


def check_ts_file_lengths(root, policy):
    limit = policy["ts_max_file_lines"]
    for path in ts_production_sources(root):
        name = path.relative_to(root).as_posix()
        with path.open("rb") as source:
            count = sum(1 for _ in source)
        if count > limit:
            raise ValueError(f"{name}: {count} lines exceeds limit of {limit}")


def ts_tsconfigs(root):
    configs = []
    root_tsconfig = root / "tsconfig.json"
    if root_tsconfig.is_file():
        configs.append(root_tsconfig)
    for pattern in ("packages/*/tsconfig.json", "apps/*/tsconfig.json"):
        for path in sorted(root.glob(pattern)):
            if path.is_file():
                configs.append(path)
    return configs


def normalize_relpath(raw_path):
    rel = raw_path.strip().replace("\\", "/")
    while rel.startswith("./"):
        rel = rel[2:]
    return rel


def is_rust_path(path):
    rel = normalize_relpath(path)
    if not rel:
        return False
    parts = Path(rel).parts
    if parts and parts[0] in ("crates", ".cargo"):
        return True
    name = Path(rel).name
    return rel.endswith(".rs") or name in RUST_EXACT_NAMES or rel in SHARED_POLICY_FILES


def is_ts_path(path):
    rel = normalize_relpath(path)
    if not rel:
        return False
    parts = Path(rel).parts
    name = Path(rel).name
    if parts and parts[0] in ("apps", "packages"):
        return True
    if rel in SHARED_POLICY_FILES:
        return True
    if name in TS_CHANGE_FILENAMES:
        return True
    if any(fnmatch(name, pattern) for pattern in TS_CHANGE_GLOBS):
        return True
    return any(rel.endswith(ext) for ext in TS_CHANGE_EXTENSIONS)


def is_python_path(path):
    rel = normalize_relpath(path)
    if not rel:
        return False
    parts = Path(rel).parts
    if rel.endswith(".py") or rel in ("test", "run"):
        return True
    return bool(parts) and parts[0] in ("tools", "skills", ".mahjong", "scripts")


def classify_changes(files):
    matched = {"rust": [], "ts": [], "python": []}
    for raw in sorted({normalize_relpath(item) for item in files if normalize_relpath(item)}):
        if is_rust_path(raw):
            matched["rust"].append(raw)
        if is_ts_path(raw):
            matched["ts"].append(raw)
        if is_python_path(raw):
            matched["python"].append(raw)
    return matched


def detect_changed_files(root=ROOT, base_ref=DEFAULT_BASE_REF):
    try:
        merge_base_proc = subprocess.run(
            ["git", "merge-base", base_ref, "HEAD"],
            cwd=root,
            check=False,
            text=True,
            capture_output=True,
        )
    except OSError:
        return None, f"git is unavailable; falling back to running all domains"
    if merge_base_proc.returncode != 0 or not merge_base_proc.stdout.strip():
        return None, f"base ref '{base_ref}' is unavailable; falling back to running all domains"
    merge_base = merge_base_proc.stdout.strip()
    commands = (
        ["git", "diff", "--name-only", "--no-renames", "-z", merge_base, "HEAD"],
        ["git", "diff", "--name-only", "--no-renames", "-z", "--cached"],
        ["git", "diff", "--name-only", "--no-renames", "-z"],
        ["git", "ls-files", "--others", "--exclude-standard", "-z"],
    )
    changed = set()
    for cmd in commands:
        proc = subprocess.run(cmd, cwd=root, check=False, text=True, capture_output=True)
        if proc.returncode != 0:
            return None, f"git diff inspection failed ({' '.join(cmd)}); falling back to running all domains"
        for entry in proc.stdout.split("\0"):
            rel = normalize_relpath(entry)
            if rel:
                changed.add(rel)
    return sorted(changed), f"changes vs {base_ref} (merge-base {merge_base[:12]})"


def select_domains(args, *, root=ROOT):
    run_all = getattr(args, "all", False)
    rust_only = getattr(args, "rust_only", False)
    ts_only = getattr(args, "ts_only", False)
    python_only = getattr(args, "python_only", False)
    base_ref = getattr(args, "base", DEFAULT_BASE_REF)

    if run_all:
        return (
            {"rust": True, "ts": True, "python": True},
            {d: "forced by --all" for d in ("rust", "ts", "python")},
            "explicit --all",
        )
    if rust_only:
        return (
            {"rust": True, "ts": False, "python": False},
            {"rust": "selected by --rust-only", "ts": "skipped by --rust-only", "python": "skipped by --rust-only"},
            "explicit --rust-only",
        )
    if ts_only:
        return (
            {"rust": False, "ts": True, "python": False},
            {"rust": "skipped by --ts-only", "ts": "selected by --ts-only", "python": "skipped by --ts-only"},
            "explicit --ts-only",
        )
    if python_only:
        return (
            {"rust": False, "ts": False, "python": True},
            {"rust": "skipped by --python-only", "ts": "skipped by --python-only", "python": "selected by --python-only"},
            "explicit --python-only",
        )

    files, note = detect_changed_files(root=root, base_ref=base_ref)
    if files is None:
        return (
            {"rust": True, "ts": True, "python": True},
            {d: note for d in ("rust", "ts", "python")},
            note,
        )
    matched = classify_changes(files)
    selected = {d: bool(matched[d]) for d in ("rust", "ts", "python")}
    reasons = {}
    for domain in ("rust", "ts", "python"):
        if matched[domain]:
            sample = ", ".join(matched[domain][:3])
            extra = f" (+{len(matched[domain]) - 3} more)" if len(matched[domain]) > 3 else ""
            reasons[domain] = f"{len(matched[domain])} matching file(s): {sample}{extra}"
        else:
            reasons[domain] = f"no {domain.upper() if domain == 'ts' else domain.capitalize()} inputs changed ({note})"
    return selected, reasons, note


def announce_selection(command_name, selected, reasons, note, *, domains=("rust", "ts", "python")):
    banner(f"Domain selection ({command_name} · {note})")
    labels = {"rust": "Rust", "ts": "TypeScript", "python": "Python"}
    for domain in domains:
        status = "RUN " if selected[domain] else "SKIP"
        print(f"  [{status}] {labels[domain]:10} — {reasons[domain]}", flush=True)


def lint_rust(policy):
    banner("Rust formatting")
    run(["cargo", "fmt", "--all", "--", "--check"])
    banner("Clippy 1/2 · strict libraries and binaries")
    run(["cargo", "clippy", "--locked", "--workspace", "--lib", "--bins",
         "--", "-D", "warnings", "-D", "unfulfilled_lint_expectations"])
    banner("Clippy 2/2 · all targets with test allowances")
    run(build_clippy_all_targets_cmd(policy))
    banner("Production Rust file lengths")
    check_file_lengths(ROOT, policy)


def lint_ts(policy):
    banner("TypeScript typecheck (tsc --noEmit)")
    configs = ts_tsconfigs(ROOT)
    if not configs:
        raise ValueError("Missing tsconfig.json at repository root")
    for config in configs:
        rel = config.relative_to(ROOT).as_posix()
        run(["pnpm", "exec", "tsc", "--noEmit", "-p", rel])
    banner("TypeScript lint (ESLint anti-slop & modular boundaries)")
    run(["pnpm", "exec", "eslint", ".", "--max-warnings", "0"])
    banner("TypeScript dead-code & orphan check (Knip)")
    run(["pnpm", "exec", "knip"])
    banner("Production TypeScript file lengths")
    check_ts_file_lengths(ROOT, policy)


def lint_python():
    banner("Python syntax")
    for directory in ("tools", "skills", "scripts"):
        root_dir = ROOT / directory
        if not root_dir.is_dir():
            continue
        for path in sorted(root_dir.rglob("*.py")):
            if not {"__pycache__", "temp"}.intersection(path.relative_to(ROOT).parts):
                py_compile.compile(str(path), doraise=True)


def lint(args=None):
    policy = lint_policy()
    if args is None:
        args = argparse.Namespace(all=True, rust_only=False, ts_only=False, python_only=False, base=DEFAULT_BASE_REF)
    selected, reasons, note = select_domains(args)
    announce_selection("lint", selected, reasons, note)
    if selected["rust"]:
        lint_rust(policy)
    if selected["ts"]:
        lint_ts(policy)
    if selected["python"]:
        lint_python()


def unit_rust(release=False):
    banner("Rust workspace tests")
    cmd = ["cargo", "test", "--locked", "--workspace"]
    env = os.environ.copy()
    if release:
        cmd.append("--release")
    else:
        env.setdefault("CARGO_PROFILE_TEST_OPT_LEVEL", "2")
    run(cmd, env=env)


def unit_ts():
    tests = ts_test_files(ROOT)
    if not tests:
        banner("TypeScript unit tests (Vitest)")
        print("Skipping Vitest unit tests: no TypeScript test files found under apps/ or packages/.", flush=True)
        return
    banner(f"TypeScript unit tests (Vitest · {len(tests)} file(s))")
    run(["pnpm", "exec", "vitest", "run", "--config", "vitest.coverage.config.ts"])


def unit_python():
    for suite in SUITES:
        banner(suite)
        run([sys.executable, "-m", "unittest", "discover", "-s", suite, "-p", "*_test.py"])


def unit(args):
    selected, reasons, note = select_domains(args)
    announce_selection("unit", selected, reasons, note)
    if selected["rust"]:
        unit_rust(release=getattr(args, "release", False))
    if selected["ts"]:
        unit_ts()
    if selected["python"]:
        unit_python()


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
            i = pairs[i]
            if token == "{" and not (binding or angles):
                following = tokens[i + 1] if i + 1 < limit else None
                # Follow else even inside a field initializer. Outside a match
                # pattern, an if after a braced macro starts a new statement.
                if (following in ("else", "=", ".")
                        or (in_match and following in ("=>", "if", "|"))):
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


def coverage_rust(policy):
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


def coverage_ts(policy):
    floor = policy["ts_per_file_percent"]
    sources = list(ts_production_sources(ROOT))
    if not sources:
        banner("TypeScript coverage (Vitest V8)")
        print(
            f"Skipping TypeScript coverage: no production TypeScript files found under apps/ or packages/ "
            f"(policy floor: {floor}% per file across lines/branches/functions/statements).",
            flush=True,
        )
        return
    banner(f"TypeScript per-file coverage (Vitest V8 · {floor}% floor · {len(sources)} source file(s))")
    run(["pnpm", "exec", "vitest", "run", "--config", "vitest.coverage.config.ts", "--coverage"])


def coverage(args=None):
    policy = coverage_policy()
    if args is None:
        coverage_rust(policy)
        return
    selected, reasons, note = select_domains(args)
    selected = {**selected, "python": False}
    reasons = {**reasons, "python": "no Python coverage gate is configured"}
    announce_selection("coverage", selected, reasons, note)
    if selected["rust"]:
        coverage_rust(policy)
    if selected["ts"]:
        coverage_ts(policy)


def add_domain_flags(subparser):
    selection = subparser.add_mutually_exclusive_group()
    selection.add_argument(
        "--all",
        action="store_true",
        help="Run all applicable domains regardless of changed files.",
    )
    selection.add_argument(
        "--rust-only",
        action="store_true",
        help="Run only Rust checks and skip TypeScript and Python.",
    )
    selection.add_argument(
        "--ts-only",
        action="store_true",
        help="Run only TypeScript checks and skip Rust and Python.",
    )
    selection.add_argument(
        "--python-only",
        action="store_true",
        help="Run only Python checks and skip Rust and TypeScript.",
    )
    subparser.add_argument(
        "--base",
        default=DEFAULT_BASE_REF,
        metavar="REF",
        help=f"Git base ref for change-aware file detection (default: {DEFAULT_BASE_REF}).",
    )


def _load_qa_cli():
    qa_path = Path(__file__).resolve().parent / "qa_cli.py"
    spec = importlib.util.spec_from_file_location("mahjong_qa_cli", qa_path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load QA CLI module at {qa_path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def build_parser():
    parser = argparse.ArgumentParser(
        prog="./test",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        description=(
            "Run the repository's change-aware lint, unit test, coverage gates, and black-box QA commands.\n\n"
            "Change-aware default mode (lint, unit, coverage):\n"
            "  Inspects committed changes since merge-base(<base>, HEAD) plus staged,\n"
            "  unstaged, and untracked non-ignored files, running only the affected\n"
            "  domains (Rust, TypeScript, Python) and printing why untouched domains\n"
            "  were skipped. Falls back to running all domains if --base is unavailable.\n\n"
            "Override flags (available on lint, unit, and coverage):\n"
            "  --all          Run every applicable domain regardless of changed files\n"
            "  --rust-only    Run only Rust checks\n"
            "  --ts-only      Run only TypeScript checks\n"
            "  --python-only  Run only Python checks\n"
            "  --base <ref>   Override the base git ref (default: origin/main)\n\n"
            "Black-box QA / gesture / log / report commands (target sessions started via ./run start;\n"
            "  --session <id> may appear either before or after the subcommand):\n"
            "  load, inspect, audit-text, tap, swap, move, split, merge, discard,\n"
            "  swipe-discard, drag-cancel, drag-interrupt, press-over-overlay, draw-gesture,\n"
            "  skip-animation, action, navigate, setup, undo, setting, locale,\n"
            "  viewport, view-mode, clock, network, screenshot, logs, report, regression"
        ),
        epilog=(
            "Examples:\n"
            "  ./test lint\n"
            "  ./test lint --all\n"
            "  ./test lint --ts-only\n"
            "  ./test unit --rust-only --release\n"
            "  ./test coverage --base origin/main\n"
            "  ./test load manual-sorting --session qa-web --json\n"
            "  ./test --session qa-web inspect --include-text --json\n"
            "  ./test tap 1 --session qa-web --json\n"
            "  ./test swipe-discard drawn --session qa-web --json\n"
            "  ./test logs qa-web --min-level warn --tail 50 --json\n"
            "  ./test regression --target web --json\n"
            "  ./test lint --help"
        ),
    )
    commands = parser.add_subparsers(dest="command", required=True)

    lint_parser = commands.add_parser(
        "lint",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        help="Run change-aware Rust, TypeScript anti-slop/boundaries/knip, and Python lint gates.",
        description=(
            "Run static analysis and policy gates for affected domains.\n\n"
            "Rust gates (triggered by crates/**, .rs, Cargo.toml, Cargo.lock, clippy.toml, rustfmt/toolchain/.cargo configs, policy files):\n"
            "  - cargo fmt --all -- --check\n"
            "  - cargo clippy strict libraries/binaries (-D warnings, unfulfilled_lint_expectations)\n"
            "  - cargo clippy all targets with test allowances from .mahjong/lint-policy.toml\n"
            "  - Production Rust file length cap (800 lines, grandfathered caps in lint-policy.toml)\n\n"
            "TypeScript gates (triggered by TS/JS/CSS/HTML, workspace configs, apps/**, packages/**, policy files):\n"
            "  - tsc --noEmit across root tsconfig.json and workspace tsconfigs\n"
            "  - eslint . --max-warnings 0 (strict/stylistic type-checked, sonarjs, unicorn,\n"
            "    eslint-comments, determinism/total-function rules, import-x/no-cycle, and\n"
            "    machine-enforced pairwise modular import boundaries)\n"
            "  - knip dead-code, unused export, and orphan-file detection\n"
            "  - Production TS/TSX file length cap (800 lines under apps/ and packages/, zero exceptions)\n\n"
            "Python gates (triggered by .py, tools/**, skills/**, scripts/**, .mahjong/**, test, run):\n"
            "  - py_compile syntax check across tools/, skills/, and scripts/"
        ),
        epilog=(
            "Examples:\n"
            "  ./test lint\n"
            "  ./test lint --all\n"
            "  ./test lint --ts-only\n"
            "  ./test lint --base HEAD~1"
        ),
    )
    add_domain_flags(lint_parser)

    unit_parser = commands.add_parser(
        "unit",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        help="Run change-aware Rust, TypeScript (Vitest), and Python unit test suites.",
        description=(
            "Run unit test suites for affected domains.\n\n"
            "Rust:   cargo test --locked --workspace (opt-level 2 by default, or --release)\n"
            "TS:     pnpm exec vitest run --config vitest.coverage.config.ts (skipped cleanly when no apps/ or packages/ tests exist)\n"
            "Python: unittest discovery across tools/tests and skill script test suites"
        ),
        epilog=(
            "Examples:\n"
            "  ./test unit\n"
            "  ./test unit --all\n"
            "  ./test unit --ts-only\n"
            "  ./test unit --rust-only --release\n"
            "  ./test unit --python-only"
        ),
    )
    add_domain_flags(unit_parser)
    unit_parser.add_argument(
        "--release",
        action="store_true",
        help="Run Rust tests in release mode.",
    )

    coverage_parser = commands.add_parser(
        "coverage",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        help="Measure change-aware Rust LLVM (70%% aggregate) and TS Vitest V8 (90%% per-file) coverage.",
        description=(
            "Measure and enforce production code coverage floors from .mahjong/coverage-policy.json.\n\n"
            "Rust:   LLVM line coverage (70% aggregate production floor; writes temp/coverage/summary.json)\n"
            "TS:     Vitest V8 per-file coverage (90% floor across lines, branches, functions, and\n"
            "        statements via vitest.coverage.config.ts; skipped cleanly when no TS packages exist)\n"
            "Python: no coverage gate currently configured (skipped cleanly if --python-only)"
        ),
        epilog=(
            "Examples:\n"
            "  ./test coverage\n"
            "  ./test coverage --all\n"
            "  ./test coverage --rust-only\n"
            "  ./test coverage --ts-only"
        ),
    )
    add_domain_flags(coverage_parser)

    _load_qa_cli().register_qa_subcommands(commands)

    return parser


def main(argv=None):
    qa_cli = _load_qa_cli()
    parser = build_parser()
    raw = list(sys.argv[1:] if argv is None else argv)
    args = parser.parse_args(qa_cli.normalize_session_argv(raw))
    if args.command == "lint":
        lint(args)
    elif args.command == "unit":
        unit(args)
    elif args.command == "coverage":
        coverage(args)
    else:
        rc = qa_cli.dispatch_qa_args(args)
        if rc:
            sys.exit(rc)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as exc:
        if exc.stdout:
            print(exc.stdout, file=sys.stderr)
        sys.exit(exc.returncode)
    except (OSError, ValueError, py_compile.PyCompileError) as exc:
        sys.exit(f"error: {exc}")
