"""Behavioral probes for worktree_remove.py session cleanup and symlink isolation."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "worktree_remove.py"


class WorktreeCloseSessionCleanupTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root / "main"
        self.target = self.root / "feature"
        self.bin = self.root / "bin"
        self.bin.mkdir()
        (self.bin / "git").symlink_to(shutil.which("git"))
        self.git("init", "-q", str(self.repo))
        (self.repo / ".gitignore").write_text("/temp/\n", encoding="utf-8")
        self.git("-C", str(self.repo), "add", ".gitignore")
        self.git(
            "-C", str(self.repo),
            "-c", "user.name=Test",
            "-c", "user.email=test@example.com",
            "commit", "-qm", "initial",
        )
        self.git("-C", str(self.repo), "worktree", "add", "-qb", "feature", str(self.target))
        self._write_empty_bus()

    @staticmethod
    def git(*args):
        return subprocess.run(["git", *args], check=True, capture_output=True, text=True)

    def _write_empty_bus(self):
        state = {"ok": True, "result": {"agents": []}, "error": None}
        cli = self.bin / "bus"
        cli.write_text(
            f"#!{sys.executable}\nimport sys\n"
            "assert sys.argv[1:] == ['state']\n"
            f"print({json.dumps(state)!r})\n",
            encoding="utf-8",
        )
        cli.chmod(0o755)

    def _spawn_sleeper(self) -> subprocess.Popen:
        proc = subprocess.Popen(
            [sys.executable, "-c", "import time; time.sleep(60)"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

        def _cleanup():
            if proc.poll() is None:
                proc.kill()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass

        self.addCleanup(_cleanup)
        return proc

    def _run_helper(self, *args):
        env = {
            k: v for k, v in os.environ.items()
            if not k.startswith(("BUS_", "HERDR_"))
        }
        env["PATH"] = str(self.bin)
        return subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "--repo", str(self.repo),
                "--worktree", str(self.target),
                "--session-cwd", str(self.repo),
                *args,
            ],
            cwd=self.repo,
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )

    def _write_session(self, base_dir: Path, session_id: str, pid: int, app_pid=None) -> Path:
        sdir = base_dir / "temp" / "sessions" / session_id
        logs_dir = sdir / "logs"
        logs_dir.mkdir(parents=True, exist_ok=True)
        log_file = logs_dir / "events.ndjson"
        log_file.write_text('{"seq":1,"msg":"session started"}\n', encoding="utf-8")
        record = {
            "session_id": session_id,
            "target": "electron" if app_pid is not None else "web",
            "pid": pid,
            "app_pid": app_pid,
            "log_path": str(log_file),
        }
        (sdir / "session.json").write_text(json.dumps(record), encoding="utf-8")
        return log_file

    def test_dirty_worktree_rejection_preserves_live_session_and_logs(self):
        """Without --force, a Git dirty-worktree rejection must not kill live sessions or wipe temp/sessions."""
        (self.target / "keep.txt").write_text("uncommitted work\n", encoding="utf-8")
        proc = self._spawn_sleeper()
        log_file = self._write_session(self.target, "qa-web", proc.pid)

        result = self._run_helper()

        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertTrue(self.target.is_dir())
        self.assertTrue((self.target / "keep.txt").exists())
        time.sleep(0.1)
        self.assertIsNone(
            proc.poll(),
            "live ./run session was terminated even though Git rejected worktree removal",
        )
        self.assertTrue(
            log_file.exists(),
            "temp/sessions logs were deleted even though Git rejected worktree removal",
        )

    def test_symlinked_temp_dir_does_not_kill_or_delete_external_sessions(self):
        """Symlinked temp/ inside a worktree must not kill or delete sessions outside the worktree."""
        main_proc = self._spawn_sleeper()
        main_log = self._write_session(self.repo, "main-qa", main_proc.pid)
        (self.target / "temp").symlink_to(self.repo / "temp", target_is_directory=True)

        result = self._run_helper("--force")

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(self.target.exists())
        time.sleep(0.1)
        self.assertIsNone(
            main_proc.poll(),
            "main checkout live session was killed through worktree's symlinked temp/ directory",
        )
        self.assertTrue(
            main_log.exists(),
            "main checkout temp/sessions directory was deleted through worktree's symlinked temp/",
        )

    def test_non_executable_run_file_falls_back_instead_of_aborting_removal(self):
        """A non-executable ./run file in the target worktree must not raise PermissionError and abort removal."""
        run_file = self.target / "run"
        run_file.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        run_file.chmod(0o644)
        proc = self._spawn_sleeper()
        self._write_session(self.target, "qa-web", proc.pid)

        result = self._run_helper("--force")

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(self.target.exists())
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.fail("live session process was left running after worktree removal")

    def test_orphaned_app_pid_is_stopped_when_daemon_pid_already_exited(self):
        """When a session daemon PID has died but Electron app_pid is still alive, removal must stop app_pid."""
        dead_proc = subprocess.Popen([sys.executable, "-c", "pass"])
        dead_proc.wait(timeout=5)
        orphan_app = self._spawn_sleeper()
        self._write_session(self.target, "qa-electron", dead_proc.pid, app_pid=orphan_app.pid)

        result = self._run_helper("--force")

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(self.target.exists())
        try:
            orphan_app.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.fail("orphaned Electron app_pid remained alive after worktree removal")


if __name__ == "__main__":
    unittest.main()
