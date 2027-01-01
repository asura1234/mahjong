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
const profileIdx = process.argv.indexOf('--profile');
const profileDir =
  profileIdx !== -1 && process.argv[profileIdx + 1] !== undefined
    ? (process.argv[profileIdx + 1] as string)
    : path.resolve(currentDir, '..', '..', '..', '..', '..', 'temp', 'electron-profile');

const wasmIdx = process.argv.indexOf('--wasm-path');
const wasmPath =
  wasmIdx !== -1 && process.argv[wasmIdx + 1] !== undefined
    ? (process.argv[wasmIdx + 1] as string)
    : undefined;

const parentPort = (process as unknown as { readonly parentPort?: ParentPortLike }).parentPort;

const logger = createStructuredLogger({
  sessionId: `utility-${String(process.pid)}`,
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

const ENGINE_DISPATCH: Readonly<Record<string, (payload: unknown) => Promise<unknown>>> = {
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

function dispatchEngine(method: string, payload: unknown): Promise<unknown> {
  const handler = ENGINE_DISPATCH[method];
  if (handler === undefined) {
    return Promise.reject(new Error(`Unknown engine RPC method: ${method}`));
  }
  return handler(payload);
}

async function dispatchStorage(method: string, payload: unknown): Promise<unknown> {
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
}

if (parentPort !== undefined) {
  parentPort.on('message', (event) => {
    const req = event.data as UtilityRequest;
    if (req === null || typeof req !== 'object' || typeof req.id !== 'number') {
      return;
    }
    const runner =
      req.channel === 'engine'
        ? dispatchEngine(req.method, req.payload)
        : dispatchStorage(req.method, req.payload);
    void runner.then(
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
