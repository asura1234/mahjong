import type { LoggerPort, SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import { createMemoryGameStorage } from './memory-storage.js';
import {
  computeAppendableSuffix,
  parseGameJson,
  sanitizeGameDirName,
  serializeGameJson,
  sortSummariesDesc,
  type GameStoragePort,
} from './types.js';

export interface OpfsWritableLike {
  write(data: string | { readonly type: 'write'; readonly position: number; readonly data: string }): Promise<void>;
  close(): Promise<void>;
}

export interface OpfsFileHandleLike {
  getFile(): Promise<{ text(): Promise<string>; readonly size: number }>;
  createWritable(options?: { readonly keepExistingData?: boolean }): Promise<OpfsWritableLike>;
}

export interface OpfsDirectoryHandleLike {
  getDirectoryHandle(
    name: string,
    options?: { readonly create?: boolean },
  ): Promise<OpfsDirectoryHandleLike>;
  getFileHandle(
    name: string,
    options?: { readonly create?: boolean },
  ): Promise<OpfsFileHandleLike>;
  removeEntry(name: string, options?: { readonly recursive?: boolean }): Promise<void>;
  entries(): AsyncIterableIterator<[string, { readonly kind: 'file' | 'directory' }]>;
}

async function readTextFile(dir: OpfsDirectoryHandleLike, name: string): Promise<string | null> {
  try {
    const handle = await dir.getFileHandle(name);
    const file = await handle.getFile();
    return await file.text();
  } catch {
    return null;
  }
}

async function writeTextFile(
  dir: OpfsDirectoryHandleLike,
  name: string,
  text: string,
): Promise<void> {
  const handle = await dir.getFileHandle(name, { create: true });
  const writable = await handle.createWritable();
  await writable.write(text);
  await writable.close();
}

async function appendOrWriteEvents(
  dir: OpfsDirectoryHandleLike,
  nextEventsJsonl: string,
): Promise<void> {
  const existing = (await readTextFile(dir, 'events.jsonl')) ?? '';
  const suffix = computeAppendableSuffix(existing, nextEventsJsonl);
  if (suffix !== null && existing.length > 0) {
    if (suffix.length === 0) {
      return;
    }
    const handle = await dir.getFileHandle('events.jsonl', { create: true });
    const file = await handle.getFile();
    const writable = await handle.createWritable({ keepExistingData: true });
    await writable.write({ type: 'write', position: file.size, data: suffix });
    await writable.close();
    return;
  }
  await writeTextFile(dir, 'events.jsonl', nextEventsJsonl);
}

function isNotFoundError(error: unknown): boolean {
  return (
    error !== null &&
    typeof error === 'object' &&
    'name' in error &&
    error.name === 'NotFoundError'
  );
}

export function createOpfsGameStorage(
  getRootDir: (() => Promise<OpfsDirectoryHandleLike | null>) | undefined,
  logger: LoggerPort,
): GameStoragePort {
  const fallback = createMemoryGameStorage();
  let gamesDirPromise: Promise<OpfsDirectoryHandleLike | null> | null = null;
  const gameQueues = new Map<string, Promise<void>>();

  const enqueueGame = (key: string, work: () => Promise<void>): Promise<void> => {
    const prev = gameQueues.get(key) ?? Promise.resolve();
    const next = prev.catch(() => undefined).then(work);
    const tail = next.then(
      () => undefined,
      () => undefined,
    );
    gameQueues.set(key, tail);
    void tail.finally(() => {
      if (gameQueues.get(key) === tail) {
        gameQueues.delete(key);
      }
    });
    return next;
  };

  const getGamesDir = (): Promise<OpfsDirectoryHandleLike | null> => {
    if (gamesDirPromise !== null) {
      return gamesDirPromise;
    }
    gamesDirPromise = (async () => {
      if (getRootDir === undefined) {
        logger.warn('game-storage', 'OPFS unavailable, falling back to memory storage', {
          reason: 'getRootDir callback not provided',
        });
        return null;
      }
      try {
        const root = await getRootDir();
        if (root === null) {
          logger.warn('game-storage', 'OPFS unavailable, falling back to memory storage', {
            reason: 'OPFS root directory returned null',
          });
          return null;
        }
        return await root.getDirectoryHandle('mahjong-games', { create: true });
      } catch (error: unknown) {
        logger.warn('game-storage', 'OPFS unavailable, falling back to memory storage', {
          reason: error instanceof Error ? error.message : String(error),
        });
        return null;
      }
    })();
    return gamesDirPromise;
  };

  const scanSummaries = async (
    gamesDir: OpfsDirectoryHandleLike,
  ): Promise<readonly SavedGameSummary[]> => {
    const items: SavedGameSummary[] = [];
    for await (const [name, handle] of gamesDir.entries()) {
      if (handle.kind !== 'directory') {
        continue;
      }
      const sub = await gamesDir.getDirectoryHandle(name);
      const raw = await readTextFile(sub, 'game.json');
      if (raw === null) {
        continue;
      }
      const parsed = parseGameJson(raw);
      if (parsed !== null) {
        items.push(parsed.summary);
      }
    }
    return sortSummariesDesc(items);
  };

  return {
    listGames: async () => {
      const gamesDir = await getGamesDir();
      if (gamesDir === null) {
        return fallback.listGames();
      }
      return scanSummaries(gamesDir);
    },
    loadGame: async (gameId: string) => {
      const gamesDir = await getGamesDir();
      if (gamesDir === null) {
        return fallback.loadGame(gameId);
      }
      try {
        const sub = await gamesDir.getDirectoryHandle(sanitizeGameDirName(gameId));
        const rawMeta = await readTextFile(sub, 'game.json');
        const rawEvents = await readTextFile(sub, 'events.jsonl');
        if (rawMeta === null || rawEvents === null) {
          return null;
        }
        const parsed = parseGameJson(rawMeta);
        if (parsed === null) {
          return null;
        }
        return {
          summary: parsed.summary,
          meta: parsed.meta,
          events_jsonl: rawEvents,
        };
      } catch {
        return null;
      }
    },
    saveGame: async (payload: StoredGamePayload) => {
      const gamesDir = await getGamesDir();
      if (gamesDir === null) {
        await fallback.saveGame(payload);
        return;
      }
      const key = sanitizeGameDirName(payload.summary.game_id);
      await enqueueGame(key, async () => {
        const sub = await gamesDir.getDirectoryHandle(key, { create: true });
        // Durable append to events.jsonl before updating game.json (matches game-history contract).
        await appendOrWriteEvents(sub, payload.events_jsonl);
        await writeTextFile(sub, 'game.json', serializeGameJson(payload));
      });
    },
    deleteGame: async (gameId: string) => {
      const gamesDir = await getGamesDir();
      if (gamesDir === null) {
        await fallback.deleteGame(gameId);
        return;
      }
      const key = sanitizeGameDirName(gameId);
      await enqueueGame(key, async () => {
        try {
          await gamesDir.removeEntry(key, { recursive: true });
        } catch (error: unknown) {
          if (isNotFoundError(error)) {
            return;
          }
          logger.warn('game-storage', 'OPFS deleteGame failed', {
            game_id: gameId,
            reason: error instanceof Error ? error.message : String(error),
          });
          throw error;
        }
      });
    },
    rebuildIndex: async () => {
      const gamesDir = await getGamesDir();
      if (gamesDir === null) {
        return fallback.rebuildIndex();
      }
      return scanSummaries(gamesDir);
    },
  };
}
