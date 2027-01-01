import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

import {
  appendLogHealthCheck,
  createMemoryLogAdapter,
  createSessionLogWriter,
  detectLogLeaks,
  filterLogRecords,
  formatNdjsonRecord,
  generateReportFromFiles,
  sanitizeLogData,
  type NdjsonLogRecord,
  type QaShardReport,
  type ShardFinding,
  type ShardStepRecord,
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

describe('qa-harness logs, regression, and report behavioral probes', () => {
  it('redacts or truncates private keys nested past MAX_LOG_SANITIZE_DEPTH', () => {
    const deep = {
      l1: {
        l2: {
          l3: {
            l4: {
              l5: {
                l6: {
                  concealed_tiles: ['1w', '2w'],
                  wall_order: ['3w', '4w'],
                  shuffle_seed: 98765,
                },
              },
            },
          },
        },
      },
    };

    const sanitized = sanitizeLogData(deep);
    const serialized = JSON.stringify(sanitized);
    expect(serialized).not.toContain('98765');
    expect(serialized).not.toContain('1w');
  });

  it('formatNdjsonRecord does not crash on circular references in data', () => {
    const cyclic: Record<string, unknown> = { ok: true };
    cyclic['self'] = cyclic;
    const record: NdjsonLogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 's-cyclic',
      platform: 'web',
      source: 'renderer',
      level: 'info',
      category: 'debug',
      msg: 'cyclic payload',
      data: cyclic,
    };

    expect(() => formatNdjsonRecord(record)).not.toThrow();
  });

  it('detectLogLeaks catches JSON privacy leaks embedded in browser-console msg', () => {
    const consoleLeakRecord: NdjsonLogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 's-leak',
      platform: 'web',
      source: 'browser-console',
      level: 'info',
      category: 'console',
      msg: JSON.stringify({ concealed_tiles: ['1w', '2w'], wall_order: ['3w'], shuffle_seed: 42 }),
    };

    expect(detectLogLeaks([consoleLeakRecord]).length).toBeGreaterThan(0);
  });

  it('detectLogLeaks catches all REDACTED_KEYS and case-insensitive variants in record data', () => {
    const otherRedactedKeysRecord: NdjsonLogRecord = {
      ts: '2027-01-01T00:00:01.000Z',
      seq: 2,
      sessionId: 's-leak',
      platform: 'web',
      source: 'renderer',
      level: 'info',
      category: 'engine',
      msg: 'state dump',
      data: {
        opponent_hands: [['1w', '2w']],
        rng_seed: 12345,
        Concealed_Tiles: ['5p'],
      },
    };

    expect(detectLogLeaks([otherRedactedKeysRecord]).length).toBeGreaterThanOrEqual(3);
  });

  it('filterLogRecords returns an empty list when tail is 0', () => {
    const records: NdjsonLogRecord[] = [
      {
        ts: '2027-01-01T00:00:00.000Z',
        seq: 1,
        sessionId: 's-tail',
        platform: 'web',
        source: 'cli',
        level: 'info',
        category: 'session',
        msg: 'one',
      },
      {
        ts: '2027-01-01T00:00:01.000Z',
        seq: 2,
        sessionId: 's-tail',
        platform: 'web',
        source: 'cli',
        level: 'info',
        category: 'session',
        msg: 'two',
      },
    ];

    expect(filterLogRecords(records, { tail: 0 })).toEqual([]);
  });

  it('createSessionLogWriter.appendRaw emits monotonic session seq so --since <seq> keeps later renderer logs', () => {
    const sink: NdjsonLogRecord[] = [];
    const writer = createSessionLogWriter(
      's-seq',
      'web',
      createMemoryLogAdapter(sink),
      () => '2027-01-01T00:00:00.000Z',
    );

    writer.write('cli', 'info', 'session', 'starting');
    writer.write('worker', 'info', 'lifecycle', 'worker attached');
    writer.appendRaw({
      ts: '2027-01-01T00:00:01.000Z',
      seq: 1,
      sessionId: 's-seq',
      platform: 'web',
      source: 'renderer',
      level: 'info',
      category: 'ui',
      msg: 'renderer boot',
    });
    writer.write('cli', 'info', 'session', 'ready');

    const seqs = sink.map((r) => r.seq);
    expect(seqs).toEqual([1, 2, 3, 4]);
    const since2 = filterLogRecords(sink, { since: '2' });
    expect(since2.map((r) => r.msg)).toContain('renderer boot');
  });

  it('appendLogHealthCheck fails when the session log file is missing or contains zero records', () => {
    const dir = makeTempDir('qa-empty-log-');
    const missingLogPath = path.join(dir, 'events.ndjson');
    const steps: ShardStepRecord[] = [];
    const findings: ShardFinding[] = [];

    appendLogHealthCheck(missingLogPath, 's-missing', steps, findings);

    expect(steps).toHaveLength(1);
    expect(steps[0]?.status).toBe('FAIL');
  });

  it('generateReportFromFiles escapes seed and status badgeClass from shard JSON to prevent HTML injection', () => {
    const dir = makeTempDir('qa-xss-');
    const shardPath = path.join(dir, 'shard-web.json');
    const outPath = path.join(dir, 'report.html');
    const craftedShard = {
      run_id: 'r-xss',
      target: 'web',
      commit_sha: 'abc123',
      fixture: 'manual-sorting',
      seed: '</code><script>alert(1)</script><code>',
      ruleset: 'sichuan-xuezhan',
      settings: {},
      log_path: '',
      steps: [
        {
          step: 'Crafted step',
          command: './test inspect',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS"\tonclick="alert(2)',
        },
      ],
      findings: [],
    };
    fs.writeFileSync(shardPath, JSON.stringify(craftedShard), 'utf8');

    generateReportFromFiles([shardPath], outPath);
    const html = fs.readFileSync(outPath, 'utf8');
    expect(html).not.toContain('<script>alert(1)</script>');
    expect(html).not.toContain('onclick="alert(2)"');
  });

  it('generateReportFromFiles percent-encodes # and ? in relative media hrefs', () => {
    const dir = makeTempDir('qa-href-');
    const shardPath = path.join(dir, 'shard-web.json');
    const outPath = path.join(dir, 'report.html');
    const shard: QaShardReport = {
      run_id: 'r-href',
      target: 'web',
      commit_sha: 'abc123',
      fixture: 'case#1?v=2',
      seed: 1,
      ruleset: 'sichuan-xuezhan',
      settings: {},
      log_path: path.join(dir, 'logs', 'run#1.ndjson'),
      steps: [
        {
          step: 'Capture screenshot',
          command: './test screenshot',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS',
          screenshot: path.join(dir, 'screenshots', 'web-case#1?v=2.png'),
        },
      ],
      findings: [],
    };
    fs.writeFileSync(shardPath, JSON.stringify(shard), 'utf8');

    generateReportFromFiles([shardPath], outPath);
    const html = fs.readFileSync(outPath, 'utf8');
    expect(html).not.toContain('href="screenshots/web-case#1?v=2.png"');
    expect(html).not.toContain('href="logs/run#1.ndjson"');
    expect(html).toContain('screenshots/web-case%231%3Fv');
    expect(html).toContain('logs/run%231.ndjson');
  });

  it('generateReportFromFiles preserves #L line fragments on step log_ref while encoding filename # and ?', () => {
    const dir = makeTempDir('qa-href-frag-');
    const shardPath = path.join(dir, 'shard-web.json');
    const outPath = path.join(dir, 'report.html');
    const shard: QaShardReport = {
      run_id: 'r-frag',
      target: 'web',
      commit_sha: 'abc123',
      fixture: 'frag-check',
      seed: 1,
      ruleset: 'sichuan-xuezhan',
      settings: {},
      log_path: path.join(dir, 'logs', 'run#1.ndjson'),
      steps: [
        {
          step: 'Single line ref',
          command: './test inspect',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS',
          log_ref: `${path.join(dir, 'logs', 'shard-01-web.ndjson')}#L4`,
        },
        {
          step: 'Range line ref',
          command: './test inspect',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS',
          log_ref: `${path.join(dir, 'logs', 'shard-02-electron.ndjson')}#L1-L4`,
        },
        {
          step: 'Filename hash plus line ref',
          command: './test inspect',
          expected: 'ok',
          observed: 'ok',
          status: 'PASS',
          screenshot: path.join(dir, 'screenshots', 'web-case#1?v=2.png'),
          log_ref: `${path.join(dir, 'logs', 'run#1.ndjson')}#L4`,
        },
      ],
      findings: [],
    };
    fs.writeFileSync(shardPath, JSON.stringify(shard), 'utf8');

    generateReportFromFiles([shardPath], outPath);
    const html = fs.readFileSync(outPath, 'utf8');
    expect(html).toContain('href="logs/shard-01-web.ndjson#L4"');
    expect(html).toContain('href="logs/shard-02-electron.ndjson#L1-L4"');
    expect(html).toContain('href="logs/run%231.ndjson#L4"');
    expect(html).not.toContain('%23L4');
    expect(html).not.toContain('%23L1-L4');
    expect(html).toContain('href="screenshots/web-case%231%3Fv%3D2.png"');
    expect(html).toContain('href="logs/run%231.ndjson"');
  });
});
