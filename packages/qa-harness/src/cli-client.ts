import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  filterLogRecords,
  formatConciseLogLine,
  formatNdjsonRecord,
  readLogRecords,
} from './logs.js';
import {
  cleanupSessionMetadata,
  isProcessAlive,
  readSessionRecord,
  sessionDirPath,
} from './session-store.js';
import {
  DAEMON_POLL_INTERVAL_MS,
  DAEMON_READY_TIMEOUT_MS,
  DAEMON_STDERR_TAIL_CHARS,
  HTTP_ERROR_STATUS,
  LOG_FOLLOW_POLL_MS,
  STOP_POLL_INTERVAL_MS,
  STOP_TIMEOUT_MS,
} from './constants.js';
import type { DaemonLaunchConfig } from './daemon.js';
import type { LogFilterOptions, SessionRecord } from './types.js';

export function httpJsonRequest<T>(
  port: number,
  method: 'GET' | 'POST',
  urlPath: string,
  payload?: unknown,
): Promise<T> {
  return new Promise((resolve, reject) => {
    const body = payload !== undefined ? JSON.stringify(payload) : undefined;
    const req = http.request(
      {
        hostname: '127.0.0.1',
        port,
        path: urlPath,
        method,
        headers:
          body !== undefined
            ? {
                'Content-Type': 'application/json; charset=utf-8',
                'Content-Length': Buffer.byteLength(body),
              }
            : {},
      },
      (res) => {
        const chunks: Buffer[] = [];
        res.on('data', (c: Buffer) => chunks.push(c));
        res.on('end', () => {
          const text = Buffer.concat(chunks).toString('utf8');
          try {
            const parsed = JSON.parse(text) as {
              readonly ok?: boolean;
              readonly result?: T;
              readonly error?: string;
            };
            if (res.statusCode !== undefined && res.statusCode >= HTTP_ERROR_STATUS) {
              reject(new Error(parsed.error ?? `HTTP ${String(res.statusCode)}`));
              return;
            }
            resolve((parsed.result !== undefined ? parsed.result : parsed) as T);
          } catch (error: unknown) {
            reject(error instanceof Error ? error : new Error(text));
          }
        });
      },
    );
    req.on('error', reject);
    if (body !== undefined) {
      req.write(body);
    }
    req.end();
  });
}

async function waitForDaemonReady(
  config: DaemonLaunchConfig,
  childPid: number | undefined,
  stderrLog: string,
): Promise<SessionRecord> {
  const deadline = Date.now() + DAEMON_READY_TIMEOUT_MS;
  while (Date.now() < deadline) {
    const rec = readSessionRecord(config.repoRoot, config.sessionId);
    if (rec !== null && rec.pid === childPid) {
      try {
        await httpJsonRequest(rec.control_port, 'GET', '/health');
        return rec;
      } catch {
        // Wait for control HTTP server to finish listening.
      }
    }
    if (childPid !== undefined && !isProcessAlive(childPid)) {
      const detail = fs.existsSync(stderrLog)
        ? fs.readFileSync(stderrLog, 'utf8').slice(DAEMON_STDERR_TAIL_CHARS)
        : '';
      throw new Error(`Session daemon exited early.\n${detail}`);
    }
    await new Promise((r) => setTimeout(r, DAEMON_POLL_INTERVAL_MS));
  }
  throw new Error(`Timed out waiting for session "${config.sessionId}" to become ready`);
}

export async function spawnDetachedSession(config: DaemonLaunchConfig): Promise<SessionRecord> {
  const existing = readSessionRecord(config.repoRoot, config.sessionId);
  if (existing !== null && isProcessAlive(existing.pid)) {
    throw new Error(`Session "${config.sessionId}" is already running (pid ${String(existing.pid)})`);
  }

  const sDir = sessionDirPath(config.repoRoot, config.sessionId);
  fs.mkdirSync(path.join(sDir, 'logs'), { recursive: true });
  const stderrLog = path.join(sDir, 'logs', 'daemon-stderr.log');
  const outFd = fs.openSync(stderrLog, 'a');

  const currentDir = path.dirname(fileURLToPath(import.meta.url));
  const siblingDaemon = path.resolve(currentDir, 'daemon.mjs');
  const daemonEntry = fs.existsSync(siblingDaemon)
    ? siblingDaemon
    : path.resolve(currentDir, '..', 'dist', 'daemon.mjs');
  const encoded = Buffer.from(JSON.stringify(config), 'utf8').toString('base64');

  const child = spawn(process.execPath, [daemonEntry, encoded], {
    cwd: config.repoRoot,
    detached: true,
    stdio: ['ignore', outFd, outFd],
  });
  child.unref();
  fs.closeSync(outFd);

  return waitForDaemonReady(config, child.pid, stderrLog);
}

export async function stopSessionById(
  repoRoot: string,
  sessionId: string,
): Promise<{ readonly stopped: string; readonly pid: number }> {
  const rec = readSessionRecord(repoRoot, sessionId);
  if (rec === null) {
    throw new Error(`Unknown session "${sessionId}"`);
  }
  if (isProcessAlive(rec.pid)) {
    try {
      await httpJsonRequest(rec.control_port, 'POST', '/stop');
    } catch {
      try {
        process.kill(rec.pid, 'SIGTERM');
      } catch {
        // Process already exited.
      }
    }
    const deadline = Date.now() + STOP_TIMEOUT_MS;
    while (Date.now() < deadline && isProcessAlive(rec.pid)) {
      await new Promise((r) => setTimeout(r, STOP_POLL_INTERVAL_MS));
    }
    if (isProcessAlive(rec.pid)) {
      try {
        process.kill(rec.pid, 'SIGKILL');
      } catch {
        // Already gone.
      }
    }
  }
  cleanupSessionMetadata(repoRoot, rec);
  return { stopped: rec.session_id, pid: rec.pid };
}

export async function streamOrPrintLogs(
  logPath: string,
  filter: LogFilterOptions,
  options: { readonly json: boolean; readonly follow: boolean; readonly write: (s: string) => void },
): Promise<void> {
  const emit = (recs: ReturnType<typeof readLogRecords>): void => {
    for (const r of recs) {
      options.write(options.json ? formatNdjsonRecord(r) : `${formatConciseLogLine(r)}\n`);
    }
  };
  const initial = filterLogRecords(readLogRecords(logPath), filter);
  emit(initial);
  if (!options.follow) {
    return;
  }
  let seenCount = readLogRecords(logPath).length;
  const { tail: _tail, limit: _limit, ...followFilter } = filter;
  await new Promise<void>((resolve) => {
    const timer = setInterval(() => {
      const all = readLogRecords(logPath);
      if (all.length > seenCount) {
        const fresh = filterLogRecords(all.slice(seenCount), followFilter);
        seenCount = all.length;
        emit(fresh);
      }
    }, LOG_FOLLOW_POLL_MS);
    const finish = (): void => {
      clearInterval(timer);
      resolve();
    };
    process.once('SIGINT', finish);
    process.once('SIGTERM', finish);
  });
}
