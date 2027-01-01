import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { chromium, type Browser, type Page } from 'playwright';
import { afterAll, afterEach, describe, expect, it } from 'vitest';

import {
  runDragCancelGesture,
  runDragInterruptGesture,
  runPressOverOverlay,
} from '../src/driver-gesture-cancels.js';
import {
  runDiscardGesture,
  runSplitGesture,
  runSwapGesture,
  runTapGesture,
} from '../src/driver-gestures.js';
import type { HitGapInfo, HitLayoutInfo, HitTileInfo, SessionRecord } from '../src/types.js';

const tempDirs: string[] = [];
let browser: Browser | null = null;

interface SimulatedCommit {
  readonly kind: 'discard' | 'move' | 'split' | 'merge' | 'promote';
  readonly handle?: number;
}

function makeSession(): SessionRecord {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'qa-gesture-probe-'));
  tempDirs.push(dir);
  const logPath = path.join(dir, 'events.ndjson');
  fs.writeFileSync(logPath, '', 'utf8');
  return {
    session_id: 'probe-s1',
    target: 'web',
    commit_sha: 'probe',
    pid: process.pid,
    app_pid: null,
    control_port: 1,
    app_port: 2,
    profile_dir: dir,
    log_path: logPath,
    viewport: { width: 1440, height: 900 },
    dpr: 1,
    keep_profile: false,
    started_at: '2027-01-01T00:00:00.000Z',
  };
}

