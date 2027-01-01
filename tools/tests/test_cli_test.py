"""Exercise test policies without requiring a local Rust installation."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import test_cli as cli


class CliTests(unittest.TestCase):
    def test_help_from_another_directory(self):
        expected_tokens = {
            (): ("usage: ./test", "Example", "--all", "--rust-only", "--ts-only", "--python-only", "--base", "Change-aware"),
            ("lint",): ("usage: ./test lint", "Example", "--all", "--rust-only", "--ts-only", "--python-only", "--base", "knip", "eslint", "boundaries", "800"),
            ("unit",): ("usage: ./test unit", "Example", "--all", "--rust-only", "--ts-only", "--python-only", "--base", "--release", "vitest"),
            ("coverage",): ("usage: ./test coverage", "Example", "--all", "--rust-only", "--ts-only", "--python-only", "--base", "70%", "90%", "vitest.coverage.config.ts"),
        }
        for command, tokens in expected_tokens.items():
            with self.subTest(command=command):
                result = subprocess.run([ROOT / "test", *command, "--help"], cwd=ROOT.parent,
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                for token in tokens:
                    self.assertIn(token, result.stdout)

    def test_policy_and_clippy(self):
        policy = cli.lint_policy()
        self.assertEqual(policy["max_file_lines"], 800)
        self.assertEqual(policy["ts_max_file_lines"], 800)
        self.assertEqual(len(policy["grandfathered_file_lines"]), 16)
        cmd = cli.build_clippy_all_targets_cmd(policy)
        self.assertIn("--all-targets", cmd)
        self.assertEqual(cmd[cmd.index("--") + 1:][:2], ["-D", "warnings"])
        self.assertEqual(cmd.count("-A"), 28)
        self.assertIn("clippy::panic", cmd)
        self.assertNotIn("clippy::disallowed_methods", cmd)
        self.assertNotIn("clippy::disallowed_types", cmd)
        coverage = cli.coverage_policy()
        self.assertEqual(coverage["rust_line_percent"], 70)
        self.assertEqual(coverage["ts_per_file_percent"], 90)
        for name in ("/tests/a.rs", "/crates/mahjong-verify/src/lib.rs", "/build.rs",
                     "/.cargo/registry/crate/src/lib.rs", "/rustc/foo.rs"):
            self.assertRegex(name, coverage["exclude_filename_regex"])

    @patch("test_cli.run")
    def test_unit_selection(self, run):
        args = argparse.Namespace(rust_only=True, python_only=False, release=False)
        with patch.dict(cli.os.environ, CARGO_PROFILE_TEST_OPT_LEVEL="1"):
            cli.unit(args)
        self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_TEST_OPT_LEVEL"], "1")
        args.release = True
        cli.unit(args)
        self.assertEqual(run.call_args.args[0], ["cargo", "test", "--locked", "--workspace", "--release"])
        run.reset_mock()
        args.rust_only, args.python_only, args.release = False, True, False
        cli.unit(args)
        self.assertEqual([call.args[0][-3] for call in run.call_args_list], list(cli.SUITES))

    def test_missing_sysroot_tools(self):
        with tempfile.TemporaryDirectory() as root, patch("test_cli.run") as run:
            run.side_effect = [subprocess.CompletedProcess([], 0, root),
                               subprocess.CompletedProcess([], 0, "host: fake-host\n")]
            with self.assertRaisesRegex(ValueError, "rustup component add llvm-tools-preview"):
                cli.llvm_tools()

    def test_test_executables_include_verify_once(self):
        def artifact(path, test=True):
            return json.dumps({"reason": "compiler-artifact", "profile": {"test": test},
                               "executable": path})

        output = "\n".join([artifact("verify"), artifact("bots"), artifact(None),
                            artifact("verify"), artifact("bench", False), '{"reason":"build-finished"}'])
        self.assertEqual(cli.test_executables(output), ["bots", "verify"])

    def test_release_requires_exactly_one_success_per_name(self):
        results = [f"test {name} ... ok" for name in cli.TIMED_BATCH_TESTS]
        for bad in [results[:-1], results + results[:1], results[:2] + results[:1],
                    [results[0].replace("ok", "FAILED"), *results[1:]],
                    [results[0].replace("test ", "test other::"), *results[1:]]]:
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "mandatory release"):
                cli.check_batch_results("\n".join(bad))


class PolicyTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.old = "crates/a/src/nested/old.rs"
        self.limits = {"max_file_lines": 2, "grandfathered_file_lines": {self.old: 4}}

    def source(self, name, content):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def test_file_length_boundaries(self):
        self.source("crates/a/src/lib.rs", "x\n")
        self.source(self.old, "x\n" * 4)
        self.source("crates/mahjong-verify/src/lib.rs", "x\n" * 5)
        self.source("crates/a/tests/test.rs", "x\n" * 5)
        cli.check_file_lengths(self.root, self.limits)

    def test_grandfathered_growth(self):
        self.source(self.old, "x\n" * 5)
        with self.assertRaisesRegex(ValueError, "old.rs: 5 lines exceeds limit of 4"):
            cli.check_file_lengths(self.root, self.limits)

    def test_new_file_over_limit(self):
        self.source("crates/b/src/lib.rs", "x\nx\nx")
        with self.assertRaisesRegex(ValueError, "lib.rs: 3 lines exceeds limit of 2"):
            cli.check_file_lengths(self.root, self.limits)

    def test_aggregate_only_physical_production_lines(self):
        a = self.source("crates/a/src/lib.rs",
                        "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn test_a() {}\n}\nfn b() {}\n")
        b = self.source("crates/b/src/lib.rs", "fn c() {}\n#[test]\nfn t() {\n}\n")
        excluded = ["crates/mahjong-verify/src/lib.rs", "crates/a/tests/integration.rs",
                    "crates/a/src/tests/unit.rs", "crates/a/build.rs", "external/src/lib.rs"]
        files = [a, b, *(self.source(name, "fn f() {}\n") for name in excluded)]
        export = {"data": [{"files": [{"filename": str(f)} for f in files]}]}
        hits = cli.line_hits(f"SF:{a}\nDA:1,5\nDA:4,1\nDA:6,0\nend_of_record\n"
                             f"SF:{b}\nDA:1,1\nDA:3,1\nend_of_record\n")
        summary = cli.production_summary(self.root, export, hits, cli.coverage_policy())
        self.assertEqual(summary["crates"]["a"], cli.totals(1, 2))
        self.assertEqual(summary["crates"]["b"], cli.totals(1, 1))
        self.assertEqual(summary["total"], cli.totals(2, 3))
        self.assertEqual(len(summary["files"]), 2)

    def test_threshold_uses_unrounded_counts(self):
        policy = cli.coverage_policy()
        cli.check_threshold({"total": cli.totals(7, 10)}, policy)
        with self.assertRaisesRegex(ValueError, "below"):
            cli.check_threshold({"total": cli.totals(69999, 100000)}, policy)

    def test_nested_comments_and_literals_do_not_close_an_initializer(self):
        path = self.source(self.old, r'''#[cfg(test)]
const FIXTURE: &str = {
    /* outer /* }; */ } */
    let _ = ('}', '\'', '\\', '\n', b'\'', b"\"}", c"}");
    let _ = (br##"}"#}"##, cr#"}"#, r"}");
    "escaped \" } //"
}
;
fn production<'a>(x: &'a str) -> &'a str { x }
''')
        self.assertEqual(cli.inline_test_lines(path), set(range(1, 9)))

    def test_only_attributes_that_require_test_exclude_items(self):
        path = self.source(self.old, '''#![allow(dead_code)]
#[cfg(any(test, feature = "x"))]
fn feature() {}
#[cfg(not(test))]
fn regular() {}
#[cfg_attr(test, allow(dead_code))]
fn both() {}
/// A test-only helper
#[cfg(
    any(all(unix, test), test,),
)]
#[allow(unused)]
fn helper<'a, T>(_: &'a T)
where T: Copy,
{}
#[std::prelude::v1::test] fn one() {}
#[core::prelude::v1::test] fn two() {}
fn after() {}
''')
        self.assertEqual(cli.inline_test_lines(path), set(range(8, 18)))

    def test_variants_stop_at_comma_or_enclosing_brace(self):
        path = self.source(self.old, """enum E {
    #[cfg(test)]
    One(Result<u8, u8>),
    Two,
    #[cfg(test)]
    Three
}
fn after() {}
""")
        self.assertEqual(cli.inline_test_lines(path), {2, 3, 5, 6})

    def test_cfg_conditional_stops_before_production_if(self):
        for condition in ("n < 3", "let Some(n) = value"):
            with self.subTest(condition=condition):
                path = self.source(self.old, f"""fn check(value: Option<u8>, n: u8) {{
    #[cfg(test)]
    if {condition} {{
        assert_ne!(n, 0);
    }}
    if n == 4 {{
        return;
    }}
    score(n);
}}
""")
                self.assertEqual(cli.inline_test_lines(path), {2, 3, 4, 5})

    def test_cfg_conditional_includes_all_else_branches(self):
        path = self.source(self.old, """fn check(n: u8) {
    #[cfg(test)]
    if n == 0 {
        zero();
    } else if n < 3 {
        small();
    } else {
        large();
    };
    score(n);
}
""")
        self.assertEqual(cli.inline_test_lines(path), set(range(2, 10)))

    def test_conditional_test_field_excludes_all_branches(self):
        path = self.source(self.old, """fn hand(n: u8) -> Hand {
    Hand {
        #[cfg(test)]
        note: if n == 2 {
            "double"
        } else if n == 1 {
            "single"
        } else {
            "other"
        },
        score: n,
    }
}
""")
        self.assertEqual(cli.inline_test_lines(path), set(range(3, 11)))

    def test_braced_patterns_exclude_the_entire_test_arm(self):
        for pattern in ("bonus! {} if doubles", "Event::Bonus {} | Event::Win {}"):
            with self.subTest(pattern=pattern):
                path = self.source(self.old, f"""fn score(event: Event, doubles: bool) -> u8 {{
    match event {{
        #[cfg(test)]
        {pattern} => {{
            8
        }}
        _ => 1,
    }}
}}
""")
                self.assertEqual(cli.inline_test_lines(path), {3, 4, 5, 6})

    def test_braced_test_statement_keeps_production_if_inside_arm(self):
        for statement in ("assert! { !doubles }", "const { check() }"):
            with self.subTest(statement=statement):
                path = self.source(self.old, f"""fn seats(event: Foo, doubles: bool) -> u8 {{
    match {{ event }} {{
        #[cfg(test)]
        Foo {{ a }} if a < 3 => {{
            1
        }},
        _ => {{
            #[cfg(test)]
            {statement}
            if doubles {{ return 4; }}
            2
        }}
    }}
}}
""")
                self.assertEqual(cli.inline_test_lines(path), {3, 4, 5, 6, 8, 9})

    def test_qualified_const_functions_stop_before_production_fn(self):
        for qualifiers in ("const", "const unsafe", 'const extern "C"', 'const unsafe extern "C"'):
            with self.subTest(qualifiers=qualifiers):
                path = self.source(self.old, f"""#[cfg(test)]
