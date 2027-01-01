"""Contract tests for the build branch of the root launcher."""

import ast
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class BuildTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.cwd = Path(tmp.name)
        cargo = self.cwd / "cargo"
        cargo.write_text("""#!/bin/sh
echo "$PWD $*" >&2
case "$*" in *--release*) profile=release ;; *) profile=debug ;; esac
echo '{"reason":"compiler-artifact","target":{"name":"other","kind":["bin"]},"executable":"other"}'
echo '{"reason":"compiler-artifact","target":{"name":"mahjong-bench","kind":["lib"]},"executable":"lib"}'
if [ "$STUB_ARTIFACT" = yes ]; then
    printf '{"reason":"compiler-artifact","target":{"name":"mahjong-bench","kind":["bin"]},"executable":"%s/%s/mahjong-bench"}\\n' "$CARGO_TARGET_DIR" "$profile"
fi
exit "$STUB_STATUS"
""")
        cargo.chmod(0o755)

    def launch(self, *args, status=0, artifact=True):
        env = dict(
            os.environ,
            PATH=f"{self.cwd}{os.pathsep}{os.environ['PATH']}",
            CARGO_TARGET_DIR=str(self.cwd / "custom target"),
            STUB_ARTIFACT="yes" if artifact else "no",
            STUB_STATUS=str(status),
        )
        env.pop("CARGO_BUILD_TARGET", None)
        return subprocess.run(
            [ROOT / "run", *args], cwd=self.cwd, env=env, text=True, capture_output=True
        )

    def test_help(self):
        for command in [(), ("build",)]:
            with self.subTest(command=command):
                result = self.launch(*command, "--help")
                self.assertEqual(result.returncode, 0)
                self.assertIn("./run build", result.stdout + result.stderr)
                self.assertIn("--debug", result.stdout + result.stderr)

    def test_cargo_invocation_and_output(self):
        for target in [(), ("engine",)]:
            for flags in [(), ("--release",), ("--debug",)]:
                with self.subTest(target=target, flags=flags):
                    result = self.launch("build", *target, *flags)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    debug = "--debug" in flags
                    profile = "debug" if debug else "release"
                    release = "" if debug else " --release"
                    self.assertEqual(
                        result.stderr.strip(),
                        f"{ROOT} build --locked{release} "
                        "--workspace --message-format=json-render-diagnostics",
                    )
                    self.assertEqual(
                        result.stdout.splitlines()[0],
                        str(self.cwd / "custom target" / profile / "mahjong-bench"),
                    )

    def test_failure_does_not_announce_artifact(self):
        result = self.launch("build", status=42)
        self.assertEqual(result.returncode, 42)
        self.assertNotIn("mahjong-bench", result.stdout)

    def test_missing_binary_fails_clearly(self):
        result = self.launch("build", artifact=False)
        self.assertEqual(result.returncode, 1)
        self.assertIn("no mahjong-bench executable", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_invalid_args(self):
        for args in [("--debug", "--release"), ("other",), ("engine", "extra"), ("--deb",), ("--unknown",)]:
            with self.subTest(args=args):
                result = self.launch("build", *args)
                self.assertEqual(result.returncode, 2)
                self.assertIn("usage:", result.stderr)
                self.assertEqual(result.stdout, "")

    def test_unscaffolded_ui_targets(self):
        for target in ("windows", "android", "ios"):
            with self.subTest(target=target):
                result = self.launch("build", target)
                self.assertEqual(result.returncode, 2)
                self.assertIn(f"{target} is not scaffolded", result.stderr)
                self.assertIn("engine", result.stderr)
                self.assertEqual(result.stdout, "")


def _load_worktree_smoke_commands():
    repo_toml = ROOT / ".mahjong" / "repo.toml"
    raw = repo_toml.read_text(encoding="utf-8")
    if sys.version_info >= (3, 11):
        import tomllib

        data = tomllib.loads(raw)
        return [list(item["argv"]) for item in data["worktree"]["smoke"]]
    match = re.search(r"smoke\s*=\s*\[(.*?)\n\]", raw, re.DOTALL)
    if not match:
        raise AssertionError("Missing [worktree].smoke in .mahjong/repo.toml")
    return [ast.literal_eval(m.group(1)) for m in re.finditer(r"argv\s*=\s*(\[[^\]]+\])", match.group(1))]


class WorktreeSmokeConfigTests(unittest.TestCase):
    def test_vitest_smoke_command_runs_jsdom_and_workspace_alias_tests(self):
        smoke_argvs = _load_worktree_smoke_commands()
        vitest_cmd = next(
            (
                argv
                for argv in smoke_argvs
                if "vitest" in argv or argv[:3] == ["pnpm", "run", "test"]
            ),
            None,
        )
        self.assertIsNotNone(vitest_cmd, f"No Vitest smoke command found in {smoke_argvs}")
        cases = [
            ("apps/electron/tests/electron-app.test.tsx", "builds Electron renderer host bindings"),
            ("packages/ui/tests/ui.test.tsx", "formats chooseChi"),
        ]
        for test_file, pattern in cases:
            with self.subTest(test_file=test_file):
                result = subprocess.run(
                    [*vitest_cmd, test_file, "-t", pattern],
                    cwd=ROOT,
                    text=True,
                    capture_output=True,
                )
                self.assertEqual(
                    result.returncode,
                    0,
                    f"worktree smoke command {vitest_cmd!r} failed on {test_file}:\n{result.stdout}\n{result.stderr}",
                )

    def test_tools_tests_smoke_command_handles_python3_below_3_11(self):
        smoke_argvs = _load_worktree_smoke_commands()
        tools_cmd = next(
            (
                argv
                for argv in smoke_argvs
                if "tools/tests" in argv
                or (argv and argv[0] in ("./test", "test") and "unit" in argv and "--python-only" in argv)
            ),
            None,
        )
        self.assertIsNotNone(tools_cmd, f"No tools/tests Python smoke command found in {smoke_argvs}")
        if tools_cmd[0] in ("./test", "test"):
            probe_argv = [tools_cmd[0], "--help"]
        else:
            probe_argv = [
                "test_cli_test.py" if token == "*_test.py" else token
                for token in tools_cmd
            ]
        env = os.environ.copy()
        system_py = Path("/usr/bin/python3")
        if system_py.is_file():
            ver = subprocess.run(
                [str(system_py), "-c", "import sys; print(sys.version_info >= (3, 11))"],
                text=True,
                capture_output=True,
            )
            if ver.returncode == 0 and ver.stdout.strip() == "False":
                tmp = tempfile.TemporaryDirectory()
                self.addCleanup(tmp.cleanup)
                shim = Path(tmp.name) / "python3"
                shim.symlink_to(system_py)
                env["PATH"] = f"{tmp.name}{os.pathsep}{env.get('PATH', '')}"
        result = subprocess.run(
            probe_argv,
            cwd=ROOT,
            env=env,
            text=True,
            capture_output=True,
        )
        self.assertEqual(
            result.returncode,
            0,
            f"worktree smoke command {tools_cmd!r} failed under macOS default python3:\n{result.stdout}\n{result.stderr}",
        )
