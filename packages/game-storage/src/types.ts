import type { SavedGameSummary, StorageHostPort, StoredGamePayload } from '@mahjong/ui-contract';

export type GameStoragePort = StorageHostPort;

export interface PersistedGameJson {
  readonly schema_version: 1;
  readonly summary: SavedGameSummary;
  readonly meta: Readonly<Record<string, unknown>>;
}

function isPlainObject(value: unknown): value is Readonly<Record<string, unknown>> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

export function isSavedGameSummary(value: unknown): value is SavedGameSummary {
  if (!isPlainObject(value)) {
    return false;
  }
  return (
    typeof value['game_id'] === 'string' &&
    typeof value['preset_id'] === 'string' &&
    typeof value['preset_name'] === 'string' &&
    (value['status'] === 'in_progress' || value['status'] === 'finished') &&
    typeof value['updated_at'] === 'string' &&
    typeof value['branch_count'] === 'number' &&
    typeof value['active_branch'] === 'number' &&
    typeof value['practice_god_view_used'] === 'boolean'
  );
}

export function sanitizeGameDirName(gameId: string): string {
  const cleaned = gameId
    .replace(/[^a-zA-Z0-9._-]/g, '_')
    .replace(/^\.+/, (dots) => '_'.repeat(dots.length));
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
      isPlainObject(parsed) &&
      parsed['schema_version'] === 1 &&
      isSavedGameSummary(parsed['summary']) &&
      isPlainObject(parsed['meta'])
    ) {
      return {
        schema_version: 1,
        summary: parsed['summary'],
        meta: parsed['meta'],
      };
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