pub(crate) {qualifiers} fn helper() -> u8 {{ 1 }}
fn production() -> u8 {{ 2 }}
""")
                self.assertEqual(cli.inline_test_lines(path), {1, 2})

    def test_attributed_expression_boundaries(self):
        for statement in (
            "while n < 3 { break; }", "for x in 0..n { check(x); }", "loop { break; }",
            "match n < 3 { true => small(), false => large() }", "{ check(n); }",
            "'label: { break 'label; }", "unsafe { check(n); }", "async move { check(n); };",
            "let smaller = a < b;", "assert!(a < b);", "check::<Foo, Bar>(n);",
            "let check = |a, b| a < b;", "a < b;", "if let Foo { n } = value { check(n); }",
            "if let Some(x) = value { check(x); } else { empty(); }",
        ):
            with self.subTest(statement=statement):
                path = self.source(self.old, f"fn f() {{\n#[cfg(test)]\n{statement}\nscore(n);\n}}")
                self.assertEqual(cli.inline_test_lines(path), {2, 3})

    def test_attributed_match_arms_stop_before_production_arm(self):
        path = self.source(self.old, """fn check(n: Event) {
    match n {
        #[cfg(test)]
        Event::Value(x) if x < 3 => {
            small();
        }
        Event::Value(3) => score(n),
        #[cfg(test)]
        Event::Value(4) => if ready() { start() } else { wait() },
        #[cfg(test)]
        Event::Bonus { x } if x < 6 => small(),
        _ => score(n),
    }
}
""")
        self.assertEqual(cli.inline_test_lines(path), {3, 4, 5, 6, 8, 9, 10, 11})

    def test_closure_arm_includes_body_after_parameter_comma(self):
        path = self.source(self.old, """fn choose(n: u8) -> fn(u8, u8) -> bool {
    match n {
        #[cfg(test)]
        0 => |a,
              b| a < b,
        _ => |a, b| a == b,
    }
}
""")
        self.assertEqual(cli.inline_test_lines(path), {3, 4, 5})

    def test_generic_declarations_and_comparisons_in_fields(self):
        path = self.source(self.old, """struct Flags {
    #[cfg(test)]
    value: Result<u8,
                  u16>,
    other: bool,
}
#[cfg(test)]
pub(crate) unsafe fn call<A, B>(_: A, _: B)
where A: Copy, B: Copy,
{}
fn flags(a: u8, b: u8) -> Flags {
    Flags {
        #[cfg(test)]
        value: if a < b { Ok(a) } else { Err(0) },
        other: a > b,
    }
}
""")
        self.assertEqual(cli.inline_test_lines(path), {2, 3, 4, 7, 8, 9, 10, 13, 14})

    def test_shared_library_module_counts_despite_binary_test_import(self):
        lib = self.source("crates/a/src/lib.rs", "pub mod scoring;\npub fn seats() -> u8 {\n4\n}\n")
        self.source("crates/a/src/main.rs", "#[cfg(test)]\nmod scoring;\nfn main() {}\n")
        scoring = self.source("crates/a/src/scoring.rs", "pub fn bonus() -> u8 {\n5\n}\n")
        export = {"data": [{"files": [{"filename": str(lib)}, {"filename": str(scoring)}]}]}
        hits = {lib: {2: True, 3: True, 4: True}, scoring: {1: False, 2: False, 3: False}}
        summary = cli.production_summary(self.root, export, hits, cli.coverage_policy())
        self.assertEqual(summary["total"], {"covered": 3, "count": 6, "percent": 50})

    def test_fixture_tree_keeps_production_descendants(self):
        src = "crates/a/src/"
        lib = self.source(src + "lib.rs", "mod scoring;\n#[cfg(test)]\nmod fixtures;\n")
        self.source(src + "fixtures.rs", '#[path = "scoring/shared.rs"]\nmod shared;\nmod helper;')
        self.source(src + "fixtures/helper.rs", "fn helper() {}")
        scoring = self.source(src + "scoring.rs", "mod shared;")
        shared = self.source(src + "scoring/shared.rs", "fn score() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())),
                         {lib, scoring, shared})

    def test_inner_test_file_cannot_be_a_production_root(self):
        src = "crates/a/src/"
        self.source(src + "lib.rs", "#![cfg(all(test, unix))]\nmod helper;")
        self.source(src + "helper.rs", "fn fixture() {}")
        standalone = self.source(src + "other.rs", "fn other() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())), {standalone})

    def test_binary_entry_points_remain_roots_when_imported_by_tests(self):
        src = "crates/a/src/"
        lib = self.source(src + "lib.rs", """#[cfg(test)]
