// @vitest-environment node

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { build } from 'esbuild';
import type { Page } from 'playwright';
import { afterEach, describe, expect, it } from 'vitest';

import {
  allocateFreePort,
  createNdjsonFileAdapter,
  createSessionLogWriter,
  dispatchDaemonCommand,
  isProcessAlive,
  listSessions,
  runQaCli,
  sessionDirPath,
  stopSessionById,
  streamOrPrintLogs,
  writeSessionRecord,
  type SessionRecord,
} from '../src/index.js';

const tempDirs: string[] = [];
const spawnedChildren: ChildProcess[] = [];

function makeTempDir(prefix: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  tempDirs.push(dir);
  return dir;
}

function spawnSleeper(): ChildProcess {
  const child = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 30000)'], {
    stdio: 'ignore',
  });
  spawnedChildren.push(child);
  return child;
}

function makeSessionRecord(
  repoRoot: string,
  overrides: Partial<SessionRecord> & { readonly session_id: string },
): SessionRecord {
  const sessionDir = path.join(repoRoot, 'temp', 'sessions', overrides.session_id);
  return {
    target: 'web',
    commit_sha: 'abc123456789',
    pid: process.pid,
    app_pid: null,
    control_port: 1,
    app_port: null,
    profile_dir: path.join(sessionDir, 'profile'),
    log_path: path.join(sessionDir, 'logs', 'events.ndjson'),
    viewport: { width: 1440, height: 900 },
    dpr: 2,
    keep_profile: false,
    started_at: '2027-01-01T00:00:00.000Z',
    ...overrides,
  };
}

