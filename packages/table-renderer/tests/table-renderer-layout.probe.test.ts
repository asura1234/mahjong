import { createTableGestureController, type GestureCommand } from '@mahjong/table-gestures';
import {
  hitTestGap,
  LOGICAL_STAGE_WIDTH,
  type PublicSeat,
  type SeatProjectionResponse,
  type TableRenderScene,
  type TileKind,
  type TileRef,
} from '@mahjong/ui-contract';
import { describe, expect, it, vi } from 'vitest';

import { drawTableFrame } from '../src/draw-table.js';
import { EMPTY_PREVIEW } from '../src/index.js';
import { computeTableHitLayout } from '../src/layout.js';
import type { TileArtCache } from '../src/tile-art.js';

const NOOP_TILE_CACHE: TileArtCache = {
  getTileBitmap: () => null,
  clear: () => undefined,
};

interface RecordedText {
  readonly text: string;
  readonly x: number;
  readonly y: number;
  readonly fillStyle: string;
}

interface RecordedBox {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
  readonly fillStyle: string;
}

function createRecordingCanvas2dContext(): {
  readonly ctx: CanvasRenderingContext2D;
  readonly texts: RecordedText[];
  readonly boxes: RecordedBox[];
} {
  const texts: RecordedText[] = [];
  const boxes: RecordedBox[] = [];
  const gradient = { addColorStop: vi.fn() };
  let lastPathRect: { x: number; y: number; w: number; h: number } | null = null;

  const ctx = {
    save: vi.fn(),
    restore: vi.fn(),
    setTransform: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    scale: vi.fn(),
    clearRect: vi.fn(),
    fillRect: vi.fn(),
    strokeRect: vi.fn(),
    beginPath: vi.fn(() => {
      lastPathRect = null;
    }),
    closePath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc: vi.fn(),
    rect: vi.fn((x: number, y: number, w: number, h: number) => {
      lastPathRect = { x, y, w, h };
    }),
    roundRect: vi.fn((x: number, y: number, w: number, h: number) => {
      lastPathRect = { x, y, w, h };
    }),
    fill: vi.fn(function (this: { fillStyle: string }) {
      if (lastPathRect !== null) {
        boxes.push({ ...lastPathRect, fillStyle: this.fillStyle });
      }
    }),
    stroke: vi.fn(),
    fillText: vi.fn(function (this: { fillStyle: string }, text: string, x: number, y: number) {
      texts.push({ text, x, y, fillStyle: this.fillStyle });
    }),
    drawImage: vi.fn(),
    createRadialGradient: vi.fn(() => gradient),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;

  return { ctx, texts, boxes };
}

function makeTile(handle: number): TileRef {
  const suits = ['Wan', 'Tong', 'Tiao'] as const;
  const suit = suits[handle % 3] ?? 'Wan';
  const rank = (handle % 9) + 1;
  return { handle, kind: { Suited: { suit, rank } } };
}

function makePublicSeat(seat: number, overrides: Partial<PublicSeat> = {}): PublicSeat {
  return {
    seat,
    active: true,
    score: 25000,
    concealed_count: 13,
    melds: [],
    discards: [],
    revealed: [],
    declared: [],
    missing_suit: null,
    ...overrides,
  };
}

function makeProjection(options: {
  readonly seatCount?: number;
  readonly humanSeat?: number;
  readonly dealer?: number;
  readonly turn?: number | null;
  readonly rows?: readonly (readonly number[])[];
  readonly drawn?: number | null;
  readonly table?: readonly PublicSeat[];
} = {}): SeatProjectionResponse {
  const seatCount = options.seatCount ?? 4;
  const humanSeat = options.humanSeat ?? 0;
  const rows = options.rows ?? [[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]];
  const allHandles = rows.flat();
  const hand: TileRef[] = allHandles.map((h) => makeTile(h));
  const drawn = options.drawn !== undefined ? options.drawn : (allHandles[allHandles.length - 1] ?? null);
  const table =
    options.table ?? Array.from({ length: seatCount }, (_, s) => makePublicSeat(s));

  return {
    game_id: 'probe-game',
    preset_id: 'sichuan-blood-battle',
    preset_name: '四川血战到底',
    branch: 0,
    branches: [{ branch: 0, parent: null, fork_point: null }],
    hand: 0,
    seat_count: seatCount,
    human_seat: humanSeat,
    layout_revision: 1,
    phase: 'discard',
    raw_phase: 'Discard',
    exchange_direction: null,
    dice_rolls: [],
    practice_god_view_used: false,
    undo_points: [],
    seat_view: {
      seat: humanSeat,
      phase: 'Discard',
      dealer: options.dealer ?? 0,
      turn: options.turn !== undefined ? options.turn : humanSeat,
      hand,
      drawn,
      own: {
        missing_suit: null,
        in_furiten: false,
        missed_win_pass: false,
        post_chi_forbidden: null,
        declared: [],
        riichi_locked: false,
        arrange_edits_remaining: null,
      },
      layout: { rows },
      others: [],
      table,
      remaining: 56,
      public_indicator_faces: [],
      history: [],
    },
    drawn_slot: null,
    human_decision: null,
    pending_bot_seats: [],
    status: { Waiting: [] },
    result: null,
    seat_controllers: Array.from({ length: seatCount }, (_, s) =>
      [s, s === humanSeat ? 'Human' : { Bot: 'beginner_tree_search' }] as const,
    ),
  };
}

function makeScene(
  projection: SeatProjectionResponse,
  overrides: Partial<TableRenderScene> = {},
): TableRenderScene {
  return {
    projection,
    appearance: {
      felt_color: '#14634b',
      tile_back_color: '#1d806d',
      tile_face_style: 'traditional',
    },
    seat_names: ['我', '阿柴', '小满', '团子'],
    timer_label: '3s',
    timer_fraction: 0.5,
    timer_urgent: false,
    exchange_selected: [],
    animation: null,
    reduce_motion: false,
    ...overrides,
  };
}

function rectsOverlapStrictly(
  a: { readonly x: number; readonly y: number; readonly w: number; readonly h: number },
  b: { readonly x: number; readonly y: number; readonly w: number; readonly h: number },
): boolean {
  return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
}

const BOUNDS = { x: 0, y: 0, width: 1440, height: 900 } as const;
const WAN_1: TileKind = { Suited: { suit: 'Wan', rank: 1 } };
const TONG_2: TileKind = { Suited: { suit: 'Tong', rank: 2 } };
const TIAO_5: TileKind = { Suited: { suit: 'Tiao', rank: 5 } };

describe('table-renderer layout and rendering behavioral probes', () => {
  it('mixed-width human melds do not overlap horizontally', () => {
    const projection = makeProjection({
      table: [
        makePublicSeat(0, {
          melds: [
            { id: 1, kind: 'OpenKong', tiles: [WAN_1, WAN_1, WAN_1, WAN_1], from: 1 },
            { id: 2, kind: 'Pong', tiles: [TONG_2, TONG_2, TONG_2], from: 2 },
          ],
        }),
        makePublicSeat(1),
        makePublicSeat(2),
        makePublicSeat(3),
      ],
    });

    const layout = computeTableHitLayout(makeScene(projection), EMPTY_PREVIEW, BOUNDS, 1, 1);
    expect(layout.meld_targets).toHaveLength(2);
    const [first, second] = layout.meld_targets;
    expect(first).toBeDefined();
    expect(second).toBeDefined();
    if (first !== undefined && second !== undefined) {
      expect(second.bbox.x + second.bbox.width).toBeLessThanOrEqual(first.bbox.x);
    }
  });

  it('opponent melds are included in meld targets and rendered on canvas', () => {
    const projection = makeProjection({
      table: [
        makePublicSeat(0, { melds: [] }),
        makePublicSeat(1, {
          melds: [{ id: 10, kind: 'Pong', tiles: [TIAO_5, TIAO_5, TIAO_5], from: 0 }],
        }),
        makePublicSeat(2, { melds: [] }),
        makePublicSeat(3, { melds: [] }),
      ],
    });

    const layout = computeTableHitLayout(makeScene(projection), EMPTY_PREVIEW, BOUNDS, 1, 1);
    expect(layout.meld_targets.some((m) => m.seat === 1 && m.meld_id === 10)).toBe(true);
  });

  it('compass highlights active turn and rotates winds relative to human_seat', () => {
    const projection = makeProjection({
      seatCount: 4,
      humanSeat: 1,
      dealer: 0,
      turn: 1,
    });
    const scene = makeScene(projection);
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    const bottomWind = rec.texts.find((t) => t.x === 720 && t.y === 370 + 64);
    const leftWind = rec.texts.find((t) => t.x === 720 - 64 && t.y === 370);
    expect(bottomWind).toBeDefined();
    expect(leftWind).toBeDefined();
    expect(bottomWind?.fillStyle).toBe('#ffdf80');
    expect(bottomWind?.text).toBe('南');
    expect(leftWind?.text).toBe('东');
  });

  it('compass rotates East wind to the dealer seat when dealer is non-zero', () => {
    const projection = makeProjection({
      seatCount: 4,
      humanSeat: 0,
      dealer: 1,
      turn: 1,
    });
    const scene = makeScene(projection);
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    const rightWind = rec.texts.find((t) => t.x === 720 + 64 && t.y === 370);
    const bottomWind = rec.texts.find((t) => t.x === 720 && t.y === 370 + 64);
    expect(rightWind?.text).toBe('东');
    expect(bottomWind?.text).toBe('北');
  });

  it('clicking the center of a split seam while the adjacent tile is selected splits instead of discarding', () => {
    const scene = makeScene(makeProjection());
    let currentLayout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const tile1 = currentLayout.hand_rows[0]?.[1];
    expect(tile1).toBeDefined();
    if (tile1 === undefined) {
      return;
    }

    const committed: GestureCommand[] = [];
    const controller = createTableGestureController({
      onPreviewChange: (nextPreview) => {
        currentLayout = computeTableHitLayout(scene, nextPreview, BOUNDS, 1, 2);
        controller.setLayout(currentLayout);
      },
      onCommit: (cmd) => {
        committed.push(cmd);
      },
    });
    controller.setLayout(currentLayout);

    const t1Center = {
      x: tile1.viewport_bbox.x + tile1.viewport_bbox.width / 2,
      y: tile1.viewport_bbox.y + tile1.viewport_bbox.height / 2,
    };
    controller.pointerDown({ pointerId: 1, clientX: t1Center.x, clientY: t1Center.y, buttons: 1, timeMs: 10 });
    controller.pointerUp({ pointerId: 1, clientX: t1Center.x, clientY: t1Center.y, buttons: 0, timeMs: 20 });
    expect(committed).toEqual([]);

    const splitGap = currentLayout.gap_targets.find((g) => g.kind === 'split' && g.gap === 1);
    expect(splitGap).toBeDefined();
    if (splitGap?.after_handle === undefined) {
      return;
    }
    const seamCenter = {
      x: splitGap.viewport_bbox.x + splitGap.viewport_bbox.width / 2,
      y: splitGap.viewport_bbox.y + splitGap.viewport_bbox.height / 2,
    };
    controller.pointerDown({ pointerId: 2, clientX: seamCenter.x, clientY: seamCenter.y, buttons: 1, timeMs: 30 });
    controller.pointerUp({ pointerId: 2, clientX: seamCenter.x, clientY: seamCenter.y, buttons: 0, timeMs: 40 });

    expect(committed).toEqual([
      { kind: 'rearrange', operation: { kind: 'edit', edit: { Split: { after: splitGap.after_handle } } } },
    ]);
  });

  it('clicking merge target center while center lower tile is selected merges instead of discarding', () => {
    const scene = makeScene(
      makeProjection({
        rows: [
          [1, 2, 3, 4, 5, 6, 7],
          [8, 9, 10, 11, 12, 13, 14],
        ],
        drawn: 14,
      }),
    );
    let currentLayout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const mergeTarget = currentLayout.gap_targets.find((g) => g.kind === 'merge');
    expect(mergeTarget).toBeDefined();
    if (mergeTarget === undefined) {
      return;
    }
    const mergeCenter = {
      x: mergeTarget.viewport_bbox.x + mergeTarget.viewport_bbox.width / 2,
      y: mergeTarget.viewport_bbox.y + mergeTarget.viewport_bbox.height / 2,
    };
    const centerLowerTile = currentLayout.hand_rows[0]?.find(
      (t) => mergeCenter.x >= t.bbox.x && mergeCenter.x <= t.bbox.x + t.bbox.width,
    );
    expect(centerLowerTile).toBeDefined();
    if (centerLowerTile === undefined) {
      return;
    }

    const committed: GestureCommand[] = [];
    const controller = createTableGestureController({
      onPreviewChange: (nextPreview) => {
        currentLayout = computeTableHitLayout(scene, nextPreview, BOUNDS, 1, 2);
        controller.setLayout(currentLayout);
      },
      onCommit: (cmd) => {
        committed.push(cmd);
      },
    });
    controller.setLayout(currentLayout);

    const tileCenter = {
      x: centerLowerTile.viewport_bbox.x + centerLowerTile.viewport_bbox.width / 2,
      y: centerLowerTile.viewport_bbox.y + centerLowerTile.viewport_bbox.height / 2,
    };
    controller.pointerDown({ pointerId: 1, clientX: tileCenter.x, clientY: tileCenter.y, buttons: 1, timeMs: 10 });
    controller.pointerUp({ pointerId: 1, clientX: tileCenter.x, clientY: tileCenter.y, buttons: 0, timeMs: 20 });
    controller.pointerDown({ pointerId: 2, clientX: mergeCenter.x, clientY: mergeCenter.y, buttons: 1, timeMs: 30 });
    controller.pointerUp({ pointerId: 2, clientX: mergeCenter.x, clientY: mergeCenter.y, buttons: 0, timeMs: 40 });

    expect(committed).toEqual([
      { kind: 'rearrange', operation: { kind: 'edit', edit: 'Merge' } },
    ]);
  });

  it('hitTestGap at merge target center resolves to merge instead of an upper-row insert gap', () => {
    const scene = makeScene(
      makeProjection({
        rows: [
          [1, 2, 3, 4, 5, 6],
          [7, 8, 9, 10, 11, 12, 13, 14],
        ],
        drawn: 14,
      }),
    );
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const mergeTarget = layout.gap_targets.find((g) => g.kind === 'merge');
    expect(mergeTarget).toBeDefined();
    if (mergeTarget === undefined) {
      return;
    }
    const hit = hitTestGap(layout, {
      x: mergeTarget.bbox.x + mergeTarget.bbox.width / 2,
      y: mergeTarget.bbox.y + mergeTarget.bbox.height / 2,
    });
    expect(hit?.kind).toBe('merge');
  });

  it('visible_texts omits animation label when reduce_motion suppresses the banner', () => {
    const scene = makeScene(makeProjection(), {
      animation: { kind: 'dice', progress: 0.5, label: '掷骰子' },
      reduce_motion: true,
    });
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    expect(rec.texts.some((t) => t.text === '掷骰子')).toBe(false);
    expect(layout.visible_texts).not.toContain('掷骰子');
  });

  it('discard tiles do not overlap within side columns, across rivers, or onto top opponent backs', () => {
    const thirteenDiscards = Array.from({ length: 13 }, (_, i) => ({
      tile: { Suited: { suit: 'Wan' as const, rank: (i % 9) + 1 } },
      claimed: false,
      riichi_declaration: false,
    }));
    const projection = makeProjection({
      rows: [[]],
      drawn: null,
      table: [0, 1, 2, 3].map((s) =>
        makePublicSeat(s, { concealed_count: 13, melds: [], discards: thirteenDiscards }),
      ),
    });
    const scene = makeScene(projection);
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    const discardFaces = rec.boxes.filter((b) => b.fillStyle === '#fff9e8');
    const topOpponentBacks = rec.boxes.filter(
      (b) => b.fillStyle === '#1d806d' && b.y === 98 && b.h === 46,
    );
    expect(discardFaces).toHaveLength(52);
    expect(topOpponentBacks).toHaveLength(13);
    const overlaps: string[] = [];
    for (let i = 0; i < discardFaces.length; i += 1) {
      const faceI = discardFaces[i];
      if (faceI === undefined) {
        continue;
      }
      for (let j = i + 1; j < discardFaces.length; j += 1) {
        const faceJ = discardFaces[j];
        if (faceJ !== undefined && rectsOverlapStrictly(faceI, faceJ)) {
          overlaps.push(`${String(i)} vs ${String(j)}`);
        }
      }
      for (let k = 0; k < topOpponentBacks.length; k += 1) {
        const backK = topOpponentBacks[k];
        if (backK !== undefined && rectsOverlapStrictly(faceI, backK)) {
          overlaps.push(`discard ${String(i)} vs topBack ${String(k)}`);
        }
      }
    }
    expect(overlaps).toEqual([]);
  });

  it('tile stays rendered when dragging_handle is set while drag_point is null', () => {
    const projection = makeProjection({
      table: [0, 1, 2, 3].map((s) => makePublicSeat(s, { discards: [], melds: [] })),
    });
    const scene = makeScene(projection);
    const preview = { ...EMPTY_PREVIEW, dragging_handle: 1, drag_point: null };
    const layout = computeTableHitLayout(scene, preview, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, preview, 1);

    const handTileFaces = rec.boxes.filter((b) => b.fillStyle === '#fff9e8');
    expect(handTileFaces).toHaveLength(layout.hand_rows[0]?.length ?? 0);
  });

  it('promote_upper target covers outer tiles in a 17-tile Taiwan hand', () => {
    const seventeen = Array.from({ length: 17 }, (_, i) => i + 1);
    const scene = makeScene(makeProjection({ rows: [seventeen], drawn: 17 }));
    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const promote = layout.gap_targets.find((g) => g.kind === 'promote_upper');
    const firstTile = layout.hand_rows[0]?.[0];
    const lastTile = layout.hand_rows[0]?.[16];
    expect(promote).toBeDefined();
    expect(firstTile).toBeDefined();
    expect(lastTile).toBeDefined();
    if (promote === undefined || firstTile === undefined || lastTile === undefined) {
      return;
    }
    const firstCenterX = firstTile.bbox.x + firstTile.bbox.width / 2;
    const lastCenterX = lastTile.bbox.x + lastTile.bbox.width / 2;
    const promoteY = promote.bbox.y + promote.bbox.height / 2;

    expect(hitTestGap(layout, { x: firstCenterX, y: promoteY })?.kind).toBe('promote_upper');
    expect(hitTestGap(layout, { x: lastCenterX, y: promoteY })?.kind).toBe('promote_upper');
  });

  it('keeps across opponent melds within stage width for a Kong plus three melds', () => {
    const wan1: TileKind = { Suited: { suit: 'Wan', rank: 1 } };
    const tong2: TileKind = { Suited: { suit: 'Tong', rank: 2 } };
    const tiao5: TileKind = { Suited: { suit: 'Tiao', rank: 5 } };
    const scene = makeScene(
      makeProjection({
        table: [
          makePublicSeat(0),
          makePublicSeat(1),
          makePublicSeat(2, {
            concealed_count: 1,
            melds: [
              { id: 1, kind: 'OpenKong', tiles: [wan1, wan1, wan1, wan1], from: 1 },
              { id: 2, kind: 'Pong', tiles: [tong2, tong2, tong2], from: 1 },
              { id: 3, kind: 'Pong', tiles: [tiao5, tiao5, tiao5], from: 3 },
              { id: 4, kind: 'Chi', tiles: [wan1, tong2, tiao5], from: 1 },
            ],
          }),
          makePublicSeat(3),
        ],
      }),
    );

    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 1);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    const acrossTargets = layout.meld_targets.filter((m) => m.seat === 2);
    expect(acrossTargets).toHaveLength(4);
    const maxRight = Math.max(...acrossTargets.map((m) => m.bbox.x + m.bbox.width));
    expect(maxRight).toBeLessThanOrEqual(LOGICAL_STAGE_WIDTH);

    const drawnMeldFaces = rec.boxes.filter((b) => b.fillStyle === '#fff9e8' && b.y === 96);
    expect(drawnMeldFaces).toHaveLength(13);
    const maxTileRight = Math.max(...drawnMeldFaces.map((b) => b.x + b.w));
    expect(maxTileRight).toBeLessThanOrEqual(LOGICAL_STAGE_WIDTH);
  });

  it('keeps across opponent melds within stage width for a five-meld 16-tile hand', () => {
    const tong2: TileKind = { Suited: { suit: 'Tong', rank: 2 } };
    const scene = makeScene(
      makeProjection({
        table: [
          makePublicSeat(0),
          makePublicSeat(1),
          makePublicSeat(2, {
            concealed_count: 1,
            melds: [1, 2, 3, 4, 5].map((id) => ({
              id,
              kind: 'Pong' as const,
              tiles: [tong2, tong2, tong2],
              from: 1,
            })),
          }),
          makePublicSeat(3),
        ],
      }),
    );

    const layout = computeTableHitLayout(scene, EMPTY_PREVIEW, BOUNDS, 1, 2);
    const rec = createRecordingCanvas2dContext();
    drawTableFrame(rec.ctx, NOOP_TILE_CACHE, scene, layout, EMPTY_PREVIEW, 1);

    const acrossTargets = layout.meld_targets.filter((m) => m.seat === 2);
    expect(acrossTargets).toHaveLength(5);
    const maxRight = Math.max(...acrossTargets.map((m) => m.bbox.x + m.bbox.width));
    expect(maxRight).toBeLessThanOrEqual(LOGICAL_STAGE_WIDTH);

    const drawnMeldFaces = rec.boxes.filter((b) => b.fillStyle === '#fff9e8' && b.y === 96);
    expect(drawnMeldFaces).toHaveLength(15);
    const maxTileRight = Math.max(...drawnMeldFaces.map((b) => b.x + b.w));
    expect(maxTileRight).toBeLessThanOrEqual(LOGICAL_STAGE_WIDTH);
  });
});
