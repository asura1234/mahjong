import type { SavedGameSummary, StoredGamePayload } from '@mahjong/ui-contract';

import {
  computeAppendableSuffix,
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
      const existing = dirs.get(key);
      const suffix =
        existing !== undefined
          ? computeAppendableSuffix(existing.eventsJsonl, payload.events_jsonl)
          : null;
      const eventsJsonl =
        existing !== undefined && suffix !== null
          ? `${existing.eventsJsonl}${suffix}`
          : payload.events_jsonl;
      dirs.set(key, { summary: payload.summary, meta: payload.meta, eventsJsonl });
      return Promise.resolve();
    },
    deleteGame: (gameId: string) => {
      dirs.delete(sanitizeGameDirName(gameId));
      return Promise.resolve();
    },
    rebuildIndex: () => Promise.resolve(readSummaryList()),
  };
}
