"""Focused edge-case tests for change-aware detection, TS lint/boundaries, and TS coverage."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools/tests"))
import test_cli as cli
import ts_quality_fixture_test as fixture


class ChangeDetectionEdgeTests(unittest.TestCase):
    def _init_git_repo(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        repo = Path(tmp.name)
        env = {
            **os.environ,
            "GIT_AUTHOR_NAME": "Test",
            "GIT_AUTHOR_EMAIL": "test@example.com",
            "GIT_COMMITTER_NAME": "Test",
            "GIT_COMMITTER_EMAIL": "test@example.com",
        }

        def git(*args):
            return subprocess.run(
                ["git", *args],
                cwd=repo,
                env=env,
                check=True,
                text=True,
                capture_output=True,
            )

        git("init", "-b", "main")
        (repo / "crates/a/src").mkdir(parents=True)
        (repo / "crates/a/src/lib.rs").write_text("pub fn a() {}\n")
        (repo / "packages/ui/src").mkdir(parents=True)
        (repo / "packages/ui/src/index.ts").write_text("export const x = 1;\n")
        git("add", ".")
        git("commit", "-m", "chore: init")
        git("update-ref", "refs/remotes/origin/main", "HEAD")
        git("checkout", "-b", "feature")
        return repo, git

    def test_detect_changed_files_classifies_non_ascii_paths(self):
        repo, git = self._init_git_repo()
        (repo / "packages/ui/src/牌谱.ts").write_text("export const tile = 1;\n")
        git("add", "packages/ui/src/牌谱.ts")
        git("commit", "-m", "feat: add non-ascii ts file")

        files, _note = cli.detect_changed_files(root=repo, base_ref="origin/main")
        self.assertIsNotNone(files)
        classified = cli.classify_changes(files)
        self.assertTrue(
            classified["ts"],
            f"Expected non-ASCII TS file to trigger ts domain, got files={files}",
        )

    def test_detect_changed_files_includes_old_domain_on_cross_domain_rename(self):
        repo, git = self._init_git_repo()
        (repo / "docs").mkdir(exist_ok=True)
        git("mv", "packages/ui/src/index.ts", "docs/moved.md")
        git("commit", "-m", "docs: move ts file out of packages")

        files, _note = cli.detect_changed_files(root=repo, base_ref="origin/main")
        self.assertIsNotNone(files)
        classified = cli.classify_changes(files)
        self.assertTrue(
            classified["ts"],
            f"Expected renaming TS file out of packages/ to trigger ts domain, got files={files}",
        )

    def test_classify_changes_includes_non_rs_fixtures_under_crates(self):
        for path in (
            "crates/mahjong-core/tests/fixtures/hand.json",
            "rustfmt.toml",
            ".cargo/config.toml",
            "rust-toolchain.toml",
        ):
            with self.subTest(path=path):
                classified = cli.classify_changes([path])
                self.assertTrue(
                    classified["rust"],
                    f"Expected {path} to trigger rust domain",
                )


class TsBoundaryAndLintEdgeTests(unittest.TestCase):
    def _run_cmd(self, cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
        return subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)

    def test_app_host_web_cannot_import_node_using_host_subpath(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "apps/web/src/host/bad_node_host_subpath.ts",
                (
                    "import { resolveEngineSocket } from \"@mahjong/engine-bridge/host\";\n"
                    "export const sock = resolveEngineSocket(\"/tmp\", 1);\n"
                ),
            )
            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "apps/web/src/host/bad_node_host_subpath.ts"],
                ws,
            )
            report = json.loads(eslint.stdout)
            rules = {msg["ruleId"] for entry in report for msg in entry["messages"] if msg.get("ruleId")}
            self.assertTrue(
                bool({"boundaries/element-types", "no-restricted-imports"} & rules),
                f"Expected web host importing node-using @mahjong/engine-bridge/host to be rejected, observed={sorted(rules)}",
            )

    def test_mjs_file_in_workspace_package_enforces_no_restricted_imports(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "packages/table-renderer/src/leak.mjs",
                "import fs from \"node:fs\";\nexport const hasExists = typeof fs.existsSync;\n",
            )
            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "packages/table-renderer/src/leak.mjs"],
                ws,
            )
            report = json.loads(eslint.stdout)
            rules = {msg["ruleId"] for entry in report for msg in entry["messages"] if msg.get("ruleId")}
            self.assertIn(
                "no-restricted-imports",
                rules,
                f"Expected no-restricted-imports on .mjs file in table-renderer, observed rules={sorted(rules)}",
            )

    def test_colocated_unit_test_in_package_can_import_node_path_for_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "packages/ui-contract/src/index.test.ts",
                (
                    "import path from \"node:path\";\n"
                    "import { describe, expect, it } from \"vitest\";\n"
                    "import { normalizeSlot } from \"./index.js\";\n\n"
                    "describe(\"ui-contract\", () => {\n"
                    "  it(\"normalizes slot\", () => {\n"
                    "    expect(path.basename(\"/a/b\")).toBe(\"b\");\n"
                    "    expect(normalizeSlot(3).index).toBe(3);\n"
                    "  });\n"
                    "});\n"
                ),
            )
            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "packages/ui-contract/src/index.test.ts"],
                ws,
            )
            report = json.loads(eslint.stdout)
            rules = {msg["ruleId"] for entry in report for msg in entry["messages"] if msg.get("ruleId")}
            self.assertEqual(
                eslint.returncode,
                0,
                f"Expected co-located unit test to allow node:path for Vitest fixtures, got rules={sorted(rules)}",
            )

    def test_colocated_unit_test_still_blocks_cross_layer_imports(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "packages/ui-contract/src/cross_layer.test.ts",
                (
                    "import { describe, expect, it } from \"vitest\";\n"
                    "import { renderSlot } from \"@mahjong/table-renderer\";\n\n"
                    "describe(\"ui-contract\", () => {\n"
                    "  it(\"cannot reach across layers\", () => {\n"
                    "    expect(renderSlot({ index: 0 })).toBe(\"render:0\");\n"
                    "  });\n"
                    "});\n"
                ),
            )
            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "packages/ui-contract/src/cross_layer.test.ts"],
                ws,
            )
            report = json.loads(eslint.stdout)
            rules = {msg["ruleId"] for entry in report for msg in entry["messages"] if msg.get("ruleId")}
            self.assertIn(
                "no-restricted-imports",
                rules,
                f"Expected co-located unit test to keep cross-layer bans active, got rules={sorted(rules)}",
            )

    def test_numeric_literal_types_and_enums_not_rejected_by_no_magic_numbers(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            fixture._write(
                ws,
                "packages/ui-contract/src/seats.ts",
                (
                    "export type SeatCount = 4;\n"
                    "export enum Wind {\n"
                    "  East = 0,\n"
                    "  South = 1,\n"
                    "  West = 2,\n"
                    "  North = 3,\n"
                    "}\n"
                ),
            )
            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "packages/ui-contract/src/seats.ts"],
                ws,
            )
            report = json.loads(eslint.stdout)
            rules = {msg["ruleId"] for entry in report for msg in entry["messages"] if msg.get("ruleId")}
            self.assertNotIn(
                "no-magic-numbers",
                rules,
                f"Core no-magic-numbers flagged TS enum/numeric literal type: {report[0]['messages']}",
            )
            self.assertNotIn(
                "@typescript-eslint/no-magic-numbers",
                rules,
                f"@typescript-eslint/no-magic-numbers flagged TS enum/numeric literal type: {report[0]['messages']}",
            )
            # Runtime magic numbers outside constants*.ts must still be caught
            fixture._write(
                ws,
                "packages/ui-contract/src/runtime_magic.ts",
                "export function scaleScore(base: number): number { return base * 42; }\n",
            )
            magic_lint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", "packages/ui-contract/src/runtime_magic.ts"],
                ws,
            )
            magic_report = json.loads(magic_lint.stdout)
            magic_rules = {
                msg["ruleId"] for entry in magic_report for msg in entry["messages"] if msg.get("ruleId")
            }
            self.assertIn(
                "@typescript-eslint/no-magic-numbers",
                magic_rules,
                f"Expected runtime magic number to fail @typescript-eslint/no-magic-numbers, observed={sorted(magic_rules)}",
            )


class TsCoverageEdgeTests(unittest.TestCase):
    def test_coverage_ts_enforces_policy_floor_from_coverage_policy_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write_clean_monorepo(ws)
            (ws / ".mahjong").mkdir(exist_ok=True)
            (ws / ".mahjong/coverage-policy.json").write_text(
                json.dumps({"rust_line_percent": 70, "ts_per_file_percent": 50}) + "\n"
            )
            # 1 of 2 branches (50% branches), 3 of 4 statements (75% lines/statements), 100% functions
            fixture._write(
                ws,
                "packages/qa-harness/src/index.ts",
                (
                    "export function formatQaCommand(action: string): string {\n"
                    "  const trimmed = action.trim();\n"
                    "  if (trimmed === \"never\") {\n"
                    "    return \"unreachable\";\n"
                    "  }\n"
                    "  return `qa:${trimmed}`;\n"
                    "}\n"
                ),
            )
            with patch.object(cli, "ROOT", ws):
                try:
                    cli.coverage_ts({"ts_per_file_percent": 50})
                except subprocess.CalledProcessError as exc:
                    self.fail(
                        f"coverage_ts failed despite policy ts_per_file_percent=50 and >=50% file coverage "
                        f"(returncode={exc.returncode})"
                    )

    def test_coverage_ts_skips_when_only_non_src_package_config_exists(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = fixture._create_isolated_workspace(Path(tmp))
            fixture._write(ws, "apps/web/vite.config.ts", "export default {};\n")
            with patch.object(cli, "ROOT", ws):
                try:
                    cli.coverage_ts({"ts_per_file_percent": 90})
                except subprocess.CalledProcessError as exc:
                    self.fail(
                        f"coverage_ts failed with exit {exc.returncode} on non-src vite.config.ts "
                        f"instead of skipping"
                    )


if __name__ == "__main__":
    unittest.main()
