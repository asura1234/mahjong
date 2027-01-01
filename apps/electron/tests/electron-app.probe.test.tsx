import fs from 'node:fs';
import fsPromises from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

import type { LogRecord } from '@mahjong/ui-contract';
import { afterEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  ipcHandlers: new Map<string, (...args: unknown[]) => unknown>(),
  ipcListeners: new Map<string, (...args: unknown[]) => void>(),
  appListeners: new Map<string, () => void>(),
  windowListeners: new Map<string, () => void>(),
  workerListeners: new Map<string, (...args: unknown[]) => void>(),
  forkArgs: [] as string[][],
  loadUrlMock: vi.fn(() => Promise.resolve()),
  loadFileMock: vi.fn(() => Promise.resolve()),
  showInactiveMock: vi.fn(),
  killWorkerMock: vi.fn(),
  appQuitMock: vi.fn(),
  appSetPathMock: vi.fn(),
  appGetPathMock: vi.fn(() => '/tmp/mock-electron-userdata'),
  appendSwitchMock: vi.fn(),
  dockHideMock: vi.fn(),
}));

const {
  ipcHandlers,
  ipcListeners,
  appListeners,
  windowListeners,
  workerListeners,
  forkArgs,
  loadUrlMock,
  loadFileMock,
  killWorkerMock,
} = mocks;

vi.mock('electron', () => ({
  app: {
    setPath: mocks.appSetPathMock,
    getPath: mocks.appGetPathMock,
    commandLine: { appendSwitch: mocks.appendSwitchMock },
    whenReady: () => Promise.resolve(),
    dock: { hide: mocks.dockHideMock },
    on: (ev: string, fn: () => void) => {
      mocks.appListeners.set(ev, fn);
    },
    quit: mocks.appQuitMock,
  },
  BrowserWindow: class MockBrowserWindow {
    public once(ev: string, fn: () => void): void {
      mocks.windowListeners.set(ev, fn);
    }
    public showInactive = mocks.showInactiveMock;
    public loadURL = mocks.loadUrlMock;
    public loadFile = mocks.loadFileMock;
  },
  ipcMain: {
    handle: (ch: string, fn: (...args: unknown[]) => unknown) => {
      mocks.ipcHandlers.set(ch, fn);
    },
    on: (ch: string, fn: (...args: unknown[]) => void) => {
      mocks.ipcListeners.set(ch, fn);
    },
  },
  utilityProcess: {
    fork: vi.fn((_script: string, args: string[] = []) => {
      mocks.forkArgs.push(args);
      return {
        on: (ev: string, fn: (...cbArgs: unknown[]) => void) => {
          mocks.workerListeners.set(ev, fn);
        },
        postMessage: vi.fn(),
        kill: mocks.killWorkerMock,
      };
    }),
  },
}));

import { parseElectronCliArgs } from '../src/main/cli-args.js';
import { createNdjsonFileLogSink } from '../src/main/log-sink.js';
import { bootElectronApp } from '../src/main/main.js';
import { startUtilityWorkerHost } from '../src/utility/utility.js';

interface RpcResponse {
  readonly id: number;
  readonly ok: boolean;
  readonly result?: unknown;
  readonly error?: { readonly code?: string; readonly message: string };
}

function createFakeParentPort() {
  const responses: unknown[] = [];
  const listeners: ((ev: { readonly data: unknown }) => void)[] = [];
  const port = {
    postMessage: (msg: unknown) => {
      responses.push(msg);
    },
    on: (_ev: 'message', fn: (ev: { readonly data: unknown }) => void) => {
      listeners.push(fn);
    },
  };
  const sendRpc = async (
    id: number,
    channel: string,
    method: string,
    payload?: unknown,
  ): Promise<RpcResponse> => {
    const dispatch = listeners[0];
    if (dispatch === undefined) {
      throw new Error('Expected utility message listener');
    }
    const startLen = responses.length;
    dispatch({ data: { id, channel, method, payload } });
    for (let i = 0; i < 40; i += 1) {
      const found = responses
        .slice(startLen)
        .find(
          (r): r is RpcResponse =>
            r !== null && typeof r === 'object' && 'id' in r && r.id === id,
        );
      if (found !== undefined) {
        return found;
      }
      await new Promise((r) => setTimeout(r, 10));
    }
    throw new Error(`Timed out waiting for RPC #${String(id)} (${channel}.${method})`);
  };
  return { port, listeners, responses, sendRpc };
}

const tempDirs: string[] = [];

