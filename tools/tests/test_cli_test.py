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
        for command in [(), ("lint",), ("unit",), ("coverage",)]:
            with self.subTest(command=command):
                result = subprocess.run([ROOT / "test", *command, "--help"], cwd=ROOT.parent,
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("usage: ./test", result.stdout)
                self.assertIn("Example", result.stdout)

    def test_policy_and_clippy(self):
        policy = cli.lint_policy()
        self.assertEqual(policy["max_file_lines"], 800)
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
