import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

import { VIEWPORT_MAX_H, VIEWPORT_MAX_W, VIEWPORT_MIN_H, VIEWPORT_MIN_W } from './constants.js';
import type { QaTarget, SessionRecord, ViewportSize } from './types.js';

export function normalizeTarget(raw: string): QaTarget {
  const lowered = raw.trim().toLowerCase();
  if (lowered === 'web') {
    return 'web';
  }
  if (lowered === 'electron' || lowered === 'macos') {
    return 'electron';
  }
  throw new Error(`Unsupported target: ${raw} (expected web, electron, or macos)`);
}

export function parseViewport(raw: string | undefined): ViewportSize {
  if (raw === undefined || raw.trim().length === 0) {
    return { width: 1440, height: 900 };
  }
  const match = /^(\d+)x(\d+)$/i.exec(raw.trim());
  if (match === null) {
    throw new Error(`Invalid viewport "${raw}" (expected <W>x<H>, e.g. 1440x900)`);
  }
  const width = Number(match[1]);
  const height = Number(match[2]);
  if (
    width < VIEWPORT_MIN_W ||
    height < VIEWPORT_MIN_H ||
    width > VIEWPORT_MAX_W ||
    height > VIEWPORT_MAX_H
  ) {
    throw new Error(`Viewport out of supported bounds: ${raw}`);
  }
  return { width, height };
}

export function allocateFreePort(host = '127.0.0.1'): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on('error', reject);
    server.listen(0, host, () => {
      const addr = server.address();
      if (addr === null || typeof addr === 'string') {
        server.close(() => { reject(new Error('Failed to allocate free TCP port')); });
        return;
      }
      const { port } = addr;
      server.close(() => { resolve(port); });
    });
  });
}

export function readGitCommitSha(repoRoot: string): string {
  try {
    return execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], {
      cwd: repoRoot,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
  } catch {
    return 'unknown';
  }
}

function isValidSessionId(sessionId: string): boolean {
  return sessionId !== '.' && sessionId !== '..' && /^[A-Za-z0-9._-]+$/.test(sessionId);
}

function sessionsRootDir(repoRoot: string): string {
  return path.join(repoRoot, 'temp', 'sessions');
}

export function sessionDirPath(repoRoot: string, sessionId: string): string {
  if (!isValidSessionId(sessionId)) {
    throw new Error(`Invalid session id "${sessionId}"`);
  }
  return path.join(sessionsRootDir(repoRoot), sessionId);
}

function sessionMetaPath(repoRoot: string, sessionId: string): string {
  return path.join(sessionDirPath(repoRoot, sessionId), 'session.json');
}

export function isProcessAlive(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) {
    return false;
  }
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

export function writeSessionRecord(repoRoot: string, record: SessionRecord): void {
  const dir = sessionDirPath(repoRoot, record.session_id);
  fs.mkdirSync(dir, { recursive: true });
  const target = sessionMetaPath(repoRoot, record.session_id);
  const tmp = `${target}.tmp`;
  fs.writeFileSync(tmp, `${JSON.stringify(record, null, 2)}\n`, 'utf8');
  fs.renameSync(tmp, target);
}

export function readSessionRecord(repoRoot: string, sessionId: string): SessionRecord | null {
  const metaFile = sessionMetaPath(repoRoot, sessionId);
  if (!fs.existsSync(metaFile)) {
    return null;
  }
  try {
    return JSON.parse(fs.readFileSync(metaFile, 'utf8')) as SessionRecord;
  } catch {
    return null;
  }
}

export function listSessions(repoRoot: string, onlyLive = true): SessionRecord[] {
  const root = sessionsRootDir(repoRoot);
  if (!fs.existsSync(root)) {
    return [];
  }
  const entries = fs.readdirSync(root, { withFileTypes: true });
  const records: SessionRecord[] = [];
  for (const entry of entries) {
    if (!entry.isDirectory() || !isValidSessionId(entry.name)) {
      continue;
    }
    const rec = readSessionRecord(repoRoot, entry.name);
    if (rec === null) {
      continue;
    }
    if (!onlyLive || isProcessAlive(rec.pid)) {
      records.push(rec);
    }
  }
  return records.sort((a, b) => a.session_id.localeCompare(b.session_id));
}

export function resolveActiveSession(repoRoot: string, explicitId?: string): SessionRecord {
  if (explicitId !== undefined && explicitId.trim().length > 0) {
    const rec = readSessionRecord(repoRoot, explicitId.trim());
    if (rec === null || !isProcessAlive(rec.pid)) {
      throw new Error(`Session "${explicitId}" is not running`);
    }
    return rec;
  }
  const live = listSessions(repoRoot, true);
  if (live.length === 0) {
    throw new Error('No active session found. Start one with ./run start <web|electron> first.');
  }
  if (live.length > 1) {
    const ids = live.map((s) => s.session_id).join(', ');
    throw new Error(
      `Multiple active sessions (${ids}); pass --session <id> to disambiguate.`,
    );
  }
  const single = live[0];
  if (single === undefined) {
    throw new Error('No active session found.');
  }
  return single;
}

export function cleanupSessionMetadata(repoRoot: string, record: SessionRecord): void {
  const metaFile = sessionMetaPath(repoRoot, record.session_id);
  if (fs.existsSync(metaFile)) {
    fs.rmSync(metaFile, { force: true });
  }
  if (!record.keep_profile && fs.existsSync(record.profile_dir)) {
    const defaultProfile = path.join(sessionDirPath(repoRoot, record.session_id), 'profile');
    if (path.resolve(record.profile_dir) === path.resolve(defaultProfile)) {
      fs.rmSync(record.profile_dir, { recursive: true, force: true });
    }
  }
}
