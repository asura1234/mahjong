import fs from 'node:fs/promises';
import path from 'node:path';

import type { LoggerPort, SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import {
  computeAppendableSuffix,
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
  const gamesRoot = path.join(profileDir, 'games');
  const indexPath = path.join(gamesRoot, 'index.json');

  const scanDisk = async (): Promise<readonly SavedGameSummary[]> => {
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
  };

  return {
    listGames: async () => {
      const raw = await readFileIfExists(indexPath);
      if (raw !== null) {
        try {
          const parsed: unknown = JSON.parse(raw);
          if (Array.isArray(parsed)) {
            return sortSummariesDesc(parsed as readonly SavedGameSummary[]);
          }
        } catch {
          logger.warn('node-storage', 'index.json unreadable, rebuilding from disk');
        }
      }
      return scanDisk();
    },
    loadGame: async (gameId: string) => {
      const dir = path.join(gamesRoot, sanitizeGameDirName(gameId));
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
      const dir = path.join(gamesRoot, sanitizeGameDirName(payload.summary.game_id));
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
    },
    deleteGame: async (gameId: string) => {
      const dir = path.join(gamesRoot, sanitizeGameDirName(gameId));
      await fs.rm(dir, { recursive: true, force: true });
      await scanDisk();
    },
    rebuildIndex: () => scanDisk(),
  };
}
