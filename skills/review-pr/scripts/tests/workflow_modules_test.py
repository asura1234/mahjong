"""Loading and scope contracts for the review-pr entrypoint and its full-round helper."""

import re
import unittest
from pathlib import Path


SKILL = Path(__file__).resolve().parents[2]


class WorkflowModulesTests(unittest.TestCase):
    def test_entrypoint_fits_cap_and_requires_full_review_helper(self) -> None:
        entrypoint = (SKILL / "SKILL.md").read_text(encoding="utf-8")
        self.assertLessEqual(len(entrypoint.splitlines()), 250)
        self.assertIn("Read($SKILL_DIR/../review-pr/scripts/full_review.md) completely", entrypoint)

    def test_helper_loads_only_in_full_mode(self) -> None:
        reviewer = (SKILL / "SKILL.md").read_text(encoding="utf-8")
        helper = "Read($SKILL_DIR/../review-pr/scripts/full_review.md)"
        self.assertEqual(reviewer.count(helper), 1)
        self.assertIn(f"IF MODE == full:\n  {helper} completely", reviewer)
        self.assertLess(reviewer.index("1. VERIFICATION BOUNDARY"), reviewer.index(helper))
        self.assertIn("6. MODE = incremental", reviewer)
        self.assertIn("CLOSED WORLD:", reviewer)
        self.assertIn("8. DETERMINISTIC RESPONSE GATE", reviewer)

    def test_local_links_resolve_in_the_installed_layout(self) -> None:
        for path in (SKILL / "SKILL.md", SKILL / "guide.md", SKILL / "scripts/full_review.md"):
            links = re.findall(r"\[[^\]]+\]\(([^)]+)\)", path.read_text(encoding="utf-8"))
            self.assertTrue(links)
            for link in links:
                self.assertTrue((path.parent / link.split("#")[0]).is_file(), f"{path}: {link}")

    def test_scope_identity_and_probe_permissions_reach_the_response_gate(self) -> None:
        for path in (SKILL / "SKILL.md", SKILL / "guide.md"):
            text = path.read_text(encoding="utf-8")
            with self.subTest(path=path):
                self.assertIn("--scope <FILE_LIST|chunk.json>", text)
                self.assertIn("temp/review-pr/<branch_slug>/scopes/<SCOPE_HASH>/<reviewer>/", text)
                self.assertIn("SCOPE_SNAPSHOT", text)
                self.assertIn("SCOPE_TEST_FILES", text)
                self.assertIn('--scope "$SCOPE_FILE"', text)
        reviewer = (SKILL / "SKILL.md").read_text(encoding="utf-8")
        self.assertIn("**Scope Hash**: <SCOPE_HASH>\n    **Scope File**: <SCOPE_FILE>", reviewer)
        self.assertIn("SCOPE_TEST_FILES=none means no test writes", reviewer)

    def test_full_review_helper_keeps_probe_and_delegation_boundaries(self) -> None:
        text = (SKILL / "scripts/full_review.md").read_text(encoding="utf-8")
        self.assertIn("Only dimensions 2 / 3 / 7 write and run red probes, restricted to SCOPE_TEST_FILES", text)
        self.assertIn("obey §1 VERIFICATION BOUNDARY", text)
        self.assertIn("**You must also dispatch one fresh-eyes subagent**", text)
        self.assertIn('guide.md "Write behavioral suspicion as a test first, then as a finding"', text)
        self.assertIn("it **must not** read the rest of guide.md", text)
        self.assertIn("The main agent covers the 9 dimensions serially", text)
        self.assertIn("then closes all subagents of this round", text)
        self.assertIn("GOTO REPORT", text)


if __name__ == "__main__":
    unittest.main()
