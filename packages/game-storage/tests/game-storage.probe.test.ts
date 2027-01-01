import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import { createNoopLogger, type StoredGamePayload } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { createNodeFileGameStorage } from '../src/host/index.js';
import {
  createOpfsGameStorage,
  parseGameJson,
  sanitizeGameDirName,
  type OpfsDirectoryHandleLike,
  type OpfsFileHandleLike,
} from '../src/index.js';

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

function createFakeOpfsDir(options?: {
  readonly onEventsGetFile?: (callIndex: number) => Promise<void>;
}): OpfsDirectoryHandleLike {
  const dirs = new Map<string, OpfsDirectoryHandleLike>();
  const files = new Map<string, string>();
  let eventsGetFileCalls = 0;

  const makeFileHandle = (name: string): OpfsFileHandleLike => ({
    getFile: async () => {
      if (name === 'events.jsonl' && options?.onEventsGetFile !== undefined) {
        eventsGetFileCalls += 1;
        await options.onEventsGetFile(eventsGetFileCalls);
      }
      const content = files.get(name) ?? '';
      return {
        text: () => Promise.resolve(content),
        size: Buffer.byteLength(content, 'utf8'),
      };
    },
    createWritable: (opts) => {
      let current = opts?.keepExistingData === true ? (files.get(name) ?? '') : '';
      return Promise.resolve({
        write: (data) => {
          if (typeof data === 'string') {
            current = data;
          } else {
            const buf = Buffer.from(current, 'utf8');
            const prefix = buf.subarray(0, data.position).toString('utf8');
            current = prefix + data.data;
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

  return {
    getDirectoryHandle: (name, opts) => {
      const existing = dirs.get(name);
      if (existing !== undefined) {
        return Promise.resolve(existing);
      }
      if (opts?.create !== true) {
        return Promise.reject(new Error(`dir not found: ${name}`));
      }
      const created = createFakeOpfsDir(options);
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
}

describe('game-storage boundary, concurrency, error handling, and validation', () => {
  it('blocks dot-segment path traversal so deleteGame("..") and deleteGame(".") stay inside games/', async () => {
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'mahjong-storage-traversal-'));
    try {
      const siblingFile = path.join(tmpDir, 'profile-settings.json');
      await fs.writeFile(siblingFile, '{"keep":true}\n', 'utf8');

      const storage = createNodeFileGameStorage(tmpDir, createNoopLogger());
      await storage.saveGame(makePayload('safe-game', '{"seq":1}\n', '2027-01-01T01:00:00Z'));

      await storage.deleteGame('..');

      await expect(fs.readFile(siblingFile, 'utf8')).resolves.toBe('{"keep":true}\n');
      expect(await storage.loadGame('safe-game')).not.toBeNull();
      expect(sanitizeGameDirName('..')).not.toBe('..');
      expect(sanitizeGameDirName('.')).not.toBe('.');
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  });

  it('serializes concurrent saveGame calls on the same game in node file storage', async () => {
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'mahjong-storage-node-race-'));
    try {
      const storage = createNodeFileGameStorage(tmpDir, createNoopLogger());
      await storage.saveGame(makePayload('race-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));

      await Promise.all([
        storage.saveGame(makePayload('race-1', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z')),
        storage.saveGame(
          makePayload('race-1', '{"seq":1}\n{"seq":2}\n{"seq":3}\n', '2027-01-01T03:00:00Z'),
        ),
      ]);

      const loaded = await storage.loadGame('race-1');
      expect(loaded?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n{"seq":3}\n');
      expect(loaded?.summary.updated_at).toBe('2027-01-01T03:00:00Z');
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  });

  it('serializes concurrent saveGame calls on the same game in OPFS storage', async () => {
    let resolveCall3: (() => void) | null = null;
    const call3Promise = new Promise<void>((resolve) => {
      resolveCall3 = resolve;
    });
    let resolveCall4: (() => void) | null = null;
    const call4Promise = new Promise<void>((resolve) => {
      resolveCall4 = resolve;
    });

    const fakeRoot = createFakeOpfsDir({
      onEventsGetFile: async (callIndex) => {
        if (callIndex === 2) {
          resolveCall3?.();
        } else if (callIndex === 3) {
          await call3Promise;
          setTimeout(() => {
            resolveCall4?.();
          }, 5);
        } else if (callIndex === 4) {
          await call4Promise;
        }
      },
    });

    const storage = createOpfsGameStorage(() => Promise.resolve(fakeRoot), createNoopLogger());
    await storage.saveGame(makePayload('race-opfs', '{"seq":1}\n', '2027-01-01T01:00:00Z'));

    await Promise.all([
      storage.saveGame(makePayload('race-opfs', '{"seq":1}\n{"seq":2}\n', '2027-01-01T02:00:00Z')),
      storage.saveGame(
        makePayload('race-opfs', '{"seq":1}\n{"seq":2}\n{"seq":3}\n', '2027-01-01T03:00:00Z'),
      ),
    ]);

    const loaded = await storage.loadGame('race-opfs');
    expect(loaded?.events_jsonl).toBe('{"seq":1}\n{"seq":2}\n{"seq":3}\n');
  });

  it('propagates non-NotFoundError failures from OPFS deleteGame', async () => {
    const fakeRoot = createFakeOpfsDir();
    const lockErr = new DOMException('Entry is locked', 'NoModificationAllowedError');
    const wrappedRoot: OpfsDirectoryHandleLike = {
      ...fakeRoot,
      getDirectoryHandle: async (name, opts) => {
        const sub = await fakeRoot.getDirectoryHandle(name, opts);
        if (name !== 'mahjong-games') {
          return sub;
        }
        return {
          ...sub,
          removeEntry: () => Promise.reject(lockErr),
        };
      },
    };
    const storage = createOpfsGameStorage(() => Promise.resolve(wrappedRoot), createNoopLogger());
    await storage.saveGame(makePayload('locked-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));

    await expect(storage.deleteGame('locked-1')).rejects.toThrow('Entry is locked');
  });

  it('rebuilds index.json when it contains malformed single-element entries', async () => {
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), 'mahjong-storage-corrupt-index-'));
    try {
      const storage = createNodeFileGameStorage(tmpDir, createNoopLogger());
      await storage.saveGame(makePayload('disk-1', '{"seq":1}\n', '2027-01-01T01:00:00Z'));
      await fs.writeFile(path.join(tmpDir, 'games', 'index.json'), '[null]\n', 'utf8');

      const games = await storage.listGames();
      expect(games.map((g) => g.game_id)).toEqual(['disk-1']);
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  });

  it('rejects malformed game.json payloads with non-object summary/meta or unsupported schema_version', () => {
    expect(parseGameJson('{"summary":[],"meta":[]}')).toBeNull();
    expect(parseGameJson('{"schema_version":99,"summary":{},"meta":{}}')).toBeNull();
  });
});
