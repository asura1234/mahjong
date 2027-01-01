"""Regression tests verifying unused eslint-disable directives are rejected as errors under ESLint flat config."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/tests"))
import ts_quality_fixture_test as fixture


class EslintUnusedDisableTests(unittest.TestCase):
    def test_unused_eslint_disable_directive_reports_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "packages/ui-contract/src/unused_disable.ts",
                (
                    "// eslint-disable-next-line no-console -- stale suppression\n"
                    "export const CLEAN = 1;\n"
                ),
            )
            eslint = subprocess.run(
                [
                    "pnpm",
                    "exec",
                    "eslint",
                    "--format",
                    "json",
                    "packages/ui-contract/src/unused_disable.ts",
                ],
                cwd=ws,
                text=True,
                capture_output=True,
            )
            report = json.loads(eslint.stdout)
            error_count = sum(entry["errorCount"] for entry in report)
            messages = [msg for entry in report for msg in entry["messages"]]
            self.assertNotEqual(
                eslint.returncode,
                0,
                f"Expected unused eslint-disable directive to fail as error, got rc={eslint.returncode}, errorCount={error_count}, messages={messages}",
            )
            self.assertGreater(
                error_count,
                0,
                f"Expected errorCount > 0 for unused eslint-disable directive, got messages={messages}",
            )


if __name__ == "__main__":
    unittest.main()
