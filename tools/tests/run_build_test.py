"""Contract tests for the build branch of the root launcher."""

import os
from pathlib import Path
import subprocess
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
