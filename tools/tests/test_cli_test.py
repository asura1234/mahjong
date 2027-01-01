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
            run.side_effect = [None, subprocess.CompletedProcess([], 0, "")]
            with self.assertRaisesRegex(ValueError, "no test executables"):
                cli.coverage()
        self.assertFalse(stale.exists() or merged.exists())
        self.assertTrue(artifact.is_file())
        release, measured = run.call_args_list
        first, second = release.args[0], measured.args[0]
        self.assertIn("--release", first)
        self.assertIn("--workspace", second)
        self.assertEqual(first[first.index("--exact") + 1:],
                         [second[i + 1] for i, arg in enumerate(second) if arg == "--skip"])
        self.assertEqual(measured.kwargs["env"]["RUSTFLAGS"], "-C instrument-coverage")
