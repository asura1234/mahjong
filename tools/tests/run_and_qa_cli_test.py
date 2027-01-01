"""Unit tests for ./run CLI and standalone tools/qa_cli.py."""

from __future__ import annotations

from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import qa_cli  # noqa: E402
import run_cli  # noqa: E402


class RunAndQaCliTests(unittest.TestCase):
    def test_run_help_and_every_subcommand_help_work_offline(self):
        subcommands = [
            (),
            ("setup",),
            ("build",),
            ("web",),
            ("electron",),
            ("start",),
            ("list",),
            ("stop",),
            ("logs",),
        ]
        for sub in subcommands:
            with self.subTest(sub=sub):
                done = subprocess.run(
                    [str(ROOT / "run"), *sub, "--help"],
                    cwd=ROOT,
                    text=True,
                    capture_output=True,
                )
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertTrue(len(done.stdout.strip()) > 20)

    def test_qa_cli_help_covers_all_29_subcommands_offline(self):
        self.assertEqual(len(qa_cli.QA_SUBCOMMANDS), 29)
        done = subprocess.run(
            [sys.executable, "-I", str(ROOT / "tools" / "qa_cli.py"), "--help"],
            cwd=ROOT,
            text=True,
            capture_output=True,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        for cmd in qa_cli.QA_SUBCOMMANDS:
            with self.subTest(cmd=cmd):
                sub_done = subprocess.run(
                    [sys.executable, "-I", str(ROOT / "tools" / "qa_cli.py"), cmd, "--help"],
                    cwd=ROOT,
                    text=True,
                    capture_output=True,
                )
                self.assertEqual(sub_done.returncode, 0, sub_done.stderr)

    def test_target_alias_mapping(self):
        self.assertEqual(run_cli.normalize_target("web"), "web")
        self.assertEqual(run_cli.normalize_target("electron"), "electron")
        self.assertEqual(run_cli.normalize_target("macos"), "electron")
        self.assertEqual(qa_cli.normalize_target("macos"), "electron")
        with self.assertRaises(ValueError):
            run_cli.normalize_target("ios")

    def test_log_filter_argument_forwarding(self):
        parser = qa_cli.build_parser()
        args = parser.parse_args(
            [
                "logs",
                "smoke-web",
                "--min-level",
                "warn",
                "--source",
                "renderer,worker",
                "--category",
                "engine",
                "--grep",
                "timeout",
                "--since",
                "30s",
                "--tail",
                "25",
                "--limit",
                "10",
                "--follow",
                "--json",
            ]
        )
        argv = qa_cli.build_qa_argv(args)
        self.assertEqual(argv[0], "logs")
        self.assertIn("smoke-web", argv)
        self.assertIn("--min-level=warn", argv)
        self.assertIn("--source=renderer,worker", argv)
        self.assertIn("--category=engine", argv)
        self.assertIn("--grep=timeout", argv)
        self.assertIn("--since=30s", argv)
        self.assertIn("--tail=25", argv)
        self.assertIn("--limit=10", argv)
        self.assertIn("--follow", argv)
        self.assertIn("--json", argv)

    def test_report_and_regression_forwarding(self):
        parser = qa_cli.build_parser()
        rep = parser.parse_args(
            ["report", "--inputs", "a.json", "b.json", "--out", "temp/qa/r/report.html", "--json"]
        )
        rep_argv = qa_cli.build_qa_argv(rep)
        cwd = Path.cwd()
        self.assertEqual(
            rep_argv,
            [
                "report",
                "--json",
                "--inputs",
                str((cwd / "a.json").resolve()),
                str((cwd / "b.json").resolve()),
                f"--out={(cwd / 'temp/qa/r/report.html').resolve()}",
            ],
        )

        reg = parser.parse_args(["regression", "--target", "macos", "--case", "two-row-hand"])
        reg_argv = qa_cli.build_qa_argv(reg)
        self.assertEqual(
            reg_argv,
            ["regression", "--target=electron", "--case=two-row-hand"],
        )

    def test_root_test_entrypoint_exposes_all_qa_subcommands_offline(self):
        done = subprocess.run(
            [str(ROOT / "test"), "--help"],
            cwd=ROOT,
            text=True,
            capture_output=True,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        for cmd in ("lint", "unit", "coverage", "load", "inspect", "swap", "discard", "logs", "report", "regression"):
            self.assertIn(cmd, done.stdout)
        for sub in ("load", "inspect", "logs", "report", "regression"):
            sub_done = subprocess.run(
                [str(ROOT / "test"), sub, "--help"],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(sub_done.returncode, 0, sub_done.stderr)

    def test_gesture_and_session_forwarding(self):
        parser = qa_cli.build_parser()
        args = parser.parse_args(["drag-interrupt", "1", "--by", "settings", "--session", "s1", "--json"])
        self.assertEqual(
            qa_cli.build_qa_argv(args),
            ["drag-interrupt", "--session=s1", "--json", "1", "--by=settings"],
        )

        # Pre-subcommand --session normalization places session flags right after the subcommand.
        norm1 = qa_cli.normalize_session_argv(["--session", "s1", "inspect", "--json"])
        self.assertEqual(norm1, ["inspect", "--session", "s1", "--json"])
        norm2 = qa_cli.normalize_session_argv(["--session=s2", "tap", "1", "--json"])
        self.assertEqual(norm2, ["tap", "--session=s2", "1", "--json"])

        tap_args = parser.parse_args(["tap", "drawn", "--session", "s1"])
        self.assertEqual(qa_cli.build_qa_argv(tap_args), ["tap", "--session=s1", "drawn"])
        swipe_args = parser.parse_args(["swipe-discard", "1", "--session", "s1"])
        self.assertEqual(qa_cli.build_qa_argv(swipe_args), ["swipe-discard", "--session=s1", "1"])
        disc_args = parser.parse_args(["discard", "drawn", "--gesture", "swipe"])
        self.assertEqual(qa_cli.build_qa_argv(disc_args), ["discard", "drawn", "--gesture=swipe"])
        load_args = parser.parse_args(["load", "multi-ruleset-smoke", "--preset", "sanma-nuki", "--seed", "7"])
        self.assertEqual(
            qa_cli.build_qa_argv(load_args),
            ["load", "multi-ruleset-smoke", "--seed=7", "--preset=sanma-nuki"],
        )
        setup_clear = parser.parse_args(["setup", "--search", ""])
        self.assertEqual(qa_cli.build_qa_argv(setup_clear), ["setup", "--search="])


if __name__ == "__main__":
    unittest.main()
