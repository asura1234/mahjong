import type { SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import {
  computeAppendableSuffix,
  parseGameJson,
  sanitizeGameDirName,
  serializeGameJson,
  sortSummariesDesc,
  type GameStoragePort,
} from './types.js';

interface MemoryGameFiles {
  gameJson: string;
  eventsJsonl: string;
}

export function createMemoryGameStorage(): GameStoragePort {
  const dirs = new Map<string, MemoryGameFiles>();

  const readSummaryList = (): readonly SavedGameSummary[] => {
    const items: SavedGameSummary[] = [];
    for (const files of dirs.values()) {
      const parsed = parseGameJson(files.gameJson);
      if (parsed !== null) {
        items.push(parsed.summary);
      }
    }
    return sortSummariesDesc(items);
  };

  return {
    listGames: () => Promise.resolve(readSummaryList()),
    loadGame: (gameId: string) => {
      const key = sanitizeGameDirName(gameId);
      const files = dirs.get(key);
      if (files === undefined) {
        return Promise.resolve(null);
      }
      const parsed = parseGameJson(files.gameJson);
      if (parsed === null) {
        return Promise.resolve(null);
      }
      const payload: StoredGamePayload = {
        summary: parsed.summary,
        meta: parsed.meta,
        events_jsonl: files.eventsJsonl,
      };
      return Promise.resolve(payload);
    },
    saveGame: (payload: StoredGamePayload) => {
      const key = sanitizeGameDirName(payload.summary.game_id);
      const existing = dirs.get(key);
      const nextGameJson = serializeGameJson(payload);
      if (existing !== undefined) {
        const suffix = computeAppendableSuffix(existing.eventsJsonl, payload.events_jsonl);
        const eventsJsonl =
          suffix !== null ? `${existing.eventsJsonl}${suffix}` : payload.events_jsonl;
        dirs.set(key, { gameJson: nextGameJson, eventsJsonl });
      } else {
        dirs.set(key, { gameJson: nextGameJson, eventsJsonl: payload.events_jsonl });
      }
      return Promise.resolve();
    },
    deleteGame: (gameId: string) => {
      dirs.delete(sanitizeGameDirName(gameId));
      return Promise.resolve();
    },
    rebuildIndex: () => Promise.resolve(readSummaryList()),
  };
}
