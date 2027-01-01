import type { SavedGameSummary, StorageHostPort, StoredGamePayload } from '@mahjong/ui-contract';

export type GameStoragePort = StorageHostPort;

export interface PersistedGameJson {
  readonly schema_version: 1;
  readonly summary: SavedGameSummary;
  readonly meta: Readonly<Record<string, unknown>>;
}

export function sanitizeGameDirName(gameId: string): string {
  const cleaned = gameId.replace(/[^a-zA-Z0-9._-]/g, '_');
  return cleaned.length > 0 ? cleaned : 'unnamed-game';
}

export function serializeGameJson(payload: StoredGamePayload): string {
  const doc: PersistedGameJson = {
    schema_version: 1,
    summary: payload.summary,
    meta: payload.meta,
  };
  return `${JSON.stringify(doc, null, 2)}\n`;
}

export function parseGameJson(raw: string): PersistedGameJson | null {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (
      parsed !== null &&
      typeof parsed === 'object' &&
      'summary' in parsed &&
      'meta' in parsed &&
      parsed.summary !== null &&
      typeof parsed.summary === 'object' &&
      parsed.meta !== null &&
      typeof parsed.meta === 'object'
    ) {
      return parsed as PersistedGameJson;
    }
    return null;
  } catch {
    return null;
  }
}

export function computeAppendableSuffix(existingJsonl: string, nextJsonl: string): string | null {
  if (existingJsonl.length === 0) {
    return nextJsonl;
  }
  if (nextJsonl.startsWith(existingJsonl)) {
    return nextJsonl.slice(existingJsonl.length);
  }
  return null;
}

export function sortSummariesDesc(
  summaries: readonly SavedGameSummary[],
): readonly SavedGameSummary[] {
  return [...summaries].sort((a, b) => {
    if (a.updated_at !== b.updated_at) {
      return a.updated_at > b.updated_at ? -1 : 1;
    }
    if (a.game_id === b.game_id) {
      return 0;
    }
    return a.game_id < b.game_id ? -1 : 1;
  });
}
