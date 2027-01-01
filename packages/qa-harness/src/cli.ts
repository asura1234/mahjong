import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

import {
  httpJsonRequest,
  spawnDetachedSession,
  stopSessionById,
  streamOrPrintLogs,
} from './cli-client.js';
import { runRegressionSuite } from './regression.js';
import { generateReportFromFiles } from './report.js';
import {
  listSessions,
  normalizeTarget,
  parseViewport,
  readSessionRecord,
  resolveActiveSession,
  sessionDirPath,
} from './session-store.js';
import type { LogFilterOptions, LogLevel, LogSource } from './types.js';

export interface ParsedCliArgs {
  readonly command: string;
  readonly positionals: readonly string[];
  readonly flags: Readonly<Record<string, string | boolean | readonly string[]>>;
}

const BOOLEAN_FLAGS = new Set([
  'json',
  'include-text',
  'keep-profile',
  'headed',
  'follow',
  'start',
]);

function readInputList(argv: readonly string[], startIndex: number): { readonly vals: string[]; readonly nextIndex: number } {
  const vals: string[] = [];
  let idx = startIndex;
  let peek = argv[idx + 1];
  while (peek !== undefined && !peek.startsWith('--')) {
    idx += 1;
    vals.push(peek);
    peek = argv[idx + 1];
  }
  return { vals, nextIndex: idx };
}

export function parseCliArgv(argv: readonly string[]): ParsedCliArgs {
  const command = argv[0] ?? 'help';
  const positionals: string[] = [];
  const flags: Record<string, string | boolean | string[]> = {};
  for (let i = 1; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === undefined) {
      continue;
    }
    if (!token.startsWith('--')) {
      positionals.push(token);
      continue;
    }
    const eq = token.indexOf('=');
    if (eq !== -1) {
      flags[token.slice(2, eq)] = token.slice(eq + 1);
      continue;
    }
    const key = token.slice(2);
    const next = argv[i + 1];
    if (BOOLEAN_FLAGS.has(key)) {
      flags[key] = true;
    } else if (key === 'inputs') {
      const { vals, nextIndex } = readInputList(argv, i);
      flags[key] = vals;
      i = nextIndex;
    } else if (next !== undefined) {
      flags[key] = next;
      i += 1;
    } else {
      flags[key] = true;
    }
  }
  return { command, positionals, flags };
}

function strFlag(flags: ParsedCliArgs['flags'], name: string): string | undefined {
  const v = flags[name];
  return typeof v === 'string' ? v : undefined;
}

export function buildLogFilter(flags: ParsedCliArgs['flags']): LogFilterOptions {
  const filter: {
    level?: LogLevel;
    minLevel?: LogLevel;
    sources?: readonly LogSource[];
    category?: string;
    grep?: string;
    since?: string;
    tail?: number;
    limit?: number;
  } = {};
  const level = strFlag(flags, 'level');
  if (level !== undefined) {
    filter.level = level as LogLevel;
  }
  const minLevel = strFlag(flags, 'min-level');
  if (minLevel !== undefined) {
    filter.minLevel = minLevel as LogLevel;
  }
  const src = strFlag(flags, 'source');
  if (src !== undefined) {
    filter.sources = src.split(',').map((s) => s.trim() as LogSource);
  }
  const category = strFlag(flags, 'category');
  if (category !== undefined) {
    filter.category = category;
  }
  const grep = strFlag(flags, 'grep');
  if (grep !== undefined) {
    filter.grep = grep;
  }
  const since = strFlag(flags, 'since');
  if (since !== undefined) {
    filter.since = since;
  }
  const tail = strFlag(flags, 'tail');
  if (tail !== undefined) {
    filter.tail = Number(tail);
  }
  const limit = strFlag(flags, 'limit');
  if (limit !== undefined) {
    filter.limit = Number(limit);
  }
  return filter;
}

type PayloadBuilder = (p: readonly string[], f: ParsedCliArgs['flags']) => Record<string, unknown>;

