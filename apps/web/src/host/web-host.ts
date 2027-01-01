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
  const rawSessionId = params.get('sessionId')?.trim() ?? '';
  const sessionId = rawSessionId.length > 0 ? rawSessionId : idGen.nextId('web-session');
  const fixtureParam = params.get('fixture')?.trim() ?? '';
  const seedParam = params.get('seed')?.trim() ?? '';

  const records: LogRecord[] = [];
  window.__MAHJONG_LOGS__ = records;

  const logAdapter: LogAdapter = {
    emit: (record: LogRecord) => {
      records.push(record);
      // eslint-disable-next-line no-console -- single justified sink for Playwright NDJSON capture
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

  const worker = new Worker(new URL('./engine.worker.ts', import.meta.url), {
    type: 'module',
  });
  worker.addEventListener('message', (event: MessageEvent<unknown>) => {
    if (isLogEnvelope(event.data)) {
      logAdapter.emit({
        ...event.data.__mahjong_log__,
        sessionId,
      });
    }
  });

  const engine = createWebWorkerEngineBridge(worker, logger);
  const storage = createOpfsGameStorage(async () => {
    if (typeof navigator === 'undefined') {
      return null;
    }
    const navStorage = navigator.storage as
      | (StorageManager & {
          getDirectory?: () => Promise<OpfsDirectoryHandleLike>;
        })
      | undefined;
    if (navStorage === undefined || typeof navStorage.getDirectory !== 'function') {
      return null;
    }
    return (await navStorage.getDirectory()) as unknown as OpfsDirectoryHandleLike;
  }, logger);

  const parsedSeed =
    /^\d+$/.test(seedParam) && Number.isSafeInteger(Number(seedParam))
      ? Number(seedParam)
      : undefined;
  const host: MahjongHostBindings = {
    platform: 'web',
    sessionId,
    engine,
    storage,
    clock,
    idGen,
    logger,
    logAdapter,
    ...(fixtureParam.length > 0 ? { initialFixtureId: fixtureParam as FixtureId } : {}),
    ...(parsedSeed !== undefined ? { initialSeed: parsedSeed } : {}),
  };

  return {
    host,
    getRecordedLogs: () => records,
  };
}
