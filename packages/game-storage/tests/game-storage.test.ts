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
  sortSummariesDesc,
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
    getFile: () => {
      const content = files.get(name) ?? '';
      return Promise.resolve({ text: () => Promise.resolve(content), size: content.length });
    },
    createWritable: (opts) => {
      let current = opts?.keepExistingData === true ? (files.get(name) ?? '') : '';
      return Promise.resolve({
        write: (data) => {
          if (typeof data === 'string') {
            current = data;
          } else {
            current = current.slice(0, data.position) + data.data;
          }
          return Promise.resolve();
        },
        close: () => {
          files.set(name, current);
          return Promise.resolve();
        },
      });
    },
  });

  const handle: OpfsDirectoryHandleLike = {
    getDirectoryHandle: (name, opts) => {
      const existing = dirs.get(name);
      if (existing !== undefined) {
        return Promise.resolve(existing);
      }
      if (opts?.create !== true) {
        return Promise.reject(new Error(`dir not found: ${name}`));
      }
      const created = createFakeOpfsDir();
      dirs.set(name, created);
      return Promise.resolve(created);
    },
    getFileHandle: (name, opts) => {
      if (!files.has(name) && opts?.create !== true) {
        return Promise.reject(new Error(`file not found: ${name}`));
      }
      return Promise.resolve(makeFileHandle(name));
    },
    removeEntry: (name) => {
      dirs.delete(name);
      files.delete(name);
      return Promise.resolve();
    },
    entries: async function* () {
      await Promise.resolve();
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
    expect(sanitizeGameDirName('')).toBe('unnamed-game');
    expect(computeAppendableSuffix('', 'a\n')).toBe('a\n');
    expect(computeAppendableSuffix('a\n', 'a\nb\n')).toBe('b\n');
    expect(computeAppendableSuffix('a\n', 'x\n')).toBeNull();
    expect(parseGameJson('{bad')).toBeNull();
    expect(parseGameJson('{"only":1}')).toBeNull();

    const p1 = makePayload('g-1', '{"seq":1}\n', '2027-01-01T01:00:00Z');
    const p2 = makePayload('g-2', '{"seq":1}\n', '2027-01-01T02:00:00Z');
    const p2b = makePayload('g-0', '{"seq":1}\n', '2027-01-01T02:00:00Z');
    expect(
      sortSummariesDesc([p1.summary, p2.summary, p2b.summary, p2.summary]).map((g) => g.game_id),
    ).toEqual(['g-0', 'g-2', 'g-2', 'g-1']);

    const storage = createMemoryGameStorage();
    expect(parseGameJson(serializeGameJson(p1))?.summary.game_id).toBe('g-1');

    await storage.saveGame(p1);
    await storage.saveGame(p2);
    await storage.saveGame(makePayload('g-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T03:00:00Z'));
    await storage.saveGame(makePayload('g-1', '{"seq":9}\n', '2027-01-01T04:00:00Z'));

    const list = await storage.listGames();
    expect(list.map((g) => g.game_id)).toEqual(['g-1', 'g-2']);
    expect((await storage.loadGame('g-1'))?.events_jsonl).toBe('{"seq":9}\n');
    expect(await storage.loadGame('missing')).toBeNull();

    await storage.deleteGame('g-2');
    expect((await storage.rebuildIndex()).map((g) => g.game_id)).toEqual(['g-1']);
  });

  it('persists via OPFS and falls back cleanly when OPFS is unavailable', async () => {
    const logger = createNoopLogger();
    const fakeRoot = createFakeOpfsDir();
    const opfs = createOpfsGameStorage(() => Promise.resolve(fakeRoot), logger);

    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));
    await opfs.saveGame(makePayload('opfs-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));

    // Add stray file, empty dir, and corrupt dir inside mahjong-games to cover scan/load guards.
    const gamesDir = await fakeRoot.getDirectoryHandle('mahjong-games', { create: true });
    await gamesDir.getFileHandle('stray.txt', { create: true });
    await gamesDir.getDirectoryHandle('empty-dir', { create: true });
    const badDir = await gamesDir.getDirectoryHandle('corrupt-dir', { create: true });
    const badGameFile = await badDir.getFileHandle('game.json', { create: true });
    const bw = await badGameFile.createWritable();
    await bw.write('{bad-json');
    await bw.close();
    const badEvFile = await badDir.getFileHandle('events.jsonl', { create: true });
    const bew = await badEvFile.createWritable();
    await bew.write('');
    await bew.close();

    expect((await opfs.listGames()).map((g) => g.game_id)).toEqual(['opfs-1']);
    expect((await opfs.loadGame('opfs-1'))?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n');
    expect(await opfs.loadGame('empty-dir')).toBeNull();
    expect(await opfs.loadGame('corrupt-dir')).toBeNull();
    expect(await opfs.loadGame('unknown')).toBeNull();
    expect((await opfs.rebuildIndex())).toHaveLength(1);
    await opfs.deleteGame('opfs-1');
    expect(await opfs.listGames()).toHaveLength(0);

    // Undefined getter, null root, rejected getRootDir, and removeEntry NotFoundError vs hard error.
    const warnings: { readonly category: string; readonly msg: string }[] = [];
    const spyLogger = {
      debug: () => undefined,
      info: () => undefined,
      warn: (category: string, msg: string) => {
        warnings.push({ category, msg });
      },
      error: () => undefined,
    };
    const undefOpfs = createOpfsGameStorage(undefined, spyLogger);
    expect(await undefOpfs.listGames()).toEqual([]);
    const nullOpfs = createOpfsGameStorage(() => Promise.resolve(null), spyLogger);
    expect(await nullOpfs.listGames()).toEqual([]);
    const deniedOpfs = createOpfsGameStorage(() => Promise.reject(new Error('denied')), spyLogger);
    await deniedOpfs.saveGame(makePayload('fb-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
    expect((await deniedOpfs.listGames()).map((g) => g.game_id)).toEqual(['fb-1']);
    expect((await deniedOpfs.loadGame('fb-1'))?.summary.game_id).toBe('fb-1');
    await deniedOpfs.deleteGame('fb-1');
    expect(await deniedOpfs.rebuildIndex()).toHaveLength(0);
    expect(warnings.filter((w) => w.category === 'game-storage').length).toBeGreaterThanOrEqual(3);

    const notFoundDir: OpfsDirectoryHandleLike = {
      ...fakeRoot,
      getDirectoryHandle: () =>
        Promise.resolve({
          ...fakeRoot,
          removeEntry: () => Promise.reject(new DOMException('missing', 'NotFoundError')),
        }),
    };
    const notFoundOpfs = createOpfsGameStorage(() => Promise.resolve(notFoundDir), spyLogger);
    await expect(notFoundOpfs.deleteGame('missing')).resolves.toBeUndefined();

    const errRemoveDir: OpfsDirectoryHandleLike = {
      ...fakeRoot,
      getDirectoryHandle: () =>
        Promise.resolve({
          ...fakeRoot,
          removeEntry: () => Promise.reject(new Error('busy')),
        }),
    };
    const errDelOpfs = createOpfsGameStorage(() => Promise.resolve(errRemoveDir), spyLogger);
    await expect(errDelOpfs.deleteGame('any')).rejects.toThrow('busy');
  });

  it('writes game.json + append-only events.jsonl on disk under isolated profile dir', async () => {
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'mahjong-storage-'));
    try {
      const storage = createNodeFileGameStorage(tmpDir, createNoopLogger());
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z'));
      // Same events (0-length append) and cache-hit listGames.
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:01Z'));
      expect((await storage.listGames()).map((g) => g.game_id)).toEqual(['disk-1']);

      // Empty dir & corrupt game.json dir.
      await fs.mkdir(path.join(tmpDir, 'games', 'empty-game'), { recursive: true });
      await fs.mkdir(path.join(tmpDir, 'games', 'bad-game'), { recursive: true });
      await fs.writeFile(path.join(tmpDir, 'games', 'bad-game', 'game.json'), '{bad', 'utf8');
      await fs.writeFile(path.join(tmpDir, 'games', 'bad-game', 'events.jsonl'), '', 'utf8');
      expect(await storage.loadGame('bad-game')).toBeNull();

      const loaded = await storage.loadGame('disk-1');
      expect(loaded?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n');

      // Delete index.json and verify rebuildIndex reconstructs it from disk folders.
      await fs.rm(path.join(tmpDir, 'games', 'index.json'));
      const rebuilt = await storage.rebuildIndex();
      expect(rebuilt.map((g) => g.game_id)).toEqual(['disk-1']);

      // Non-array index.json -> falls through to scanDisk.
      await fs.writeFile(path.join(tmpDir, 'games', 'index.json'), '{"not":"array"}', 'utf8');
      expect((await storage.listGames()).map((g) => g.game_id)).toEqual(['disk-1']);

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