const PAYLOAD_BUILDERS: Readonly<Record<string, PayloadBuilder>> = {
  inspect: (_p, f) => ({ includeText: f['include-text'] === true }),
  'audit-text': () => ({}),
  load: (p, f) => ({
    ...(p[0] !== undefined ? { fixture: p[0] } : {}),
    ...(strFlag(f, 'seed') !== undefined ? { seed: Number(strFlag(f, 'seed')) } : {}),
    ...(strFlag(f, 'preset') !== undefined ? { preset: strFlag(f, 'preset') } : {}),
    ...(strFlag(f, 'position') !== undefined ? { position: strFlag(f, 'position') } : {}),
  }),
  tap: (p) => ({ tile: p[0] }),
  swap: (p) => ({ from: p[0], to: p[1] }),
  move: (p) => ({ tile: p[0], target: p[1] }),
  split: (p) => ({ gap: p[0] ?? '' }),
  merge: () => ({}),
  discard: (p, f) => ({
    tile: p[0],
    ...(strFlag(f, 'gesture') !== undefined ? { gesture: strFlag(f, 'gesture') } : {}),
  }),
  'swipe-discard': (p) => ({ tile: p[0] }),
  'drag-cancel': (p, f) => ({ tile: p[0], ...(strFlag(f, 'to') !== undefined ? { to: strFlag(f, 'to') } : {}) }),
  'drag-interrupt': (p, f) => ({ tile: p[0], by: strFlag(f, 'by') ?? 'escape' }),
  'press-over-overlay': (p, f) => ({ control: p[0], tile: strFlag(f, 'release-on-tile') ?? '1' }),
  'draw-gesture': (p) => ({ mode: p[0] ?? 'drag' }),
  'skip-animation': (p) => ({ mode: p[0] ?? 'click' }),
  action: (p) => ({ id: p[0] }),
  navigate: (p) => ({ route: p[0] }),
  setup: (_p, f) => ({ preset: strFlag(f, 'preset'), search: strFlag(f, 'search'), start: f['start'] === true }),
  undo: () => ({}),
  setting: (p, f) => ({ key: p[0], value: p[1], panel: strFlag(f, 'panel') ?? 'game' }),
  locale: (p) => ({ code: p[0] }),
  viewport: (p, f) => ({
    size: p[0],
    ...(strFlag(f, 'dpr') !== undefined ? { dpr: Number(strFlag(f, 'dpr')) } : {}),
  }),
  'view-mode': (p) => ({ mode: p[0] }),
  clock: (p) => ({ sub: p[0], ms: Number(p[1] ?? 0) }),
  network: (p) => ({ state: p[0] }),
  screenshot: (p, f) => ({ out: strFlag(f, 'out') ?? p[0] ?? `temp/qa/shot-${String(Date.now())}.png` }),
};

export function buildRpcPayload(parsed: ParsedCliArgs): Record<string, unknown> {
  const builder = Object.hasOwn(PAYLOAD_BUILDERS, parsed.command)
    ? PAYLOAD_BUILDERS[parsed.command]
    : undefined;
  return builder !== undefined ? builder(parsed.positionals, parsed.flags) : {};
}

function resolveLogFilePath(repoRoot: string, explicitId: string | undefined): string {
  if (explicitId !== undefined) {
    const rec = readSessionRecord(repoRoot, explicitId);
    if (rec !== null) {
      return rec.log_path;
    }
    return path.join(sessionDirPath(repoRoot, explicitId), 'logs', 'events.ndjson');
  }
  return resolveActiveSession(repoRoot).log_path;
}

function collectReportInputs(parsed: ParsedCliArgs): readonly string[] {
  const raw = parsed.flags['inputs'];
  if (Array.isArray(raw)) {
    return raw.filter((item): item is string => typeof item === 'string');
  }
  if (typeof raw === 'string') {
    return raw.split(',');
  }
  return parsed.positionals;
}

type LifecycleHandler = (
  repoRoot: string,
  parsed: ParsedCliArgs,
  write: (s: string) => void,
) => Promise<void>;

