import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createNodeFileGameStorage } from '@mahjong/game-storage/host';
import {
  createStructuredLogger,
  type LogRecord,
  type StoredGamePayload,
} from '@mahjong/ui-contract';

interface UtilityRequest {
  readonly id: number;
  readonly channel: 'engine' | 'storage';
  readonly method: string;
  readonly payload: unknown;
}

interface UtilityResponse {
  readonly id: number;
  readonly ok: boolean;
  readonly result?: unknown;
  readonly error?: { readonly code: string; readonly message: string };
}

interface ParentPortLike {
  postMessage(message: unknown): void;
  on(event: 'message', listener: (messageEvent: { readonly data: unknown }) => void): void;
}

const currentDir = path.dirname(fileURLToPath(import.meta.url));
export function startUtilityWorkerHost(
  argv: readonly string[] = process.argv,
  parentPort: ParentPortLike | undefined = (
    process as unknown as { readonly parentPort?: ParentPortLike }
  ).parentPort,
): void {
  const profileIdx = argv.indexOf('--profile');
  const profileArg = profileIdx !== -1 ? argv[profileIdx + 1] : undefined;
  const profileDir =
    profileArg ?? path.resolve(currentDir, '..', '..', '..', '..', '..', 'temp', 'electron-profile');

  const wasmIdx = argv.indexOf('--wasm-path');
  const wasmPath = wasmIdx !== -1 ? argv[wasmIdx + 1] : undefined;

  const sessionIdx = argv.indexOf('--session-id');
  const sessionArg = sessionIdx !== -1 ? argv[sessionIdx + 1] : undefined;
  const sessionId = sessionArg ?? `utility-${String(process.pid)}`;

  const logger = createStructuredLogger({
    sessionId,
    platform: 'electron',
    source: 'utility',
    nowIso: () => new Date().toISOString(),
    adapter: {
      emit: (record: LogRecord) => {
        parentPort?.postMessage({ __mahjong_log__: record });
      },
    },
  });

  const engine = createNodeWasmEngineBridge(logger, wasmPath);
  const storage = createNodeFileGameStorage(profileDir, logger);

  const engineDispatch: Readonly<Record<string, (payload: unknown) => Promise<unknown>>> = {
    engineVersion: () => engine.engineVersion(),
    listPresets: () => engine.listPresets(),
    presetSummary: (p) => engine.presetSummary(p as string),
    listFixtures: () => engine.listFixtures(),
    newGame: (p) => engine.newGame(p as Parameters<typeof engine.newGame>[0]),
    loadReplay: (p) => engine.loadReplay(p as Parameters<typeof engine.loadReplay>[0]),
    loadPosition: (p) => engine.loadPosition(p as Parameters<typeof engine.loadPosition>[0]),
    loadFixture: (p) => engine.loadFixture(p as Parameters<typeof engine.loadFixture>[0]),
    seatView: () => engine.seatView(),
    godView: () => engine.godView(),
    visibleSince: (p) => engine.visibleSince(p as boolean),
    classifyAction: (p) => engine.classifyAction(p as Parameters<typeof engine.classifyAction>[0]),
    submitAction: (p) => engine.submitAction(p as Parameters<typeof engine.submitAction>[0]),
    rearrange: (p) => engine.rearrange(p as Parameters<typeof engine.rearrange>[0]),
    expireHuman: (p) => engine.expireHuman(p as Parameters<typeof engine.expireHuman>[0]),
    stepBots: (p) => engine.stepBots(p as Parameters<typeof engine.stepBots>[0]),
    undo: (p) => engine.undo(p as Parameters<typeof engine.undo>[0]),
    exportReplay: () => engine.exportReplay(),
    dispose: () => engine.dispose(),
  };

  const dispatchStorage = async (method: string, payload: unknown): Promise<unknown> => {
    switch (method) {
      case 'listGames':
        return storage.listGames();
      case 'loadGame':
        return storage.loadGame(payload as string);
      case 'saveGame':
        return storage.saveGame(payload as StoredGamePayload);
      case 'deleteGame':
        return storage.deleteGame(payload as string);
      case 'rebuildIndex':
        return storage.rebuildIndex();
      default:
        throw new Error(`Unknown storage RPC method: ${method}`);
    }
  };

  const runRequest = (req: UtilityRequest): Promise<unknown> => {
    if (req.channel !== 'engine') {
      return dispatchStorage(req.method, req.payload);
    }
    const engineHandler = engineDispatch[req.method];
    if (engineHandler === undefined) {
      return Promise.reject(new Error(`Unknown engine RPC method: ${req.method}`));
    }
    return engineHandler(req.payload);
  };

  if (parentPort === undefined) {
    return;
  }
  parentPort.on('message', (event) => {
    const raw: unknown = event.data;
    if (raw === null || typeof raw !== 'object' || !('id' in raw) || typeof raw.id !== 'number') {
      return;
    }
    const req = raw as UtilityRequest;
    void runRequest(req).then(
      (result) => {
        const res: UtilityResponse = { id: req.id, ok: true, result };
        parentPort.postMessage(res);
      },
      (err: unknown) => {
        const res: UtilityResponse = {
          id: req.id,
          ok: false,
          error: {
            code: 'utility_error',
            message: err instanceof Error ? err.message : String(err),
          },
        };
        parentPort.postMessage(res);
      },
    );
  });
}

/* v8 ignore start -- Electron utility process bootstrap */
if (Object.hasOwn(process.versions, 'electron')) {
  startUtilityWorkerHost();
}
/* v8 ignore stop */
