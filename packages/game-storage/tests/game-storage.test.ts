import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import { createNoopLogger, type StoredGamePayload } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import {
  computeAppendableSuffix,
  createMemoryGameStorage,
  createOpfsGameStorage,
  parseGameJson,
  sanitizeGameDirName,
  serializeGameJson,
  type OpfsDirectoryHandleLike,
  type OpfsFileHandleLike,
} from '../src/index.js';
import { createNodeFileGameStorage } from '../src/host/index.js';

function makePayload(gameId: string, events: string, updatedAt: string): StoredGamePayload {
  return {
    summary: {
      game_id: gameId,
      preset_id: 'sichuan-xuezhan',
      preset_name: '四川血战到底',
      status: 'in_progress',
      updated_at: updatedAt,
      branch_count: 1,
      active_branch: 0,
      practice_god_view_used: false,
    },
    meta: { game_id: gameId, active_branch: 0 },
    events_jsonl: events,
  };
}

function createFakeOpfsDir(): OpfsDirectoryHandleLike {
  const dirs = new Map<string, OpfsDirectoryHandleLike>();
  const files = new Map<string, string>();

  const makeFileHandle = (name: string): OpfsFileHandleLike => ({
    getFile: async () => {
      const content = files.get(name) ?? '';
      return { text: async () => content, size: content.length };
    },
    createWritable: async (opts) => {
      let current = opts?.keepExistingData === true ? (files.get(name) ?? '') : '';
      return {
        write: async (data) => {
          if (typeof data === 'string') {
            current = data;
          } else {
            current = current.slice(0, data.position) + data.data;
          }
        },
        close: async () => {
          files.set(name, current);
        },
      };
    },
  });

  const handle: OpfsDirectoryHandleLike = {
    getDirectoryHandle: async (name, opts) => {
      const existing = dirs.get(name);
      if (existing !== undefined) {
        return existing;
      }
      if (opts?.create !== true) {
        throw new Error(`dir not found: ${name}`);
      }
      const created = createFakeOpfsDir();
      dirs.set(name, created);
      return created;
    },
    getFileHandle: async (name, opts) => {
      if (!files.has(name) && opts?.create !== true) {
        throw new Error(`file not found: ${name}`);
      }
      return makeFileHandle(name);
    },
    removeEntry: async (name) => {
      dirs.delete(name);
      files.delete(name);
    },
    entries: async function* () {
      for (const name of dirs.keys()) {
        yield [name, { kind: 'directory' as const }];
      }
      for (const name of files.keys()) {
        yield [name, { kind: 'file' as const }];
      }
    },
  };
  return handle;
}

describe('game-storage memory, OPFS, and Node filesystem adapters', () => {
  it('handles helpers and in-memory append-only persistence', async () => {
    expect(sanitizeGameDirName('game/1:2')).toBe('game_1_2');
    expect(sanitizeGameDirName('   ')).toBe('___');
    expect(computeAppendableSuffix('', 'a\n')).toBe('a\n');
    expect(computeAppendableSuffix('a\n', 'a\nb\n')).toBe('b\n');
    expect(computeAppendableSuffix('a\n', 'x\n')).toBeNull();
    expect(parseGameJson('{bad')).toBeNull();

    const storage = createMemoryGameStorage();
    const p1 = makePayload('g-1', '{"seq":1}\n', '2027-01-01T01:00:00Z');
    const p2 = makePayload('g-2', '{"seq":1}\n', '2027-01-01T02:00:00Z');
    expect(parseGameJson(serializeGameJson(p1))?.summary.game_id).toBe('g-1');

    await storage.saveGame(p1);
    await storage.saveGame(p2);
    await storage.saveGame(makePayload('g-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T03:00:00Z'));

    const list = await storage.listGames();
    expect(list.map((g) => g.game_id)).toEqual(['g-1', 'g-2']);
    expect((await storage.loadGame('g-1'))?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n');
    expect(await storage.loadGame('missing')).toBeNull();

    await storage.deleteGame('g-2');
    expect((await storage.rebuildIndex()).map((g) => g.game_id)).toEqual(['g-1']);
  });

  it('persists via OPFS and falls back cleanly when OPFS is unavailable', async () => {
    const logger = createNoopLogger();
    const fakeRoot = createFakeOpfsDir();
    const opfs = createOpfsGameStorage(async () => fakeRoot, logger);

    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));
    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));

    expect((await opfs.listGames()).map((g) => g.game_id)).toEqual(['opfs-1']);
    expect((await opfs.loadGame('opfs-1'))?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n');
    expect(await opfs.loadGame('unknown')).toBeNull();
    expect((await opfs.rebuildIndex())).toHaveLength(1);
    await opfs.deleteGame('opfs-1');
    expect(await opfs.listGames()).toHaveLength(0);

    const fallback = createOpfsGameStorage(async () => {
      throw new Error('OPFS denied');
    }, logger);
    await fallback.saveGame(makePayload('fb-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
    expect((await fallback.listGames()).map((g) => g.game_id)).toEqual(['fb-1']);
    expect((await fallback.loadGame('fb-1'))?.summary.game_id).toBe('fb-1');
    await fallback.deleteGame('fb-1');
    expect(await fallback.rebuildIndex()).toHaveLength(0);
  });

  it('writes game.json + append-only events.jsonl on disk under isolated profile dir', async () => {
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'mahjong-storage-'));
    try {
      const storage = createNodeFileGameStorage(tmpDir, createNoopLogger());
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));

      const loaded = await storage.loadGame('disk-1');
      expect(loaded?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n');

      // Delete index.json and verify rebuildIndex reconstructs it from disk folders.
      await fs.rm(path.join(tmpDir, 'games', 'index.json'));
      const rebuilt = await storage.rebuildIndex();
      expect(rebuilt.map((g) => g.game_id)).toEqual(['disk-1']);

      // Corrupt index.json -> listGames transparently rebuilds.
      await fs.writeFile(path.join(tmpDir, 'games', 'index.json'), '{broken', 'utf8');
      expect((await storage.listGames()).map((g) => g.game_id)).toEqual(['disk-1']);

      await storage.deleteGame('disk-1');
      expect(await storage.loadGame('disk-1')).toBeNull();
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  });
});
