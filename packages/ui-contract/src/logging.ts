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
  'wall',
  'deal_seed',
  'shuffle_seed',
  'seed',
  'concealed_hands',
  'opponent_hands',
  'god_seats',
  'physical_tile_id',
  'physical_id',
  'seat_states',
  'rng',
]);

function sanitizeValue(value: unknown, depth: number): unknown {
  if (depth > 5) {
    return '[truncated]';
  }
  if (value === null || value === undefined) {
    return value;
  }
  if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
    return value;
  }
  if (Array.isArray(value)) {
    return value.slice(0, 64).map((item) => sanitizeValue(item, depth + 1));
  }
  if (typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value)) {
      if (FORBIDDEN_LOG_KEYS.has(key.toLowerCase())) {
        out[key] = '[redacted]';
      } else {
        out[key] = sanitizeValue(entry, depth + 1);
      }
    }
    return out;
  }
  return String(value);
}

/**
 * Strips any potentially privileged engine data (wall order, shuffle seeds, opponent concealed
 * hands, physical tile IDs) before an ordinary structured log record is emitted.
 */
export function sanitizeLogData(
  data: Readonly<Record<string, unknown>>,
): Readonly<Record<string, unknown>> {
  const sanitized = sanitizeValue(data, 0);
  if (sanitized !== null && typeof sanitized === 'object' && !Array.isArray(sanitized)) {
    return sanitized as Readonly<Record<string, unknown>>;
  }
  return {};
}

export function formatNdjsonLine(record: LogRecord): string {
  return `${JSON.stringify(record)}\n`;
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
    debug: (category, msg, data) => log('debug', category, msg, data),
    info: (category, msg, data) => log('info', category, msg, data),
    warn: (category, msg, data) => log('warn', category, msg, data),
    error: (category, msg, data) => log('error', category, msg, data),
  };
}

export function createNoopLogger(): LoggerPort {
  const noop = (): void => {};
  return {
    debug: noop,
    info: noop,
    warn: noop,
    error: noop,
  };
}
