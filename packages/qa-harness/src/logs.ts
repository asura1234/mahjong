import fs from 'node:fs';
import path from 'node:path';

import { MAX_LOG_ARRAY_LEN, MAX_LOG_SANITIZE_DEPTH, MS_PER_SECOND } from './constants.js';
import type {
  LogAdapter,
  LogFilterOptions,
  LogLevel,
  LogPlatform,
  LogSource,
  NdjsonLogRecord,
} from './types.js';

const LEVEL_RANK: Readonly<Record<LogLevel, number>> = {
  debug: 0,
  info: 1,
  warn: 2,
  error: 3,
};

const REDACTED_KEYS = new Set([
  'wall_order',
  'wall_remaining',
  'wall_tiles',
  'wall',
  'deal_seed',
  'shuffle_seed',
  'rng_seed',
  'seed',
  'concealed_hands',
  'concealed_hand',
  'concealed_tiles',
  'opponent_hands',
  'private_hand',
  'god_seats',
  'physical_tile_id',
  'physical_id',
  'seat_states',
  'rng',
]);

const REDACTED_SENTINELS = new Set(['[redacted]', '[REDACTED]', '[truncated]']);

const MSG_LEAK_RE = new RegExp(
  `"(${[...REDACTED_KEYS].join('|')})"\\s*:\\s*(?!null\\b|"?\\[(?:redacted|REDACTED|truncated)\\]"?)(?:\\[|\\{|"|-?\\d|true|false)`,
  'gi',
);

function sanitizeValue(value: unknown, depth: number): unknown {
  if (depth > MAX_LOG_SANITIZE_DEPTH) {
    return '[truncated]';
  }
  if (value === null || value === undefined) {
    return value;
  }
  if (Array.isArray(value)) {
    return value.slice(0, MAX_LOG_ARRAY_LEN).map((item) => sanitizeValue(item, depth + 1));
  }
  if (typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      if (REDACTED_KEYS.has(k.toLowerCase())) {
        out[k] = '[redacted]';
      } else {
        out[k] = sanitizeValue(v, depth + 1);
      }
    }
    return out;
  }
  return value;
}

export function sanitizeLogData(
  data: Readonly<Record<string, unknown>> | undefined,
): Readonly<Record<string, unknown>> | undefined {
  if (data === undefined) {
    return undefined;
  }
  return sanitizeValue(data, 0) as Readonly<Record<string, unknown>>;
}

function sanitizeLogRecord(record: NdjsonLogRecord): NdjsonLogRecord {
  const sanitized = sanitizeLogData(record.data);
  if (sanitized === undefined) {
    return {
      ts: record.ts,
      seq: record.seq,
      sessionId: record.sessionId,
      platform: record.platform,
      source: record.source,
      level: record.level,
      category: record.category,
      msg: record.msg,
    };
  }
  return { ...record, data: sanitized };
}

export function formatNdjsonRecord(record: NdjsonLogRecord): string {
  return `${JSON.stringify(sanitizeLogRecord(record))}\n`;
}

export function createNdjsonFileAdapter(logPath: string): LogAdapter {
  let ensured = false;
  return {
    emit: (record: NdjsonLogRecord) => {
      if (!ensured) {
        fs.mkdirSync(path.dirname(logPath), { recursive: true });
        ensured = true;
      }
      fs.appendFileSync(logPath, formatNdjsonRecord(record), 'utf8');
    },
  };
}

export function createMemoryLogAdapter(sink: NdjsonLogRecord[]): LogAdapter {
  return {
    emit: (record: NdjsonLogRecord) => {
      sink.push(sanitizeLogRecord(record));
    },
  };
}

export interface SessionLogWriter {
  write(
    source: LogSource,
    level: LogLevel,
    category: string,
    msg: string,
    data?: Readonly<Record<string, unknown>>,
  ): NdjsonLogRecord;
  appendRaw(record: NdjsonLogRecord): void;
  getLineCount(): number;
}

export function createSessionLogWriter(
  sessionId: string,
  platform: LogPlatform,
  adapter: LogAdapter,
  nowIso: () => string = () => new Date().toISOString(),
): SessionLogWriter {
  let seq = 0;
  let lines = 0;

  return {
    write: (source, level, category, msg, data) => {
      seq += 1;
      lines += 1;
      const base: NdjsonLogRecord = {
        ts: nowIso(),
        seq,
        sessionId,
        platform,
        source,
        level,
        category,
        msg,
        ...(data !== undefined ? { data } : {}),
      };
      const clean = sanitizeLogRecord(base);
      adapter.emit(clean);
      return clean;
    },
    appendRaw: (record) => {
      seq = Number.isFinite(record.seq) ? Math.max(seq + 1, record.seq) : seq + 1;
      lines += 1;
      const sid = record.sessionId.length > 0 ? record.sessionId : sessionId;
      adapter.emit(sanitizeLogRecord({ ...record, seq, sessionId: sid }));
    },
    getLineCount: () => lines,
  };
}

