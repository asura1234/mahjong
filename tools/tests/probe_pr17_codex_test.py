"""Production coverage invariants for standalone Rust sources and batch test results."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import test_cli as cli


class ProductionCoverageTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def source(self, text):
        path = self.root / "crates/example/src/lib.rs"
        path.parent.mkdir(parents=True)
        path.write_text(text)
        return path

    def summary(self, path, records):
        export = {"data": [{"files": [{"filename": str(path)}]}]}
        hits = cli.line_hits(f"SF:{path}\n{records}\nend_of_record\n")
        return cli.production_summary(self.root, export, hits, cli.coverage_policy())

    def test_unix_test_helper_cannot_lift_production_above_floor(self):
        path = self.source("""pub fn used() -> usize {
    1
}
pub fn unused() -> usize {
    2
}
#[cfg(all(test, unix))]
fn check_values() {
    let n = used();
    assert_eq!(n, 1);
}
#[cfg(all(test, unix))]
#[test]
fn check() {
    check_values();
}
""")
        summary = self.summary(path, "DA:1,1\nDA:2,1\nDA:3,1\nDA:4,0\nDA:5,0\nDA:6,0\n"
                                     "DA:8,1\nDA:9,1\nDA:10,1\nDA:11,1\nDA:14,1\nDA:15,1\nDA:16,1")
        with self.assertRaises(ValueError, msg=f"Expected 3/6 production lines, got {summary['total']}"):
            cli.check_threshold(summary, cli.coverage_policy())

    def test_json_brace_cannot_end_test_module(self):
        path = self.source('''#[cfg(test)]
mod tests {
    #[test]
    fn parses_json() {
        let sample = r#"{
  "wall_order": []
}
"#;
        assert!(sample.contains("wall_order"));
    }
}
pub fn hand_size() -> usize {
    13
}
''')
        summary = self.summary(path, "DA:4,1\nDA:5,1\nDA:9,1\nDA:10,1\nDA:12,0\nDA:13,0\nDA:14,0")
        self.assertEqual(summary["total"], {"covered": 0, "count": 3, "percent": 0})

    def test_checkout_parent_named_tests_preserves_production(self):
        self.root = self.root / "tests/mahjong"
        path = self.source("pub fn hand_size() -> usize {\n    13\n}\n")
        summary = self.summary(path, "DA:1,1\nDA:2,1\nDA:3,1")
        self.assertEqual(summary["total"], {"covered": 3, "count": 3, "percent": 100})

    def test_ignored_mandatory_batch_cannot_produce_success(self):
        path = self.source("pub fn hand_size() -> usize {\n    13\n}\n")
        out = self.root / "coverage"
        release = (
            "running 2 tests\n"
            "test batch::tests::parallel_batch_matches_sequential_identically ... ok\n"
            "test tests::ten_game_smoke_all_matchups_with_per_step_conservation ... ok\n"
            "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 14 filtered out\n"
            "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
            "running 1 test\n"
            "test seeded_sichuan_matchups_conserve_tiles_and_beans_after_every_action ... ignored\n"
            "test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n"
        )

        def tool(cmd, **kwargs):
            output = ""
            if cmd[0] == "cargo" and "--release" in cmd:
                output = release
            elif cmd[0] == "cargo":
                (out / "profraw/measured.profraw").touch()
                output = json.dumps({"reason": "compiler-artifact", "profile": {"test": True},
                                     "executable": "example"})
            elif "--summary-only" in cmd:
                output = json.dumps({"data": [{"files": [{"filename": str(path)}]}]})
            elif "--format=lcov" in cmd:
                output = f"SF:{path}\nDA:1,1\nDA:2,1\nDA:3,1\nend_of_record\n"
            return subprocess.CompletedProcess(cmd, 0, output)

        with (patch.object(cli, "ROOT", self.root), patch.object(cli, "COVERAGE", out),
              patch.object(cli, "llvm_tools", return_value=("profdata", "cov")),
              patch.object(cli, "run", side_effect=tool)):
            with self.assertRaises((ValueError, subprocess.CalledProcessError),
                                   msg="Coverage succeeded with only two mandatory tests passed"):
                cli.coverage()

    def test_external_test_module_helpers_do_not_count(self):
        lib = self.source("""#[cfg(test)]
mod tests;

pub fn hand_size() -> usize {
    13
}
""")
        tests = lib.with_name("tests.rs")
        tests.write_text("""fn fixture() -> usize {
    14
}
#[test]
fn check_fixture() {
    assert!(fixture() > 0);
}
""")
        export = {"data": [{"files": [{"filename": str(lib)}, {"filename": str(tests)}]}]}
        hits = cli.line_hits(f"SF:{lib}\nDA:4,0\nDA:5,0\nDA:6,0\nend_of_record\n"
                             f"SF:{tests}\nDA:1,1\nDA:2,1\nDA:3,1\nDA:5,1\nDA:6,1\nDA:7,1\nend_of_record\n")
        summary = cli.production_summary(self.root, export, hits, cli.coverage_policy())
        self.assertEqual(summary["total"], {"covered": 0, "count": 3, "percent": 0})


class BuildOutputTests(unittest.TestCase):
    def test_explicit_cargo_target_prints_built_executable(self):
        from contextlib import redirect_stdout
        from io import StringIO
        import os
        import run_build

        def build(cmd, *, cwd, env, **kwargs):
            output = Path(env["CARGO_TARGET_DIR"]) / env.get("CARGO_BUILD_TARGET", "")
            binary = output / "release/mahjong-bench"
            binary.parent.mkdir(parents=True)
            binary.touch()
            artifact = {"reason": "compiler-artifact", "target": {"name": "mahjong-bench",
                        "kind": ["bin"]}, "executable": str(binary)}
            return subprocess.CompletedProcess(cmd, 0, json.dumps(artifact))

        with (tempfile.TemporaryDirectory() as scratch, patch.object(run_build, "ROOT", Path(scratch)),
              patch.dict(os.environ, CARGO_BUILD_TARGET="aarch64-apple-darwin",
                         CARGO_TARGET_DIR=str(Path(scratch) / "target")),
              patch.object(run_build.subprocess, "run", side_effect=build),
              redirect_stdout(StringIO()) as stdout):
            self.assertEqual(run_build.main(["engine"]), 0)
            built, = Path(scratch).rglob("mahjong-bench")
            self.assertEqual(stdout.getvalue().strip(), str(built))
