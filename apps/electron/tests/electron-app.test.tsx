import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import type { LogRecord } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mocks = vi.hoisted(() => ({
  ipcHandlers: new Map<string, (...args: unknown[]) => unknown>(),
  ipcListeners: new Map<string, (...args: unknown[]) => void>(),
  appListeners: new Map<string, () => void>(),
  windowListeners: new Map<string, () => void>(),
  exposedBridges: new Map<string, unknown>(),
  workerListeners: new Map<string, (msg: unknown) => void>(),
  workerPosted: [] as unknown[],
  loadUrlMock: vi.fn(() => Promise.resolve()),
  loadFileMock: vi.fn(() => Promise.resolve()),
  showInactiveMock: vi.fn(),
  killWorkerMock: vi.fn(),
  appQuitMock: vi.fn(),
  appSetPathMock: vi.fn(),
  appGetPathMock: vi.fn(() => '/tmp/mock-userdata'),
  appendSwitchMock: vi.fn(),
  dockHideMock: vi.fn(),
  setWindowOpenHandlerMock: vi.fn(),
  ipcRendererInvokeMock: vi.fn(() => Promise.resolve({ ok: true })),
  ipcRendererSendMock: vi.fn(),
}));

const {
  ipcHandlers,
  ipcListeners,
  appListeners,
  windowListeners,
  exposedBridges,
  workerListeners,
  workerPosted,
  loadUrlMock,
  loadFileMock,
  showInactiveMock,
  killWorkerMock,
  appQuitMock,
  appSetPathMock,
  appendSwitchMock,
  ipcRendererInvokeMock,
  ipcRendererSendMock,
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
    public webContents = {
      setWindowOpenHandler: mocks.setWindowOpenHandlerMock,
    };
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
    fork: vi.fn(() => ({
      on: (ev: string, fn: (msg: unknown) => void) => {
        mocks.workerListeners.set(ev, fn);
      },
      postMessage: (msg: unknown) => {
        mocks.workerPosted.push(msg);
      },
      kill: mocks.killWorkerMock,
    })),
  },
  contextBridge: {
    exposeInMainWorld: (key: string, api: unknown) => {
      mocks.exposedBridges.set(key, api);
    },
  },
  ipcRenderer: {
    invoke: mocks.ipcRendererInvokeMock,
    send: mocks.ipcRendererSendMock,
  },
}));

import { parseElectronCliArgs } from '../src/main/cli-args.js';
import { createNdjsonFileLogSink } from '../src/main/log-sink.js';
import { bootElectronApp } from '../src/main/main.js';
import '../src/preload/preload.js';
import { AppRoot } from '../src/renderer/AppRoot.js';
import { createElectronHostBindings } from '../src/renderer/electron-host.js';
import { mountElectronApp } from '../src/renderer/main.js';
import { startUtilityWorkerHost } from '../src/utility/utility.js';

