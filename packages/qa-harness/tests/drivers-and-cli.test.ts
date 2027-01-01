import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import type { Page } from 'playwright';
import { afterEach, describe, expect, it, vi } from 'vitest';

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
  runUndoCommand,
  runViewModeCommand,
  runViewportCommand,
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
      visible_text: includeText ? (opts?.forbiddenText === true ? ['AI 助手'] : ['四川血战到底']) : undefined,
    },
    actionButtons: ['pong', 'kong', 'win'],
    viewportWidth: 1440,
    viewportHeight: 900,
    dpr: 2,
  });

  let checked = false;
  const locator = {
    first: () => locator,
    count: vi.fn(async () => opts?.buttonCount ?? 1),
    isDisabled: vi.fn(async () => opts?.disabled ?? false),
    isChecked: vi.fn(async () => checked),
    click: vi.fn(async () => {
      checked = !checked;
      godOpen = !godOpen;
    }),
    fill: vi.fn(async () => undefined),
    selectOption: vi.fn(async () => undefined),
    boundingBox: vi.fn(async () => ({ x: 50, y: 50, width: 80, height: 30 })),
  };

  return {
    evaluate: vi.fn(async (_fn: unknown, arg?: unknown) => {
      if (typeof arg === 'boolean') {
        return makeBundle(arg);
      }
      return undefined;
    }),
    mouse: {
      move: vi.fn(async () => undefined),
      down: vi.fn(async () => undefined),
      up: vi.fn(async () => undefined),
      click: vi.fn(async () => {
        clickCount += 1;
      }),
    },
    keyboard: {
      press: vi.fn(async () => undefined),
    },
    locator: vi.fn(() => locator),
    waitForTimeout: vi.fn(async () => undefined),
    setViewportSize: vi.fn(async () => undefined),
    screenshot: vi.fn(async ({ path: p }: { path: string }) => {
      fs.writeFileSync(p, Buffer.from([137, 80, 78, 71]));
    }),
    context: () => ({
      setOffline: vi.fn(async () => undefined),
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
      evaluate: async <T, A>(fn: (a: A) => T, arg: A) => fn(arg),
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
    expect(fs.existsSync(shot.screenshot as string)).toBe(true);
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
    const dispatchCalls: ReadonlyArray<readonly [string, Record<string, unknown>]> = [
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
    listeners.get('worker')?.({ url: () => 'worker.js' });
    expect(memLogs.length).toBe(5);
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
      res.end(JSON.stringify({ ok: true, result: { echoed: req.url } }));
    });
    await new Promise<void>((r) => server.listen(port, '127.0.0.1', () => r()));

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

      // Exercise follow streaming briefly and terminate cleanly via SIGINT.
      const followOut: string[] = [];
      const followPromise = streamOrPrintLogs(
        logPath,
        {},
        { json: true, follow: true, write: (s) => followOut.push(s) },
      );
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
      await expect(stopSessionById(repo, 'missing')).rejects.toThrow('Unknown session');
      await expect(runQaCli(['stop'], repo, write)).rejects.toThrow('Provide session id');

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
    } finally {
      await new Promise<void>((r) => server.close(() => r()));
    }
  });
});