afterEach(() => {
  while (spawnedChildren.length > 0) {
    const child = spawnedChildren.pop();
    if (child?.pid !== undefined && isProcessAlive(child.pid)) {
      try {
        process.kill(child.pid, 'SIGKILL');
      } catch {
        // Already exited.
      }
    }
  }
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('qa-harness CLI, client, dispatch, and session-store behavioral checks', () => {
  it('executes_cli_entrypoint_when_bundle_path_contains_spaces', async () => {
    const pkgDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
    const dir = makeTempDir('qa-cli-space-');
    const bundlePath = path.join(dir, 'dir with space', 'cli.mjs');
    fs.mkdirSync(path.dirname(bundlePath), { recursive: true });

    await build({
      entryPoints: [path.join(pkgDir, 'src/cli.ts')],
      outfile: bundlePath,
      bundle: true,
      platform: 'node',
      format: 'esm',
      target: 'node22',
      external: ['playwright', 'playwright-core', 'electron'],
    });

    const stdout = execFileSync(process.execPath, [bundlePath, 'list', '--json'], {
      encoding: 'utf8',
      env: { ...process.env, MAHJONG_REPO_ROOT: dir },
    });
    expect(stdout.trim().length).toBeGreaterThan(0);
    expect(JSON.parse(stdout)).toEqual({ sessions: [] });
  });

  it('rejects_dot_and_dotdot_session_ids_in_session_dir_path', () => {
    const repo = makeTempDir('qa-sess-traversal-');
    expect(() => sessionDirPath(repo, '..')).toThrow(/Invalid session id/);
    expect(() => sessionDirPath(repo, '.')).toThrow(/Invalid session id/);
  });

  it(
    'falls_back_to_sigterm_when_stop_control_endpoint_hangs',
    async () => {
      const repo = makeTempDir('qa-stop-hang-');
      const port = await allocateFreePort();
      const server = http.createServer((_req, _res) => {
        // Intentionally never respond to simulate a wedged daemon control server.
      });
      await new Promise<void>((resolve) => server.listen(port, '127.0.0.1', () => { resolve(); }));

      const sleeper = spawnSleeper();
      expect(sleeper.pid).toBeDefined();
      writeSessionRecord(
        repo,
        makeSessionRecord(repo, {
          session_id: 'hung-daemon',
          pid: sleeper.pid ?? 0,
          control_port: port,
        }),
      );

      let timeoutHandle: ReturnType<typeof setTimeout> | undefined;
      try {
        const outcome = await Promise.race([
          stopSessionById(repo, 'hung-daemon').then(() => 'stopped'),
          new Promise<string>((resolve) => {
            timeoutHandle = setTimeout(() => { resolve('timed_out'); }, 6500);
          }),
        ]);
        expect(outcome).toBe('stopped');
        expect(isProcessAlive(sleeper.pid ?? 0)).toBe(false);
      } finally {
        if (timeoutHandle !== undefined) {
          clearTimeout(timeoutHandle);
        }
        server.closeAllConnections();
        await new Promise<void>((resolve) => server.close(() => { resolve(); }));
      }
    },
    15_000,
  );

  it('terminates_orphaned_app_pid_when_daemon_already_exited', async () => {
    const repo = makeTempDir('qa-orphan-app-');
    const appChild = spawnSleeper();
    expect(appChild.pid).toBeDefined();

    writeSessionRecord(
      repo,
      makeSessionRecord(repo, {
        session_id: 'el-orphan',
        target: 'electron',
        pid: 999_999,
        app_pid: appChild.pid ?? null,
      }),
    );

    await stopSessionById(repo, 'el-orphan');
    expect(isProcessAlive(appChild.pid ?? 0)).toBe(false);
  });

  it('preserves_double_dash_prefixed_grep_values_in_cli_logs', async () => {
    const repo = makeTempDir('qa-grep-dash-');
    const logPath = path.join(repo, 'temp', 'sessions', 's1', 'logs', 'events.ndjson');
    const writer = createSessionLogWriter('s1', 'electron', createNdjsonFileAdapter(logPath));
    writer.write('cli', 'info', 'launch', 'spawned with --background flag');
    writer.write('cli', 'info', 'other', 'unrelated routine message');

    const output: string[] = [];
    await runQaCli(['logs', 's1', '--grep', '--background', '--json'], repo, (s) => output.push(s));
    const joined = output.join('');
    expect(joined).toContain('--background');
    expect(joined).not.toContain('unrelated routine message');
  });

  it('preserves_concurrent_log_lines_appended_during_follow_initial_emit', async () => {
    const repo = makeTempDir('qa-follow-race-');
    const logPath = path.join(repo, 'events.ndjson');
    const writer = createSessionLogWriter('s1', 'web', createNdjsonFileAdapter(logPath));
    writer.write('cli', 'info', 'boot', 'first-line');

    const sigtermBefore = process.listenerCount('SIGTERM');
    const emitted: string[] = [];
    let appendedDuringEmit = false;

    const followPromise = streamOrPrintLogs(
      logPath,
      {},
      {
        json: true,
        follow: true,
        write: (line) => {
          emitted.push(line);
          if (!appendedDuringEmit) {
            appendedDuringEmit = true;
            writer.write('cli', 'info', 'race', 'appended-during-initial-emit');
          }
        },
      },
    );

    await new Promise((r) => setTimeout(r, 350));
    process.emit('SIGINT', 'SIGINT');
    await followPromise;

    while (process.listenerCount('SIGTERM') > sigtermBefore) {
      const listeners = process.listeners('SIGTERM');
      const leaked = listeners[listeners.length - 1];
      if (leaked !== undefined) {
        process.off('SIGTERM', leaked as (...args: unknown[]) => void);
      }
    }

    expect(emitted.join('')).toContain('appended-during-initial-emit');
  });

  it('removes_unused_signal_listener_when_follow_exits', async () => {
    const repo = makeTempDir('qa-follow-sig-');
    const logPath = path.join(repo, 'events.ndjson');
    const writer = createSessionLogWriter('s1', 'web', createNdjsonFileAdapter(logPath));
    writer.write('cli', 'info', 'boot', 'line-1');

    const sigtermBefore = process.listenerCount('SIGTERM');
    const followPromise = streamOrPrintLogs(logPath, {}, { json: true, follow: true, write: () => undefined });

    await new Promise((r) => setTimeout(r, 100));
    process.emit('SIGINT', 'SIGINT');
    await followPromise;

    const sigtermAfter = process.listenerCount('SIGTERM');
    while (process.listenerCount('SIGTERM') > sigtermBefore) {
      const listeners = process.listeners('SIGTERM');
      const leaked = listeners[listeners.length - 1];
      if (leaked !== undefined) {
        process.off('SIGTERM', leaked as (...args: unknown[]) => void);
      }
    }

    expect(sigtermAfter).toBe(sigtermBefore);
  });

  it('skips_stray_non_session_subdirectories_when_listing_sessions', () => {
    const repo = makeTempDir('qa-stray-dir-');
    writeSessionRecord(repo, makeSessionRecord(repo, { session_id: 'valid-s1' }));
    fs.mkdirSync(path.join(repo, 'temp', 'sessions', 'notes backup'), { recursive: true });

    const sessions = listSessions(repo, true);
    expect(sessions.map((s) => s.session_id)).toEqual(['valid-s1']);
  });

  it('rejects_object_prototype_keys_in_daemon_dispatch', async () => {
    const repo = makeTempDir('qa-proto-dispatch-');
    const session = makeSessionRecord(repo, { session_id: 's1' });
    const fakePage = {} as unknown as Page;

    await expect(dispatchDaemonCommand(fakePage, session, 'toString', {})).rejects.toThrow(
      /Unknown command/,
    );
  });

  it('rejects_object_prototype_keys_in_cli_lifecycle_dispatch', async () => {
    const repo = makeTempDir('qa-proto-cli-');
    await expect(runQaCli(['toString'], repo, () => undefined)).rejects.toThrow();
  });
});
