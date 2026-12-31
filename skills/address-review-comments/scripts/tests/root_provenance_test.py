import hashlib
import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "proposed_provenance", Path(__file__).resolve().parents[1] / "root_provenance.py"
)
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)

TRIAGE = "**Mode**: pr\n\n## APPLY\n\n- C1 — accepted root\n\n## REJECT\n\n- C2 — rejected root\n"


class RootProvenanceTest(unittest.TestCase):
    def test_scoped_cli_requires_the_canonical_manifest_and_pr_ledger(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        scope = root / "chunk.json"
        scope.write_text('{"files":["game.py"]}')
        digest = hashlib.sha256(b'{"files":["game.py"],"test_files":[]}').hexdigest()
        triage = root / "triage.md"
        claims = root / "canonical-claims.json"
        output = root / "provenance.md"
        claims.write_text('[{"claim_id":"C1","outcome":"APPLY","sources":["rules@1:1"]}]')
        command = [sys.executable, MODULE.__file__, "--triage", str(triage), "--claims", str(claims),
                   "--output", str(output)]
        scoped = TRIAGE.replace("**Mode**: pr", f"**Mode**: pr\n**Scope Hash**: {digest}")
        for content, options in [(TRIAGE, ["--scope", str(scope)]), (scoped, []),
                                 (scoped.replace(digest, "a" * 64), ["--scope", str(scope)]),
                                 (scoped.replace("**Mode**: pr", "**Mode**: plan"), ["--scope", str(scope)])]:
            triage.write_text(content)
            result = subprocess.run(command + options, cwd=root, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(output.exists())
        triage.write_text(scoped)
        run = subprocess.run(command + ["--scope", str(scope)], cwd=root, capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(output.read_text(), "## Root cause provenance\n\n| claim_id | outcome | sources |\n"
                         '|---|---|---|\n| C1 | APPLY | ["rules@1:1"] |\n')

    def test_scope_header_must_be_unique_valid_and_outside_fences(self):
        header = "**Scope Hash**: " + "a" * 64
        self.assertIsNone(MODULE.provenance_scope(TRIAGE + "\n```\n" + header + "\n```\n"))
        for contents in (header + "\n" + header, "**Scope Hash**:", TRIAGE + header):
            with self.assertRaises(ValueError):
                MODULE.provenance_scope(contents)

    def test_canonical_claim_projection_is_deterministic_and_preserves_opaque_test_ids(self):
        claims = [
            {"claim_id": "C2", "outcome": "REJECT", "sources": ["reviewer@1:2"]},
            {
                "claim_id": "C1",
                "outcome": "APPLY",
                "sources": [
                    "reviewer@1:1",
                    "run@failed.json#tests/x.py::test[one,two|three]",
                ],
            },
        ]
        table = MODULE.render_provenance(claims, TRIAGE)
        self.assertEqual(table, MODULE.render_provenance(list(reversed(claims)), TRIAGE))
        parsed = MODULE.parse_provenance(TRIAGE + "\n" + table)
        self.assertEqual([x["claim_id"] for x in parsed], ["C1", "C2"])
        self.assertEqual(parsed[0]["sources"], sorted(claims[1]["sources"]))

    def test_projection_rejects_new_judgment_fields_and_inconsistent_decisions(self):
        for claims in [
            [{"claim_id": "C1", "outcome": "APPLY", "sources": [], "rating": 10}],
            [{"claim_id": "C1", "outcome": "REJECT", "sources": []}],
            [{"claim_id": "ghost", "outcome": "APPLY", "sources": []}],
            [
                {
                    "claim_id": "C1",
                    "outcome": "APPLY",
                    "sources": ["reviewer@1:1", "reviewer@1:1"],
                }
            ],
        ]:
            with self.assertRaises(ValueError):
                MODULE.render_provenance(claims, TRIAGE)

    def test_owned_reader_accepts_published_legacy_source_cells_and_ignores_fenced_tables(self):
        table = "## Root cause provenance\n\n| claim_id | outcome | sources |\n|---|---|---|\n| C1 | APPLY | first@1:1, second@1:2 |\n"
        self.assertEqual(MODULE.parse_provenance(TRIAGE + "\n" + table)[0]["sources"], [
            "first@1:1",
            "second@1:2",
        ])
        self.assertIs(MODULE.parse_provenance(TRIAGE + "\n```markdown\n" + table + "```\n"), None)

    def test_owned_schema_rejects_wrong_columns_and_claim_prefix_matches(self):
        wrong = "| claim_id | verdict | refs |\n|---|---|---|\n| C1 | APPLY | [] |\n"
        with self.assertRaises(ValueError):
            MODULE.parse_provenance(TRIAGE + "\n## Root cause provenance\n\n" + wrong)
        with self.assertRaises(ValueError):
            MODULE.render_provenance(
                [dict(claim_id="C1", outcome="APPLY", sources=[])],
                TRIAGE.replace("- C1 —", "- C1-other —"),
            )

    def test_scope_accessor_preserves_the_existing_machine_namespace(self):
        self.assertIs(MODULE.provenance_scope(TRIAGE), None)
        self.assertEqual(MODULE.provenance_scope("**Scope Hash**: " + "a" * 64 + "\n" + TRIAGE), "a" * 64)
        with self.assertRaises(ValueError):
            MODULE.provenance_scope("**Scope Hash**: invalid\n" + TRIAGE)
