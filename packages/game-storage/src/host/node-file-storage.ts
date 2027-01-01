import fs from 'node:fs/promises';
import path from 'node:path';

import type { LoggerPort, SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import {
  computeAppendableSuffix,
  isSavedGameSummary,
  parseGameJson,
  sanitizeGameDirName,
  serializeGameJson,
  sortSummariesDesc,
  type GameStoragePort,
} from '../index.js';

async function readFileIfExists(filePath: string): Promise<string | null> {
  try {
    return await fs.readFile(filePath, 'utf8');
  } catch {
    return null;
  }
}

export function createNodeFileGameStorage(
  profileDir: string,
  logger: LoggerPort,
): GameStoragePort {
  const gamesRoot = path.resolve(profileDir, 'games');
  const indexPath = path.join(gamesRoot, 'index.json');
  const gameQueues = new Map<string, Promise<void>>();
  let indexQueue: Promise<unknown> = Promise.resolve();

  const resolveSafeGameDir = (gameId: string): { readonly key: string; readonly dir: string } => {
    const key = sanitizeGameDirName(gameId);
    const dir = path.resolve(gamesRoot, key);
    if (path.dirname(dir) !== gamesRoot) {
      throw new Error(`Unsafe game directory path for id "${gameId}"`);
    }
    return { key, dir };
  };

  const enqueueGame = (key: string, work: () => Promise<void>): Promise<void> => {
    const prev = gameQueues.get(key) ?? Promise.resolve();
    const next = (async (): Promise<void> => {
      await prev;
      await work();
    })();
    const tail = next
      .catch(() => undefined)
      .finally(() => {
        if (gameQueues.get(key) === tail) {
          gameQueues.delete(key);
        }
      });
    gameQueues.set(key, tail);
    return next;
  };

  const enqueueIndex = <T>(work: () => Promise<T>): Promise<T> => {
    const prev = indexQueue;
    const next = (async (): Promise<T> => {
      await prev;
      return work();
    })();
    indexQueue = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  };

  const scanDisk = (): Promise<readonly SavedGameSummary[]> =>
    enqueueIndex(async () => {
      await fs.mkdir(gamesRoot, { recursive: true });
      const entries = await fs.readdir(gamesRoot, { withFileTypes: true });
      const summaries: SavedGameSummary[] = [];
      for (const entry of entries) {
        if (!entry.isDirectory()) {
          continue;
        }
        const raw = await readFileIfExists(path.join(gamesRoot, entry.name, 'game.json'));
        if (raw === null) {
          continue;
        }
        const parsed = parseGameJson(raw);
        if (parsed !== null) {
          summaries.push(parsed.summary);
        }
      }
      const sorted = sortSummariesDesc(summaries);
      await fs.writeFile(indexPath, `${JSON.stringify(sorted, null, 2)}\n`, 'utf8');
      return sorted;
    });

  return {
    listGames: async () => {
      const raw = await readFileIfExists(indexPath);
      if (raw !== null) {
        try {
          const parsed: unknown = JSON.parse(raw);
          if (Array.isArray(parsed) && parsed.every(isSavedGameSummary)) {
            return sortSummariesDesc(parsed);
          }
          logger.warn('game-storage', 'index.json schema invalid, rebuilding from disk', {
            reason: 'expected array of SavedGameSummary entries',
          });
        } catch (error: unknown) {
          logger.warn('game-storage', 'index.json unreadable, rebuilding from disk', {
            reason: error instanceof Error ? error.message : String(error),
          });
        }
      }
      return scanDisk();
    },
    loadGame: async (gameId: string) => {
      const { dir } = resolveSafeGameDir(gameId);
      const rawMeta = await readFileIfExists(path.join(dir, 'game.json'));
      const rawEvents = await readFileIfExists(path.join(dir, 'events.jsonl'));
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
    },
    saveGame: async (payload: StoredGamePayload) => {
      const { key, dir } = resolveSafeGameDir(payload.summary.game_id);
      await enqueueGame(key, async () => {
        await fs.mkdir(dir, { recursive: true });
        const eventsPath = path.join(dir, 'events.jsonl');
        const existingEvents = (await readFileIfExists(eventsPath)) ?? '';
        const suffix = computeAppendableSuffix(existingEvents, payload.events_jsonl);
        if (suffix !== null && existingEvents.length > 0) {
          if (suffix.length > 0) {
            await fs.appendFile(eventsPath, suffix, 'utf8');
          }
        } else {
          await fs.writeFile(eventsPath, payload.events_jsonl, 'utf8');
        }
        await fs.writeFile(path.join(dir, 'game.json'), serializeGameJson(payload), 'utf8');
        await scanDisk();
      });
    },
    deleteGame: async (gameId: string) => {
      const { key, dir } = resolveSafeGameDir(gameId);
      await enqueueGame(key, async () => {
        await fs.rm(dir, { recursive: true, force: true });
        await scanDisk();
      });
    },
    rebuildIndex: () => scanDisk(),
  };
}
