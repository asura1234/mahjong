import {
  createStructuredLogger,
  type ClockPort,
  type EngineHostPort,
  type FixtureId,
  type IdGeneratorPort,
  type LogAdapter,
  type LogRecord,
  type MahjongHostBindings,
  type StorageHostPort,
} from '@mahjong/ui-contract';

interface ElectronPreloadBridge {
  readonly invokeEngine: (method: string, payload?: unknown) => Promise<unknown>;
  readonly invokeStorage: (method: string, payload?: unknown) => Promise<unknown>;
  readonly getLaunchInfo: () => Promise<{
    readonly sessionId: string;
    readonly fixtureId: string | null;
    readonly seed: number | null;
  }>;
  readonly emitLog: (record: LogRecord) => void;
}

declare global {
  interface Window {
    mahjongElectron?: ElectronPreloadBridge;
    __MAHJONG_LOGS__?: LogRecord[];
  }
}

export interface ElectronHostBundle {
  readonly host: MahjongHostBindings;
  readonly getRecordedLogs: () => readonly LogRecord[];
}

export async function createElectronHostBindings(): Promise<ElectronHostBundle> {
  const bridge = window.mahjongElectron;
  if (bridge === undefined) {
    throw new Error('Electron preload bridge (window.mahjongElectron) is unavailable');
  }

  const info = await bridge.getLaunchInfo();
  const records: LogRecord[] = [];
  window.__MAHJONG_LOGS__ = records;

  const clock: ClockPort = {
    nowMs: () => Date.now(),
    nowIso: () => new Date().toISOString(),
  };
  let idSeq = 0;
  const idGen: IdGeneratorPort = {
    nextId: (prefix: string) => {
      idSeq += 1;
      return `${prefix}-${String(Date.now())}-${String(idSeq)}`;
    },
  };

  const logAdapter: LogAdapter = {
    emit: (record: LogRecord) => {
      records.push(record);
      bridge.emitLog(record);
    },
  };

  const logger = createStructuredLogger({
    sessionId: info.sessionId,
    platform: 'electron',
    source: 'renderer',
    nowIso: clock.nowIso,
    adapter: logAdapter,
  });

  const engine: EngineHostPort = {
    engineVersion: () => bridge.invokeEngine('engineVersion') as ReturnType<EngineHostPort['engineVersion']>,
    listPresets: () => bridge.invokeEngine('listPresets') as ReturnType<EngineHostPort['listPresets']>,
    presetSummary: (id) => bridge.invokeEngine('presetSummary', id) as ReturnType<EngineHostPort['presetSummary']>,
    listFixtures: () => bridge.invokeEngine('listFixtures') as ReturnType<EngineHostPort['listFixtures']>,
    newGame: (req) => bridge.invokeEngine('newGame', req) as ReturnType<EngineHostPort['newGame']>,
    loadReplay: (req) => bridge.invokeEngine('loadReplay', req) as ReturnType<EngineHostPort['loadReplay']>,
    loadPosition: (req) => bridge.invokeEngine('loadPosition', req) as ReturnType<EngineHostPort['loadPosition']>,
    loadFixture: (req) => bridge.invokeEngine('loadFixture', req) as ReturnType<EngineHostPort['loadFixture']>,
    seatView: () => bridge.invokeEngine('seatView') as ReturnType<EngineHostPort['seatView']>,
    godView: () => bridge.invokeEngine('godView') as ReturnType<EngineHostPort['godView']>,
    visibleSince: (reset) =>
      bridge.invokeEngine('visibleSince', reset) as ReturnType<EngineHostPort['visibleSince']>,
    classifyAction: (action) =>
      bridge.invokeEngine('classifyAction', action) as ReturnType<EngineHostPort['classifyAction']>,
    submitAction: (req) =>
      bridge.invokeEngine('submitAction', req) as ReturnType<EngineHostPort['submitAction']>,
    rearrange: (req) =>
      bridge.invokeEngine('rearrange', req) as ReturnType<EngineHostPort['rearrange']>,
    expireHuman: (req) =>
      bridge.invokeEngine('expireHuman', req) as ReturnType<EngineHostPort['expireHuman']>,
    stepBots: (req) =>
      bridge.invokeEngine('stepBots', req) as ReturnType<EngineHostPort['stepBots']>,
    undo: (req) => bridge.invokeEngine('undo', req) as ReturnType<EngineHostPort['undo']>,
    exportReplay: () =>
      bridge.invokeEngine('exportReplay') as ReturnType<EngineHostPort['exportReplay']>,
    dispose: () => bridge.invokeEngine('dispose') as ReturnType<EngineHostPort['dispose']>,
  };

  const storage: StorageHostPort = {
    listGames: () => bridge.invokeStorage('listGames') as ReturnType<StorageHostPort['listGames']>,
    loadGame: (id) => bridge.invokeStorage('loadGame', id) as ReturnType<StorageHostPort['loadGame']>,
    saveGame: (payload) =>
      bridge.invokeStorage('saveGame', payload) as ReturnType<StorageHostPort['saveGame']>,
    deleteGame: (id) =>
      bridge.invokeStorage('deleteGame', id) as ReturnType<StorageHostPort['deleteGame']>,
    rebuildIndex: () =>
      bridge.invokeStorage('rebuildIndex') as ReturnType<StorageHostPort['rebuildIndex']>,
  };

  const host: MahjongHostBindings = {
    platform: 'electron',
    sessionId: info.sessionId,
    engine,
    storage,
    clock,
    idGen,
    logger,
    logAdapter,
    ...(info.fixtureId !== null ? { initialFixtureId: info.fixtureId as FixtureId } : {}),
    ...(info.seed !== null ? { initialSeed: info.seed } : {}),
  };

  return {
    host,
    getRecordedLogs: () => records,
  };
}