export function parseNdjsonLines(raw: string): NdjsonLogRecord[] {
  const out: NdjsonLogRecord[] = [];
  for (const line of raw.split('\n')) {
    const trimmed = line.trim();
    if (trimmed.length === 0) {
      continue;
    }
    try {
      const parsed = JSON.parse(trimmed) as Partial<NdjsonLogRecord>;
      if (typeof parsed.ts === 'string' && typeof parsed.msg === 'string') {
        out.push(parsed as NdjsonLogRecord);
      }
    } catch {
      // Ignore partial/malformed trailing lines during concurrent writes.
    }
  }
  return out;
}

export function readLogRecords(logPath: string): NdjsonLogRecord[] {
  if (!fs.existsSync(logPath)) {
    return [];
  }
  return parseNdjsonLines(fs.readFileSync(logPath, 'utf8'));
}

function parseSincePredicate(
  since: string,
  nowMs: number,
): (record: NdjsonLogRecord) => boolean {
  if (/^\d+$/.test(since)) {
    const minSeq = Number(since);
    return (r) => r.seq >= minSeq;
  }
  const dur = /^(\d+)(ms|s|m|h)$/.exec(since);
  if (dur !== null) {
    const unitMs: Readonly<Record<string, number>> = {
      ms: 1,
      s: 1000,
      m: 60_000,
      h: 3_600_000,
    };
    const amount = Number(dur[1]);
    const mult = unitMs[dur[2] ?? 's'] ?? MS_PER_SECOND;
    const cutoff = nowMs - amount * mult;
    return (r) => Date.parse(r.ts) >= cutoff;
  }
  const isoCutoff = Date.parse(since);
  if (Number.isFinite(isoCutoff)) {
    return (r) => Date.parse(r.ts) >= isoCutoff;
  }
  return () => true;
}

function buildGrepMatcher(pattern: string): (text: string) => boolean {
  try {
    const rx = new RegExp(pattern, 'i');
    return (text) => rx.test(text);
  } catch {
    const lower = pattern.toLowerCase();
    return (text) => text.toLowerCase().includes(lower);
  }
}

export function filterLogRecords(
  records: readonly NdjsonLogRecord[],
  options: LogFilterOptions,
): NdjsonLogRecord[] {
  const sinceFn =
    options.since !== undefined
      ? parseSincePredicate(options.since, options.nowMs ?? Date.now())
      : null;
  const grepFn = options.grep !== undefined ? buildGrepMatcher(options.grep) : null;
  const sourceSet = options.sources !== undefined ? new Set(options.sources) : null;

  let filtered = records.filter((rec) => {
    if (options.level !== undefined && rec.level !== options.level) {
      return false;
    }
    if (options.minLevel !== undefined && LEVEL_RANK[rec.level] < LEVEL_RANK[options.minLevel]) {
      return false;
    }
    if (sourceSet !== null && !sourceSet.has(rec.source)) {
      return false;
    }
    if (options.category !== undefined && rec.category !== options.category) {
      return false;
    }
    if (sinceFn !== null && !sinceFn(rec)) {
      return false;
    }
    if (grepFn !== null) {
      const hay = `${rec.category} ${rec.msg} ${rec.data !== undefined ? JSON.stringify(rec.data) : ''}`;
      if (!grepFn(hay)) {
        return false;
      }
    }
    return true;
  });

  if (options.tail !== undefined && options.tail >= 0) {
    filtered = options.tail === 0 ? [] : filtered.slice(-options.tail);
  }
  if (options.limit !== undefined && options.limit >= 0) {
    filtered = filtered.slice(0, options.limit);
  }
  return filtered;
}

export function formatConciseLogLine(record: NdjsonLogRecord): string {
  const dataStr =
    record.data !== undefined && Object.keys(record.data).length > 0
      ? ` ${JSON.stringify(record.data)}`
      : '';
  return `[${record.ts}] #${String(record.seq)} ${record.level.toUpperCase()} ${record.platform}/${record.source} ${record.category}: ${record.msg}${dataStr}`;
}

function collectDataLeaks(
  value: unknown,
  seq: number,
  leaks: string[],
  depth = 0,
): void {
  if (depth > MAX_LOG_SANITIZE_DEPTH || value === null || value === undefined || typeof value !== 'object') {
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      collectDataLeaks(item, seq, leaks, depth + 1);
    }
    return;
  }
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    const lowered = key.toLowerCase();
    if (REDACTED_KEYS.has(lowered)) {
      const safe =
        entry === null || (typeof entry === 'string' && REDACTED_SENTINELS.has(entry));
      if (!safe) {
        leaks.push(`seq=${String(seq)} leaked ${lowered}`);
      }
    } else {
      collectDataLeaks(entry, seq, leaks, depth + 1);
    }
  }
}

export function detectLogLeaks(records: readonly NdjsonLogRecord[]): string[] {
  const leaks: string[] = [];
  for (const rec of records) {
    if (rec.data !== undefined) {
      collectDataLeaks(rec.data, rec.seq, leaks, 0);
    }
    MSG_LEAK_RE.lastIndex = 0;
    let match = MSG_LEAK_RE.exec(rec.msg);
    while (match !== null) {
      const key = (match[1] ?? '').toLowerCase();
      leaks.push(`seq=${String(rec.seq)} leaked ${key} in msg`);
      match = MSG_LEAK_RE.exec(rec.msg);
    }
  }
  return leaks;
}
