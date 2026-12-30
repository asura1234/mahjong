"""Tests for the cross-provider skill installer, ./run wrapper, and installed skill portability."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROVIDERS = (".claude", ".agents", ".cursor", ".grok", ".kimi-code", ".gemini")


def scrubbed_env(**updates: str) -> dict[str, str]:
    env = {
        key: value
        for key, value in os.environ.items()
        if not key.startswith(("XDG_",))
    }
    env.update(updates)
    return env


def run_wrapper(home: Path, *args: str, stdin: str = "") -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(ROOT / "run"), *args],
        cwd=home,
        env=scrubbed_env(HOME=str(home), USERPROFILE=str(home)),
        input=stdin,
        capture_output=True,
        text=True,
    )


def provider_snapshot(home: Path) -> dict[str, list[str] | None]:
    found: dict[str, list[str] | None] = {}
    for name in PROVIDERS:
        path = home / name
        if path.is_symlink() or path.exists():
            found[name] = sorted(
                str(child.relative_to(home)) for child in path.rglob("*") if child.is_file()
            )
        else:
            found[name] = None
    return found


class InstallSkillsTest(unittest.TestCase):
    def test_repo_registries_do_not_shadow_user_installs(self) -> None:
        for registry in (ROOT / ".agents" / "skills", ROOT / ".claude" / "skills"):
            self.assertFalse(registry.exists(), f"repo skills shadow user copies: {registry}")

    def test_canonical_entrypoints_stay_within_line_budget(self) -> None:
        for skill in ("commit-and-push", "pr", "split-pr", "worktree-new", "worktree-close"):
            entrypoint = ROOT / "skills" / skill / "SKILL.md"
            self.assertTrue(entrypoint.is_file())
            self.assertLessEqual(len(entrypoint.read_text(encoding="utf-8").splitlines()), 250)

    def test_install_skills_copies_to_all_providers_and_writes_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            home.mkdir(mode=0o700)
            result = run_wrapper(home, "install-skills", "--yes")
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            lines = dict(line.split(": ", 1) for line in result.stdout.splitlines())
            for provider in ("claude", "codex", "cursor", "grok", "kimi", "agy"):
                self.assertTrue(lines[provider].startswith("installed "), lines)
                self.assertIn("skills to ", lines[provider])
            for rel in (
                ".claude/skills/commit-and-push/SKILL.md",
                ".agents/skills/pr/SKILL.md",
                ".cursor/skills/pr/SKILL.md",
                ".grok/skills/commit-and-push/SKILL.md",
                ".kimi-code/skills/pr/SKILL.md",
                ".gemini/config/skills/pr/SKILL.md",
            ):
                self.assertTrue((home / rel).is_file(), rel)
            self.assertEqual(
                (home / ".cursor/skills/pr/SKILL.md").read_bytes(),
                (ROOT / "skills/pr/SKILL.md").read_bytes(),
            )
            self.assertTrue((home / ".config/mahjong-skills/manifest.json").is_file())

    def test_install_skills_decline_writes_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            home.mkdir(mode=0o700)
            result = run_wrapper(home, "install-skills", stdin="")
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("declined", result.stderr)
            self.assertEqual(provider_snapshot(home), {name: None for name in PROVIDERS})

    def test_failed_provider_exits_nonzero_and_installs_others(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            home.mkdir(mode=0o700)
            (home / ".claude").write_text("not a directory", encoding="utf-8")
            result = run_wrapper(home, "install-skills", "--yes")
            self.assertNotEqual(result.returncode, 0)
            lines = result.stdout.splitlines()
            self.assertTrue(any(line.startswith("claude: failed:") for line in lines))
            self.assertTrue(any(line.startswith("codex: installed ") for line in lines))
            self.assertEqual((home / ".claude").read_text(encoding="utf-8"), "not a directory")
            self.assertTrue((home / ".agents/skills/pr/SKILL.md").is_file())

    def test_install_then_remove_preserves_user_skills_and_prunes_created_dirs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            home.mkdir(mode=0o700)
            user = home / ".cursor/skills/pr/SKILL.md"
            user.parent.mkdir(parents=True)
            user.write_text("cursor user skill\n", encoding="utf-8")
            before = provider_snapshot(home)

            installed = run_wrapper(home, "install-skills", "--yes")
            self.assertEqual(installed.returncode, 0, installed.stderr)
            self.assertEqual(user.read_text(encoding="utf-8"), "cursor user skill\n")
            self.assertNotEqual(
                (home / ".grok/skills/pr/SKILL.md").read_bytes(), b"cursor user skill\n"
            )

            removed = run_wrapper(home, "remove-skills", "--yes")
            self.assertEqual(removed.returncode, 0, removed.stderr)
            self.assertIn("claude: removed ", removed.stdout)
            self.assertEqual(user.read_text(encoding="utf-8"), "cursor user skill\n")
            after = provider_snapshot(home)
            for name in (".claude", ".agents", ".grok", ".kimi-code", ".gemini"):
                self.assertIsNone(after[name])
            self.assertEqual(after[".cursor"], before[".cursor"])

    def test_remove_preserves_edited_owned_skill(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            home.mkdir(mode=0o700)
            self.assertEqual(run_wrapper(home, "install-skills", "--yes").returncode, 0)
            edited = home / ".agents/skills/pr/SKILL.md"
            edited.write_text("my edited copy\n", encoding="utf-8")
            removed = run_wrapper(home, "remove-skills", "--yes")
            self.assertEqual(removed.returncode, 0, removed.stderr)
            self.assertEqual(edited.read_text(encoding="utf-8"), "my edited copy\n")
            self.assertFalse((home / ".agents/skills/commit-and-push").exists())

    def test_nested_gemini_config_preserves_sibling_settings(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory) / "home"
            cli = home / ".gemini" / "antigravity-cli"
            cli.mkdir(parents=True)
            (cli / "settings.json").write_text("{}", encoding="utf-8")
            user_skill = home / ".gemini" / "config" / "skills" / "pr"
            user_skill.mkdir(parents=True)
            (user_skill / "SKILL.md").write_text("mine", encoding="utf-8")

            self.assertEqual(run_wrapper(home, "install-skills", "--yes").returncode, 0)
            manifest = json.loads(
                (home / ".config/mahjong-skills/manifest.json").read_text(encoding="utf-8")
            )
            self.assertNotIn(".gemini", manifest["created_dirs"])
            self.assertEqual((user_skill / "SKILL.md").read_text(encoding="utf-8"), "mine")

            self.assertEqual(run_wrapper(home, "remove-skills", "--yes").returncode, 0)
            self.assertEqual((cli / "settings.json").read_text(encoding="utf-8"), "{}")
            self.assertEqual((user_skill / "SKILL.md").read_text(encoding="utf-8"), "mine")

    def test_installed_pr_and_commit_scripts_target_callers_repo(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            home = root / "home"
            repo = root / "project"
            home.mkdir(mode=0o700)
            repo.mkdir()
            env = scrubbed_env(
                HOME=str(home),
                USERPROFILE=str(home),
                GIT_CONFIG_NOSYSTEM="1",
            )
            installed = subprocess.run(
                [str(ROOT / "run"), "install-skills", "--yes"],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(installed.returncode, 0, installed.stdout + installed.stderr)
            skills = home / ".agents" / "skills"

            subprocess.run(["git", "init", "-q", "-b", "feat/portable", str(repo)], env=env, check=True)
            (repo / ".mahjong").mkdir()
            (repo / ".mahjong/repo.toml").write_text('commit_style = "conventional"\n', encoding="utf-8")

            ctx = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(skills / "_mahjong/scripts/repository_context.py"),
                    "--repo",
                    str(repo),
                    "--optional-base",
                    "--check-branch",
                    "feat/portable",
                ],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(ctx.returncode, 0, ctx.stderr)
            payload = json.loads(ctx.stdout)
            self.assertEqual(payload["policy"]["commit_style"], "conventional")

            blocked = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(skills / "_mahjong/scripts/repository_context.py"),
                    "--repo",
                    str(repo),
                    "--optional-base",
                    "--check-branch",
                    "main",
                ],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(blocked.returncode, 0)

            plan = repo / "plan.md"
            plan.write_text("## Goal\n\nPortable goal\n\n## Non-Goals\n\nNone\n", encoding="utf-8")
            goal_ctx = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(skills / "pr/scripts/pr_goal_context.py"),
                    "--branch",
                    "feat/portable",
                    "--plan",
                    str(plan),
                    "--output",
                    str(repo / "context.md"),
                ],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(goal_ctx.returncode, 0, goal_ctx.stderr)
            lock = repo / "temp/review-pr/feat-portable/.locked-goal"
            self.assertTrue(lock.is_file())
            self.assertEqual(lock.read_text(encoding="utf-8"), "Portable goal\n")
            self.assertFalse((skills / "temp").exists())

            msg = repo / "commit.txt"
            msg.write_text("infra(skills): add workflow skills\n", encoding="utf-8")
            cc = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(skills / "_mahjong/scripts/conventional_commits.py"),
                    "--message-file",
                    str(msg),
                ],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(cc.returncode, 0, cc.stdout + cc.stderr)

            host = subprocess.run(
                [
                    sys.executable,
                    "-I",
                    str(skills / "_mahjong/cli_extensions/pr_host.py"),
                    "--help",
                ],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(host.returncode, 0, host.stderr)


if __name__ == "__main__":
    unittest.main()
