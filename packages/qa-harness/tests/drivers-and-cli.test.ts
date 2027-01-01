import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import { _electron as electronLauncher, chromium, type BrowserContext, type ElectronApplication, type Page } from 'playwright';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  applyCdpDeviceMetrics,
  reapplyCdpDeviceMetrics,
  startWebServerWithProfilePort,
} from '../src/daemon-helpers.js';
import { buildElectronLaunchOptions, resolveElectronExecutable, startSessionDaemon } from '../src/daemon.js';
import { runDaemonEntry } from '../src/daemon-entry.js';
import { appendLogHealthCheck, summarizeRegressionOutcome } from '../src/regression.js';
import {
  allocateFreePort,
  auditPageText,
  buildLogFilter,
  buildRpcPayload,
  captureScreenshot,
  createMemoryLogAdapter,
  createNdjsonFileAdapter,
  createSessionLogWriter,
  dispatchDaemonCommand,
  httpJsonRequest,
  inspectPage,
  isProcessAlive,
  mapConsoleLevel,
  parseCliArgv,
  runActionCommand,
  runClockCommand,
  runDiscardGesture,
  runDragCancelGesture,
  runDragInterruptGesture,
  runDrawOrSkipGesture,
  runLoadCommand,
  runLocaleCommand,
  runMergeGesture,
  runMoveGesture,
  runNavigateCommand,
  runNetworkCommand,
  runPressOverOverlay,
  runQaCli,
  runSettingCommand,
  runSetupCommand,
  runSplitGesture,
  runSwapGesture,
  runSwipeDiscardGesture,
  runTapGesture,
  runUndoCommand,
  runViewModeCommand,
  runViewportCommand,
  spawnDetachedSession,
  stopSessionById,
  streamOrPrintLogs,
  wirePageLogging,
  writeSessionRecord,
  type NdjsonLogRecord,
  type SessionRecord,
} from '../src/index.js';

const tempDirs: string[] = [];

