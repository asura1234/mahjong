import type { SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import {
  sanitizeGameDirName,
  sortSummariesDesc,
  type GameStoragePort,
} from './types.js';

interface MemoryGameFiles {
  readonly summary: SavedGameSummary;
  readonly meta: Readonly<Record<string, unknown>>;
  readonly eventsJsonl: string;
}

export function createMemoryGameStorage(): GameStoragePort {
  const dirs = new Map<string, MemoryGameFiles>();

  const readSummaryList = (): readonly SavedGameSummary[] =>
    sortSummariesDesc([...dirs.values()].map((f) => f.summary));

  return {
    listGames: () => Promise.resolve(readSummaryList()),
    loadGame: (gameId: string) => {
      const files = dirs.get(sanitizeGameDirName(gameId));
      if (files === undefined) {
        return Promise.resolve(null);
      }
      return Promise.resolve({
        summary: files.summary,
        meta: files.meta,
        events_jsonl: files.eventsJsonl,
      });
    },
    saveGame: (payload: StoredGamePayload) => {
      const key = sanitizeGameDirName(payload.summary.game_id);
      dirs.set(key, {
        summary: payload.summary,
        meta: payload.meta,
        eventsJsonl: payload.events_jsonl,
      });
      return Promise.resolve();
    },
    deleteGame: (gameId: string) => {
      dirs.delete(sanitizeGameDirName(gameId));
      return Promise.resolve();
    },
    rebuildIndex: () => Promise.resolve(readSummaryList()),
  };
}