#[path = "bin/one.rs"]
mod one;
#[cfg(test)]
#[path = "bin/two/main.rs"]
mod two;
""")
        one = self.source(src + "bin/one.rs", "fn main() {}")
        two = self.source(src + "bin/two/main.rs", "fn main() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())), {lib, one, two})

    def test_disabled_autobins_protects_only_declared_targets_and_their_modules(self):
        manifest = self.source("crates/a/Cargo.toml", """[package]
name = "a"
autobins = false
[[bin]]
name = "bench"
path = "src/bin/bench.rs"
""")
        src = "crates/a/src/bin/"
        bench = self.source(src + "bench.rs", "#[cfg(test)] mod fixtures;\n"
                                             "#[cfg(test)] mod support;\nfn main() {}")
        fixtures = self.source(src + "fixtures.rs", "#[cfg(not(test))] mod support;\nfn main() {}")
        support = self.source(src + "support.rs", "pub fn helper() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())), {bench})
        manifest.write_text(manifest.read_text() + '[[bin]]\nname = "fixtures"\n')
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())),
                         {bench, fixtures, support})

    def test_custom_targets_resolve_siblings_and_replace_default_names(self):
        self.source("crates/a/Cargo.toml", """[package]
name = "a"
autolib = false
[lib]
path = "api.rs"
[[bin]]
name = "game"
path = "src/play.rs"
""")
        src = "crates/a/src/"
        api = self.source("crates/a/api.rs", '#[cfg(test)] #[path = "src/lib.rs"] mod lib;\nmod score;')
        play = self.source(src + "play.rs", '#[cfg(test)] #[path = "bin/game.rs"] mod game;\n'
                                           '#[cfg(test)] mod helper;\nfn main() {}')
        self.source(src + "helper.rs", "fn fixture() {}")
        score = self.source("crates/a/score.rs", "fn score() {}")
        self.source(src + "lib.rs", "fn fixture() {}")
        self.source(src + "bin/game.rs", "fn fixture() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())), {api, play, score})

    def test_name_only_bins_use_conventional_paths_when_discovery_is_disabled(self):
        self.source("crates/a/Cargo.toml", """[package]