afterEach(() => {
  vi.restoreAllMocks();
  vi.clearAllMocks();
  ipcHandlers.clear();
  ipcListeners.clear();
  appListeners.clear();
  windowListeners.clear();
  workerListeners.clear();
  forkArgs.length = 0;
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('apps/electron security, lifecycle, path resolution, and CLI validation', () => {
  it('rejects path traversal gameId in storage deleteGame and preserves sibling profileDir files', async () => {
    const profileDir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-traversal-'));
    tempDirs.push(profileDir);
    const sentinel = path.join(profileDir, 'userdata-sentinel.txt');
    fs.writeFileSync(sentinel, 'keep-me', 'utf8');

    const { port, sendRpc } = createFakeParentPort();
    startUtilityWorkerHost(['node', 'utility.mjs', '--profile', profileDir], port);

    const res = await sendRpc(1, 'storage', 'deleteGame', '..');
    expect({ ok: res.ok, sentinelExists: fs.existsSync(sentinel) }).toEqual({
      ok: false,
      sentinelExists: true,
    });
  });

  it('keeps default utility profile directory inside repository root when --profile is omitted', async () => {
    const capturedPaths: string[] = [];
    vi.spyOn(fsPromises, 'mkdir').mockImplementation((target) => {
      capturedPaths.push(String(target));
      return Promise.reject(new Error('probe-stop-before-disk-write'));
    });

    const { port, sendRpc } = createFakeParentPort();
    startUtilityWorkerHost(['node', 'utility.mjs'], port);
    await sendRpc(1, 'storage', 'listGames');

    const repoRoot = path.resolve(process.cwd());
    expect(capturedPaths.length).toBeGreaterThan(0);
    expect(capturedPaths[0]).toMatch(new RegExp(`^${repoRoot.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}[\\\\/]`));
  });

  it('rejects Object.prototype method names on engine channel without throwing synchronously and rejects unknown channels', async () => {
    const profileDir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-proto-'));
    tempDirs.push(profileDir);

    const { port, listeners, sendRpc } = createFakeParentPort();
    startUtilityWorkerHost(['node', 'utility.mjs', '--profile', profileDir], port);
    const dispatch = listeners[0];
    if (dispatch === undefined) {
      throw new Error('Expected utility message listener');
    }

    expect(() => {
      dispatch({ data: { id: 1, channel: 'engine', method: 'toString', payload: undefined } });
    }).not.toThrow();
    expect(() => {
      dispatch({ data: { id: 2, channel: 'engine', method: '__proto__', payload: undefined } });
    }).not.toThrow();

    const unknownChannelRes = await sendRpc(3, 'invalid-channel', 'listGames');
    expect(unknownChannelRes.ok).toBe(false);
  });

  it('registers utility process exit listener and rejects in-flight IPC calls when worker exits', async () => {
    await bootElectronApp(['electron', 'main.mjs']);
    const engineRpc = ipcHandlers.get('mahjong:engine');
    if (engineRpc === undefined) {
      throw new Error('Expected mahjong:engine IPC handler');
    }

    const pending = engineRpc({}, 'listPresets', undefined) as Promise<unknown>;
    const onExit = workerListeners.get('exit');
    expect(onExit).toBeTypeOf('function');
    onExit?.(1);
    await expect(pending).rejects.toThrow();
  });

  it('kills forked utility worker when renderer loadFile rejects during bootElectronApp', async () => {
    loadFileMock.mockRejectedValueOnce(new Error('ERR_FILE_NOT_FOUND'));

    await expect(bootElectronApp(['electron', 'main.mjs'])).rejects.toThrow('ERR_FILE_NOT_FOUND');
    expect(killWorkerMock).toHaveBeenCalledTimes(1);
  });

  it('redacts forbidden engine keys in NDJSON log sink and tolerates malformed mahjong:log payloads', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-log-redact-'));
    tempDirs.push(dir);
    const logPath = path.join(dir, 'events.ndjson');

    const sink = createNdjsonFileLogSink(logPath);
    const secretRecord: LogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'el-sec',
      platform: 'electron',
      source: 'renderer',
      level: 'info',
      category: 'probe-leak',
      msg: 'debug dump',
      data: {
        wall_order: [1, 2, 3],
        shuffle_seed: 42,
        concealed_hands: [[9, 10]],
      },
    };
    sink.emit(secretRecord);

    const written = fs.readFileSync(logPath, 'utf8').trim();
    const parsed = JSON.parse(written) as { data: Record<string, unknown> };
    expect(parsed.data['wall_order']).toBe('[redacted]');
    expect(parsed.data['shuffle_seed']).toBe('[redacted]');
    expect(parsed.data['concealed_hands']).toBe('[redacted]');

    await bootElectronApp(['electron', 'main.mjs', '--log-file', logPath]);
    const logListener = ipcListeners.get('mahjong:log');
    if (logListener === undefined) {
      throw new Error('Expected mahjong:log IPC listener');
    }
    expect(() => {
      logListener({}, { ...secretRecord, data: { big: 1n } });
    }).not.toThrow();
  });

  it('rejects remote non-loopback --url origins before loading BrowserWindow with preload IPC', async () => {
    await expect(
      bootElectronApp(['electron', 'main.mjs', '--url', 'https://evil.example/pwn']),
    ).rejects.toThrow();
    expect(loadUrlMock).not.toHaveBeenCalled();
  });

  it('rejects empty-string CLI flags and negative --seed incompatible with Rust u64', () => {
    const emptyFlags = parseElectronCliArgs([
      'electron',
      'main.mjs',
      '--profile',
      '',
      '--seed',
      '',
      '--fixture',
      '',
    ]);
    const negSeed = parseElectronCliArgs(['electron', 'main.mjs', '--seed', '-1']);
    expect({
      profileDir: emptyFlags.profileDir,
      seed: emptyFlags.seed,
      fixtureId: emptyFlags.fixtureId,
      negativeSeed: negSeed.seed,
    }).toEqual({
      profileDir: null,
      seed: null,
      fixtureId: null,
      negativeSeed: null,
    });
  });
});