function createControllerBackedPage(options: {
  initialRows: number[][];
  rejectDiscard?: boolean;
  stripInsertGaps?: boolean;
}): {
  readonly page: Page;
  readonly committed: SimulatedCommit[];
  readonly getRows: () => number[][];
  readonly getSelectedHandle: () => number | null;
} {
  let engineRows: number[][] = options.initialRows.map((r) => [...r]);
  let selectedHandle: number | null = null;
  let rejectedCount = 0;
  let committedCount = 0;
  let cancelledCount = 0;
  let lastNotice: string | null = null;
  let frameSeq = 1;
  let mouseX = 0;
  let mouseY = 0;
  let downX = 0;
  let downY = 0;
  let downTile: HitTileInfo | null = null;
  let downGap: HitGapInfo | null = null;
  const committed: SimulatedCommit[] = [];

  const visualRows = (): number[][] =>
    engineRows.length === 2 ? [engineRows[1] ?? [], engineRows[0] ?? []] : [engineRows[0] ?? []];

  const appendRowGaps = (
    vRow: 0 | 1,
    handles: readonly number[],
    rowY: number,
    isTwoRows: boolean,
    gapTargets: HitGapInfo[],
  ): void => {
    if (options.stripInsertGaps !== true) {
      for (let g = 0; g <= handles.length; g += 1) {
        const gBox = { x: 94 + g * 68, y: rowY, width: 12, height: 94 };
        gapTargets.push({ row: vRow, gap: g, kind: 'insert', bbox: gBox, viewport_bbox: gBox });
      }
    }
    if (!isTwoRows && handles.length >= 2) {
      for (let s = 1; s < handles.length; s += 1) {
        const sBox = { x: 94 + s * 68, y: 760, width: 12, height: 18 };
        gapTargets.push({ row: 0, gap: s, kind: 'split', bbox: sBox, viewport_bbox: sBox });
      }
      const pBox = { x: 200, y: 656, width: 900, height: 94 };
      gapTargets.push({ row: 1, gap: 0, kind: 'promote_upper', bbox: pBox, viewport_bbox: pBox });
    }
  };

  const buildLayout = (): HitLayoutInfo => {
    const vRows = visualRows();
    const handRows: HitTileInfo[][] = [];
    const gapTargets: HitGapInfo[] = [];
    let nextIdx = 1;
    const isTwoRows = vRows.length === 2;
    const order: readonly (0 | 1)[] = isTwoRows ? [1, 0] : [0];
    const builtByVisualRow = new Map<number, HitTileInfo[]>();

    for (const vRow of order) {
      const handles = vRows[vRow] ?? [];
      const rowY = vRow === 0 ? 780 : 656;
      const tiles: HitTileInfo[] = handles.map((handle, slot) => {
        const box = { x: 100 + slot * 68, y: rowY, width: 62, height: 94 };
        const isSel = selectedHandle === handle;
        return {
          index: nextIdx++,
          handle,
          tile_kind: { Suited: { suit: 'Wan', rank: 1 } },
          row: vRow,
          slot,
          is_drawn: vRow === 0 && slot === handles.length - 1,
          selected: isSel,
          raised: isSel,
          bbox: box,
          viewport_bbox: box,
        };
      });
      builtByVisualRow.set(vRow, tiles);
      appendRowGaps(vRow, handles, rowY, isTwoRows, gapTargets);
    }
    if (isTwoRows) {
      const mBox = { x: 400, y: 750, width: 400, height: 20 };
      gapTargets.push({ row: 0, gap: 0, kind: 'merge', bbox: mBox, viewport_bbox: mBox });
    }
    for (let r = 0; r < vRows.length; r += 1) {
      handRows.push(builtByVisualRow.get(r) ?? []);
    }
    const lower = handRows[0] ?? [];
    return {
      canvas_frame_seq: frameSeq++,
      canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
      dpr: 1,
      hand_rows: handRows,
      drawn_tile: lower[lower.length - 1] ?? null,
      gap_targets: gapTargets,
      visible_texts: [],
    };
  };

  const hitBox = (x: number, y: number, b: { x: number; y: number; width: number; height: number }): boolean =>
    x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height;

  const applyEngineMove = (tile: number, visualDstRow: number, dstGap: number): void => {
    const next = engineRows.map((r) => [...r]);
    let engineDstRow = 0;
    if (next.length === 2) {
      engineDstRow = visualDstRow === 1 ? 0 : 1;
    }
    let srcRow = -1;
    let srcSlot = -1;
    for (let r = 0; r < next.length; r += 1) {
      const idx = next[r]?.indexOf(tile) ?? -1;
      if (idx !== -1) {
        srcRow = r;
        srcSlot = idx;
        break;
      }
    }
    if (srcRow === -1) {
      return;
    }
    let adjustedGap = dstGap;
    if (srcRow === engineDstRow && srcSlot < dstGap) {
      adjustedGap = dstGap - 1;
    }
    next[srcRow]?.splice(srcSlot, 1);
    const targetRow = next[engineDstRow];
    if (targetRow === undefined) {
      return;
    }
    targetRow.splice(Math.min(adjustedGap, targetRow.length), 0, tile);
    engineRows = next.filter((r) => r.length > 0);
  };

  const commitTileTap = (handle: number): void => {
    if (selectedHandle !== handle) {
      selectedHandle = handle;
      return;
    }
    selectedHandle = null;
    committed.push({ kind: 'discard', handle });
    if (options.rejectDiscard === true) {
      rejectedCount += 1;
      lastNotice = '定缺限制';
      return;
    }
    committedCount += 1;
    engineRows = engineRows.map((r) => r.filter((h) => h !== handle)).filter((r) => r.length > 0);
  };

  const commitTileDrop = (layout: HitLayoutInfo, handle: number, x: number, y: number): void => {
    const gap = layout.gap_targets.find(
      (g) => (g.kind === 'insert' || g.kind === 'promote_upper') && hitBox(x, y, g.viewport_bbox),
    );
    if (gap?.kind === 'promote_upper' && engineRows.length === 1) {
      const lower = (engineRows[0] ?? []).filter((h) => h !== handle);
      if (lower.length > 0) {
        engineRows = [[handle], lower];
        committed.push({ kind: 'promote', handle });
        committedCount += 1;
      }
      return;
    }
    if (gap?.kind === 'insert') {
      applyEngineMove(handle, gap.row, gap.gap);
      committed.push({ kind: 'move', handle });
      committedCount += 1;
    }
  };

  const handleRelease = (x: number, y: number): void => {
    const layout = buildLayout();
    const dist = Math.hypot(x - downX, y - downY);
    if (downGap !== null) {
      if (dist < 12 && downGap.kind === 'split' && engineRows.length === 1) {
        const row = engineRows[0] ?? [];
        engineRows = [row.slice(0, downGap.gap), row.slice(downGap.gap)];
        committed.push({ kind: 'split' });
        committedCount += 1;
      }
      downGap = null;
      return;
    }
    if (downTile === null) {
      return;
    }
    const tile = downTile;
    downTile = null;
    if (dist < 12) {
      commitTileTap(tile.handle);
      return;
    }
    commitTileDrop(layout, tile.handle, x, y);
  };

  const handlePress = (x: number, y: number): void => {
    const layout = buildLayout();
    downX = x;
    downY = y;
    downGap = layout.gap_targets.find((g) => (g.kind === 'split' || g.kind === 'merge') && hitBox(x, y, g.viewport_bbox)) ?? null;
    downTile = downGap === null ? layout.hand_rows.flat().find((t) => hitBox(x, y, t.viewport_bbox)) ?? null : null;
  };

  const makeInspectBundle = () => {
    const layout = buildLayout();
    return {
      raw: {
        screen: 'table',
        phase: 'discard',
        game_id: 'probe-game',
        preset_id: 'sichuan-xuezhan',
        branch: 0,
        offline: false,
        modal_kind: null,
        locale: 'zh-Hans',
        last_notice: lastNotice,
        practice_god_view_used: false,
        god_view_open: false,
        canvas_frame_seq: layout.canvas_frame_seq,
        layout,
        timers: { discard_remaining_ms: 55_000, response_remaining_ms: null, paused: false },
        gesture_diagnostics: {
          committed_commands_count: committedCount,
          rejected_commands_count: rejectedCount,
          cancelled_gestures_count: cancelledCount,
          active_pointer_owners: downTile !== null ? [1] : [],
        },
        seat_view: null,
        god_view: null,
      },
      actionButtons: [],
      viewportWidth: 1440,
      viewportHeight: 900,
      dpr: 1,
    };
  };

  const emptyLocator = {
    first: () => emptyLocator,
    count: () => Promise.resolve(0),
    click: () => Promise.reject(new Error('Locator not found')),
    boundingBox: () => Promise.resolve(null),
  };

  const page = {
    evaluate: (_fn: unknown, arg?: unknown) =>
      Promise.resolve(typeof arg === 'boolean' ? makeInspectBundle() : undefined),
    mouse: {
      move: (x: number, y: number) => {
        mouseX = x;
        mouseY = y;
        return Promise.resolve();
      },
      down: () => {
        handlePress(mouseX, mouseY);
        return Promise.resolve();
      },
      up: () => {
        handleRelease(mouseX, mouseY);
        return Promise.resolve();
      },
      click: (x: number, y: number) => {
        mouseX = x;
        mouseY = y;
        handlePress(x, y);
        handleRelease(x, y);
        return Promise.resolve();
      },
    },
    keyboard: {
      press: (key: string) => {
        if ((key === 'Escape' || key === 'Control+z') && downTile !== null) {
          cancelledCount += 1;
          downTile = null;
        }
        return Promise.resolve();
      },
    },
    locator: () => emptyLocator,
    waitForTimeout: () => Promise.resolve(),
  } as unknown as Page;

  return {
    page,
    committed,
    getRows: () => engineRows.map((r) => [...r]),
    getSelectedHandle: () => selectedHandle,
  };
}

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