function makeTempDir(prefix: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

function createMockPage(opts?: {
  godViewOpen?: boolean;
  dropTileAfterFirstClick?: boolean;
  buttonCount?: number;
  disabled?: boolean;
  forbiddenText?: boolean;
}): Page {
  let clickCount = 0;
  let godOpen = opts?.godViewOpen ?? false;
  const visibleText = opts?.forbiddenText === true ? ['AI 助手'] : ['四川血战到底'];
  const makeBundle = (includeText: boolean) => ({
    raw: {
      screen: 'table',
      phase: 'discard',
      game_id: 'g-1',
      preset_id: 'sichuan-xuezhan',
      branch: 0,
      offline: false,
      modal_kind: null,
      locale: 'zh-Hans',
      last_notice: null,
      practice_god_view_used: godOpen,
      god_view_open: godOpen,
      canvas_frame_seq: 3,
      layout: {
        canvas_frame_seq: 3,
        canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
        dpr: 2,
        hand_rows: [
          opts?.dropTileAfterFirstClick === true && clickCount > 0
            ? []
            : [
                {
                  index: 1,
                  handle: 10,
                  tile_kind: { Suited: { suit: 'Wan', rank: 1 } },
                  row: 0,
                  slot: 0,
                  is_drawn: false,
                  selected: false,
                  raised: false,
                  bbox: { x: 100, y: 780, width: 64, height: 90 },
                  viewport_bbox: { x: 100, y: 780, width: 64, height: 90 },
                },
                {
                  index: 2,
                  handle: 11,
                  tile_kind: { Suited: { suit: 'Wan', rank: 2 } },
                  row: 0,
                  slot: 1,
                  is_drawn: true,
                  selected: false,
                  raised: false,
                  bbox: { x: 180, y: 780, width: 64, height: 90 },
                  viewport_bbox: { x: 180, y: 780, width: 64, height: 90 },
                },
              ],
        ],
        drawn_tile: {
          index: 2,
          handle: 11,
          tile_kind: { Suited: { suit: 'Wan', rank: 2 } },
          row: 0,
          slot: 1,
          is_drawn: true,
          selected: false,
          raised: false,
          bbox: { x: 180, y: 780, width: 64, height: 90 },
          viewport_bbox: { x: 180, y: 780, width: 64, height: 90 },
        },
        gap_targets: [
          {
            row: 0,
            gap: 0,
            kind: 'insert',
            bbox: { x: 94, y: 780, width: 10, height: 90 },
            viewport_bbox: { x: 94, y: 780, width: 10, height: 90 },
          },
          {
            row: 0,
            gap: 1,
            kind: 'insert',
            bbox: { x: 164, y: 780, width: 10, height: 90 },
            viewport_bbox: { x: 164, y: 780, width: 10, height: 90 },
          },
          {
            row: 0,
            gap: 2,
            kind: 'insert',
            bbox: { x: 244, y: 780, width: 10, height: 90 },
            viewport_bbox: { x: 244, y: 780, width: 10, height: 90 },
          },
          {
            row: 1,
            gap: 0,
            kind: 'promote_upper',
            bbox: { x: 240, y: 660, width: 960, height: 90 },
            viewport_bbox: { x: 240, y: 660, width: 960, height: 90 },
          },
          {
            row: 0,
            gap: 1,
            kind: 'split',
            after_handle: 10,
            bbox: { x: 160, y: 768, width: 10, height: 16 },
            viewport_bbox: { x: 160, y: 768, width: 10, height: 16 },
          },
          {
            row: 0,
            gap: 0,
            kind: 'merge',
            bbox: { x: 520, y: 748, width: 400, height: 18 },
            viewport_bbox: { x: 520, y: 748, width: 400, height: 18 },
          },
        ],
        visible_texts: ['四川血战到底'],
      },
      timers: { discard_remaining_ms: 55000, response_remaining_ms: null, paused: false },
      gesture_diagnostics: {
        committed_commands_count: 1,
        cancelled_gestures_count: 0,
        active_pointer_owners: [],
      },
      seat_view: {
        seat_view: {
          table: [
            { seat: 0, active: true, score: 0, concealed_count: 14, missing_suit: null, discards: [], melds: [] },
            { seat: 1, active: true, score: 0, concealed_count: 13, missing_suit: null, discards: [], melds: [] },
          ],
        },
        human_decision: { legal_actions: ['Pass'] },
        result: null,
      },
      god_view: godOpen
        ? { seats: [{ seat: 0, hand: ['1w'] }, { seat: 1, hand: ['2w'] }] }
        : null,
      visible_text: includeText ? visibleText : undefined,
    },
    actionButtons: ['pong', 'kong', 'win'],
    viewportWidth: 1440,
    viewportHeight: 900,
    dpr: 2,
  });

  let checked = false;
  const locator = {
    first: () => locator,
    count: vi.fn(() => Promise.resolve(opts?.buttonCount ?? 1)),
    isDisabled: vi.fn(() => Promise.resolve(opts?.disabled ?? false)),
    isChecked: vi.fn(() => Promise.resolve(checked)),
    click: vi.fn(() => {
      checked = !checked;
      godOpen = !godOpen;
      return Promise.resolve();
    }),
    fill: vi.fn(() => Promise.resolve()),
    selectOption: vi.fn(() => Promise.resolve()),
    boundingBox: vi.fn(() => Promise.resolve({ x: 50, y: 50, width: 80, height: 30 })),
  };

  return {
    evaluate: vi.fn((_fn: unknown, arg?: unknown) => {
      if (typeof arg === 'boolean') {
        return Promise.resolve(makeBundle(arg));
      }
      return Promise.resolve(undefined);
    }),
    mouse: {
      move: vi.fn(() => Promise.resolve()),
      down: vi.fn(() => Promise.resolve()),
      up: vi.fn(() => Promise.resolve()),
      click: vi.fn(() => {
        clickCount += 1;
        return Promise.resolve();
      }),
    },
    keyboard: {
      press: vi.fn(() => Promise.resolve()),
    },
    locator: vi.fn(() => locator),
    waitForTimeout: vi.fn(() => Promise.resolve()),
    setViewportSize: vi.fn(() => Promise.resolve()),
    screenshot: vi.fn(({ path: p }: { path: string }) => {
      fs.writeFileSync(p, Buffer.from([137, 80, 78, 71]));
      return Promise.resolve();
    }),
    context: () => ({
      setOffline: vi.fn(() => Promise.resolve()),
    }),
  } as unknown as Page;
}

describe('qa-harness black-box drivers, CLI parser, and RPC client', () => {
  it('exercises inspect, audit-text, screenshot, all gestures, and all action drivers', async () => {
    const dir = makeTempDir('qa-driver-');
    const logPath = path.join(dir, 'events.ndjson');
    const writer = createSessionLogWriter('s-drv', 'web', createNdjsonFileAdapter(logPath));
    writer.write('renderer', 'warn', 'test', 'sample warn');

    const session: SessionRecord = {
      session_id: 's-drv',
      target: 'web',
      commit_sha: 'abc',
      pid: process.pid,
      app_pid: null,
      control_port: 1,
      app_port: 2,
      profile_dir: dir,
      log_path: logPath,
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: false,
      started_at: '2027-01-01T00:00:00.000Z',
    };

    const page = createMockPage();
    const insp = await inspectPage(page, session, true);
    expect(insp.seats[1]?.concealed_tiles).toBeNull();
    expect(insp.drawn_tile?.row).toBe(0);

    // Execute the real in-browser evaluate callback in jsdom to verify DOM action-button collection.
    const btnEl = document.createElement('button');
    btnEl.setAttribute('data-call-kind', 'pong');
    document.body.appendChild(btnEl);
    (window as unknown as { __MAHJONG_QA__?: unknown }).__MAHJONG_QA__ = {
      inspect: () => ({
        screen: 'table',
        phase: 'discard',
        game_id: 'g-dom',
        preset_id: 'sichuan-xuezhan',
        branch: 0,
        offline: false,
        practice_god_view_used: false,
        god_view_open: false,
        canvas_frame_seq: 1,
        layout: null,
        timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: false },
        gesture_diagnostics: {
          committed_commands_count: 0,
          cancelled_gestures_count: 0,
          active_pointer_owners: [],
        },
        seat_view: null,
      }),
    };
    const evalPage = {
      evaluate: <T, A>(fn: (a: A) => T, arg: A) => Promise.resolve(fn(arg)),
    } as unknown as Page;
    const domInsp = await inspectPage(evalPage, session, false);
    expect(domInsp.action_buttons).toEqual(['pong']);
    delete (window as unknown as { __MAHJONG_QA__?: unknown }).__MAHJONG_QA__;
    btnEl.remove();

    const godPage = createMockPage({ godViewOpen: true });
    const godInsp = await inspectPage(godPage, session, false);
    expect(godInsp.seats[1]?.concealed_tiles).toEqual(['2w']);

    expect((await auditPageText(page, session)).ok).toBe(true);
    expect((await auditPageText(createMockPage({ forbiddenText: true }), session)).ok).toBe(false);

    const shot = await captureScreenshot(page, session, path.join(dir, 'shots', 'a.png'));
    expect(shot.screenshot).toBeDefined();
    if (shot.screenshot !== undefined) {
      expect(fs.existsSync(shot.screenshot)).toBe(true);
    }
    expect(shot.recent_warnings_or_errors).toHaveLength(1);

    // Gestures
    expect((await runSwapGesture(page, session, '1', '2')).status).toBe('ok');
    expect((await runSwapGesture(page, session, '99', '2')).status).toBe('rejected');
    expect((await runMoveGesture(page, session, '1', '1:0')).status).toBe('ok');
    expect((await runMoveGesture(page, session, '1', 'bad')).status).toBe('rejected');
    expect((await runMoveGesture(page, session, '1', '0:99')).status).toBe('rejected');
    expect((await runSplitGesture(page, session, '1')).status).toBe('ok');
    expect((await runMergeGesture(page, session)).status).toBe('ok');
    expect((await runDiscardGesture(page, session, 'drawn')).status).toBe('ok');
    expect((await runDiscardGesture(page, session, '99')).status).toBe('rejected');
    expect(
      (await runDiscardGesture(createMockPage({ dropTileAfterFirstClick: true }), session, '1')).status,
    ).toBe('target_changed');

    expect((await runDragCancelGesture(page, session, '1', 'above-hand')).status).toBe('ok');
    expect((await runDragCancelGesture(page, session, '1', 'outside')).status).toBe('ok');
    expect((await runDragCancelGesture(page, session, '1', '0:1')).status).toBe('ok');
    expect((await runDragCancelGesture(page, session, '99')).status).toBe('rejected');

    for (const by of ['menu', 'settings', 'blur', 'undo', 'expiry', 'backdrop']) {
      expect((await runDragInterruptGesture(page, session, '1', by)).status).toBe('ok');
    }
    expect((await runDragInterruptGesture(page, session, '99', 'blur')).status).toBe('rejected');
    expect((await runPressOverOverlay(page, session, 'hud-settings-btn', '1')).status).toBe('ok');
    expect((await runPressOverOverlay(page, session, 'hud-settings-btn', '99')).status).toBe('rejected');

    expect((await runDrawOrSkipGesture(page, session, 'draw-gesture', 'multi-finger')).status).toBe('unsupported');
    expect((await runDrawOrSkipGesture(page, session, 'draw-gesture', 'drag')).status).toBe('ok');
    expect((await runDrawOrSkipGesture(page, session, 'draw-gesture', 'escape')).status).toBe('ok');
    expect((await runDrawOrSkipGesture(page, session, 'skip-animation', 'click')).status).toBe('ok');
    expect((await runDrawOrSkipGesture(page, session, 'skip-animation', 'escape')).status).toBe('ok');

    // Actions
    const posFile = path.join(dir, 'pos.jsonl');
    fs.writeFileSync(posFile, '{"kind":"position"}\n', 'utf8');
    expect((await runLoadCommand(page, session, { fixture: 'manual-sorting', seed: 7 })).status).toBe('ok');
    expect((await runLoadCommand(page, session, { positionPath: posFile })).status).toBe('ok');
    expect((await runActionCommand(page, session, 'pong')).status).toBe('ok');
    expect((await runActionCommand(createMockPage({ buttonCount: 0 }), session, 'pong')).status).toBe('rejected');
    expect((await runNavigateCommand(page, session, 'settings')).status).toBe('ok');
    expect((await runNavigateCommand(page, session, 'unknown-route')).status).toBe('rejected');
    expect((await runSetupCommand(page, session, { search: '四川', preset: 'sichuan-xuezhan', start: true })).status).toBe('rejected');
    expect((await runUndoCommand(page, session)).status).toBe('ok');
    expect((await runUndoCommand(createMockPage({ disabled: true }), session)).status).toBe('rejected');
    for (const [k, v] of [
      ['discardTimerSeconds', '30'],
      ['responseTimerSeconds', '5'],
      ['promptsEnabled', 'true'],
      ['tileFaceStyle', 'corner'],
      ['locale', 'en'],
    ] as const) {
      expect((await runSettingCommand(page, session, k, v, 'table')).status).toBe('ok');
    }
    expect((await runLocaleCommand(page, session, 'zh-TW')).status).toBe('ok');
    expect((await runLocaleCommand(page, session, 'invalid-loc')).status).toBe('rejected');
    expect((await runViewportCommand(page, session, '1280x720')).status).toBe('ok');
    expect((await runViewModeCommand(page, session, 'god')).status).toBe('ok');
    expect((await runViewModeCommand(createMockPage({ godViewOpen: true }), session, 'seat')).status).toBe('ok');
    expect((await runClockCommand(page, session, 'wait', 5)).status).toBe('ok');
    expect((await runClockCommand(page, session, 'advance', 3000)).status).toBe('ok');
    expect((await runNetworkCommand(page, session, 'offline')).status).toBe('ok');

    // Exercise every handler in dispatchDaemonCommand + wirePageLogging + mapConsoleLevel with explicit observable checks.
    const shotOut = path.join(dir, 'shots', 'd.png');
    const inspectRes = (await dispatchDaemonCommand(page, session, 'inspect', { includeText: true })) as {
      readonly session_id: string;
      readonly visible_text: readonly string[];
    };
    expect(inspectRes.session_id).toBe(session.session_id);
    expect(inspectRes.visible_text).toEqual(['四川血战到底']);

    const auditRes = (await dispatchDaemonCommand(page, session, 'audit-text', {})) as {
      readonly ok: boolean;
      readonly violations: readonly unknown[];
    };
    expect(auditRes.ok).toBe(true);
    expect(auditRes.violations).toEqual([]);

    const shotRes = (await dispatchDaemonCommand(page, session, 'screenshot', { out: shotOut })) as {
      readonly screenshot: string;
    };
    expect(shotRes.screenshot).toBe(shotOut);

    const dispatchExpectations: readonly (readonly [string, Record<string, unknown>, string, string])[] = [
      ['load', { fixture: 'manual-sorting', seed: 1 }, 'load manual-sorting', 'ok'],
      ['load', { position: posFile }, `load --position ${posFile}`, 'ok'],
      ['swap', { from: '1', to: '2' }, 'swap 1 2', 'ok'],
      ['move', { tile: '1', target: '1:0' }, 'move 1 1:0', 'ok'],
      ['split', { gap: '1' }, 'split 1', 'ok'],
      ['merge', {}, 'merge', 'ok'],
      ['discard', { tile: '1' }, 'discard 1', 'ok'],
      ['drag-cancel', { tile: '1', to: 'outside' }, 'drag-cancel 1 --to outside', 'ok'],
      ['drag-interrupt', { tile: '1', by: 'blur' }, 'drag-interrupt 1 --by blur', 'ok'],
      ['press-over-overlay', { control: 'hud-settings-btn', tile: '1' }, 'press-over-overlay hud-settings-btn --release-on-tile 1', 'ok'],
      ['draw-gesture', { mode: 'drag' }, 'draw-gesture drag', 'ok'],
      ['skip-animation', { mode: 'click' }, 'skip-animation click', 'ok'],
      ['action', { id: 'pong' }, 'action pong', 'ok'],
      ['navigate', { route: 'settings' }, 'navigate settings', 'ok'],
      ['setup', { preset: 'sichuan-xuezhan', search: 'sc', start: true }, 'setup {"preset":"sichuan-xuezhan","search":"sc","start":true}', 'rejected'],
      ['undo', {}, 'undo', 'ok'],
      ['setting', { key: 'promptsEnabled', value: 'true', panel: 'table' }, 'setting promptsEnabled true --panel table', 'ok'],
      ['locale', { code: 'en' }, 'setting locale en --panel table', 'ok'],
      ['viewport', { size: '1280x720' }, 'viewport 1280x720', 'ok'],
      ['view-mode', { mode: 'god' }, 'view-mode god', 'ok'],
      ['clock', { sub: 'wait', ms: 1 }, 'clock wait 1', 'ok'],
      ['network', { state: 'online' }, 'network online', 'ok'],
    ];
    for (const [cmd, args, expectedDispatched, expectedStatus] of dispatchExpectations) {
      const res = (await dispatchDaemonCommand(page, session, cmd, args)) as {
        readonly command_dispatched: string;
        readonly status: string;
      };
      expect(res.command_dispatched, `Expected command_dispatched for ${cmd}`).toBe(expectedDispatched);
      expect(res.status, `Expected status for ${cmd}`).toBe(expectedStatus);
    }
    await expect(dispatchDaemonCommand(page, session, 'unknown-xyz', {})).rejects.toThrow(/Unknown command/);

    expect(mapConsoleLevel('error')).toBe('error');
    expect(mapConsoleLevel('warning')).toBe('warn');
    expect(mapConsoleLevel('debug')).toBe('debug');
    expect(mapConsoleLevel('log')).toBe('info');

    const listeners = new Map<string, (arg: unknown) => void>();
    const fakeEventPage = {
      on: (event: string, fn: (arg: unknown) => void) => listeners.set(event, fn),
    } as unknown as Page;
    const memLogs: NdjsonLogRecord[] = [];
    const memWriter = createSessionLogWriter('s-ev', 'web', createMemoryLogAdapter(memLogs));
    wirePageLogging(fakeEventPage, 'web', memWriter);
    listeners.get('console')?.({
      type: () => 'info',
      text: () =>
        `[MAHJONG_NDJSON]${JSON.stringify({ ts: '2027-01-01T00:00:00.000Z', seq: 1, sessionId: 's-ev', platform: 'web', source: 'renderer', level: 'info', category: 'ui', msg: 'ok' })}`,
    });
    listeners.get('console')?.({ type: () => 'warning', text: () => '[MAHJONG_NDJSON]{bad' });
    listeners.get('console')?.({ type: () => 'error', text: () => 'plain console error' });
    listeners.get('pageerror')?.(new Error('boom pageerror'));
    const noStackErr = new Error('no stack');
    delete noStackErr.stack;
    listeners.get('pageerror')?.(noStackErr);
    listeners.get('worker')?.({ url: () => 'worker.js' });
    expect(memLogs.length).toBe(6);

    // Electron target skips [MAHJONG_NDJSON] console re-emission (main process sink already writes it).
    const elListeners = new Map<string, (arg: unknown) => void>();
    const elEventPage = {
      on: (event: string, fn: (arg: unknown) => void) => elListeners.set(event, fn),
    } as unknown as Page;
    const elLogs: NdjsonLogRecord[] = [];
    wirePageLogging(elEventPage, 'electron', createSessionLogWriter('s-el', 'electron', createMemoryLogAdapter(elLogs)));
    elListeners.get('console')?.({
      type: () => 'info',
      text: () =>
        `[MAHJONG_NDJSON]${JSON.stringify({ ts: '2027-01-01T00:00:00.000Z', seq: 1, sessionId: 's-el', platform: 'electron', source: 'renderer', level: 'info', category: 'ui', msg: 'dup' })}`,
    });
    expect(elLogs).toHaveLength(0);
  });

  it('parses all CLI flags, builds RPC payloads, streams logs, and dispatches over HTTP', async () => {
    const p1 = parseCliArgv(['logs', 's1', '--level=warn', '--min-level', 'info', '--source', 'renderer,worker', '--category', 'c', '--grep', 'g', '--since', '30s', '--tail', '5', '--limit', '3', '--json']);
    const lf = buildLogFilter(p1.flags);
    expect(lf.level).toBe('warn');
    expect(lf.sources).toEqual(['renderer', 'worker']);
    expect(lf.tail).toBe(5);
    expect(lf.limit).toBe(3);

    const expectedPayloads: readonly (readonly [readonly string[], Record<string, unknown>])[] = [
      [['inspect', '--include-text'], { includeText: true }],
      [['audit-text'], {}],
      [['load', 'manual-sorting', '--seed', '42', '--position', 'p.jsonl'], { fixture: 'manual-sorting', seed: 42, position: 'p.jsonl' }],
      [['swap', '1', '2'], { from: '1', to: '2' }],
      [['move', '1', '1:0'], { tile: '1', target: '1:0' }],
      [['split', '5'], { gap: '5' }],
      [['merge'], {}],
      [['discard', '1'], { tile: '1' }],
      [['drag-cancel', '1', '--to', 'outside'], { tile: '1', to: 'outside' }],
      [['drag-interrupt', '1', '--by', 'blur'], { tile: '1', by: 'blur' }],
      [['press-over-overlay', 'btn', '--release-on-tile', '2'], { control: 'btn', tile: '2' }],
      [['draw-gesture', 'drag'], { mode: 'drag' }],
      [['skip-animation', 'escape'], { mode: 'escape' }],
      [['action', 'pong'], { id: 'pong' }],
      [['navigate', 'setup'], { route: 'setup' }],
      [['setup', '--preset', 'sichuan-xuezhan', '--search', 'sc', '--start'], { preset: 'sichuan-xuezhan', search: 'sc', start: true }],
      [['undo'], {}],
      [['setting', 'promptsEnabled', 'true', '--panel', 'table'], { key: 'promptsEnabled', value: 'true', panel: 'table' }],
      [['locale', 'ja'], { code: 'ja' }],
      [['viewport', '1280x720'], { size: '1280x720' }],
      [['view-mode', 'god'], { mode: 'god' }],
      [['clock', 'advance', '3000'], { sub: 'advance', ms: 3000 }],
      [['network', 'offline'], { state: 'offline' }],
      [['screenshot', '--out', 'a.png'], { out: 'a.png' }],
      [['unknown-cmd'], {}],
    ];
    for (const [argv, expected] of expectedPayloads) {
      expect(buildRpcPayload(parseCliArgv(argv))).toEqual(expected);
    }

    // Spin up a lightweight local RPC server to exercise runQaCli, httpJsonRequest, logs, report, list, stop.
    const repo = makeTempDir('qa-cli-repo-');
    const port = await allocateFreePort();
    const server = http.createServer((req, res) => {
      res.setHeader('Content-Type', 'application/json');
      if (req.url === '/fail') {
        res.statusCode = 500;
        res.end(JSON.stringify({ ok: false, error: 'boom' }));
        return;
      }
      if (req.url === '/fail-empty') {
        res.statusCode = 502;
        res.end(JSON.stringify({ ok: false }));
        return;
      }
      if (req.url === '/bad-json') {
        res.statusCode = 200;
        res.end('not-json');
        return;
      }
      res.end(JSON.stringify({ ok: true, result: { echoed: req.url } }));
    });
    await new Promise<void>((r) => server.listen(port, '127.0.0.1', () => { r(); }));

    const logPath = path.join(repo, 'temp', 'sessions', 's1', 'logs', 'events.ndjson');
    createSessionLogWriter('s1', 'web', createNdjsonFileAdapter(logPath)).write('cli', 'info', 'boot', 'hello');
    writeSessionRecord(repo, {
      session_id: 's1',
      target: 'web',
      commit_sha: 'abc',
      pid: process.pid,
      app_pid: null,
      control_port: port,
      app_port: null,
      profile_dir: path.join(repo, 'temp', 'sessions', 's1', 'profile'),
      log_path: logPath,
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: true,
      started_at: '2027-01-01T00:00:00.000Z',
    });

    try {
      const out: string[] = [];
      const write = (s: string) => out.push(s);

      await runQaCli(['list', '--json'], repo, write);
      expect(out.join('')).toContain('"s1"');

      await runQaCli(['inspect', '--session', 's1', '--json'], repo, write);
      expect(out.join('')).toContain('"/cmd"');

      await runQaCli(['logs', 's1', '--json'], repo, write);
      expect(out.join('')).toContain('"hello"');

      const conciseOut: string[] = [];
      await streamOrPrintLogs(logPath, {}, { json: false, follow: false, write: (s) => conciseOut.push(s) });
      expect(conciseOut.join('')).toContain('INFO web/cli boot: hello');

      // Exercise follow streaming (idle poll tick + fresh line) and terminate cleanly via SIGINT.
      const followOut: string[] = [];
      const followPromise = streamOrPrintLogs(
        logPath,
        {},
        { json: true, follow: true, write: (s) => followOut.push(s) },
      );
      await new Promise((r) => setTimeout(r, 300));
      createSessionLogWriter('s1', 'web', createNdjsonFileAdapter(logPath)).write(
        'cli',
        'info',
        'follow',
        'streamed-line',
      );
      await new Promise((r) => setTimeout(r, 320));
      process.emit('SIGINT', 'SIGINT');
      await followPromise;
      expect(followOut.join('')).toContain('streamed-line');

      const defaultLogOut: string[] = [];
      await runQaCli(['logs', '--json'], repo, (s) => defaultLogOut.push(s));
      expect(defaultLogOut.join('')).toContain('"hello"');
      const missingLogOut: string[] = [];
      await runQaCli(['logs', 'nonexistent-session', '--json'], repo, (s) => missingLogOut.push(s));
      expect(missingLogOut.join('')).toBe('');

      await expect(httpJsonRequest(port, 'GET', '/fail')).rejects.toThrow('boom');
      await expect(httpJsonRequest(port, 'GET', '/fail-empty')).rejects.toThrow('HTTP 502');
      await expect(httpJsonRequest(port, 'GET', '/bad-json')).rejects.toThrow();
      await expect(stopSessionById(repo, 'missing')).rejects.toThrow('Unknown session');
      await expect(runQaCli(['stop'], repo, write)).rejects.toThrow('Provide session id');

      // Stop already-dead session cleans up metadata cleanly without killing.
      writeSessionRecord(repo, {
        session_id: 's-dead',
        target: 'web',
        commit_sha: 'abc',
        pid: 999_999,
        app_pid: null,
        control_port: port,
        app_port: null,
        profile_dir: path.join(repo, 'temp', 'sessions', 's-dead', 'profile'),
        log_path: logPath,
        viewport: { width: 1440, height: 900 },
        dpr: 2,
        keep_profile: false,
        started_at: '2027-01-01T00:00:00.000Z',
      });
      expect((await stopSessionById(repo, 's-dead')).stopped).toBe('s-dead');

      // Exercise SIGTERM fallback path when control port is unreachable.
      const sleeper = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 30000)'], { stdio: 'ignore' });
      try {
        const deadPort = await allocateFreePort();
        writeSessionRecord(repo, {
          session_id: 's-sigterm',
          target: 'web',
          commit_sha: 'abc',
          pid: sleeper.pid ?? 0,
          app_pid: null,
          control_port: deadPort,
          app_port: null,
          profile_dir: path.join(repo, 'temp', 'sessions', 's-sigterm', 'profile'),
          log_path: logPath,
          viewport: { width: 1440, height: 900 },
          dpr: 2,
          keep_profile: false,
          started_at: '2027-01-01T00:00:00.000Z',
        });
        const stopped = await stopSessionById(repo, 's-sigterm');
        expect(stopped.stopped).toBe('s-sigterm');
        expect(isProcessAlive(sleeper.pid ?? 0)).toBe(false);
      } finally {
        if (sleeper.pid !== undefined && isProcessAlive(sleeper.pid)) {
          process.kill(sleeper.pid, 'SIGKILL');
        }
      }

      const shardFile = path.join(repo, 's.json');
      fs.writeFileSync(
        shardFile,
        JSON.stringify({
          run_id: 'r',
          target: 'web',
          commit_sha: 'c',
          fixture: 'f',
          seed: null,
          ruleset: 'sichuan-xuezhan',
          settings: {},
          log_path: logPath,
          steps: [],
          findings: [],
        }),
      );
      await runQaCli(['report', '--inputs', shardFile, '--out', path.join(repo, 'r.html')], repo, write);
      expect(fs.existsSync(path.join(repo, 'r.html'))).toBe(true);
      await runQaCli(['report', `--inputs=${shardFile}`, '--out', path.join(repo, 'r2.html')], repo, write);
      expect(fs.existsSync(path.join(repo, 'r2.html'))).toBe(true);
      await runQaCli(['report', shardFile, '--out', path.join(repo, 'r3.html')], repo, write);
      expect(fs.existsSync(path.join(repo, 'r3.html'))).toBe(true);
    } finally {
      await new Promise<void>((r) => server.close(() => { r(); }));
    }
  });

  it('covers daemon-entry, default dispatch args, browser evaluate callbacks, and empty-gap rejections', async () => {
    // 1. runDaemonEntry: missing arg, success + signal, Error failure, string failure.
    const exits: number[] = [];
    const errs: string[] = [];
    const dummyDeps = {
      startDaemon: () => Promise.resolve({ record: {} as SessionRecord, stop: () => Promise.resolve() }),
      exit: (c: number) => { exits.push(c); },
      writeErr: (s: string) => { errs.push(s); },
      onSignal: () => undefined,
    };
    await runDaemonEntry(['node', 'daemon.mjs'], dummyDeps);
    expect(exits).toEqual([2]);

    const signals = new Map<string, () => void>();
    const stopMock = vi.fn(() => Promise.resolve());
    const encoded = Buffer.from(JSON.stringify({ sessionId: 's-de' }), 'utf8').toString('base64');
    await runDaemonEntry(['node', 'daemon.mjs', encoded], {
      ...dummyDeps,
      startDaemon: () => Promise.resolve({ record: {} as SessionRecord, stop: stopMock }),
      onSignal: (sig, fn) => {
        signals.set(sig, fn);
      },
    });
    signals.get('SIGTERM')?.();
    await new Promise((r) => setTimeout(r, 10));
    expect(stopMock).toHaveBeenCalled();

    await runDaemonEntry(['node', 'daemon.mjs', encoded], {
      ...dummyDeps,
      startDaemon: () => Promise.reject(new Error('boot boom')),
    });
    expect(exits.includes(1)).toBe(true);

    // Exercise appendLogHealthCheck with both a leak and a pageerror!
    const badLogDir = makeTempDir('qa-badlog-');
    const badLogFile = path.join(badLogDir, 'events.ndjson');
    fs.writeFileSync(
      badLogFile,
      [
        JSON.stringify({ ts: '2027-01-01T00:00:00.000Z', seq: 1, sessionId: 's', platform: 'web', source: 'renderer', level: 'info', category: 'c', msg: 'm', data: { wall_remaining: ['1w'] } }),
        JSON.stringify({ ts: '2027-01-01T00:00:01.000Z', seq: 2, sessionId: 's', platform: 'web', source: 'pageerror', level: 'error', category: 'uncaught', msg: 'ReferenceError' }),
      ].join('\n') + '\n',
      'utf8',
    );
    const badSteps: Parameters<typeof appendLogHealthCheck>[2] = [];
    const badFindings: Parameters<typeof appendLogHealthCheck>[3] = [];
    appendLogHealthCheck(badLogFile, 's', badSteps, badFindings);
    expect(badSteps[0]?.status).toBe('FAIL');
    expect(badFindings).toHaveLength(2);
    const badSummary = summarizeRegressionOutcome(badSteps, badFindings, 's.json', 'r.html');
    expect(badSummary.ok).toBe(false);
    expect(badSummary.fail_count).toBe(1);

    // Exercise resolveElectronExecutable across app bin, root bin, and missing bin.
    const fakeRepo = makeTempDir('qa-elbin-');
    expect(resolveElectronExecutable(fakeRepo)).toBeUndefined();
    const headedOpts = buildElectronLaunchOptions(
      {
        repoRoot: fakeRepo,
        sessionId: 'h1',
        target: 'electron',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: false,
      },
      fakeRepo,
      path.join(fakeRepo, 'e.ndjson'),
    );
    expect(headedOpts.args).not.toContain('--background');
    expect(headedOpts.executablePath).toBeUndefined();
    const rootEl = path.join(fakeRepo, 'node_modules', '.bin', 'electron');
    fs.mkdirSync(path.dirname(rootEl), { recursive: true });
    fs.writeFileSync(rootEl, '', 'utf8');
    expect(resolveElectronExecutable(fakeRepo)).toBe(rootEl);
    const appEl = path.join(fakeRepo, 'apps', 'electron', 'node_modules', '.bin', 'electron');
    fs.mkdirSync(path.dirname(appEl), { recursive: true });
    fs.writeFileSync(appEl, '', 'utf8');
    expect(resolveElectronExecutable(fakeRepo)).toBe(appEl);

    // Exercise spawnDetachedSession early exit path (missing apps/web/dist in fakeRepo).
    await expect(
      spawnDetachedSession({
        repoRoot: fakeRepo,
        sessionId: 'early-exit-s',
        target: 'web',
        keepProfile: false,
        viewport: { width: 1440, height: 900 },
        dpr: 2,
        headless: true,
      }),
    ).rejects.toThrow(/exited early/);

    // 2. Default/fallback args for parseCliArgv, buildRpcPayload, and dispatchDaemonCommand.
    expect(parseCliArgv([]).command).toBe('help');
    expect(parseCliArgv(['inspect', '--out']).flags['out']).toBe(true);
    const defaultPayloads: readonly (readonly [readonly string[], Record<string, unknown>])[] = [
      [['load'], {}],
      [['split'], { gap: '' }],
      [['drag-cancel', '1'], { tile: '1' }],
      [['drag-interrupt', '1'], { tile: '1', by: 'escape' }],
      [['press-over-overlay', 'c'], { control: 'c', tile: '1' }],
      [['draw-gesture'], { mode: 'drag' }],
      [['skip-animation'], { mode: 'click' }],
      [['setting', 'k', 'v'], { key: 'k', value: 'v', panel: 'game' }],
      [['clock', 'advance'], { sub: 'advance', ms: 0 }],
    ];
    for (const [argv, expected] of defaultPayloads) {
      expect(buildRpcPayload(parseCliArgv(argv))).toEqual(expected);
    }
    const defaultShot = buildRpcPayload(parseCliArgv(['screenshot']));
    expect(String(defaultShot['out'])).toMatch(/^temp\/qa\/shot-\d+\.png$/);

    const dir = makeTempDir('qa-cov2-');
    const logPath = path.join(dir, 'events.ndjson');
    const session: SessionRecord = {
      session_id: 's-cov2',
      target: 'web',
      commit_sha: 'abc',
      pid: process.pid,
      app_pid: null,
      control_port: 1,
      app_port: 2,
      profile_dir: dir,
      log_path: logPath,
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: false,
      started_at: '2027-01-01T00:00:00.000Z',
    };
    const page = createMockPage();
    const defaultInspect = (await dispatchDaemonCommand(page, session, 'inspect', {})) as {
      readonly session_id: string;
      readonly visible_text: readonly string[];
    };
    expect(defaultInspect.session_id).toBe(session.session_id);
    expect(defaultInspect.visible_text).toBeUndefined();

    const defaultShotPath = path.join(dir, 'x.png');
    const dispatchedShot = (await dispatchDaemonCommand(page, session, 'screenshot', { out: defaultShotPath })) as {
      readonly screenshot: string;
    };
    expect(dispatchedShot.screenshot).toBe(defaultShotPath);

    for (const [cmd, args, expectedDispatched, expectedStatus] of [
      ['load', {}, 'load manual-sorting', 'ok'],
      ['swap', { from: 1, to: true }, 'swap 1 true', 'rejected'],
      ['move', {}, 'move  ', 'rejected'],
      ['split', {}, 'split ', 'ok'],
      ['discard', {}, 'discard ', 'rejected'],
      ['drag-cancel', {}, 'drag-cancel  --to above-hand', 'rejected'],
      ['drag-interrupt', {}, 'drag-interrupt  --by escape', 'rejected'],
      ['press-over-overlay', {}, 'press-over-overlay  --release-on-tile 1', 'ok'],
      ['draw-gesture', {}, 'draw-gesture drag', 'ok'],
      ['skip-animation', {}, 'skip-animation click', 'ok'],
      ['action', {}, 'action ', 'ok'],
      ['navigate', {}, 'navigate ', 'rejected'],
      ['setup', {}, 'setup {}', 'rejected'],
      ['setting', { key: 'promptsEnabled', value: 'false' }, 'setting promptsEnabled false --panel game', 'ok'],
      ['locale', {}, 'locale ', 'rejected'],
      ['viewport', {}, 'viewport 1440x900', 'ok'],
      ['view-mode', {}, 'view-mode seat', 'ok'],
      ['clock', {}, 'clock advance 0', 'ok'],
      ['network', {}, 'network online', 'ok'],
    ] as const) {
      const res = (await dispatchDaemonCommand(page, session, cmd, args)) as {
        readonly command_dispatched: string;
        readonly status: string;
      };
      expect(res.command_dispatched, `Expected defaulted command_dispatched for ${cmd}`).toBe(expectedDispatched);
      expect(res.status, `Expected status for ${cmd}`).toBe(expectedStatus);
    }

    // 3. Execute real browser evaluate callbacks in jsdom for load/clock/network/drag-interrupt!
    const loadFixtureMock = vi.fn(() => Promise.resolve());
    const loadPosMock = vi.fn(() => Promise.resolve());
    const advClockMock = vi.fn(() => Promise.resolve());
    const setOffMock = vi.fn();
    (window as unknown as { __MAHJONG_QA__?: unknown }).__MAHJONG_QA__ = {
      inspect: () => ({
        screen: 'home',
        phase: null,
        game_id: null,
        preset_id: null,
        branch: null,
        offline: false,
        modal_kind: 'settings',
        practice_god_view_used: false,
        god_view_open: false,
        canvas_frame_seq: 1,
        layout: {
          canvas_frame_seq: 1,
          canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
          dpr: 1,
          hand_rows: [
            [
              {
                index: 1,
                handle: 10,
                tile_kind: { Suited: { suit: 'Wan', rank: 1 } },
                row: 0,
                slot: 0,
                is_drawn: false,
                selected: false,
                raised: false,
                bbox: { x: 100, y: 780, width: 64, height: 90 },
                viewport_bbox: { x: 100, y: 780, width: 64, height: 90 },
              },
            ],
          ],
          drawn_tile: null,
          gap_targets: [],
          visible_texts: [],
        },
        timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: false },
        gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
        seat_view: null,
      }),
      loadFixture: loadFixtureMock,
      loadPosition: loadPosMock,
      advanceClock: advClockMock,
      setOffline: setOffMock,
    };

    const loc = {
      first: () => loc,
      count: vi.fn(() => Promise.resolve(0)),
      isDisabled: vi.fn(() => Promise.resolve(false)),
      isChecked: vi.fn(() => Promise.resolve(true)),
      click: vi.fn(() => Promise.resolve()),
      fill: vi.fn(() => Promise.resolve()),
      selectOption: vi.fn(() => Promise.resolve()),
      boundingBox: vi.fn(() => Promise.resolve(null)),
    };
    const realEvalPage = {
      evaluate: <T, A>(fn: (a: A) => T, arg: A) => Promise.resolve(fn(arg)),
      mouse: { move: vi.fn(() => Promise.resolve()), down: vi.fn(() => Promise.resolve()), up: vi.fn(() => Promise.resolve()), click: vi.fn(() => Promise.resolve()) },
      keyboard: { press: vi.fn(() => Promise.resolve()) },
      locator: vi.fn(() => loc),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      setViewportSize: vi.fn(() => Promise.resolve()),
      context: () => ({ setOffline: vi.fn(() => Promise.resolve()) }),
    } as unknown as Page;

    const posFile = path.join(dir, 'pos2.jsonl');
    fs.writeFileSync(posFile, '{}\n', 'utf8');
    expect((await runLoadCommand(realEvalPage, session, { fixture: 'manual-sorting' })).status).toBe('ok');
    expect((await runLoadCommand(realEvalPage, session, { positionPath: posFile })).status).toBe('ok');
    expect((await runClockCommand(realEvalPage, session, 'advance', 1000)).status).toBe('ok');
    expect((await runNetworkCommand(realEvalPage, session, 'online')).status).toBe('ok');
    expect((await runDragInterruptGesture(realEvalPage, session, '1', 'blur')).status).toBe('ok');
    expect((await runDragInterruptGesture(realEvalPage, session, '1', 'expiry')).status).toBe('ok');
    expect((await runSetupCommand(realEvalPage, session, {})).status).toBe('rejected');
    expect((await runNavigateCommand(realEvalPage, session, 'settings')).status).toBe('rejected');
    expect((await runNavigateCommand(realEvalPage, session, 'rules')).status).toBe('rejected');
    expect((await runNavigateCommand(realEvalPage, session, 'home')).status).toBe('ok');
    expect((await runSettingCommand(realEvalPage, session, 'promptsEnabled', 'false', 'game')).status).toBe('ok');
    expect((await runSplitGesture(realEvalPage, session, '')).status).toBe('rejected');
    expect((await runMergeGesture(realEvalPage, session)).status).toBe('rejected');
    expect((await runDrawOrSkipGesture(realEvalPage, session, 'draw-gesture', 'drag')).status).toBe('ok');
    expect((await runDrawOrSkipGesture(realEvalPage, session, 'skip-animation', 'click')).status).toBe('ok');
    expect(loadFixtureMock).toHaveBeenCalled();
    expect(loadPosMock).toHaveBeenCalled();
    expect(advClockMock).toHaveBeenCalled();
    expect(setOffMock).toHaveBeenCalled();

    delete (window as unknown as { __MAHJONG_QA__?: unknown }).__MAHJONG_QA__;
    await expect(inspectPage(realEvalPage, session)).rejects.toThrow(/not ready/);
  });

  it('covers persisted web port, CDP metrics, tap, swipe-discard, swap variants, disabled action, and modal home nav', async () => {
    const dir = makeTempDir('qa-wave3-');
    const webDist = path.join(dir, 'dist');
    const profileDir = path.join(dir, 'prof');
    fs.mkdirSync(webDist, { recursive: true });
    fs.writeFileSync(path.join(webDist, 'index.html'), '<html></html>', 'utf8');

    // Persisted web port: writes port, reuses same port, falls back if busy, handles corrupt file.
    const srv1 = await startWebServerWithProfilePort(webDist, profileDir, true);
    const savedPort = srv1.port;
    // While srv1 holds savedPort, a second call falls back to another free port.
    const srv2 = await startWebServerWithProfilePort(webDist, profileDir, true);
    expect(srv2.port).not.toBe(savedPort);
    await srv1.close();
    await srv2.close();
    // Corrupt and zero-port files safely fall back, and persistPort=false skips saving.
    fs.writeFileSync(path.join(profileDir, '.mahjong-web-port.json'), '{bad json', 'utf8');
    const srv3 = await startWebServerWithProfilePort(webDist, profileDir, true);
    const p3 = srv3.port;
    await srv3.close();
    const srv4 = await startWebServerWithProfilePort(webDist, profileDir, true);
    expect(srv4.port).toBe(p3);
    await srv4.close();
    fs.writeFileSync(path.join(profileDir, '.mahjong-web-port.json'), '{"app_port":0}', 'utf8');
    const srv5 = await startWebServerWithProfilePort(webDist, profileDir, true);
    await srv5.close();
    const srv6 = await startWebServerWithProfilePort(webDist, profileDir, false);
    await srv6.close();

    // CDP metrics helper: success + error swallow + missing newCDPSession.
    const sendMock = vi.fn(() => Promise.resolve());
    const detachMock = vi.fn(() => Promise.resolve());
    await applyCdpDeviceMetrics(
      { context: () => ({ newCDPSession: () => Promise.resolve({ send: sendMock, detach: detachMock }) }) } as unknown as Page,
      { width: 1024, height: 640 },
      2,
    );
    expect(sendMock).toHaveBeenCalled();
    await applyCdpDeviceMetrics(
      { context: () => ({ newCDPSession: () => Promise.reject(new Error('cdp unsupported')) }) } as unknown as Page,
      { width: 1024, height: 640 },
      2,
    );
    await applyCdpDeviceMetrics({ context: () => ({}) } as unknown as Page, { width: 1024, height: 640 }, 2);

    const session: SessionRecord = {
      session_id: 'w3',
      target: 'web',
      commit_sha: 'abc',
      pid: process.pid,
      app_pid: null,
      control_port: 1,
      app_port: 2,
      profile_dir: profileDir,
      log_path: path.join(dir, 'events.ndjson'),
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: true,
      started_at: '2027-01-01T00:00:00.000Z',
    };

    // Multi-row mock page supporting tap, swipe-discard, same-tile swap, non-adjacent swap, cross-row swap, rejected outcome, disabled action, win polling, feltColor/tileBackColor, modal home nav, viewport --dpr.
    let inspectCalls = 0;
    let rejectOnNext = false;
    let modalKind: string | null = 'replay';
    let screen = 'home';
    let phase = 'discard';
    const basePage = createMockPage();
    const customPage = {
      ...basePage,
      evaluate: vi.fn((_fn: unknown, arg?: unknown) => {
        if (typeof arg === 'boolean') {
          inspectCalls += 1;
          const rejCount = rejectOnNext && inspectCalls % 2 === 0 ? 1 : 0;
          const settled = inspectCalls >= 3 && phase === 'win_poll';
          return Promise.resolve({
            raw: {
              screen,
              phase: settled ? 'finished' : 'discard',
              game_id: 'g-1',
              preset_id: 'sichuan-xuezhan',
              branch: 0,
              offline: false,
              modal_kind: settled ? 'settlement' : modalKind,
              locale: 'zh-Hans',
              last_notice: rejCount > 0 ? '定缺限制' : null,
              practice_god_view_used: false,
              god_view_open: false,
              canvas_frame_seq: inspectCalls,
              layout: {
                canvas_frame_seq: inspectCalls,
                canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
                dpr: 2,
                hand_rows: [
                  [
                    { index: 1, handle: 10, tile_kind: {}, row: 0, slot: 0, is_drawn: false, selected: false, raised: false, bbox: { x: 100, y: 780, width: 62, height: 94 }, viewport_bbox: { x: 100, y: 780, width: 62, height: 94 } },
                    { index: 2, handle: 11, tile_kind: {}, row: 0, slot: 1, is_drawn: false, selected: false, raised: false, bbox: { x: 164, y: 780, width: 62, height: 94 }, viewport_bbox: { x: 164, y: 780, width: 62, height: 94 } },
                    { index: 3, handle: 12, tile_kind: {}, row: 0, slot: 2, is_drawn: true, selected: false, raised: false, bbox: { x: 250, y: 780, width: 62, height: 94 }, viewport_bbox: { x: 250, y: 780, width: 62, height: 94 } },
                  ],
                  [
                    { index: 4, handle: 13, tile_kind: {}, row: 1, slot: 0, is_drawn: false, selected: false, raised: false, bbox: { x: 100, y: 656, width: 62, height: 94 }, viewport_bbox: { x: 100, y: 656, width: 62, height: 94 } },
                  ],
                ],
                drawn_tile: { index: 3, handle: 12, tile_kind: {}, row: 0, slot: 2, is_drawn: true, selected: false, raised: false, bbox: { x: 250, y: 780, width: 62, height: 94 }, viewport_bbox: { x: 250, y: 780, width: 62, height: 94 } },
                gap_targets: [
                  { row: 0, gap: 0, kind: 'insert', bbox: { x: 95, y: 780, width: 10, height: 94 }, viewport_bbox: { x: 95, y: 780, width: 10, height: 94 } },
                  { row: 0, gap: 3, kind: 'insert', bbox: { x: 312, y: 780, width: 10, height: 94 }, viewport_bbox: { x: 312, y: 780, width: 10, height: 94 } },
                  { row: 1, gap: 0, kind: 'insert', bbox: { x: 95, y: 656, width: 10, height: 94 }, viewport_bbox: { x: 95, y: 656, width: 10, height: 94 } },
                ],
                visible_texts: [],
              },
              timers: { discard_remaining_ms: 50000, response_remaining_ms: null, paused: false },
              gesture_diagnostics: { committed_commands_count: 1, rejected_commands_count: rejCount, cancelled_gestures_count: 0, active_pointer_owners: [] },
              seat_view: { seat_view: { table: [] }, human_decision: null, result: null },
              god_view: null,
            },
            actionButtons: [],
            viewportWidth: 1440,
            viewportHeight: 900,
            dpr: 2,
          });
        }
        return Promise.resolve(undefined);
      }),
      context: () => ({
        setOffline: vi.fn(() => Promise.resolve()),
        newCDPSession: () => Promise.resolve({ send: sendMock, detach: detachMock }),
      }),
    } as unknown as Page;

    // Navigate home while modal open on home screen
    expect((await runNavigateCommand(customPage, session, 'home')).status).toBe('ok');
    screen = 'table';
    modalKind = null;

    // Tap, swipe-discard, discard --gesture swipe, swap same/non-adjacent/cross-row, and rejected gesture
    expect((await runTapGesture(customPage, session, '1')).status).toBe('ok');
    expect((await runTapGesture(customPage, session, '99')).status).toBe('rejected');
    expect((await runSwipeDiscardGesture(customPage, session, 'drawn')).status).toBe('ok');
    expect((await runSwipeDiscardGesture(customPage, session, '99')).status).toBe('rejected');
    expect((await runDiscardGesture(customPage, session, '1', 'swipe')).status).toBe('ok');
    expect((await runSwapGesture(customPage, session, '1', '1')).status).toBe('ok');
    expect((await runSwapGesture(customPage, session, '1', '3')).status).toBe('ok');
    expect((await runSwapGesture(customPage, session, '1', '4')).status).toBe('ok');

    rejectOnNext = true;
    inspectCalls = 0;
    expect((await runTapGesture(customPage, session, '1')).status).toBe('rejected');
    rejectOnNext = false;

    // Disabled action button fast reject + win action settle polling
    const disabledPage = createMockPage({ disabled: true });
    expect((await runActionCommand(disabledPage, session, 'confirm-exchange')).status).toBe('rejected');
    phase = 'win_poll';
    inspectCalls = 0;
    expect((await runActionCommand(customPage, session, 'win')).after?.modal_kind).toBe('settlement');

    // Setting feltColor / tileBackColor + viewport --dpr + daemon-dispatch commands + CLI payloads
    expect((await runSettingCommand(customPage, session, 'feltColor', '#14634b', 'table')).status).toBe('ok');
    expect((await runSettingCommand(customPage, session, 'tileBackColor', '#1d806d', 'table')).status).toBe('ok');
    expect((await runViewportCommand(customPage, session, '1024x640', 2)).status).toBe('ok');
    expect((await dispatchDaemonCommand(customPage, session, 'tap', { tile: '1' }) as { status: string }).status).toBe('ok');
    expect((await dispatchDaemonCommand(customPage, session, 'swipe-discard', { tile: 'drawn' }) as { status: string }).status).toBe('ok');
    expect((await dispatchDaemonCommand(customPage, session, 'discard', { tile: '1', gesture: 'swipe' }) as { status: string }).status).toBe('ok');
    expect((await dispatchDaemonCommand(customPage, session, 'load', { fixture: 'multi-ruleset-smoke', preset: 'sanma-nuki', seed: 9 }) as { status: string }).status).toBe('ok');
    expect((await dispatchDaemonCommand(customPage, session, 'viewport', { size: '1280x800', dpr: 1.5 }) as { status: string }).status).toBe('ok');
    expect(buildRpcPayload(parseCliArgv(['tap', '1']))).toEqual({ tile: '1' });
    expect(buildRpcPayload(parseCliArgv(['swipe-discard', 'drawn']))).toEqual({ tile: 'drawn' });
    expect(buildRpcPayload(parseCliArgv(['discard', '1', '--gesture', 'swipe']))).toEqual({ tile: '1', gesture: 'swipe' });
    expect(buildRpcPayload(parseCliArgv(['load', 'multi-ruleset-smoke', '--preset', 'sanma-nuki']))).toEqual({
      fixture: 'multi-ruleset-smoke',
      preset: 'sanma-nuki',
    });
    expect(buildRpcPayload(parseCliArgv(['viewport', '1024x640', '--dpr', '2']))).toEqual({ size: '1024x640', dpr: 2 });

    // Audit-text wire-JSON and Rust-error leak detection.
    for (const leakedText of [
      '{"Chi":[2,3]}',
      '{"Kong":{"Concealed":[1,2,3,4]}}',
      '{"Exchange":[0,1,2]}',
      'RestrictedBy(RuleId("ding_que"))',
    ]) {
      const leakPage = {
        ...createMockPage(),
        evaluate: vi.fn(() =>
          Promise.resolve({
            raw: {
              screen: 'table',
              phase: 'response',
              game_id: 'g-leak',
              preset_id: 'mcr-144',
              branch: 0,
              offline: false,
              modal_kind: 'chooseChi',
              locale: 'zh-Hans',
              last_notice: null,
              practice_god_view_used: false,
              god_view_open: false,
              canvas_frame_seq: 1,
              layout: null,
              timers: { discard_remaining_ms: null, response_remaining_ms: 3000, paused: true },
              gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
              seat_view: null,
              god_view: null,
              visible_text: ['选择吃牌组合', leakedText],
            },
            actionButtons: [],
            viewportWidth: 1440,
            viewportHeight: 900,
            dpr: 2,
          }),
        ),
      } as unknown as Page;
      const audit = await auditPageText(leakPage, session);
      expect(audit.ok, `Expected auditPageText to flag "${leakedText}"`).toBe(false);
      expect(audit.violations.length).toBeGreaterThan(0);
    }

    // Locale and setting commands fast-reject when on setup screen or Settings button absent.
    const setupPage = {
      ...createMockPage({ buttonCount: 0 }),
      evaluate: vi.fn(() =>
        Promise.resolve({
          raw: {
            screen: 'setup',
            phase: null,
            game_id: null,
            preset_id: null,
            branch: null,
            offline: false,
            modal_kind: null,
            locale: 'zh-Hans',
            last_notice: null,
            practice_god_view_used: false,
            god_view_open: false,
            canvas_frame_seq: 0,
            layout: null,
            timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: true },
            gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
            seat_view: null,
            god_view: null,
          },
          actionButtons: [],
          viewportWidth: 1440,
          viewportHeight: 900,
          dpr: 2,
        }),
      ),
    } as unknown as Page;
    const locRej = await runLocaleCommand(setupPage, session, 'en');
    expect(locRej.status).toBe('rejected');
    expect(locRej.reason).toContain('setup');

    const noBtnPage = createMockPage({ buttonCount: 0 });
    const setRej = await runSettingCommand(noBtnPage, session, 'promptsEnabled', 'true', 'table');
    expect(setRej.status).toBe('rejected');

    // CDP DPR preserved after screenshot and on same-dimension viewport --dpr.
    const cdpSend = vi.fn(() => Promise.resolve({}));
    const dprPage = {
      ...createMockPage(),
      context: () => ({
        setOffline: vi.fn(() => Promise.resolve()),
        newCDPSession: () => Promise.resolve({ send: cdpSend }),
      }),
    } as unknown as Page;
    const electronSession: SessionRecord = { ...session, target: 'electron', dpr: 2 };

    // 1) Screenshot on electron session reapplies CDP device metrics even before viewport call.
    await captureScreenshot(dprPage, electronSession, path.join(dir, 'shots', 'el-dpr.png'));
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: 900,
      deviceScaleFactor: 2,
      mobile: false,
    });

    // 2) Same-dimension viewport --dpr 1 -> --dpr 2 skips setViewportSize and forces CDP refresh.
    cdpSend.mockClear();
    await runViewportCommand(dprPage, electronSession, '1440x900', 1);
    await runViewportCommand(dprPage, electronSession, '1440x900', 2);
    expect(cdpSend).toHaveBeenCalledWith('Emulation.clearDeviceMetricsOverride');
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    });
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: 900,
      deviceScaleFactor: 2,
      mobile: false,
    });

    // 3) Viewport change without explicit --dpr preserves active CDP DPR; screenshot reapplies active metrics.
    cdpSend.mockClear();
    await runViewportCommand(dprPage, electronSession, '1280x720');
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1280,
      height: 720,
      deviceScaleFactor: 2,
      mobile: false,
    });
    cdpSend.mockClear();
    await captureScreenshot(dprPage, session, path.join(dir, 'shots', 'web-active-dpr.png'));
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1280,
      height: 720,
      deviceScaleFactor: 2,
      mobile: false,
    });

    // 4) Direct reapplyCdpDeviceMetrics with no stored metrics and no fallback is a safe no-op.
    const freshPage = createMockPage();
    await reapplyCdpDeviceMetrics(freshPage);
  });

  it('covers daemon-entry signal rejection, setup guards, load guards, and swap edge cases', async () => {
    const dir = makeTempDir('mahjong-edge-');
    const session: SessionRecord = {
      session_id: 'edge-s1',
      target: 'web',
      commit_sha: 'abc',
      pid: process.pid,
      app_pid: null,
      control_port: 1,
      app_port: 2,
      profile_dir: path.join(dir, 'profile'),
      log_path: path.join(dir, 'events.ndjson'),
      viewport: { width: 1440, height: 900 },
      dpr: 2,
      keep_profile: false,
      started_at: '2026-01-01T00:00:00.000Z',
    };

    // 1) runDaemonEntry: rejecting stop() still exits cleanly and ignores duplicate signal.
    const handlers: Partial<Record<'SIGTERM' | 'SIGINT', () => void>> = {};
    const exitCodes: number[] = [];
    const payload = Buffer.from(JSON.stringify({ repoRoot: dir, sessionId: 'rej-stop' })).toString('base64');
    const stopSpy = vi.fn(() => Promise.reject(new Error('stop failed')));
    await runDaemonEntry(['node', 'daemon.mjs', payload], {
      startDaemon: vi.fn(() => Promise.resolve({ record: session, stop: stopSpy })),
      exit: (code) => { exitCodes.push(code); },
      writeErr: vi.fn(),
      onSignal: (sig, fn) => { handlers[sig] = fn; },
    });
    handlers.SIGTERM?.();
    handlers.SIGINT?.();
    await new Promise((r) => setTimeout(r, 20));
    expect(stopSpy).toHaveBeenCalledTimes(1);
    expect(exitCodes).toEqual([0]);

    // 2) runSetupCommand on home & setup screens + missing control guards.
    const makeScreenPage = (screen: 'home' | 'setup', counts: Readonly<Record<string, number>>, disabled = false): Page => ({
      ...createMockPage(),
      locator: (sel: string) => {
        const key = /data-testid="([^"]+)"/.exec(sel)?.[1] ?? sel;
        const cnt = counts[key] ?? 1;
        const loc = {
          count: vi.fn(() => Promise.resolve(cnt)),
          click: vi.fn(() => Promise.resolve()),
          fill: vi.fn(() => Promise.resolve()),
          isDisabled: vi.fn(() => Promise.resolve(disabled)),
          first: () => loc,
        };
        return loc;
      },
      evaluate: vi.fn(() =>
        Promise.resolve({
          raw: {
            screen,
            phase: null,
            game_id: null,
            preset_id: null,
            branch: null,
            offline: false,
            modal_kind: null,
            locale: 'zh-Hans',
            last_notice: null,
            practice_god_view_used: false,
            god_view_open: false,
            canvas_frame_seq: 0,
            layout: null,
            timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: true },
            gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
            seat_view: null,
            god_view: null,
          },
          actionButtons: [],
          viewportWidth: 1440,
          viewportHeight: 900,
          dpr: 2,
        }),
      ),
    }) as unknown as Page;

    expect((await runSetupCommand(makeScreenPage('home', {}), session, { search: 'mcr', preset: 'mcr', start: true })).status).toBe('ok');
    expect((await runSetupCommand(makeScreenPage('home', { 'home-start-match-btn': 0 }), session, {})).status).toBe('rejected');
    expect((await runSetupCommand(makeScreenPage('setup', { 'preset-search-input': 0 }), session, { search: 'x' })).status).toBe('rejected');
    expect((await runSetupCommand(makeScreenPage('setup', { 'preset-card-mcr': 0 }), session, { preset: 'mcr' })).status).toBe('rejected');
    expect((await runSetupCommand(makeScreenPage('setup', {}, true), session, { start: true })).status).toBe('rejected');

    // 3) runLoadCommand when __MAHJONG_QA__ is missing on window.
    const posFile = path.join(dir, 'pos.jsonl');
    fs.writeFileSync(posFile, '{"kind":"test"}\n', 'utf8');
    const baseMock = createMockPage();
    const missingQaPage = {
      ...baseMock,
      evaluate: vi.fn((fn: unknown, arg?: unknown) => {
        if (typeof arg === 'boolean') {
          return baseMock.evaluate(fn as never, arg as never);
        }
        if (typeof fn === 'function') {
          return (fn as (a: unknown) => Promise<unknown>)(arg);
        }
        return Promise.resolve(undefined);
      }),
    } as unknown as Page;
    await expect(runLoadCommand(missingQaPage, session, { fixture: 'manual-sorting' })).rejects.toThrow('__MAHJONG_QA__ not available');
    await expect(runLoadCommand(missingQaPage, session, { positionPath: posFile })).rejects.toThrow('__MAHJONG_QA__ not available');

    // 4) runSwapGesture missing gaps & disappearing mid-swap tiles (same-row + cross-row).
    const makeSwapPage = (layouts: readonly unknown[]): Page => {
      let callIdx = 0;
      const base = createMockPage();
      return {
        ...base,
        evaluate: vi.fn(() => {
          const layout = layouts[Math.min(callIdx, layouts.length - 1)];
          callIdx += 1;
          return Promise.resolve({
            raw: {
              screen: 'table',
              phase: 'playing',
              game_id: 'g1',
              preset_id: 'mcr',
              branch: 'main',
              offline: false,
              modal_kind: null,
              locale: 'zh-Hans',
              last_notice: null,
              practice_god_view_used: false,
              god_view_open: false,
              canvas_frame_seq: callIdx,
              layout,
              timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: false },
              gesture_diagnostics: { committed_commands_count: callIdx, cancelled_gestures_count: 0, active_pointer_owners: [] },
              seat_view: null,
              god_view: null,
            },
            actionButtons: [],
            viewportWidth: 1440,
            viewportHeight: 900,
            dpr: 2,
          });
        }),
      };
    };

    const makeTile = (index: number, handle: number, row: 0 | 1, slot: number, x: number, y: number) => ({
      index,
      handle,
      tile_kind: { Suited: { suit: 'Wan', rank: handle } },
      row,
      slot,
      is_drawn: false,
      selected: false,
      raised: false,
      bbox: { x, y, width: 52, height: 74 },
      viewport_bbox: { x, y, width: 52, height: 74 },
    });
    const makeGap = (row: 0 | 1, gap: number, x: number, y: number) => ({
      row,
      gap,
      kind: 'insert',
      bbox: { x, y, width: 20, height: 74 },
      viewport_bbox: { x, y, width: 20, height: 74 },
    });
    const sameRow3Tiles = [
      makeTile(1, 1, 0, 0, 100, 760),
      makeTile(2, 2, 0, 1, 156, 760),
      makeTile(3, 3, 0, 2, 212, 760),
    ];
    const sameRow3Layout = {
      hand_rows: [sameRow3Tiles],
      drawn_tile: null,
      gap_targets: [makeGap(0, 3, 266, 760)],
      discard_zone: { x: 300, y: 200, width: 600, height: 300 },
      visible_texts: [],
    };
    const sameRowMissingHi = { ...sameRow3Layout, hand_rows: [[sameRow3Tiles[0]]] };
    const sameRowMissingReturnGap = { ...sameRow3Layout, gap_targets: [] };
    expect((await runSwapGesture(makeSwapPage([sameRow3Layout, sameRowMissingHi]), session, '1', '3')).status).toBe('target_changed');
    expect((await runSwapGesture(makeSwapPage([sameRow3Layout, sameRowMissingReturnGap]), session, '1', '3')).status).toBe('rejected');

    const crossRowLower = [makeTile(1, 1, 0, 0, 100, 760), makeTile(2, 2, 0, 1, 156, 760)];
    const crossRowUpper = [makeTile(3, 3, 1, 0, 100, 676), makeTile(4, 4, 1, 1, 156, 676)];
    const crossRowLayout = {
      hand_rows: [crossRowLower, crossRowUpper],
      drawn_tile: null,
      gap_targets: [makeGap(1, 0, 96, 676)],
      discard_zone: { x: 300, y: 200, width: 600, height: 300 },
      visible_texts: [],
    };
    const crossRowNoGap = { ...crossRowLayout, gap_targets: [] };
    const crossRowMissingSecond = { ...crossRowLayout, hand_rows: [[crossRowLower[0]], []] };
    expect((await runSwapGesture(makeSwapPage([crossRowNoGap]), session, '1', '3')).status).toBe('rejected');
    expect((await runSwapGesture(makeSwapPage([crossRowLayout, crossRowMissingSecond]), session, '1', '3')).status).toBe('target_changed');
    expect((await runSwapGesture(makeSwapPage([crossRowLayout, crossRowNoGap]), session, '1', '3')).status).toBe('rejected');
  });

  it('covers daemon startup rollback and idempotent double POST /stop', async () => {
    const fakeRepo = makeTempDir('mahjong-daemon-rb-');
    fs.mkdirSync(path.join(fakeRepo, 'apps', 'web', 'dist'), { recursive: true });
    fs.writeFileSync(path.join(fakeRepo, 'apps', 'web', 'dist', 'index.html'), '<html></html>', 'utf8');

    const launchCtxSpy = vi.spyOn(chromium, 'launchPersistentContext').mockRejectedValueOnce(new Error('chromium failed'));
    await expect(
      startSessionDaemon({
        repoRoot: fakeRepo,
        sessionId: 'web-rollback',
        target: 'web',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: true,
      }),
    ).rejects.toThrow('chromium failed');
    launchCtxSpy.mockRestore();

    const gotoFailClose = vi.fn(() => Promise.resolve());
    const gotoFailPage = {
      on: vi.fn(),
      goto: vi.fn(() => Promise.reject(new Error('goto failed'))),
    } as unknown as Page;
    const gotoCtxSpy = vi.spyOn(chromium, 'launchPersistentContext').mockResolvedValueOnce({
      pages: () => [],
      newPage: () => Promise.resolve(gotoFailPage),
      close: gotoFailClose,
    } as unknown as BrowserContext);
    await expect(
      startSessionDaemon({
        repoRoot: fakeRepo,
        sessionId: 'web-goto-rollback',
        target: 'web',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: true,
      }),
    ).rejects.toThrow('goto failed');
    expect(gotoFailClose).toHaveBeenCalledTimes(1);
    gotoCtxSpy.mockRestore();

    const electronClose = vi.fn(() => Promise.reject(new Error('already closed')));
    const electronLaunchSpy = vi.spyOn(electronLauncher, 'launch').mockResolvedValueOnce({
      firstWindow: () => Promise.reject(new Error('window failed')),
      close: electronClose,
    } as unknown as ElectronApplication);
    await expect(
      startSessionDaemon({
        repoRoot: fakeRepo,
        sessionId: 'electron-rollback',
        target: 'electron',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: true,
      }),
    ).rejects.toThrow('window failed');
    expect(electronClose).toHaveBeenCalledTimes(1);
    electronLaunchSpy.mockRestore();

    const stubPage = {
      on: vi.fn(),
      goto: vi.fn(() => Promise.resolve()),
      waitForFunction: vi.fn(() => Promise.resolve()),
    } as unknown as Page;
    const ctxClose = vi.fn(() => Promise.resolve());
    const okCtxSpy = vi.spyOn(chromium, 'launchPersistentContext').mockResolvedValueOnce({
      pages: () => [stubPage],
      close: ctxClose,
    } as unknown as BrowserContext);
    // Block writeSessionRecord by pre-creating session.json as a directory.
    fs.mkdirSync(path.join(fakeRepo, 'temp', 'sessions', 'write-fail', 'session.json'), { recursive: true });
    await expect(
      startSessionDaemon({
        repoRoot: fakeRepo,
        sessionId: 'write-fail',
        target: 'web',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: true,
      }),
    ).rejects.toThrow();
    expect(ctxClose).toHaveBeenCalledTimes(1);
    okCtxSpy.mockRestore();

    // Double POST /stop invokes onExit once.
    const ctxClose2 = vi.fn(() => Promise.resolve());
    const okCtxSpy2 = vi.spyOn(chromium, 'launchPersistentContext').mockResolvedValueOnce({
      pages: () => [stubPage],
      close: ctxClose2,
    } as unknown as BrowserContext);
    let exitCount = 0;
    let resolveExit!: () => void;
    const exited = new Promise<void>((res) => { resolveExit = res; });
    const daemon = await startSessionDaemon({
      repoRoot: fakeRepo,
      sessionId: 'double-stop',
      target: 'web',
      keepProfile: false,
      viewport: { width: 1280, height: 720 },
      dpr: 1,
      headless: true,
      onExit: () => {
        exitCount += 1;
        resolveExit();
      },
    });
    okCtxSpy2.mockRestore();
    await Promise.all([
      httpJsonRequest(daemon.record.control_port, 'POST', '/stop'),
      httpJsonRequest(daemon.record.control_port, 'POST', '/stop'),
    ]);
    await exited;
    expect(exitCount).toBe(1);
    expect(ctxClose2).toHaveBeenCalledTimes(1);

    // POST /stop without onExit delegates to process.exit(0).
    let resolveProcExit!: () => void;
    const procExited = new Promise<void>((res) => { resolveProcExit = res; });
    const procExitSpy = vi.spyOn(process, 'exit').mockImplementation(() => {
      resolveProcExit();
      return undefined as never;
    });
    const okCtxSpy3 = vi.spyOn(chromium, 'launchPersistentContext').mockResolvedValueOnce({
      pages: () => [stubPage],
      close: vi.fn(() => Promise.resolve()),
    } as unknown as BrowserContext);
    try {
      const daemon3 = await startSessionDaemon({
        repoRoot: fakeRepo,
        sessionId: 'default-exit',
        target: 'web',
        keepProfile: false,
        viewport: { width: 1280, height: 720 },
        dpr: 1,
        headless: true,
      });
      await httpJsonRequest(daemon3.record.control_port, 'POST', '/stop');
      await procExited;
      expect(procExitSpy).toHaveBeenCalledWith(0);
    } finally {
      okCtxSpy3.mockRestore();
      procExitSpy.mockRestore();
    }
  });
});
