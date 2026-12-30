"""The split-pr instructions preserve target defaults and the pr_host integration boundary."""

from pathlib import Path
import unittest


class SplitPrHostContractTest(unittest.TestCase):
    def test_default_base_and_publication_use_shared_mahjong_helpers(self):
        text = (Path(__file__).resolve().parents[2] / "SKILL.md").read_text(encoding="utf-8")
        self.assertIn("repository_context.py", text)
        self.assertIn("refs/remotes/", text)
        self.assertNotIn("base_ref = --base or origin/master", text)
        self.assertNotIn("gh pr ", text)
        self.assertIn("pr_host.py", text)
        self.assertIn("pr_goal_context.py", text)
        self.assertIn("pr_format_check.py", text)
        self.assertIn("remains on its recorded integration base", text)


if __name__ == "__main__":
    unittest.main()
