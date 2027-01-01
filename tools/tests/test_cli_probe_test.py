"""Probe test verifying ./test unit Python discovery includes RunAndQaCliTests."""

from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import test_cli as cli  # noqa: E402


def _iter_test_cases(suite):
    for item in suite:
        if isinstance(item, unittest.TestSuite):
            yield from _iter_test_cases(item)
        else:
            yield item


class PythonUnitDiscoveryTests(unittest.TestCase):
    def test_unit_python_discovers_run_and_qa_cli_tests(self):
        captured = []
        with patch.object(cli, "run", side_effect=lambda cmd, **kwargs: captured.append(cmd)):
            cli.unit_python()

        tools_cmds = [cmd for cmd in captured if "tools/tests" in cmd]
        self.assertEqual(len(tools_cmds), 1, f"Expected one tools/tests discovery call, got {captured}")
        cmd = tools_cmds[0]
        suite_dir = cmd[cmd.index("-s") + 1]
        pattern = cmd[cmd.index("-p") + 1]

        discovered = unittest.TestLoader().discover(str(ROOT / suite_dir), pattern=pattern)
        class_names = sorted({type(case).__name__ for case in _iter_test_cases(discovered)})
        self.assertIn(
            "RunAndQaCliTests",
            class_names,
            f"unit_python() discovery ({suite_dir!r}, pattern={pattern!r}) missed RunAndQaCliTests; "
            f"discovered classes={class_names}",
        )


if __name__ == "__main__":
    unittest.main()