afterAll(async () => {
  if (browser !== null) {
    await browser.close();
    browser = null;
  }
});

describe('QA gesture & cancellation driver probes', () => {
  it('discard on an already-raised tile should return ok instead of target_changed', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12]] });

    const tapRes = await runTapGesture(h.page, session, '1');
    expect(tapRes.status).toBe('ok');
    expect(h.getSelectedHandle()).toBe(10);

    const discardRes = await runDiscardGesture(h.page, session, '1', 'tap');
    expect(h.committed).toEqual([{ kind: 'discard', handle: 10 }]);
    expect(h.getRows()).toEqual([[11, 12]]);
    expect(discardRes.status).toBe('ok');
  });

  it('discard on an already-raised tile rejected by engine should not click a second time and re-raise the tile', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12]], rejectDiscard: true });

    await runTapGesture(h.page, session, '1');
    expect(h.getSelectedHandle()).toBe(10);

    const discardRes = await runDiscardGesture(h.page, session, '1', 'tap');
    expect(discardRes.status).toBe('rejected');
    expect(h.getSelectedHandle()).toBeNull();
  });

  it('same-tile swap should be a no-op and must not discard an already-raised tile', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12]] });

    await runTapGesture(h.page, session, '1');
    expect(h.getSelectedHandle()).toBe(10);

    const res = await runSwapGesture(h.page, session, '1', '1');
    expect(res.status).toBe('ok');
    expect(h.committed).toEqual([]);
    expect(h.getRows()).toEqual([[10, 11, 12]]);
  });

  it('swap when target insert gap is missing should reject rather than 0px-drag into a tap/discard', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({
      initialRows: [[10, 11, 12]],
      stripInsertGaps: true,
    });

    await runTapGesture(h.page, session, '1');
    const res = await runSwapGesture(h.page, session, '1', '2');

    expect({ status: res.status, committed: h.committed, rows: h.getRows() }).toEqual({
      status: 'rejected',
      committed: [],
      rows: [[10, 11, 12]],
    });
  });

  it('cross-row swap starting from a single-tile lower row should preserve 2-row layout and swap tiles', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12], [20]] });

    const res = await runSwapGesture(h.page, session, '4', '1');
    expect(res.status).toBe('ok');
    expect(h.getRows()).toEqual([[20, 11, 12], [10]]);
  });

  it('split with invalid non-empty gap index should reject instead of splitting at middle seam', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12, 13]] });

    const resZero = await runSplitGesture(h.page, session, '0');
    expect(resZero.status).toBe('rejected');
    expect(h.getRows()).toEqual([[10, 11, 12, 13]]);
  });

  it('drag-cancel with invalid --to target should reject instead of silently falling back to above-hand', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12]] });

    const res = await runDragCancelGesture(h.page, session, '1', '0:99');
    expect(res.status).toBe('rejected');
  });

  it('drag-interrupt with unknown --by value should reject instead of silently pressing Escape', async () => {
    const session = makeSession();
    const h = createControllerBackedPage({ initialRows: [[10, 11, 12]] });

    const res = await runDragInterruptGesture(h.page, session, '1', 'unknown-trigger');
    expect(res.status).toBe('rejected');
  });

  it('press-over-overlay with missing control testid returns rejected instead of throwing TimeoutError in real Playwright', async () => {
    browser ??= await chromium.launch({ headless: true });
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await context.newPage();
    page.setDefaultTimeout(300);
    const session = makeSession();

    try {
      await page.setContent('<div id="root"></div>');
      await page.evaluate(() => {
        (window as unknown as { __MAHJONG_QA__?: unknown }).__MAHJONG_QA__ = {
          inspect: () => ({
            screen: 'table',
            phase: 'discard',
            game_id: 'g1',
            preset_id: 'sichuan-xuezhan',
            branch: 0,
            offline: false,
            modal_kind: null,
            locale: 'zh-Hans',
            last_notice: null,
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
                    bbox: { x: 100, y: 766, width: 62, height: 94 },
                    viewport_bbox: { x: 100, y: 766, width: 62, height: 94 },
                  },
                ],
              ],
              drawn_tile: null,
              gap_targets: [],
              visible_texts: [],
            },
            timers: { discard_remaining_ms: 55000, response_remaining_ms: null, paused: false },
            gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
            seat_view: null,
            god_view: null,
          }),
        };
      });

      const res = await runPressOverOverlay(page, session, 'nonexistent-overlay-btn', '1');
      expect(res.status).toBe('rejected');
    } finally {
      await context.close();
    }
  });

  it('drag-interrupt releases mouse button even when interrupting control is missing in real Playwright', async () => {
    browser ??= await chromium.launch({ headless: true });
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await context.newPage();
    page.setDefaultTimeout(300);
    const session = makeSession();

    try {
      await page.setContent('<div id="stage" style="width:1440px;height:900px;"></div>');
      await page.evaluate(() => {
        const win = window as unknown as {
          __lastMoveButtons?: number;
          __MAHJONG_QA__?: unknown;
        };
        win.__lastMoveButtons = -1;
        window.addEventListener('pointermove', (e) => {
          win.__lastMoveButtons = e.buttons;
        });
        win.__MAHJONG_QA__ = {
          inspect: () => ({
            screen: 'table',
            phase: 'discard',
            game_id: 'g1',
            preset_id: 'sichuan-xuezhan',
            branch: 0,
            offline: false,
            modal_kind: null,
            locale: 'zh-Hans',
            last_notice: null,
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
                    bbox: { x: 100, y: 766, width: 62, height: 94 },
                    viewport_bbox: { x: 100, y: 766, width: 62, height: 94 },
                  },
                ],
              ],
              drawn_tile: null,
              gap_targets: [],
              visible_texts: [],
            },
            timers: { discard_remaining_ms: 55000, response_remaining_ms: null, paused: false },
            gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
            seat_view: null,
            god_view: null,
          }),
        };
      });

      const res = await runDragInterruptGesture(page, session, '1', 'settings');
      expect(res.status).toBe('rejected');
      await page.mouse.move(400, 400);
      const buttonsAfter = await page.evaluate(
        () => (window as unknown as { __lastMoveButtons: number }).__lastMoveButtons,
      );
      expect(buttonsAfter).toBe(0);
    } finally {
      await context.close();
    }
  });
});
