export type LogPlatform = 'web' | 'electron' | 'rn';

export type LogSource =
  | 'renderer'
  | 'worker'
  | 'main'
  | 'preload'
  | 'utility'
  | 'engine'
  | 'browser-console'
  | 'pageerror'
  | 'cli';

export type LogLevel = 'debug' | 'info' | 'warn' | 'error';

export interface LogRecord {
  readonly ts: string;
  readonly seq: number;
  readonly sessionId: string;
  readonly platform: LogPlatform;
  readonly source: LogSource;
  readonly level: LogLevel;
  readonly category: string;
  readonly msg: string;
  readonly data?: Readonly<Record<string, unknown>>;
}

export interface LogAdapter {
  emit(record: LogRecord): void;
  flush?(): Promise<void>;
}

export interface LoggerPort {
  debug(category: string, msg: string, data?: Readonly<Record<string, unknown>>): void;
  info(category: string, msg: string, data?: Readonly<Record<string, unknown>>): void;
  warn(category: string, msg: string, data?: Readonly<Record<string, unknown>>): void;
  error(category: string, msg: string, data?: Readonly<Record<string, unknown>>): void;
}

export interface StructuredLoggerOptions {
  readonly sessionId: string;
  readonly platform: LogPlatform;
  readonly source: LogSource;
  readonly nowIso: () => string;
  readonly adapter: LogAdapter;
  readonly startSeq?: number;
}

const FORBIDDEN_LOG_KEYS: ReadonlySet<string> = new Set([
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

const MAX_SANITIZE_DEPTH = 5;
const MAX_SANITIZE_ARRAY_LEN = 64;

function sanitizeRecord(
  record: Readonly<Record<string, unknown>>,
  depth: number,
): Readonly<Record<string, unknown>> {
  const out: Record<string, unknown> = {};
  for (const [key, entry] of Object.entries(record)) {
    out[key] = FORBIDDEN_LOG_KEYS.has(key.toLowerCase())
      ? '[redacted]'
      : sanitizeValue(entry, depth + 1);
  }
  return out;
}

function sanitizeValue(value: unknown, depth: number): unknown {
  if (depth > MAX_SANITIZE_DEPTH) {
    return '[truncated]';
  }
  if (value === null || value === undefined) {
    return value;
  }
  if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
    return value;
  }
  if (Array.isArray(value)) {
    return value.slice(0, MAX_SANITIZE_ARRAY_LEN).map((item) => sanitizeValue(item, depth + 1));
  }
  if (value instanceof Date) {
    return Number.isNaN(value.getTime()) ? 'Invalid Date' : value.toISOString();
  }
  if (value instanceof Error) {
    const base: Record<string, unknown> = {
      name: value.name,
      message: value.message,
    };
    if (value.cause !== undefined) {
      base['cause'] = sanitizeValue(value.cause, depth + 1);
    }
    return base;
  }
  if (typeof value === 'object') {
    return sanitizeRecord(value as Readonly<Record<string, unknown>>, depth);
  }
  if (typeof value === 'symbol' || typeof value === 'bigint') {
    return value.toString();
  }
  return '[unserializable]';
}

/**
 * Strips any potentially privileged engine data (wall order, shuffle seeds, opponent concealed
 * hands, physical tile IDs) before an ordinary structured log record is emitted.
 */
export function sanitizeLogData(
  data: Readonly<Record<string, unknown>>,
): Readonly<Record<string, unknown>> {
  return sanitizeRecord(data, 0);
}

export function formatNdjsonLine(record: LogRecord): string {
  const safeRecord: LogRecord =
    record.data !== undefined ? { ...record, data: sanitizeLogData(record.data) } : record;
  return `${JSON.stringify(safeRecord)}\n`;
}

export function createStructuredLogger(options: StructuredLoggerOptions): LoggerPort {
  let seq = options.startSeq ?? 0;

  const log = (
    level: LogLevel,
    category: string,
    msg: string,
    data?: Readonly<Record<string, unknown>>,
  ): void => {
    seq += 1;
    const base: LogRecord = {
      ts: options.nowIso(),
      seq,
      sessionId: options.sessionId,
      platform: options.platform,
      source: options.source,
      level,
      category,
      msg,
    };
    const record: LogRecord =
      data !== undefined ? { ...base, data: sanitizeLogData(data) } : base;
    options.adapter.emit(record);
  };

  return {
    debug: (category, msg, data) => { log('debug', category, msg, data); },
    info: (category, msg, data) => { log('info', category, msg, data); },
    warn: (category, msg, data) => { log('warn', category, msg, data); },
    error: (category, msg, data) => { log('error', category, msg, data); },
  };
}

export function createNoopLogger(): LoggerPort {
  const noop = (): void => undefined;
  return {
    debug: noop,
    info: noop,
    warn: noop,
    error: noop,
  };
}
