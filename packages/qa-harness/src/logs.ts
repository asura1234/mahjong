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
  'concealed_tiles',
  'concealed_hand',
  'wall_remaining',
  'wall_order',
  'wall_tiles',
  'shuffle_seed',
  'rng_seed',
  'opponent_hands',
  'private_hand',
]);

function sanitizeValue(value: unknown, depth: number): unknown {
  if (depth > MAX_LOG_SANITIZE_DEPTH || value === null || value === undefined) {
    return value;
  }
  if (Array.isArray(value)) {
    return value.slice(0, MAX_LOG_ARRAY_LEN).map((item) => sanitizeValue(item, depth + 1));
  }
  if (typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      if (REDACTED_KEYS.has(k.toLowerCase())) {
        out[k] = '[REDACTED]';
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

export function sanitizeLogRecord(record: NdjsonLogRecord): NdjsonLogRecord {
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
      seq = Math.max(seq + 1, record.seq);
      lines += 1;
      const sid = record.sessionId.length > 0 ? record.sessionId : sessionId;
      adapter.emit(sanitizeLogRecord({ ...record, sessionId: sid }));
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
    filtered = filtered.slice(-options.tail);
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

export function detectLogLeaks(records: readonly NdjsonLogRecord[]): string[] {
  const leaks: string[] = [];
  const leakPatterns: readonly (readonly [string, RegExp])[] = [
    ['wall_remaining', /"wall_remaining"\s*:\s*\[/],
    ['wall_order', /"wall_order"\s*:\s*\[/],
    ['shuffle_seed', /"shuffle_seed"\s*:\s*\d+/],
    ['concealed_tiles', /"concealed_tiles"\s*:\s*\[/],
  ];
  for (const rec of records) {
    const serialized = JSON.stringify(rec);
    for (const [label, rx] of leakPatterns) {
      if (rx.test(serialized)) {
        leaks.push(`seq=${String(rec.seq)} leaked ${label}`);
      }
    }
  }
  return leaks;
}
