"""Run the installed reviewer against an unrelated target repository."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SKILLS = Path(__file__).resolve().parents[3]


class GenericReviewTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name).resolve()
        self.git('init', '-q', '-b', 'trunk')
        self.git('config', 'user.name', 'Review Test')
        self.git('config', 'user.email', 'review@example.test')
        (self.repo / '.gitignore').write_text('temp/\n')
        (self.repo / 'file').write_text('one\n')
        self.git('add', '.gitignore', 'file')
        self.git('commit', '-qm', 'base')
        base = self.git('rev-parse', 'HEAD')
        self.git('update-ref', 'refs/remotes/origin/trunk', base)
        self.git('symbolic-ref', 'refs/remotes/origin/HEAD', 'refs/remotes/origin/trunk')
        self.git('checkout', '-qb', 'feature')
        (self.repo / 'file').write_text('two\n')
        (self.repo / 'docs/plans').mkdir(parents=True)
        (self.repo / 'docs/plans/work.md').write_text('# Target plan\n')
        self.git('add', 'file', 'docs/plans/work.md')
        self.git('commit', '-qm', 'feature')
        self.locks = self.repo / 'temp/review-pr/feature'
        self.locks.mkdir(parents=True)
        (self.locks / '.locked-goal').write_text('Deliver the requested behavior\n')
        (self.locks / '.locked-non-goals').write_text('None\n')

    def git(self, *args):
        return subprocess.check_output(['git', '-C', str(self.repo), *args], text=True).strip()

    def review(self, *args):
        return subprocess.run(
            [sys.executable, str(SKILLS / 'review-pr/scripts/review_round.py'), *args],
            cwd=self.repo, text=True, capture_output=True,
        )

    def test_review_pr_defaults_to_target_trunk_and_preserves_goal_locks(self):
        run = self.review('--reviewer', 'generic')
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn('BASE=refs/remotes/origin/trunk', run.stdout)
        self.assertEqual((self.locks / '.locked-goal').read_text(), 'Deliver the requested behavior\n')
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_review_pr_refuses_unignored_artifact_writes_and_preserves_locks(self):
        (self.repo / '.gitignore').write_text('')
        self.git('commit', '-qam', 'no temp ignore contract')
        run = self.review('--reviewer', 'unignored')
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn('ignored', run.stdout)
        self.assertFalse((self.locks / 'unignored').exists())
        self.assertEqual((self.locks / '.locked-goal').read_text(), 'Deliver the requested behavior\n')

    def test_review_pr_rejects_a_docs_plans_only_commit(self):
        self.git('checkout', '-qb', 'plan-only', 'origin/trunk')
        locks = self.repo / 'temp/review-pr/plan-only'
        locks.mkdir(parents=True)
        (locks / '.locked-goal').write_text('Deliver the requested behavior\n')
        (locks / '.locked-non-goals').write_text('None\n')
        (self.repo / 'docs/plans').mkdir(parents=True, exist_ok=True)
        (self.repo / 'docs/plans/work.md').write_text('# Plan only\n')
        self.git('add', 'docs/plans/work.md')
        self.git('commit', '-qm', 'plan only')
        run = self.review('--reviewer', 'plan-only')
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertNotIn('docs/plans/work.md', run.stdout)
        self.assertFalse((locks / 'plan-only/round-01/diff-snapshot.patch').exists())

    def test_review_pr_refuses_stale_origin_master_when_origin_head_is_missing(self):
        base = self.git('rev-parse', 'origin/trunk')
        self.git('update-ref', 'refs/remotes/origin/main', base)
        self.git('update-ref', 'refs/remotes/origin/master', self.git('rev-parse', 'HEAD~1'))
        self.git('symbolic-ref', '-d', 'refs/remotes/origin/HEAD')
        run = self.review('--reviewer', 'stale-default')
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn('origin default branch unavailable', run.stdout + run.stderr)
        self.assertNotIn('BASE=origin/master', run.stdout)

    def test_explicit_base_works_without_origin_default_and_preserves_pinned_head(self):
        self.git('symbolic-ref', '-d', 'refs/remotes/origin/HEAD')
        self.git('config', 'core.abbrev', '4')
        run = self.review('--base', 'origin/trunk')
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn('BASE=origin/trunk @ ' + self.git('rev-parse', '--short=7', 'origin/trunk'), run.stdout)
        self.assertIn('HEAD=' + self.git('rev-parse', '--short=7', 'HEAD'), run.stdout)

    def test_explicit_plan_preserves_spaces_and_excludes_dirty_plans(self):
        plan = 'docs/plans/new area/space plan.md'
        (self.repo / plan).parent.mkdir()
        (self.repo / plan).write_text(
            '## Goal\n\nDeliver the requested behavior\n\n## Non-Goals\n\nNone\n'
        )
        run = self.review('--plan', plan)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn(f'PLAN={plan}\n', run.stdout)
        self.assertIn('Uncommitted', run.stdout)
        snapshot = (self.locks / 'default/round-01/diff-snapshot.patch').read_text()
        self.assertNotIn('docs/plans/', snapshot)
        self.assertIn('+two', snapshot)

    def test_mismatched_plan_never_overwrites_a_changed_lock(self):
        goal = self.locks / '.locked-goal'
        goal.write_text('Revised goal\n')
        plan = 'docs/plans/work.md'
        (self.repo / plan).write_text('## Goal\nDeliver the requested behavior\n## Non-Goals\nNone\n')
        run = self.review('--plan', plan)
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn('does not match plan', run.stdout)
        self.assertEqual(goal.read_text(), 'Revised goal\n')
        self.assertFalse((self.locks / 'default').exists())

    def test_target_gate_is_never_run_by_the_prologue(self):
        (self.repo / '.mahjong').mkdir()
        (self.repo / '.mahjong/repo.toml').write_text('gate_command="touch gate-ran"\n')
        run = self.review()
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertFalse((self.repo / 'gate-ran').exists())

    def test_tracked_state_refuses_writes(self):
        self.git('add', '-f', 'temp/review-pr/feature/.locked-goal')
        run = self.review()
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn('tracked content', run.stdout)
        self.assertFalse((self.locks / 'default').exists())

    def test_branch_round_two_uses_only_committed_non_plan_changes(self):
        first = self.review('--reviewer', 'audit')
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        self.assertNotIn('SCOPE_', first.stdout)
        (self.locks / 'audit/round-01/review.md').write_text('completed review\n')
        (self.repo / 'file').write_text('three\n')
        (self.repo / 'plans').mkdir()
        (self.repo / 'plans/work.md').write_text('# Plan\n')
        self.git('add', 'file', 'plans/work.md')
        self.git('commit', '-qm', 'revision')
        (self.repo / 'file').write_text('dirty\n')
        second = self.review('--reviewer', 'audit')
        self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        self.assertIn('MODE=incremental', second.stdout)
        delta = (self.locks / 'audit/round-02/diff-delta.patch').read_text()
        self.assertIn('++three', delta)
        self.assertNotIn('plans/', delta)
        self.assertNotIn('dirty', delta)


if __name__ == '__main__':
    unittest.main()
