"""Focused probe tests for PR #17 coverage parsing edge cases."""

from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import test_cli as cli


class CoverageEdgeCaseProbeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def write_source(self, rel, content):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        return path

    def test_inline_test_lines_does_not_swallow_production_after_cfg_test_field(self):
        path = self.write_source(
            "crates/a/src/lib.rs",
            "struct S {\n"
            "    a: u8,\n"
            "    #[cfg(test)]\n"
            "    b: u8,\n"
            "}\n"
            "\n"
            "impl S {\n"
            "    fn prod(&self) -> u8 {\n"
            "        self.a\n"
            "    }\n"
            "}\n",
        )
        self.assertEqual(cli.inline_test_lines(path), {3, 4})

    def test_inline_test_lines_does_not_break_on_column_zero_brace_in_raw_string(self):
        path = self.write_source(
            "crates/a/src/lib.rs",
            "fn prod() {}\n"
            "\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    #[test]\n"
            "    fn json_fixture() {\n"
            '        let s = r#"\n'
            "{\n"
            '  "a": 1\n'
            "}\n"
            '"#;\n'
            "        assert!(!s.is_empty());\n"
            "    }\n"
            "}\n",
        )
        self.assertEqual(cli.inline_test_lines(path), set(range(3, 15)))

    def test_inline_test_lines_ignores_double_slash_inside_string_literal(self):
        path = self.write_source(
            "crates/a/src/lib.rs",
            "#[cfg(test)]\n"
            'const URL: &str = "https://example.com";\n'
            "fn prod() -> u8 {\n"
            "    1\n"
            "}\n",
        )
        self.assertEqual(cli.inline_test_lines(path), {1, 2})

    def test_production_summary_does_not_exclude_repo_under_tests_ancestor_dir(self):
        repo_root = self.root / "tests" / "mahjong"
        src = repo_root / "crates/a/src/lib.rs"
        src.parent.mkdir(parents=True, exist_ok=True)
        src.write_text("fn a() -> u8 {\n    1\n}\n", encoding="utf-8")
        export = {"data": [{"files": [{"filename": str(src), "summary": {"lines": {"count": 2}}}]}]}
        hits = cli.line_hits(f"SF:{src}\nDA:1,1\nDA:2,1\nend_of_record\n")
        summary = cli.production_summary(repo_root, export, hits, cli.coverage_policy())
        self.assertEqual(summary["total"], cli.totals(2, 2))

    def test_inline_test_lines_does_not_swallow_production_after_const_unsafe_fn(self):
        path = self.write_source(
            "crates/a/src/lib.rs",
            "#[cfg(test)]\n"
            "pub const unsafe fn helper() -> u8 {\n"
            "    1\n"
            "}\n"
            "\n"
            "pub fn prod() -> u8 {\n"
            "    2\n"
            "}\n",
        )
        self.assertEqual(cli.inline_test_lines(path), {1, 2, 3, 4})