const LIFECYCLE_HANDLERS: Readonly<Record<string, LifecycleHandler>> = {
  start: async (repoRoot, parsed, write) => {
    const f = parsed.flags;
    const target = normalizeTarget(parsed.positionals[0] ?? 'web');
    const sessionId = strFlag(f, 'session') ?? `${target}-${String(Date.now())}`;
    const profileDir = strFlag(f, 'profile');
    const dpr = Number(strFlag(f, 'dpr') ?? '2');
    const record = await spawnDetachedSession({
      repoRoot,
      sessionId,
      target,
      ...(profileDir !== undefined ? { profileDir } : {}),
      keepProfile: f['keep-profile'] === true,
      viewport: parseViewport(strFlag(f, 'viewport')),
      dpr: Number.isFinite(dpr) && dpr > 0 ? dpr : 2,
      headless: f['headed'] !== true,
    });
    write(`${JSON.stringify(record, null, 2)}\n`);
  },
  list: (repoRoot, _parsed, write) => {
    write(`${JSON.stringify({ sessions: listSessions(repoRoot, true) }, null, 2)}\n`);
    return Promise.resolve();
  },
  stop: async (repoRoot, parsed, write) => {
    const id = parsed.positionals[0] ?? strFlag(parsed.flags, 'session');
    if (id === undefined) {
      throw new Error('Provide session id: stop <id>');
    }
    write(`${JSON.stringify(await stopSessionById(repoRoot, id), null, 2)}\n`);
  },
  logs: async (repoRoot, parsed, write) => {
    const f = parsed.flags;
    const explicitId = parsed.positionals[0] ?? strFlag(f, 'session');
    const logPath = resolveLogFilePath(repoRoot, explicitId);
    await streamOrPrintLogs(logPath, buildLogFilter(f), {
      json: f['json'] === true,
      follow: f['follow'] === true,
      write,
    });
  },
  report: (_repoRoot, parsed, write) => {
    const outPath = strFlag(parsed.flags, 'out') ?? 'temp/qa/report.html';
    const summary = generateReportFromFiles(collectReportInputs(parsed), outPath);
    write(`${JSON.stringify(summary, null, 2)}\n`);
    return Promise.resolve();
  },
  regression: async (repoRoot, parsed, write) => {
    const f = parsed.flags;
    const targetRaw = strFlag(f, 'target') ?? parsed.positionals[0] ?? 'web';
    const caseId = strFlag(f, 'case');
    const outDir = strFlag(f, 'out-dir');
    const summary = await runRegressionSuite({
      repoRoot,
      targetRaw,
      ...(caseId !== undefined ? { caseId } : {}),
      ...(outDir !== undefined ? { outDir } : {}),
    });
    write(`${JSON.stringify(summary, null, 2)}\n`);
    if (!summary.ok) {
      process.exitCode = 1;
    }
  },
};

async function handleLifecycleCommands(
  repoRoot: string,
  parsed: ParsedCliArgs,
  write: (s: string) => void,
): Promise<boolean> {
  const handler = Object.hasOwn(LIFECYCLE_HANDLERS, parsed.command)
    ? LIFECYCLE_HANDLERS[parsed.command]
    : undefined;
  if (handler === undefined) {
    return false;
  }
  await handler(repoRoot, parsed, write);
  return true;
}

export async function runQaCli(
  argv: readonly string[],
  repoRoot: string = process.cwd(),
  write: (s: string) => void = (s) => {
    process.stdout.write(s);
  },
): Promise<void> {
  const parsed = parseCliArgv(argv);
  if (await handleLifecycleCommands(repoRoot, parsed, write)) {
    return;
  }
  const session = resolveActiveSession(repoRoot, strFlag(parsed.flags, 'session'));
  const result = await httpJsonRequest<unknown>(session.control_port, 'POST', '/cmd', {
    command: parsed.command,
    args: buildRpcPayload(parsed),
  });
  write(`${JSON.stringify(result, null, 2)}\n`);
}

/* v8 ignore start -- CLI entrypoint bootstrap */
function isDirectCliEntrypoint(): boolean {
  const entry = process.argv[1];
  if (entry === undefined || entry.length === 0) {
    return false;
  }
  const resolved = path.resolve(entry);
  try {
    return import.meta.url === pathToFileURL(fs.realpathSync(resolved)).href;
  } catch {
    return import.meta.url === pathToFileURL(resolved).href;
  }
}

if (isDirectCliEntrypoint()) {
  const repoRoot = process.env['MAHJONG_REPO_ROOT'] ?? process.cwd();
  void runQaCli(process.argv.slice(2), repoRoot).catch((error: unknown) => {
    const msg = error instanceof Error ? error.message : String(error);
    process.stderr.write(`qa-harness error: ${msg}\n`);
    process.exit(1);
  });
}
/* v8 ignore stop */