function createMockCtx(): CanvasRenderingContext2D {
  const noop = vi.fn();
  return {
    save: noop,
    restore: noop,
    setTransform: noop,
    translate: noop,
    rotate: noop,
    scale: noop,
    clearRect: noop,
    fillRect: noop,
    strokeRect: noop,
    beginPath: noop,
    closePath: noop,
    moveTo: noop,
    lineTo: noop,
    quadraticCurveTo: noop,
    arc: noop,
    rect: noop,
    roundRect: noop,
    fill: noop,
    stroke: noop,
    fillText: noop,
    drawImage: noop,
    createRadialGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;
}

const tempDirs: string[] = [];

afterEach(() => {
  delete window.mahjongElectron;
  document.body.innerHTML = '';
  vi.clearAllMocks();
  ipcHandlers.clear();
  ipcListeners.clear();
  appListeners.clear();
  windowListeners.clear();
  workerListeners.clear();
  workerPosted.length = 0;
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('apps/electron main, preload, utility worker, and renderer host', () => {
  it('parses CLI args and writes NDJSON log sink files cleanly', () => {
    const defaults = parseElectronCliArgs(['electron', 'main.mjs']);
    expect(defaults.viewportWidth).toBe(1440);
    expect(defaults.viewportHeight).toBe(900);
    expect(defaults.dpr).toBeNull();
    expect(defaults.background).toBe(false);

    const parsed = parseElectronCliArgs([
      'electron',
      'main.mjs',
      '--profile',
      '/tmp/p',
      '--viewport',
      '1280x720',
      '--dpr',
      '2',
      '--log-file',
      '/tmp/l.ndjson',
      '--fixture',
      'manual-sorting',
      '--seed',
      '42',
      '--url',
      'http://127.0.0.1:5173',
      '--session-id',
      'el-1',
      '--background',
    ]);
    expect(parsed.profileDir).toBe('/tmp/p');
    expect(parsed.viewportWidth).toBe(1280);
    expect(parsed.viewportHeight).toBe(720);
    expect(parsed.dpr).toBe(2);
    expect(parsed.seed).toBe(42);
    expect(parsed.background).toBe(true);

    const invalid = parseElectronCliArgs([
      'electron',
      '--viewport',
      'bad',
      '--dpr',
      '-1',
      '--seed',
      'abc',
      '--profile',
      '--background',
    ]);
    expect(invalid.viewportWidth).toBe(1440);
    expect(invalid.profileDir).toBeNull();
    expect(invalid.dpr).toBeNull();
    expect(invalid.seed).toBeNull();

    const sampleRecord: LogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'el-1',
      platform: 'electron',
      source: 'main',
      level: 'info',
      category: 'boot',
      msg: 'ok',
    };
    createNdjsonFileLogSink(null).emit(sampleRecord);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-log-'));
    tempDirs.push(dir);
    const logPath = path.join(dir, 'logs', 'events.ndjson');
    const sink = createNdjsonFileLogSink(logPath);
    sink.emit(sampleRecord);
    sink.emit({ ...sampleRecord, seq: 2 });
    // Malformed non-object and circular payloads are ignored cleanly without throwing.
    sink.emit(null as unknown as LogRecord);
    const circular: Record<string, unknown> = { ...sampleRecord };
    circular['self'] = circular;
    sink.emit(circular as unknown as LogRecord);
    expect(fs.readFileSync(logPath, 'utf8').trim().split('\n')).toHaveLength(2);
  });

  it('exposes preload bridge and boots Electron main process in both URL/background and file modes', async () => {
    const api = exposedBridges.get('mahjongElectron') as {
      invokeEngine: (m: string, p?: unknown) => Promise<unknown>;
      invokeStorage: (m: string, p?: unknown) => Promise<unknown>;
      getLaunchInfo: () => Promise<unknown>;
      emitLog: (r: LogRecord) => void;
    };
    expect(api).toBeDefined();
    await api.invokeEngine('listPresets');
    await api.invokeStorage('listGames');
    await api.getLaunchInfo();
    api.emitLog({
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 's',
      platform: 'electron',
      source: 'preload',
      level: 'info',
      category: 'c',
      msg: 'm',
    });
    expect(ipcRendererInvokeMock).toHaveBeenCalledTimes(3);
    expect(ipcRendererInvokeMock).toHaveBeenNthCalledWith(1, 'mahjong:engine', 'listPresets', undefined);
    expect(ipcRendererInvokeMock).toHaveBeenNthCalledWith(2, 'mahjong:storage', 'listGames', undefined);
    expect(ipcRendererInvokeMock).toHaveBeenNthCalledWith(3, 'mahjong:launch-info');
    expect(ipcRendererSendMock).toHaveBeenCalledTimes(1);
    expect(ipcRendererSendMock).toHaveBeenCalledWith(
      'mahjong:log',
      expect.objectContaining({
        sessionId: 's',
        platform: 'electron',
        source: 'preload',
        category: 'c',
        msg: 'm',
      }),
    );

    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-main-'));
    tempDirs.push(dir);
    const logPath = path.join(dir, 'events.ndjson');
    await bootElectronApp([
      'electron',
      'main.mjs',
      '--profile',
      dir,
      '--dpr',
      '2',
      '--log-file',
      logPath,
      '--url',
      'http://127.0.0.1:9000',
      '--background',
      '--session-id',
      'el-bg',
    ]);
    expect(appSetPathMock).toHaveBeenCalledWith('userData', dir);
    expect(appendSwitchMock).toHaveBeenCalled();
    expect(loadUrlMock).toHaveBeenCalledWith('http://127.0.0.1:9000');
    windowListeners.get('ready-to-show')?.();
    expect(showInactiveMock).toHaveBeenCalled();

    const engineRpc = ipcHandlers.get('mahjong:engine');
    const storageRpc = ipcHandlers.get('mahjong:storage');
    const infoRpc = ipcHandlers.get('mahjong:launch-info');
    const logListener = ipcListeners.get('mahjong:log');
    const onWorkerMsg = workerListeners.get('message');
    if (
      engineRpc === undefined ||
      storageRpc === undefined ||
      infoRpc === undefined ||
      logListener === undefined ||
      onWorkerMsg === undefined
    ) {
      throw new Error('Expected Electron IPC and worker listeners');
    }

    expect((infoRpc() as { sessionId: string }).sessionId).toBe('el-bg');
    logListener({}, {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'el-bg',
      platform: 'electron',
      source: 'renderer',
      level: 'info',
      category: 'ui',
      msg: 'hello',
    });

    const p1 = engineRpc({}, 'listPresets', undefined) as Promise<unknown>;
    expect(workerPosted[0]).toEqual({
      id: 1,
      channel: 'engine',
      method: 'listPresets',
      payload: undefined,
    });
    onWorkerMsg({
      __mahjong_log__: {
        ts: '2027-01-01T00:00:00.000Z',
        seq: 2,
        sessionId: 'el-bg',
        platform: 'electron',
        source: 'utility',
        level: 'info',
        category: 'u',
        msg: 'util',
      },
    });
    onWorkerMsg('ignore-me');
    onWorkerMsg({ id: 9999, ok: true, result: null });
    onWorkerMsg({ id: 1, ok: true, result: ['p1'] });
    expect(await p1).toEqual(['p1']);

    const p2 = storageRpc({}, 'listGames', undefined) as Promise<unknown>;
    onWorkerMsg({ id: 2, ok: false, error: { code: 'storage_error', message: 'disk err' } });
    await expect(p2).rejects.toThrow('disk err');

    const p3 = storageRpc({}, 'listGames', undefined) as Promise<unknown>;
    onWorkerMsg({ id: 3, ok: false });
    await expect(p3).rejects.toThrow('Utility process error');

    // Verify logSink wrote main, renderer, and utility log lines.
    const writtenLines = fs.readFileSync(logPath, 'utf8').trim().split('\n');
    expect(writtenLines.length).toBeGreaterThanOrEqual(3);
    // Verify window open handler denies popups.
    const openHandler = mocks.setWindowOpenHandlerMock.mock.calls[0]?.[0] as
      | (() => { readonly action: string })
      | undefined;
    expect(openHandler?.()).toEqual({ action: 'deny' });

    // Verify exited worker rejects subsequent IPC calls immediately.
    const onExit = workerListeners.get('exit');
    onExit?.(0);
    await expect(engineRpc({}, 'listPresets', undefined) as Promise<unknown>).rejects.toThrow(
      'Utility process has exited',
    );

    // Invalid URL format rejects before loading BrowserWindow.
    await expect(bootElectronApp(['electron', 'main.mjs', '--url', 'not-a-url'])).rejects.toThrow(
      'Invalid renderer URL',
    );

    appListeners.get('window-all-closed')?.();
    expect(killWorkerMock).toHaveBeenCalled();
    expect(appQuitMock).toHaveBeenCalled();

    // Also test default loadFile mode without --background/--url/--profile.
    await bootElectronApp(['electron', 'main.mjs']);
    expect(loadFileMock).toHaveBeenCalled();
  });

  it('runs utility worker RPC host over a simulated parentPort for engine & storage', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'el-util-'));
    tempDirs.push(dir);
    const responses: unknown[] = [];
    const listeners: ((ev: { readonly data: unknown }) => void)[] = [];
    const fakePort = {
      postMessage: (msg: unknown) => {
        responses.push(msg);
      },
      on: (_ev: 'message', fn: (ev: { readonly data: unknown }) => void) => {
        listeners.push(fn);
      },
    };

    // Calling without parentPort returns cleanly.
    startUtilityWorkerHost(['node', 'utility.mjs'], undefined);
    startUtilityWorkerHost(['node', 'utility.mjs', '--profile', dir], fakePort);
    const dispatch = listeners[0];
    if (dispatch === undefined) {
      throw new Error('Expected utility message listener');
    }

    const sendRpc = async (
      id: number,
      channel: 'engine' | 'storage',
      method: string,
      payload?: unknown,
    ) => {
      const startLen = responses.length;
      dispatch({ data: { id, channel, method, payload } });
      for (let i = 0; i < 40; i += 1) {
        const found = responses
          .slice(startLen)
          .find(
            (r): r is { id: number; ok: boolean; result?: unknown; error?: { message: string } } =>
              r !== null && typeof r === 'object' && 'id' in r && r.id === id,
          );
        if (found !== undefined) {
          return found;
        }
        await new Promise((r) => setTimeout(r, 10));
      }
      throw new Error(`Timed out waiting for RPC #${String(id)} (${method})`);
    };

    // Malformed message ignored cleanly.
    dispatch({ data: 'bad-msg' });

    const verRes = await sendRpc(1, 'engine', 'engineVersion');
    expect(verRes.ok).toBe(true);
    expect(typeof verRes.result).toBe('string');
    const presetsRes = await sendRpc(2, 'engine', 'listPresets');
    expect(presetsRes.ok).toBe(true);
    expect((presetsRes.result as readonly unknown[]).length).toBeGreaterThan(0);
    const summaryRes = await sendRpc(3, 'engine', 'presetSummary', 'sichuan-xuezhan');
    expect(summaryRes.ok).toBe(true);
    expect((summaryRes.result as { id: string }).id).toBe('sichuan-xuezhan');
    const fixturesRes = await sendRpc(4, 'engine', 'listFixtures');
    expect(fixturesRes.ok).toBe(true);
    expect((fixturesRes.result as readonly unknown[]).length).toBeGreaterThan(0);
    const newGameRes = await sendRpc(5, 'engine', 'newGame', { preset_id: 'sichuan-xuezhan', seed: 9, human_seat: 0 });
    expect(newGameRes.ok).toBe(true);
    expect((newGameRes.result as { preset_id: string }).preset_id).toBe('sichuan-xuezhan');
    const loadFixRes = await sendRpc(6, 'engine', 'loadFixture', { fixture_id: 'manual-sorting' });
    expect(loadFixRes.ok).toBe(true);
    expect((loadFixRes.result as { phase: string }).phase).toBe('discard');
    const seatViewRes = await sendRpc(7, 'engine', 'seatView');
    expect(seatViewRes.ok).toBe(true);
    expect((seatViewRes.result as { human_seat: number }).human_seat).toBe(0);
    const godViewRes = await sendRpc(8, 'engine', 'godView');
    expect(godViewRes.ok).toBe(true);
    expect((godViewRes.result as { practice_god_view_used: boolean }).practice_god_view_used).toBe(true);
    const visRes = await sendRpc(9, 'engine', 'visibleSince', true);
    expect(visRes.ok).toBe(true);
    expect(Array.isArray((visRes.result as { events: unknown[] }).events)).toBe(true);
    const classifyRes = await sendRpc(10, 'engine', 'classifyAction', { Pong: null });
    expect(classifyRes.ok).toBe(true);
    expect(typeof classifyRes.result).toBe('object');
    expect(Object.keys(classifyRes.result as Record<string, unknown>).length).toBe(1);
    const viewRes = await sendRpc(11, 'engine', 'seatView');
    const firstHandle = (
      viewRes.result as { seat_view: { layout: { rows: number[][] } } }
    ).seat_view.layout.rows[0]?.[0];
    const rearrangeRes = await sendRpc(12, 'engine', 'rearrange', {
      operation: { kind: 'move_to_upper_row', tile: firstHandle },
    });
    expect(rearrangeRes.ok).toBe(true);
    expect((rearrangeRes.result as { view: { seat_view: { layout: { rows: number[][] } } } }).view.seat_view.layout.rows.length).toBe(2);
    const expireRes = await sendRpc(13, 'engine', 'expireHuman', { step_bots_after: false });
    expect(expireRes.ok).toBe(true);
    expect((expireRes.result as { view: { game_id: string } }).view.game_id.length).toBeGreaterThan(0);
    const stepBotsRes = await sendRpc(14, 'engine', 'stepBots', { max_steps: 1 });
    expect(stepBotsRes.ok).toBe(true);
    expect(Array.isArray((stepBotsRes.result as { bot_steps: unknown[] }).bot_steps)).toBe(true);
    const undoFixRes = await sendRpc(140, 'engine', 'loadFixture', { fixture_id: 'undo-and-branching' });
    expect(undoFixRes.ok).toBe(true);
    const undoRes = await sendRpc(15, 'engine', 'undo', { steps: 1 });
    expect(undoRes.ok).toBe(true);
    expect((undoRes.result as { view: { branch: number } }).view.branch).toBeGreaterThan(0);
    const exported = await sendRpc(16, 'engine', 'exportReplay');
    expect(exported.ok).toBe(true);
    const exp = exported.result as { meta: Record<string, unknown>; events_jsonl: string; saved_position_jsonl: string | null };
    expect(exp.events_jsonl.length).toBeGreaterThan(0);
    const loadReplayRes = await sendRpc(17, 'engine', 'loadReplay', { meta: exp.meta, events_jsonl: exp.events_jsonl });
    expect(loadReplayRes.ok).toBe(true);
    expect((loadReplayRes.result as { branch: number }).branch).toBeGreaterThan(0);
    if (exp.saved_position_jsonl !== null) {
      const loadPosRes = await sendRpc(18, 'engine', 'loadPosition', { position_jsonl: exp.saved_position_jsonl });
      expect(loadPosRes.ok).toBe(true);
      expect((loadPosRes.result as { game_id: string }).game_id).toContain('-resumed');
    }
    expect((await sendRpc(190, 'engine', 'loadFixture', { fixture_id: 'manual-sorting' })).ok).toBe(true);
    const submitRes = await sendRpc(19, 'engine', 'submitAction', { action: { Pong: null } });
    expect(submitRes.ok).toBe(true);
    expect((submitRes.result as { view: { phase: string } }).view.phase).toBe('discard');
    const badEngine = await sendRpc(20, 'engine', 'noSuchEngine');
    expect(badEngine.ok).toBe(false);
    expect(badEngine.error?.message).toContain('noSuchEngine');
    const disposeRes = await sendRpc(21, 'engine', 'dispose');
    expect(disposeRes.ok).toBe(true);

    // Storage RPCs with full persistence and post-delete verification.
    const initialList = await sendRpc(22, 'storage', 'listGames');
    expect(initialList.ok).toBe(true);
    expect(initialList.result).toEqual([]);
    const saveRes = await sendRpc(23, 'storage', 'saveGame', {
      summary: {
        game_id: 'u-1',
        preset_id: 'sichuan-xuezhan',
        preset_name: '四川血战到底',
        status: 'in_progress',
        updated_at: '2027-01-01T00:00:00Z',
        branch_count: 1,
        active_branch: 0,
        practice_god_view_used: false,
      },
      meta: { game_id: 'u-1' },
      events_jsonl: '{"seq":1}\n',
    });
    expect(saveRes.ok).toBe(true);
    const loadedGame = await sendRpc(24, 'storage', 'loadGame', 'u-1');
    expect(loadedGame.ok).toBe(true);
    expect((loadedGame.result as { summary: { game_id: string }; events_jsonl: string }).summary.game_id).toBe('u-1');
    expect((loadedGame.result as { events_jsonl: string }).events_jsonl).toBe('{"seq":1}\n');
    const rebuilt = await sendRpc(25, 'storage', 'rebuildIndex');
    expect(rebuilt.ok).toBe(true);
    expect((rebuilt.result as readonly { game_id: string }[]).map((g) => g.game_id)).toEqual(['u-1']);
    const delRes = await sendRpc(26, 'storage', 'deleteGame', 'u-1');
    expect(delRes.ok).toBe(true);
    const afterDelete = await sendRpc(260, 'storage', 'loadGame', 'u-1');
    expect(afterDelete.ok).toBe(true);
    expect(afterDelete.result).toBeNull();
    const badStorage = await sendRpc(27, 'storage', 'noSuchStorage');
    expect(badStorage.ok).toBe(false);
    expect(badStorage.error?.message).toContain('noSuchStorage');
    expect((await sendRpc(28, 'storage', 'loadGame', 123)).ok).toBe(false);
    expect((await sendRpc(29, 'storage', 'deleteGame', 'sub/escape')).ok).toBe(false);
  });

  it('builds Electron renderer host bindings, renders AppRoot, and mounts mountElectronApp', async () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(createMockCtx());
    await expect(createElectronHostBindings()).rejects.toThrow(/unavailable/);
    expect(await mountElectronApp()).toBe(false);

    const invokeEngine = vi.fn((method: string) => {
      if (method === 'listPresets') {
        return Promise.resolve([]);
      }
      return Promise.resolve('ok');
    });
    const invokeStorage = vi.fn(() => Promise.resolve([]));
    const emitLog = vi.fn();
    window.mahjongElectron = {
      invokeEngine,
      invokeStorage,
      getLaunchInfo: () =>
        Promise.resolve({ sessionId: 'el-r1', fixtureId: 'manual-sorting', seed: 5 }),
      emitLog,
    };

    const bundle = await createElectronHostBindings();
    expect(bundle.host.platform).toBe('electron');
    expect(bundle.host.initialFixtureId).toBe('manual-sorting');
    expect(bundle.host.initialSeed).toBe(5);
    expect(bundle.host.clock.nowMs()).toBeGreaterThan(0);
    expect(bundle.host.idGen.nextId('g')).toContain('g-');
    bundle.host.logger.info('ui', 'mounted');
    expect(emitLog).toHaveBeenCalledTimes(1);
    expect(bundle.getRecordedLogs()).toHaveLength(1);

    // Exercise every proxy method on engine & storage ports and verify IPC delegation.
    expect(await bundle.host.engine.engineVersion()).toBe('ok');
    expect(await bundle.host.engine.listPresets()).toEqual([]);
    await bundle.host.engine.presetSummary('sichuan-xuezhan');
    await bundle.host.engine.listFixtures();
    await bundle.host.engine.newGame({ preset_id: 'sichuan-xuezhan', seed: 1, human_seat: 0 });
    await bundle.host.engine.loadReplay({ meta: {}, events_jsonl: '' });
    await bundle.host.engine.loadPosition({ position_jsonl: '' });
    await bundle.host.engine.loadFixture({ fixture_id: 'manual-sorting' });
    await bundle.host.engine.seatView();
    await bundle.host.engine.godView();
    await bundle.host.engine.visibleSince(false);
    await bundle.host.engine.classifyAction({ Pong: null });
    await bundle.host.engine.submitAction({ action: 'Pass' });
    await bundle.host.engine.rearrange({ operation: { kind: 'move_to_upper_row', tile: 1 } });
    await bundle.host.engine.expireHuman({});
    await bundle.host.engine.stepBots({});
    await bundle.host.engine.undo({ steps: 1 });
    await bundle.host.engine.exportReplay();
    await bundle.host.engine.dispose();
    expect(invokeEngine.mock.calls).toEqual([
      ['engineVersion'],
      ['listPresets'],
      ['presetSummary', 'sichuan-xuezhan'],
      ['listFixtures'],
      ['newGame', { preset_id: 'sichuan-xuezhan', seed: 1, human_seat: 0 }],
      ['loadReplay', { meta: {}, events_jsonl: '' }],
      ['loadPosition', { position_jsonl: '' }],
      ['loadFixture', { fixture_id: 'manual-sorting' }],
      ['seatView'],
      ['godView'],
      ['visibleSince', false],
      ['classifyAction', { Pong: null }],
      ['submitAction', { action: 'Pass' }],
      ['rearrange', { operation: { kind: 'move_to_upper_row', tile: 1 } }],
      ['expireHuman', {}],
      ['stepBots', {}],
      ['undo', { steps: 1 }],
      ['exportReplay'],
      ['dispose'],
    ]);

    const savedGamePayload = {
      summary: {
        game_id: 'g1',
        preset_id: 'sichuan-xuezhan',
        preset_name: '四川血战到底',
        status: 'in_progress' as const,
        updated_at: '2027-01-01T00:00:00Z',
        branch_count: 1,
        active_branch: 0,
        practice_god_view_used: false,
      },
      meta: {},
      events_jsonl: '',
    };
    expect(await bundle.host.storage.listGames()).toEqual([]);
    await bundle.host.storage.loadGame('g1');
    await bundle.host.storage.saveGame(savedGamePayload);
    await bundle.host.storage.deleteGame('g1');
    await bundle.host.storage.rebuildIndex();
    expect(invokeStorage.mock.calls).toEqual([
      ['listGames'],
      ['loadGame', 'g1'],
      ['saveGame', savedGamePayload],
      ['deleteGame', 'g1'],
      ['rebuildIndex'],
    ]);

    // Render AppRoot and mountElectronApp with #root present (no initialFixtureId).
    window.mahjongElectron = {
      invokeEngine: vi.fn(() => Promise.resolve([])),
      invokeStorage: vi.fn(() => Promise.resolve([])),
      getLaunchInfo: () => Promise.resolve({ sessionId: 'el-r2', fixtureId: null, seed: null }),
      emitLog: vi.fn(),
    };
    const rootDiv = document.createElement('div');
    rootDiv.id = 'root';
    document.body.appendChild(rootDiv);
    await act(async () => {
      expect(await mountElectronApp()).toBe(true);
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(rootDiv.querySelector('[data-testid="home-start-match-btn"]')).not.toBeNull();

    const directDiv = document.createElement('div');
    document.body.appendChild(directDiv);
    const directRoot = createRoot(directDiv);
    const { initialFixtureId: _f, initialSeed: _s, ...plainHost } = bundle.host;
    await act(async () => {
      directRoot.render(<AppRoot host={plainHost} getRecordedLogs={bundle.getRecordedLogs} />);
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(directDiv.querySelector('[data-testid="home-start-match-btn"]')).not.toBeNull();
    act(() => {
      directRoot.unmount();
    });
  });
});
