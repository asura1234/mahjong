import path from 'node:path';

import { attachWorkerEngineHost, type MessagePortLike } from '@mahjong/engine-bridge';
import { loadNodeWasmModule } from '@mahjong/engine-bridge/host';
import { createNodeFileGameStorage } from '@mahjong/game-storage/host';
import {
  createStructuredLogger,
  type LogRecord,
  type StorageHostPort,
  type StoredGamePayload,
} from '@mahjong/ui-contract';

interface UtilityRequest {
  readonly id: number;
  readonly channel: string;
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

class UtilityRpcError extends Error {
  public readonly code: string;

  public constructor(code: string, message: string) {
    super(message);
    this.name = 'UtilityRpcError';
    this.code = code;
  }
}

const SAFE_GAME_ID_RE = /^[A-Za-z0-9._-]+$/;

function readCliArg(argv: readonly string[], name: string): string | undefined {
  const idx = argv.indexOf(name);
  if (idx === -1) {
    return undefined;
  }
  const value = argv[idx + 1];
  return value !== undefined && !value.startsWith('--') && value.trim().length > 0
    ? value.trim()
    : undefined;
}

function assertValidGameId(value: unknown, gamesRoot: string): string {
  if (typeof value !== 'string') {
    throw new UtilityRpcError('invalid_argument', 'Invalid storage gameId: expected string');
  }
  const trimmed = value.trim();
  if (
    trimmed.length === 0 ||
    trimmed === '.' ||
    trimmed === '..' ||
    trimmed.includes('/') ||
    trimmed.includes('\\') ||
    !SAFE_GAME_ID_RE.test(trimmed)
  ) {
    throw new UtilityRpcError('invalid_argument', `Invalid storage gameId: ${value}`);
  }
  const resolved = path.resolve(gamesRoot, trimmed);
  const rel = path.relative(gamesRoot, resolved);
  if (rel.length === 0 || rel.startsWith('..') || path.isAbsolute(rel)) {
    throw new UtilityRpcError('invalid_argument', `Storage gameId escapes root: ${value}`);
  }
  return trimmed;
}

async function dispatchStorage(
  method: string,
  payload: unknown,
  storage: StorageHostPort,
  gamesRoot: string,
): Promise<unknown> {
  switch (method) {
    case 'listGames':
      return storage.listGames();
    case 'loadGame':
      return storage.loadGame(assertValidGameId(payload, gamesRoot));
    case 'saveGame': {
      const candidate =
        payload !== null && typeof payload === 'object'
          ? (payload as { readonly summary?: { readonly game_id?: unknown } })
          : undefined;
      assertValidGameId(candidate?.summary?.game_id, gamesRoot);
      return storage.saveGame(payload as StoredGamePayload);
    }
    case 'deleteGame':
      return storage.deleteGame(assertValidGameId(payload, gamesRoot));
    case 'rebuildIndex':
      return storage.rebuildIndex();
    default:
      throw new UtilityRpcError('unknown_method', `Unknown storage RPC method: ${method}`);
  }
}

export function startUtilityWorkerHost(
  argv: readonly string[] = process.argv,
  parentPort: ParentPortLike | undefined = (
    process as unknown as { readonly parentPort?: ParentPortLike }
  ).parentPort,
): void {
  const profileArg = readCliArg(argv, '--profile');
  const profileDir =
    profileArg !== undefined
      ? path.resolve(profileArg)
      : path.resolve(process.cwd(), 'temp', 'electron-profile');
  const gamesRoot = path.join(profileDir, 'games');
  const wasmPath = readCliArg(argv, '--wasm-path');
  const sessionId = readCliArg(argv, '--session-id') ?? `utility-${String(process.pid)}`;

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

  if (parentPort === undefined) {
    return;
  }

  let engineListener: ((event: { readonly data: unknown }) => void) | null = null;
  const enginePort: MessagePortLike = {
    postMessage: (message: unknown) => {
      parentPort.postMessage(message);
    },
    addEventListener: (_type, listener) => {
      engineListener = listener;
    },
    removeEventListener: () => {
      engineListener = null;
    },
  };
  attachWorkerEngineHost(loadNodeWasmModule(wasmPath), enginePort, logger);
  const storage = createNodeFileGameStorage(profileDir, logger);

  parentPort.on('message', (event) => {
    const raw: unknown = event.data;
    if (raw === null || typeof raw !== 'object' || !('id' in raw) || typeof raw.id !== 'number') {
      return;
    }
    const req = raw as UtilityRequest;
    if (req.channel === 'engine') {
      engineListener?.({
        data: { id: req.id, method: req.method, payload: req.payload },
      });
      return;
    }
    if (req.channel !== 'storage') {
      const message = `Unknown utility RPC channel: ${req.channel}`;
      logger.warn('utility-rpc', message, { channel: req.channel });
      const res: UtilityResponse = {
        id: req.id,
        ok: false,
        error: { code: 'invalid_channel', message },
      };
      parentPort.postMessage(res);
      return;
    }
    void dispatchStorage(req.method, req.payload, storage, gamesRoot).then(
      (result) => {
        const res: UtilityResponse = { id: req.id, ok: true, result };
        parentPort.postMessage(res);
      },
      (err: unknown) => {
        const code = err instanceof UtilityRpcError ? err.code : 'storage_error';
        const message = err instanceof Error ? err.message : String(err);
        logger.error('utility-storage', 'Storage RPC failed', { method: req.method, code, message });
        const res: UtilityResponse = {
          id: req.id,
          ok: false,
          error: { code, message },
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
