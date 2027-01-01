import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

import {
  allocateFreePort,
  cleanupSessionMetadata,
  createMemoryLogAdapter,
  createNdjsonFileAdapter,
  createSessionLogWriter,
  detectLogLeaks,
  filterLogRecords,
  formatConciseLogLine,
  formatNdjsonRecord,
  generateReportFromFiles,
  isProcessAlive,
  listSessions,
  normalizeTarget,
  parseNdjsonLines,
  parseViewport,
  readGitCommitSha,
  readLogRecords,
  readSessionRecord,
  resolveActiveSession,
  sanitizeLogData,
  startStaticWebServer,
  writeSessionRecord,
  type NdjsonLogRecord,
  type QaShardReport,
  type SessionRecord,
} from '../src/index.js';

const tempDirs: string[] = [];

function makeTempDir(prefix: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('qa-harness universal NDJSON logs, session store, static server, and HTML report', () => {
  it('sanitizes private fields, writes NDJSON, filters across all flags, and detects leaks', () => {
    const dir = makeTempDir('qa-logs-');
    const logPath = path.join(dir, 'logs', 'events.ndjson');
    expect(readLogRecords(logPath)).toEqual([]);

    const mem: NdjsonLogRecord[] = [];
    const memWriter = createSessionLogWriter('s1', 'rn', createMemoryLogAdapter(mem), () => '2027-01-01T00:00:00.000Z');
    memWriter.write('renderer', 'info', 'hand', 'updated', {
      concealed_tiles: ['1w', '2w'],
      wall_order: [1, 2, 3],
      shuffle_seed: 999,
      safe: [1, { nested_ok: true }],
    });
    expect(mem).toHaveLength(1);
    expect(mem[0]?.data?.['concealed_tiles']).toBe('[redacted]');
    expect(mem[0]?.data?.['wall_order']).toBe('[redacted]');
    expect(mem[0]?.data?.['shuffle_seed']).toBe('[redacted]');
    expect(sanitizeLogData(undefined)).toBeUndefined();

    const fileAdapter = createNdjsonFileAdapter(logPath);
    let tsIdx = 0;
    const timestamps = [
      '2027-01-01T00:00:00.000Z',
      '2027-01-01T00:00:10.000Z',
      '2027-01-01T00:00:50.000Z',
      '2027-01-01T00:01:00.000Z',
    ];
    const writer = createSessionLogWriter(
      'sess-a',
      'web',
      fileAdapter,
      () => timestamps[tsIdx++] ?? '2027-01-01T00:01:05.000Z',
    );
    writer.write('renderer', 'debug', 'paint', 'frame 1');
    writer.write('worker', 'info', 'engine', 'discard committed', { seat: 0 });
    writer.write('browser-console', 'warn', 'console', 'slow frame');
    writer.write('pageerror', 'error', 'uncaught', 'boom timeout');
    writer.appendRaw({
      ts: '2027-01-01T00:01:02.000Z',
      seq: 10,
      sessionId: '',
      platform: 'web',
      source: 'cli',
      level: 'info',
      category: 'session',
      msg: 'raw append',
    });
    expect(writer.getLineCount()).toBe(5);

    fs.appendFileSync(logPath, 'not-valid-json\n{"only":"partial"}\n', 'utf8');
    const loaded = readLogRecords(logPath);
    expect(loaded).toHaveLength(5);
    expect(parseNdjsonLines('')).toEqual([]);

    expect(filterLogRecords(loaded, { level: 'warn' })).toHaveLength(1);
    expect(filterLogRecords(loaded, { minLevel: 'warn' })).toHaveLength(2);
    expect(filterLogRecords(loaded, { sources: ['worker', 'pageerror'] })).toHaveLength(2);
    expect(filterLogRecords(loaded, { category: 'engine' })).toHaveLength(1);
    expect(filterLogRecords(loaded, { grep: 'timeout' })).toHaveLength(1);
    expect(filterLogRecords(loaded, { grep: '[invalid-regex' })).toHaveLength(0);
    expect(filterLogRecords(loaded, { since: '3' }).length).toBeGreaterThanOrEqual(2);
    const nowMs = Date.parse('2027-01-01T00:01:05.000Z');
    expect(filterLogRecords(loaded, { since: '20s', nowMs })).toHaveLength(3);
    expect(filterLogRecords(loaded, { since: '500ms', nowMs })).toHaveLength(0);
    expect(filterLogRecords(loaded, { since: '2m', nowMs })).toHaveLength(5);
    expect(filterLogRecords(loaded, { since: '1h', nowMs })).toHaveLength(5);
    expect(filterLogRecords(loaded, { since: '2027-01-01T00:00:55.000Z' })).toHaveLength(2);
    expect(filterLogRecords(loaded, { since: 'not-a-date' })).toHaveLength(5);
    expect(filterLogRecords(loaded, { tail: 2 })).toHaveLength(2);
    expect(filterLogRecords(loaded, { limit: 1 })).toHaveLength(1);

    const firstRec = loaded[1];
    expect(firstRec).toBeDefined();
    if (firstRec !== undefined) {
      expect(formatConciseLogLine(firstRec)).toContain('INFO web/worker engine');
      expect(formatNdjsonRecord(firstRec)).toContain('"seq":2');
    }
    expect(detectLogLeaks(loaded)).toEqual([]);

    const leaky: NdjsonLogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 99,
      sessionId: 's',
      platform: 'web',
      source: 'renderer',
      level: 'info',
      category: 'bad',
      msg: 'oops',
      data: { wall_remaining: ['1w'], shuffle_seed: 42 },
    };
    expect(detectLogLeaks([leaky]).length).toBe(2);
  });

  it('manages isolated sessions, dynamic ports, ambiguity refusal, and profile cleanup', async () => {
    expect(normalizeTarget('web')).toBe('web');
    expect(normalizeTarget('electron')).toBe('electron');
    expect(normalizeTarget('macos')).toBe('electron');
    expect(() => normalizeTarget('android')).toThrow();

    expect(parseViewport(undefined)).toEqual({ width: 1440, height: 900 });
    expect(parseViewport('1280x720')).toEqual({ width: 1280, height: 720 });
    expect(() => parseViewport('bad')).toThrow();
    expect(() => parseViewport('100x100')).toThrow();

    const p1 = await allocateFreePort();
    const p2 = await allocateFreePort();
    expect(p1).toBeGreaterThan(0);
    expect(p2).toBeGreaterThan(0);
    expect(readGitCommitSha(process.cwd()).length).toBeGreaterThan(0);
    expect(readGitCommitSha(os.tmpdir())).toBe('unknown');

    expect(isProcessAlive(process.pid)).toBe(true);
    expect(isProcessAlive(-1)).toBe(false);
    expect(isProcessAlive(999_999_999)).toBe(false);

    const repo = makeTempDir('qa-sessions-');
    expect(listSessions(repo)).toEqual([]);
    expect(() => resolveActiveSession(repo)).toThrow(/No active session/);

    const profA = path.join(repo, 'temp', 'sessions', 's-a', 'profile');
    fs.mkdirSync(profA, { recursive: true });
    const recA: SessionRecord = {
      session_id: 's-a',
      target: 'web',
      commit_sha: 'abc123',
      pid: process.pid,
      app_pid: null,
      control_port: p1,
      app_port: p2,
      profile_dir: profA,
      log_path: path.join(repo, 'temp', 'sessions', 's-a', 'logs', 'events.ndjson'),
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: false,
      started_at: '2027-01-01T00:00:00.000Z',
    };
    writeSessionRecord(repo, recA);
    expect(readSessionRecord(repo, 's-a')?.session_id).toBe('s-a');
    expect(resolveActiveSession(repo).session_id).toBe('s-a');
    expect(resolveActiveSession(repo, 's-a').session_id).toBe('s-a');
    expect(() => resolveActiveSession(repo, 'missing')).toThrow(/not running/);

    const recB: SessionRecord = {
      ...recA,
      session_id: 's-b',
      target: 'electron',
      keep_profile: true,
      profile_dir: path.join(repo, 'temp', 'sessions', 's-b', 'profile'),
    };
    fs.mkdirSync(recB.profile_dir, { recursive: true });
    writeSessionRecord(repo, recB);

    expect(listSessions(repo)).toHaveLength(2);
    // Refuses ambiguity when >1 session is live and --session is omitted!
    expect(() => resolveActiveSession(repo)).toThrow(/Multiple active sessions/);

    cleanupSessionMetadata(repo, recA);
    expect(fs.existsSync(profA)).toBe(false);
    cleanupSessionMetadata(repo, recB);
    expect(fs.existsSync(recB.profile_dir)).toBe(true);
  });

  it('serves static Web dist assets with proper MIME types and generates merged offline HTML reports', async () => {
    const dist = makeTempDir('qa-static-');
    await expect(startStaticWebServer(dist, 0)).rejects.toThrow(/Web bundle not found/);

    fs.writeFileSync(path.join(dist, 'index.html'), '<h1>Mahjong</h1>', 'utf8');
    fs.writeFileSync(path.join(dist, 'mod.wasm'), Buffer.from([0, 97, 115, 109]));
    const server = await startStaticWebServer(dist, 0);
    try {
      const resHtml = await fetch(`${server.url}/`);
      expect(resHtml.status).toBe(200);
      expect(await resHtml.text()).toContain('Mahjong');

      const resWasm = await fetch(`${server.url}/mod.wasm`);
      expect(resWasm.headers.get('content-type')).toContain('application/wasm');

      const resFallback = await fetch(`${server.url}/unknown-route`);
      expect(resFallback.status).toBe(200);
    } finally {
      await server.close();
    }

    const reportDir = makeTempDir('qa-report-');
    const shardWeb: QaShardReport = {
      run_id: 'r1',
      target: 'web',
      commit_sha: '5ca9f45',
      fixture: 'manual-sorting',
      seed: 1001,
      ruleset: 'sichuan-xuezhan',
      settings: { viewport: '1440x900' },
      log_path: path.join(reportDir, 'logs', 'web.ndjson'),
      steps: [
        {
          step: 'Swap 1 2',
          command: './test swap 1 2',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS',
          screenshot: path.join(reportDir, 'screenshots', 'w.png'),
          trace: path.join(reportDir, 'traces', 'w.zip'),
          log_ref: path.join(reportDir, 'logs', 'web.ndjson'),
        },
      ],
      findings: [{ severity: 'warn', title: 'Sample', detail: 'Details <ok>' }],
    };
    const shardEl: QaShardReport = {
      ...shardWeb,
      target: 'electron',
      steps: [{ step: 'Discard', command: './test discard 1', expected: 'ok', observed: 'fail', status: 'FAIL' }],
      findings: [],
    };
    const pWeb = path.join(reportDir, 'shard-web.json');
    const pEl = path.join(reportDir, 'shard-electron.json');
    fs.writeFileSync(pWeb, JSON.stringify(shardWeb));
    fs.writeFileSync(pEl, JSON.stringify(shardEl));

    const outHtml = path.join(reportDir, 'report.html');
    const summary = generateReportFromFiles([pWeb, pEl], outHtml);
    expect(summary.shard_count).toBe(2);
    expect(summary.counts.web.PASS).toBe(1);
    expect(summary.counts.electron.FAIL).toBe(1);
    const html = fs.readFileSync(outHtml, 'utf8');
    expect(html).toContain('screenshots/w.png');
    expect(html).toContain('traces/w.zip');
    expect(html).toContain('logs/web.ndjson');

    // Empty shards & steps without media links.
    const emptyOut = path.join(reportDir, 'empty-report.html');
    const emptyRes = generateReportFromFiles([], emptyOut);
    expect(emptyRes.shard_count).toBe(0);
    expect(fs.readFileSync(emptyOut, 'utf8')).toContain('unknown');

    const noMediaShard = path.join(reportDir, 'no-media.json');
    fs.writeFileSync(
      noMediaShard,
      JSON.stringify({
        run_id: 'r-nm',
        target: 'web',
        commit_sha: 'abc',
        fixture: 'f',
        seed: 7,
        ruleset: 'sichuan-xuezhan',
        settings: {},
        log_path: '',
        steps: [{ step: 's', command: 'c', expected: 'e', observed: 'o', status: 'PASS' }],
        findings: [],
      }),
      'utf8',
    );
    const nmOut = path.join(reportDir, 'nm-report.html');
    generateReportFromFiles([noMediaShard], nmOut);
    expect(fs.readFileSync(nmOut, 'utf8')).toContain('—');

    // Static server edge cases: unknown mime, SPA fallback, traversal 404, missing dist rejection.
    const emptyDist = path.join(reportDir, 'empty-dist');
    fs.mkdirSync(emptyDist, { recursive: true });
    await expect(startStaticWebServer(emptyDist, 0)).rejects.toThrow(/Web bundle not found/);

    const dist2 = path.join(reportDir, 'dist2');
    fs.mkdirSync(dist2, { recursive: true });
    fs.writeFileSync(path.join(dist2, 'index.html'), '<h1>ok</h1>', 'utf8');
    fs.writeFileSync(path.join(dist2, 'blob.bin'), 'raw', 'utf8');
    const srv = await startStaticWebServer(dist2, 0);
    try {
      const r1 = await fetch(`${srv.url}/`);
      expect(await r1.text()).toContain('<h1>ok</h1>');
      const r2 = await fetch(`${srv.url}/blob.bin`);
      expect(r2.headers.get('content-type')).toContain('application/octet-stream');
      const r3 = await fetch(`${srv.url}/spa/route?x=1`);
      expect(await r3.text()).toContain('<h1>ok</h1>');
      const r4Status = await new Promise<number>((resolve, reject) => {
        http
          .get(
            { hostname: '127.0.0.1', port: srv.port, path: '/%2e%2e/%2e%2e/etc/passwd' },
            (res) => {
              res.resume();
              resolve(res.statusCode ?? 0);
            },
          )
          .on('error', reject);
      });
      expect(r4Status).toBe(404);
    } finally {
      await srv.close();
    }

    // Session store edge cases: invalid id, non-positive pid, stray files & corrupt session.json.
    expect(() => readSessionRecord(reportDir, 'bad/id')).toThrow(/Invalid session id/);
    expect(isProcessAlive(0)).toBe(false);
    const sessionsDir = path.join(reportDir, 'temp', 'sessions');
    fs.mkdirSync(path.join(sessionsDir, 'corrupt-s'), { recursive: true });
    fs.writeFileSync(path.join(sessionsDir, 'stray.txt'), 'x', 'utf8');
    fs.writeFileSync(path.join(sessionsDir, 'corrupt-s', 'session.json'), '{bad', 'utf8');
    expect(readSessionRecord(reportDir, 'corrupt-s')).toBeNull();
    expect(listSessions(reportDir, false)).toEqual([]);
    expect(html).toContain('&lt;ok&gt;');
  });
});
