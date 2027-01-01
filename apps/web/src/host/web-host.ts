import { createWebWorkerEngineBridge } from '@mahjong/engine-bridge';
import {
  createOpfsGameStorage,
  type OpfsDirectoryHandleLike,
} from '@mahjong/game-storage';
import {
  createStructuredLogger,
  formatNdjsonLine,
  type ClockPort,
  type FixtureId,
  type IdGeneratorPort,
  type LogAdapter,
  type LogRecord,
  type MahjongHostBindings,
} from '@mahjong/ui-contract';

declare global {
  interface Window {
    __MAHJONG_LOGS__?: LogRecord[];
  }
}

export interface WebHostBundle {
  readonly host: MahjongHostBindings;
  readonly getRecordedLogs: () => readonly LogRecord[];
}

function createBrowserClock(): ClockPort {
  return {
    nowMs: () => Date.now(),
    nowIso: () => new Date().toISOString(),
  };
}

function createBrowserIdGen(): IdGeneratorPort {
  let seq = 0;
  return {
    nextId: (prefix: string) => {
      seq += 1;
      return `${prefix}-${String(Date.now())}-${String(seq)}`;
    },
  };
}

function isLogEnvelope(value: unknown): value is { readonly __mahjong_log__: LogRecord } {
  return value !== null && typeof value === 'object' && '__mahjong_log__' in value;
}

export function createWebHostBindings(): WebHostBundle {
  const clock = createBrowserClock();
  const idGen = createBrowserIdGen();
  const params = new URLSearchParams(window.location.search);
  const sessionId = params.get('sessionId') ?? idGen.nextId('web-session');
  const fixtureParam = params.get('fixture');
  const seedParam = params.get('seed');

  const records: LogRecord[] = [];
  window.__MAHJONG_LOGS__ = records;

  const logAdapter: LogAdapter = {
    emit: (record: LogRecord) => {
      records.push(record);
      // Single justified console sink for Playwright NDJSON capture into temp/sessions/<id>/logs/events.ndjson.
      // eslint-disable-next-line no-console
      console.info(`[MAHJONG_NDJSON]${formatNdjsonLine(record).trimEnd()}`);
    },
  };

  const logger = createStructuredLogger({
    sessionId,
    platform: 'web',
    source: 'renderer',
    nowIso: clock.nowIso,
    adapter: logAdapter,
  });

  const worker = new Worker(new URL('../worker/engine.worker.ts', import.meta.url), {
    type: 'module',
  });
  worker.addEventListener('message', (event: MessageEvent<unknown>) => {
    if (isLogEnvelope(event.data)) {
      logAdapter.emit(event.data.__mahjong_log__);
    }
  });

  const engine = createWebWorkerEngineBridge(worker, logger);
  const storage = createOpfsGameStorage(async () => {
    if (typeof navigator === 'undefined' || navigator.storage === undefined) {
      return null;
    }
    const maybeGetDir = (
      navigator.storage as StorageManager & {
        getDirectory?: () => Promise<OpfsDirectoryHandleLike>;
      }
    ).getDirectory;
    if (typeof maybeGetDir !== 'function') {
      return null;
    }
    return maybeGetDir.call(navigator.storage);
  }, logger);

  const parsedSeed = seedParam !== null ? Number(seedParam) : undefined;
  const host: MahjongHostBindings = {
    platform: 'web',
    sessionId,
    engine,
    storage,
    clock,
    idGen,
    logger,
    logAdapter,
    ...(fixtureParam !== null && fixtureParam.length > 0
      ? { initialFixtureId: fixtureParam as FixtureId }
      : {}),
    ...(parsedSeed !== undefined && Number.isFinite(parsedSeed) ? { initialSeed: parsedSeed } : {}),
  };

  return {
    host,
    getRecordedLogs: () => records,
  };
}
