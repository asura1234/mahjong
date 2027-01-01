"""Behavioral probes for tools/qa_cli.py and tools/run_cli.py."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

import qa_cli  # noqa: E402
import run_cli  # noqa: E402


def _write_executable(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    path.chmod(0o755)


def _iter_test_class_names(suite: unittest.TestSuite) -> set[str]:
    names: set[str] = set()
    for item in suite:
        if isinstance(item, unittest.TestSuite):
            names.update(_iter_test_class_names(item))
        else:
            names.add(item.__class__.__name__)
    return names


class CliBehavioralProbeTests(unittest.TestCase):
    def test_tools_tests_discovery_includes_run_and_qa_cli_suite(self) -> None:
        suite = unittest.defaultTestLoader.discover(
            str(ROOT / "tools" / "tests"),
            pattern="*_test.py",
        )
        discovered_classes = _iter_test_class_names(suite)
        self.assertIn(
            "RunAndQaCliTests",
            discovered_classes,
            "tools/tests/run_and_qa_cli_test.py (RunAndQaCliTests) is skipped by *_test.py discovery; "
            f"discovered: {sorted(discovered_classes)}",
        )

    def test_run_electron_prefers_workspace_binary_over_global_path(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            global_bin = base / "global-bin"
            marker = base / "invoked.txt"

            (repo / "apps" / "electron" / "dist").mkdir(parents=True)
            (repo / "apps" / "electron" / "dist" / "main.mjs").write_text("", encoding="utf-8")
            (repo / "packages" / "qa-harness" / "dist").mkdir(parents=True)
            (repo / "packages" / "qa-harness" / "dist" / "cli.mjs").write_text("", encoding="utf-8")

            _write_executable(
                repo / "apps" / "electron" / "node_modules" / ".bin" / "electron",
                f"#!/bin/sh\necho workspace > '{marker}'\n",
            )
            _write_executable(
                global_bin / "electron",
                f"#!/bin/sh\necho global > '{marker}'\n",
            )

            orig_root = run_cli.ROOT
            orig_bundle = run_cli.QA_CLI_BUNDLE
            orig_path = os.environ.get("PATH", "")
            try:
                run_cli.ROOT = repo
                run_cli.QA_CLI_BUNDLE = repo / "packages" / "qa-harness" / "dist" / "cli.mjs"
                os.environ["PATH"] = f"{global_bin}{os.pathsep}{orig_path}"
                rc = run_cli.main(["electron"])
            finally:
                run_cli.ROOT = orig_root
                run_cli.QA_CLI_BUNDLE = orig_bundle
                os.environ["PATH"] = orig_path

            self.assertEqual(rc, 0)
            self.assertEqual(marker.read_text(encoding="utf-8").strip(), "workspace")

    def test_run_electron_falls_back_to_root_hoisted_electron_binary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            empty_bin = base / "empty-bin"
            empty_bin.mkdir()
            marker = base / "invoked.txt"

            (repo / "apps" / "electron" / "dist").mkdir(parents=True)
            (repo / "apps" / "electron" / "dist" / "main.mjs").write_text("", encoding="utf-8")
            (repo / "packages" / "qa-harness" / "dist").mkdir(parents=True)
            (repo / "packages" / "qa-harness" / "dist" / "cli.mjs").write_text("", encoding="utf-8")

            _write_executable(
                repo / "node_modules" / ".bin" / "electron",
                f"#!/bin/sh\necho hoisted > '{marker}'\n",
            )

            orig_root = run_cli.ROOT
            orig_bundle = run_cli.QA_CLI_BUNDLE
            orig_path = os.environ.get("PATH", "")
            try:
                run_cli.ROOT = repo
                run_cli.QA_CLI_BUNDLE = repo / "packages" / "qa-harness" / "dist" / "cli.mjs"
                os.environ["PATH"] = str(empty_bin)
                rc = run_cli.main(["electron"])
            finally:
                run_cli.ROOT = orig_root
                run_cli.QA_CLI_BUNDLE = orig_bundle
                os.environ["PATH"] = orig_path

            self.assertEqual(rc, 0)
            self.assertEqual(marker.read_text(encoding="utf-8").strip(), "hoisted")

    def test_setup_json_handles_missing_rustup_without_crashing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            stub_bin = Path(tmp) / "bin"
            for tool in ("cargo", "rustc", "wasm-pack", "node", "pnpm"):
                _write_executable(stub_bin / tool, f"#!/bin/sh\necho '{tool} 1.0.0'\n")

            env = dict(os.environ, PATH=str(stub_bin))
            proc = subprocess.run(
                [sys.executable, "-I", str(ROOT / "tools" / "run_cli.py"), "setup", "--json"],
                cwd=ROOT,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertNotIn("Traceback", proc.stderr)
            self.assertNotEqual(proc.returncode, 0)
            payload = json.loads(proc.stdout)
            self.assertFalse(payload["ok"])

    def test_setup_json_emits_pure_json_during_provisioning(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            stub_bin = base / "bin"
            (repo / "scripts").mkdir(parents=True)
            (repo / "scripts" / "build-wasm.mjs").write_text("", encoding="utf-8")
            (repo / "packages" / "qa-harness" / "dist").mkdir(parents=True)
            (repo / "packages" / "qa-harness" / "dist" / "cli.mjs").write_text("", encoding="utf-8")
            _write_executable(repo / "node_modules" / ".bin" / "electron", "#!/bin/sh\nexit 0\n")

            for tool in ("cargo", "rustc", "wasm-pack", "node", "pnpm", "rustup"):
                _write_executable(
                    stub_bin / tool,
                    f"#!/bin/sh\necho '{tool} provisioning output'\nexit 0\n",
                )

            code = (
                "import sys; from pathlib import Path; "
                f"sys.path.insert(0, {str(ROOT / 'tools')!r}); "
                "import run_cli; "
                f"run_cli.ROOT = Path({str(repo)!r}); "
                f"run_cli.QA_CLI_BUNDLE = Path({str(repo / 'packages/qa-harness/dist/cli.mjs')!r}); "
                "raise SystemExit(run_cli.main(['setup', '--json']))"
            )
            env = dict(os.environ, PATH=str(stub_bin))
            proc = subprocess.run(
                [sys.executable, "-I", "-c", code],
                cwd=repo,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            payload = json.loads(proc.stdout)
            self.assertTrue(payload["ok"])

    def test_qa_cli_json_stays_valid_when_auto_building_qa_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            stub_bin = base / "bin"
            bundle = repo / "packages" / "qa-harness" / "dist" / "cli.mjs"
            repo.mkdir(parents=True)

            _write_executable(
                stub_bin / "pnpm",
                (
                    "#!/bin/sh\n"
                    "echo '> mahjong-workspace@ build:qa-harness'\n"
                    f"mkdir -p '{bundle.parent}'\n"
                    f"touch '{bundle}'\n"
                ),
            )
            _write_executable(
                stub_bin / "node",
                "#!/bin/sh\necho '{\"status\":\"ok\"}'\n",
            )

            code = (
                "import sys; from pathlib import Path; "
                f"sys.path.insert(0, {str(ROOT / 'tools')!r}); "
                "import qa_cli; "
                f"qa_cli.ROOT = Path({str(repo)!r}); "
                f"qa_cli.QA_CLI_BUNDLE = Path({str(bundle)!r}); "
                "raise SystemExit(qa_cli.main(['inspect', '--json']))"
            )
            env = dict(os.environ, PATH=f"{stub_bin}{os.pathsep}{os.environ['PATH']}")
            proc = subprocess.run(
                [sys.executable, "-I", "-c", code],
                cwd=repo,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            payload = json.loads(proc.stdout)
            self.assertEqual(payload["status"], "ok")

    def test_run_cli_json_stays_valid_when_auto_building_qa_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            stub_bin = base / "bin"
            bundle = repo / "packages" / "qa-harness" / "dist" / "cli.mjs"
            repo.mkdir(parents=True)

            _write_executable(
                stub_bin / "pnpm",
                (
                    "#!/bin/sh\n"
                    "echo '> mahjong-workspace@ build:qa-harness'\n"
                    f"mkdir -p '{bundle.parent}'\n"
                    f"touch '{bundle}'\n"
                ),
            )
            _write_executable(
                stub_bin / "node",
                "#!/bin/sh\necho '{\"sessions\":[]}'\n",
            )

            code = (
                "import sys; from pathlib import Path; "
                f"sys.path.insert(0, {str(ROOT / 'tools')!r}); "
                "import run_cli; "
                f"run_cli.ROOT = Path({str(repo)!r}); "
                f"run_cli.QA_CLI_BUNDLE = Path({str(bundle)!r}); "
                "raise SystemExit(run_cli.main(['list', '--json']))"
            )
            env = dict(os.environ, PATH=f"{stub_bin}{os.pathsep}{os.environ['PATH']}")
            proc = subprocess.run(
                [sys.executable, "-I", "-c", code],
                cwd=repo,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            payload = json.loads(proc.stdout)
            self.assertEqual(payload["sessions"], [])

    def test_normalize_session_argv_preserves_end_of_options_and_precedence(self) -> None:
        parser = qa_cli.build_parser()
        with self.subTest(case="end-of-options"):
            normalized = qa_cli.normalize_session_argv(
                ["--session", "s1", "setting", "discardTimerSeconds", "--", "-1"]
            )
            args = parser.parse_args(normalized)
            self.assertEqual(args.session, "s1")
            self.assertEqual(args.key, "discardTimerSeconds")
            self.assertEqual(args.value, "-1")

        with self.subTest(case="left-to-right-precedence"):
            normalized = qa_cli.normalize_session_argv(
                ["--session", "first", "inspect", "--session", "second"]
            )
            args = parser.parse_args(normalized)
            self.assertEqual(args.session, "second")

    def test_qa_cli_report_resolves_relative_paths_from_caller_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            caller_cwd = base / "caller"
            stub_bin = base / "bin"
            bundle = repo / "packages" / "qa-harness" / "dist" / "cli.mjs"

            caller_cwd.mkdir(parents=True)
            (caller_cwd / "shard.json").write_text("{}", encoding="utf-8")
            bundle.parent.mkdir(parents=True)
            bundle.write_text("", encoding="utf-8")

            # Real node binary would resolve --inputs relative to its process.cwd().
            _write_executable(
                stub_bin / "node",
                (
                    "#!/bin/sh\n"
                    "while [ \"$#\" -gt 0 ]; do\n"
                    "  if [ \"$1\" = \"--inputs\" ]; then\n"
                    "    shift\n"
                    "    [ -f \"$1\" ] && exit 0 || { echo \"missing:$1 in $PWD\" >&2; exit 1; }\n"
                    "  fi\n"
                    "  shift\n"
                    "done\n"
                    "exit 1\n"
                ),
            )

            code = (
                "import sys; from pathlib import Path; "
                f"sys.path.insert(0, {str(ROOT / 'tools')!r}); "
                "import qa_cli; "
                f"qa_cli.ROOT = Path({str(repo)!r}); "
                f"qa_cli.QA_CLI_BUNDLE = Path({str(bundle)!r}); "
                "raise SystemExit(qa_cli.main(['report', '--inputs', 'shard.json', '--out', 'report.html']))"
            )
            env = dict(os.environ, PATH=f"{stub_bin}{os.pathsep}{os.environ['PATH']}")
            proc = subprocess.run(
                [sys.executable, "-I", "-c", code],
                cwd=caller_cwd,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)

    def test_setup_fails_fast_on_frozen_lockfile_without_unlocked_fallback(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            repo = base / "repo"
            stub_bin = base / "bin"
            log_file = base / "pnpm.log"
            (repo / "scripts").mkdir(parents=True)
            (repo / "scripts" / "build-wasm.mjs").write_text("", encoding="utf-8")
            for tool in ("cargo", "rustc", "wasm-pack", "node", "rustup"):
                _write_executable(stub_bin / tool, f"#!/bin/sh\necho '{tool} 1.0.0'\n")
            _write_executable(
                stub_bin / "pnpm",
                (
                    "#!/bin/sh\n"
                    "if [ \"$1\" = \"--version\" ]; then echo '10.0.0'; exit 0; fi\n"
                    f"echo \"$*\" >> '{log_file}'\n"
                    "exit 1\n"
                ),
            )
            code = (
                "import sys; from pathlib import Path; "
                f"sys.path.insert(0, {str(ROOT / 'tools')!r}); "
                "import run_cli; "
                f"run_cli.ROOT = Path({str(repo)!r}); "
                "raise SystemExit(run_cli.main(['setup', '--json']))"
            )
            env = dict(os.environ, PATH=str(stub_bin))
            proc = subprocess.run(
                [sys.executable, "-I", "-c", code],
                cwd=repo,
                env=env,
                text=True,
                capture_output=True,
            )
            self.assertEqual(proc.returncode, 1)
            payload = json.loads(proc.stdout)
            self.assertFalse(payload["ok"])
            self.assertEqual(log_file.read_text(encoding="utf-8").splitlines(), ["install --frozen-lockfile"])

    def test_run_web_rejects_removed_unused_flags_and_logs_forwards_leading_dash_grep(self) -> None:
        run_parser = run_cli.build_parser()
        for removed_flag in ("--viewport", "--dpr", "--profile"):
            with self.subTest(removed_flag=removed_flag):
                with self.assertRaises(SystemExit) as ctx:
                    run_parser.parse_args(["web", removed_flag, "1"])
                self.assertEqual(ctx.exception.code, 2)

        logs_args = run_parser.parse_args(["logs", "smoke-web", "--grep=--dpr", "--json"])
        self.assertIn("--grep=--dpr", qa_cli.build_logs_qa_argv(logs_args))


if __name__ == "__main__":
    unittest.main()