name = "a"
autolib = false
autobins = false
[[bin]]
name = "a"
[[bin]]
name = "demo"
[[bin]]
name = "driver"
path = "src/driver.rs"
""")
        src = "crates/a/src/"
        driver = self.source(src + "driver.rs", '#[cfg(test)] mod main;\n#[cfg(test)] mod lib;\n'
                                               '#[cfg(test)] #[path = "bin/demo/main.rs"] mod demo;\n'
                                               'fn main() {}')
        self.source(src + "lib.rs", "fn fixture() {}")
        main = self.source(src + "main.rs", "fn main() {}")
        demo = self.source(src + "bin/demo/main.rs", "fn main() {}")
        self.assertEqual(set(cli.coverage_sources(self.root, cli.coverage_policy())),
                         {driver, main, demo})

    def test_external_module_tree_with_inline_scope_and_path_override(self):
        self.source("crates/a/src/lib.rs", "mod outer;\n")
        self.source("crates/a/src/outer.rs", """mod inner {
    #[cfg(all(test, unix))]
    #[path = "fixtures.rs"]
    pub(crate) mod cases;
    mod regular;
}
""")
        base = "crates/a/src/outer/inner/"
        files = [self.source(base + name, body) for name, body in [
            ("fixtures.rs", "mod support;\nfn fixture() {}"),
            ("support/mod.rs", "mod more;\nfn support() {}"),
            ("support/more.rs", "fn more() {}"),
            ("regular.rs", "fn regular() {}"),
        ]]
        hits = {path: {1: path != files[-1]} for path in files}
        export = {"data": [{"files": [{"filename": str(path)} for path in files]}]}
        summary = cli.production_summary(self.root, export, hits, cli.coverage_policy())
        self.assertEqual(summary["total"], cli.totals(0, 1))
        self.assertEqual(list(summary["files"]), [base + "regular.rs"])

    def test_inner_test_attribute_excludes_its_module(self):
        path = self.source(self.old, "mod hidden {\n#![cfg(test)]\nfn f() {}\n}\nfn real() {}\n")
        self.assertEqual(cli.inline_test_lines(path), {1, 2, 3, 4})

    def test_no_production_lines_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "no production"):
            cli.production_summary(self.root, {"data": [{"files": []}]}, {}, cli.coverage_policy())

    def test_coverage_runs_every_timed_case_separately_and_clears_stale_profiles(self):
        stale = self.source("profraw/old.profraw", "")
        merged = self.source("merged.profdata", "")
        artifact = self.source("target/cache", "")
        with (patch.object(cli, "COVERAGE", self.root),
              patch.object(cli, "llvm_tools", return_value=("profdata", "cov")),
              patch.object(cli, "run") as run):
            output = "".join(f"test {name} ... ok\n" for name in reversed(cli.TIMED_BATCH_TESTS))
            run.side_effect = [subprocess.CompletedProcess([], 0, output),
                               subprocess.CompletedProcess([], 0, "")]
            with self.assertRaisesRegex(ValueError, "no test executables"):
                cli.coverage()
        self.assertFalse(stale.exists() or merged.exists())
        self.assertTrue(artifact.is_file())
        release, measured = run.call_args_list
        first, second = release.args[0], measured.args[0]
        self.assertIn("--release", first)
        self.assertEqual(release.kwargs["stdout"], subprocess.PIPE)
        self.assertIn("--workspace", second)
        self.assertEqual(first[first.index("--exact") + 1:],
                         [second[i + 1] for i, arg in enumerate(second) if arg == "--skip"])
        self.assertEqual(measured.kwargs["env"]["RUSTFLAGS"], "-C instrument-coverage")


class ChangeAwareAndTsPolicyTests(unittest.TestCase):
    def _init_git_repo(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        repo = Path(tmp.name)
        env = {
            **cli.os.environ,
            "GIT_AUTHOR_NAME": "Test",
            "GIT_AUTHOR_EMAIL": "test@example.com",
            "GIT_COMMITTER_NAME": "Test",
            "GIT_COMMITTER_EMAIL": "test@example.com",
        }

        def git(*args):
            return subprocess.run(
                ["git", *args],
                cwd=repo,
                env=env,
                check=True,
                text=True,
                capture_output=True,
            )

        git("init", "-b", "main")
        (repo / "README.md").write_text("base\n")
        (repo / "crates/a/src").mkdir(parents=True)
        (repo / "crates/a/src/lib.rs").write_text("pub fn a() {}\n")
        (repo / "packages/ui/src").mkdir(parents=True)
        (repo / "packages/ui/src/index.ts").write_text("export const x = 1;\n")
        git("add", ".")
        git("commit", "-m", "chore: init")
        git("update-ref", "refs/remotes/origin/main", "HEAD")
        git("checkout", "-b", "feature")
        return repo, git

    def test_classify_changes_domains(self):
        cases = [
            ("rust_only_rs", ["crates/mahjong-core/src/lib.rs"], {"rust": True, "ts": False, "python": False}),
            ("rust_only_cargo", ["Cargo.toml", "Cargo.lock", "clippy.toml"], {"rust": True, "ts": False, "python": False}),
            (
                "ts_only_sources_and_configs",
                [
                    "packages/ui/src/view.tsx",
                    "apps/web/src/renderer/main.ts",
                    "eslint.config.mjs",
                    "eslint.boundaries.mjs",
                    "knip.json",
                    "tsconfig.base.json",
                    "vitest.coverage.config.ts",
                    "package.json",
                    "pnpm-workspace.yaml",
                    "pnpm-lock.yaml",
                    "styles/table.css",
                    "index.html",
                ],
                {"rust": False, "ts": True, "python": False},
            ),
            (
                "python_only",
                ["tools/test_cli.py", "skills/pr/scripts/pr_host.py", "test", "run", ".mahjong/repo.toml"],
                {"rust": False, "ts": False, "python": True},
            ),
            (
                "shared_policy_triggers_all",
                [".mahjong/lint-policy.toml"],
                {"rust": True, "ts": True, "python": True},
            ),
            (
                "coverage_policy_triggers_all",
                [".mahjong/coverage-policy.json"],
                {"rust": True, "ts": True, "python": True},
            ),
            (
                "mixed_rust_and_ts",
                ["crates/a/src/lib.rs", "packages/ui-contract/src/index.ts"],
                {"rust": True, "ts": True, "python": False},
            ),
            (
                "docs_only_skips_all",
                ["docs/engineering/infra.md"],
                {"rust": False, "ts": False, "python": False},
            ),
        ]
        for label, files, expected in cases:
            with self.subTest(label=label):
                classified = cli.classify_changes(files)
                self.assertEqual({k: bool(v) for k, v in classified.items()}, expected)

    def test_detect_changed_files_handles_committed_staged_unstaged_untracked_and_deleted(self):
        repo, git = self._init_git_repo()
        # Committed TS change
        (repo / "packages/ui/src/view.ts").write_text("export const v = 2;\n")
        git("add", "packages/ui/src/view.ts")
        git("commit", "-m", "feat: add view")
        # Staged Python change
        (repo / "tools").mkdir(exist_ok=True)
        (repo / "tools/helper.py").write_text("X = 1\n")
        git("add", "tools/helper.py")
        # Unstaged deletion of Rust file
        (repo / "crates/a/src/lib.rs").unlink()
        # Untracked TS file
        (repo / "packages/ui/src/extra.tsx").write_text("export const e = 3;\n")
        # Ignored file should NOT appear
        (repo / ".gitignore").write_text("ignored.rs\n")
        (repo / "ignored.rs").write_text("fn ignored() {}\n")

        files, _note = cli.detect_changed_files(root=repo, base_ref="origin/main")
        self.assertIsNotNone(files)
        self.assertIn("packages/ui/src/view.ts", files)
        self.assertIn("tools/helper.py", files)
        self.assertIn("crates/a/src/lib.rs", files)
        self.assertIn("packages/ui/src/extra.tsx", files)
        self.assertNotIn("ignored.rs", files)

    def test_select_domains_skips_rust_on_ts_and_python_only_changes(self):
        repo, git = self._init_git_repo()
        (repo / "packages/ui/src/index.ts").write_text("export const x = 2;\n")
        (repo / "tools").mkdir(exist_ok=True)
        (repo / "tools/check.py").write_text("X = 1\n")
        git("add", "packages/ui/src/index.ts", "tools/check.py")
        git("commit", "-m", "infra: update ts and python")

        args = argparse.Namespace(all=False, rust_only=False, ts_only=False, python_only=False, base="origin/main")
        selected, reasons, _note = cli.select_domains(args, root=repo)
        self.assertEqual(selected, {"rust": False, "ts": True, "python": True})
        self.assertIn("no Rust inputs changed", reasons["rust"])

    def test_select_domains_falls_back_to_all_when_base_missing(self):
        repo, _git = self._init_git_repo()
        args = argparse.Namespace(all=False, rust_only=False, ts_only=False, python_only=False, base="origin/does-not-exist")
        selected, reasons, note = cli.select_domains(args, root=repo)
        self.assertEqual(selected, {"rust": True, "ts": True, "python": True})
        self.assertIn("unavailable", note)
        self.assertIn("falling back", reasons["rust"])

    def test_select_domains_cli_overrides_across_all_subcommands(self):
        parser = cli.build_parser()
        for subcommand in ("lint", "unit", "coverage"):
            for flag, expected in (
                ("--all", {"rust": True, "ts": True, "python": True}),
                ("--rust-only", {"rust": True, "ts": False, "python": False}),
                ("--ts-only", {"rust": False, "ts": True, "python": False}),
                ("--python-only", {"rust": False, "ts": False, "python": True}),
            ):
                with self.subTest(subcommand=subcommand, flag=flag):
                    parsed = parser.parse_args([subcommand, flag])
                    selected, _reasons, _note = cli.select_domains(parsed)
                    self.assertEqual(selected, expected)
            with self.subTest(subcommand=subcommand, flag="--base"):
                parsed = parser.parse_args([subcommand, "--base", "HEAD~2"])
                self.assertEqual(parsed.base, "HEAD~2")

    def test_ts_file_length_limit_and_test_exemptions(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)

        def write(rel, lines):
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("export const x = 1;\n" * lines)

        write("packages/ui/src/ok.ts", 800)
        write("packages/ui/src/ok.test.ts", 900)
        write("packages/ui/src/ok.spec.tsx", 900)
        write("packages/ui/src/__tests__/helper.ts", 900)
        write("packages/ui/src/fixtures/data.ts", 900)
        write("apps/web/src/types.d.ts", 900)
        cli.check_ts_file_lengths(root, {"ts_max_file_lines": 800})

        write("apps/web/src/renderer/huge.tsx", 801)
        with self.assertRaisesRegex(ValueError, "apps/web/src/renderer/huge.tsx: 801 lines exceeds limit of 800"):
            cli.check_ts_file_lengths(root, {"ts_max_file_lines": 800})

    @patch("test_cli.lint_python")
    @patch("test_cli.lint_ts")
    @patch("test_cli.lint_rust")
    def test_lint_dispatch_skips_rust_when_ts_only(self, lint_rust, lint_ts, lint_python):
        args = argparse.Namespace(all=False, rust_only=False, ts_only=True, python_only=False, base="origin/main")
        cli.lint(args)
        lint_rust.assert_not_called()
        lint_ts.assert_called_once()
        lint_python.assert_not_called()

    @patch("test_cli.coverage_ts")
    @patch("test_cli.coverage_rust")
    def test_coverage_dispatch_skips_rust_when_ts_only(self, coverage_rust, coverage_ts):
        args = argparse.Namespace(all=False, rust_only=False, ts_only=True, python_only=False, base="origin/main")
        cli.coverage(args)
        coverage_rust.assert_not_called()
        coverage_ts.assert_called_once()

    @patch("test_cli.coverage_ts")
    @patch("test_cli.coverage_rust")
    def test_coverage_all_announces_python_skipped(self, coverage_rust, coverage_ts):
        import io
        from contextlib import redirect_stdout

        args = argparse.Namespace(all=True, rust_only=False, ts_only=False, python_only=False, base="origin/main")
        buf = io.StringIO()
        with redirect_stdout(buf):
            cli.coverage(args)
        output = buf.getvalue()
        self.assertIn("[SKIP] Python", output)
        self.assertNotIn("[RUN ] Python", output)
        coverage_rust.assert_called_once()
        coverage_ts.assert_called_once()
