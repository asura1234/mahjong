import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import type { Page } from 'playwright';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  applyCdpDeviceMetrics,
  reapplyCdpDeviceMetrics,
  startWebServerWithProfilePort,
} from '../src/daemon-helpers.js';
import { buildElectronLaunchOptions, resolveElectronExecutable } from '../src/daemon.js';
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
            gap: 1,
            kind: 'insert',
            bbox: { x: 164, y: 780, width: 10, height: 90 },
            viewport_bbox: { x: 164, y: 780, width: 10, height: 90 },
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
    expect((await runSetupCommand(page, session, { search: '四川', preset: 'sichuan-xuezhan', start: true })).status).toBe('ok');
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

    // Exercise every handler in dispatchDaemonCommand + wirePageLogging + mapConsoleLevel!
    const dispatchCalls: readonly (readonly [string, Record<string, unknown>])[] = [
      ['inspect', { includeText: true }],
      ['audit-text', {}],
      ['screenshot', { out: path.join(dir, 'shots', 'd.png') }],
      ['load', { fixture: 'manual-sorting', seed: 1 }],
      ['load', { position: posFile }],
      ['swap', { from: '1', to: '2' }],
      ['move', { tile: '1', target: '1:0' }],
      ['split', { gap: '1' }],
      ['merge', {}],
      ['discard', { tile: '1' }],
      ['drag-cancel', { tile: '1', to: 'outside' }],
      ['drag-interrupt', { tile: '1', by: 'blur' }],
      ['press-over-overlay', { control: 'hud-settings-btn', tile: '1' }],
      ['draw-gesture', { mode: 'drag' }],
      ['skip-animation', { mode: 'click' }],
      ['action', { id: 'pong' }],
      ['navigate', { route: 'settings' }],
      ['setup', { preset: 'sichuan-xuezhan', search: 'sc', start: true }],
      ['undo', {}],
      ['setting', { key: 'promptsEnabled', value: 'true', panel: 'table' }],
      ['locale', { code: 'en' }],
      ['viewport', { size: '1280x720' }],
      ['view-mode', { mode: 'god' }],
      ['clock', { sub: 'wait', ms: 1 }],
      ['network', { state: 'online' }],
    ];
    for (const [cmd, args] of dispatchCalls) {
      await dispatchDaemonCommand(page, session, cmd, args);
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

    const cmds: readonly (readonly string[])[] = [
      ['inspect', '--include-text'],
      ['audit-text'],
      ['load', 'manual-sorting', '--seed', '42', '--position', 'p.jsonl'],
      ['swap', '1', '2'],
      ['move', '1', '1:0'],
      ['split', '5'],
      ['merge'],
      ['discard', '1'],
      ['drag-cancel', '1', '--to', 'outside'],
      ['drag-interrupt', '1', '--by', 'blur'],
      ['press-over-overlay', 'btn', '--release-on-tile', '2'],
      ['draw-gesture', 'drag'],
      ['skip-animation', 'escape'],
      ['action', 'pong'],
      ['navigate', 'setup'],
      ['setup', '--preset', 'sichuan-xuezhan', '--search', 'sc', '--start'],
      ['undo'],
      ['setting', 'promptsEnabled', 'true', '--panel', 'table'],
      ['locale', 'ja'],
      ['viewport', '1280x720'],
      ['view-mode', 'god'],
      ['clock', 'advance', '3000'],
      ['network', 'offline'],
      ['screenshot', '--out', 'a.png'],
      ['unknown-cmd'],
    ];
    for (const argv of cmds) {
      expect(typeof buildRpcPayload(parseCliArgv(argv))).toBe('object');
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

      await runQaCli(['logs', '--json'], repo, write);
      await runQaCli(['logs', 'nonexistent-session', '--json'], repo, write);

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
      await runQaCli(['report', shardFile, '--out', path.join(repo, 'r3.html')], repo, write);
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
    for (const argv of [['load'], ['split'], ['drag-cancel', '1'], ['drag-interrupt', '1'], ['press-over-overlay', 'c'], ['draw-gesture'], ['skip-animation'], ['setting', 'k', 'v'], ['clock', 'advance'], ['screenshot']]) {
      expect(typeof buildRpcPayload(parseCliArgv(argv))).toBe('object');
    }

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
    for (const [cmd, args] of [
      ['inspect', {}],
      ['screenshot', { out: path.join(dir, 'x.png') }],
      ['load', {}],
      ['swap', { from: 1, to: true }],
      ['move', {}],
      ['split', {}],
      ['discard', {}],
      ['drag-cancel', {}],
      ['drag-interrupt', {}],
      ['press-over-overlay', {}],
      ['draw-gesture', {}],
      ['skip-animation', {}],
      ['action', {}],
      ['navigate', {}],
      ['setup', {}],
      ['setting', { key: 'promptsEnabled', value: 'false' }],
      ['locale', {}],
      ['viewport', {}],
      ['view-mode', {}],
      ['clock', {}],
      ['network', {}],
    ] as const) {
      await dispatchDaemonCommand(page, session, cmd, args);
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
    await runLoadCommand(realEvalPage, session, { fixture: 'manual-sorting' });
    await runLoadCommand(realEvalPage, session, { positionPath: posFile });
    await runClockCommand(realEvalPage, session, 'advance', 1000);
    await runNetworkCommand(realEvalPage, session, 'online');
    await runDragInterruptGesture(realEvalPage, session, '1', 'blur');
    await runDragInterruptGesture(realEvalPage, session, '1', 'expiry');
    await runSetupCommand(realEvalPage, session, {});
    await runNavigateCommand(realEvalPage, session, 'settings');
    await runNavigateCommand(realEvalPage, session, 'rules');
    await runNavigateCommand(realEvalPage, session, 'home');
    await runSettingCommand(realEvalPage, session, 'promptsEnabled', 'false', 'game');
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

  it('covers Wave 3 helpers: persisted web port, CDP metrics, tap, swipe-discard, swap variants, disabled action, and modal home nav', async () => {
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
    expect((await runActionCommand(customPage, session, 'win')).status).toBe('ok');

    // Setting feltColor / tileBackColor + viewport --dpr + daemon-dispatch new commands + CLI payloads
    expect((await runSettingCommand(customPage, session, 'feltColor', '#14634b', 'table')).status).toBe('ok');
    expect((await runSettingCommand(customPage, session, 'tileBackColor', '#1d806d', 'table')).status).toBe('ok');
    expect((await runViewportCommand(customPage, session, '1024x640', 2)).status).toBe('ok');
    await dispatchDaemonCommand(customPage, session, 'tap', { tile: '1' });
    await dispatchDaemonCommand(customPage, session, 'swipe-discard', { tile: 'drawn' });
    await dispatchDaemonCommand(customPage, session, 'discard', { tile: '1', gesture: 'swipe' });
    await dispatchDaemonCommand(customPage, session, 'load', { fixture: 'multi-ruleset-smoke', preset: 'sanma-nuki', seed: 9 });
    await dispatchDaemonCommand(customPage, session, 'viewport', { size: '1280x800', dpr: 1.5 });
    expect(buildRpcPayload(parseCliArgv(['tap', '1']))).toEqual({ tile: '1' });
    expect(buildRpcPayload(parseCliArgv(['swipe-discard', 'drawn']))).toEqual({ tile: 'drawn' });
    expect(buildRpcPayload(parseCliArgv(['discard', '1', '--gesture', 'swipe']))).toEqual({ tile: '1', gesture: 'swipe' });
    expect(buildRpcPayload(parseCliArgv(['load', 'multi-ruleset-smoke', '--preset', 'sanma-nuki']))).toEqual({
      fixture: 'multi-ruleset-smoke',
      preset: 'sanma-nuki',
    });
    expect(buildRpcPayload(parseCliArgv(['viewport', '1024x640', '--dpr', '2']))).toEqual({ size: '1024x640', dpr: 2 });

    // D18 audit-text wire-JSON & Rust-error leak detection.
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

    // Polish 3: locale & setting fast-reject when on setup screen or Settings button absent.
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

    // Wave 4A P2: CDP DPR preserved after screenshot and on same-dimension viewport --dpr.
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
});
