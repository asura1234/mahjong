import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import {
  createNoopLogger,
  type SeatProjectionResponse,
  type TableRenderScene,
  type TileFaceStyle,
  type TileKind,
} from '@mahjong/ui-contract';
import { describe, expect, it, vi } from 'vitest';

import { drawTableFrame } from '../src/draw-table.js';
import { createTableCanvasRenderer, EMPTY_PREVIEW } from '../src/index.js';
import { computeTableHitLayout } from '../src/layout.js';
import { createTileArtCache, drawTileFaceVector, tileKindCacheKey } from '../src/tile-art.js';

interface RecordedCanvas2d {
  readonly ctx: CanvasRenderingContext2D;
  readonly fillText: ReturnType<typeof vi.fn>;
  readonly arc: ReturnType<typeof vi.fn>;
  readonly rect: ReturnType<typeof vi.fn>;
  readonly roundRect: ReturnType<typeof vi.fn>;
  readonly strokeRect: ReturnType<typeof vi.fn>;
  readonly drawImage: ReturnType<typeof vi.fn>;
  readonly clearRect: ReturnType<typeof vi.fn>;
  readonly texts: string[];
}

function createRecordingCanvas2d(): RecordedCanvas2d {
  const texts: string[] = [];
  const fillText = vi.fn((text: string) => {
    texts.push(text);
  });
  const arc = vi.fn();
  const rect = vi.fn();
  const roundRect = vi.fn();
  const strokeRect = vi.fn();
  const drawImage = vi.fn();
  const clearRect = vi.fn();
  const gradient = { addColorStop: vi.fn() };
  const ctx = {
    save: vi.fn(),
    restore: vi.fn(),
    setTransform: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    scale: vi.fn(),
    clearRect,
    fillRect: vi.fn(),
    strokeRect,
    beginPath: vi.fn(),
    closePath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc,
    rect,
    roundRect,
    fill: vi.fn(),
    stroke: vi.fn(),
    fillText,
    drawImage,
    createRadialGradient: vi.fn(() => gradient),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;
  return { ctx, fillText, arc, rect, roundRect, strokeRect, drawImage, clearRect, texts };
}

function makeScene(projection: SeatProjectionResponse, style: TileFaceStyle = 'traditional'): TableRenderScene {
  return {
    projection,
    appearance: {
      felt_color: '#14634b',
      tile_back_color: '#1d806d',
      tile_face_style: style,
    },
    seat_names: ['我', '阿柴', '小满', '团子'],
    timer_label: '3s',
    timer_fraction: 0.5,
    timer_urgent: true,
    exchange_selected: [],
    animation: { kind: 'dice', progress: 0.5, label: '掷骰子' },
    reduce_motion: false,
  };
}

describe('table-renderer Canvas 2D layout, tile art, and hit snapshots', () => {
  it('generates unique cache keys, renders tile art across all face styles, validates invalid ranks, and manages bitmap cache', () => {
    const kinds: TileKind[] = [];
    for (const suit of ['Wan', 'Tong', 'Tiao'] as const) {
      for (let rank = 1; rank <= 9; rank += 1) {
        kinds.push({ Suited: { suit, rank, red: false } });
        if (rank === 5) {
          kinds.push({ Suited: { suit, rank, red: true } });
        }
      }
    }
    kinds.push(
      { Wind: 'East' },
      { Wind: 'South' },
      { Wind: 'West' },
      { Wind: 'North' },
      { Dragon: 'Red' },
      { Dragon: 'Green' },
      { Dragon: 'White' },
      { Flower: 'Spring' },
      { Flower: { Extra: 1 } },
      { Animal: 'Cat' },
      { Joker: 'General' },
      { Joker: 'HonorRestricted' },
      { Joker: { SuitRestricted: 'Wan' } },
      { Joker: { Specific: 2 } },
      { Joker: { Specific: 7 } },
    );

    const keys = kinds.map((kind) => tileKindCacheKey(kind));
    expect(new Set(keys).size).toBe(kinds.length);
    expect(tileKindCacheKey({ Suited: { suit: 'Wan', rank: 5, red: false } })).toBe('w5');
    expect(tileKindCacheKey({ Suited: { suit: 'Wan', rank: 5, red: true } })).toBe('w5r');
    expect(tileKindCacheKey({ Joker: 'HonorRestricted' })).toBe('joker_HonorRestricted');

    for (const style of ['traditional', 'corner', 'numbers'] as const) {
      const rec = createRecordingCanvas2d();
      for (const kind of kinds) {
        drawTileFaceVector(rec.ctx, kind, style);
      }
      expect(rec.fillText.mock.calls.length).toBeGreaterThan(0);
      expect(rec.strokeRect.mock.calls.length).toBeGreaterThan(0);
      if (style === 'corner') {
        expect(rec.roundRect.mock.calls.length).toBeGreaterThanOrEqual(30);
      }
      if (style === 'numbers') {
        expect(rec.arc.mock.calls.length).toBe(3);
      }
    }

    // Invalid suited ranks fail fast with RangeError.
    const errRec = createRecordingCanvas2d();
    expect(() => {
      drawTileFaceVector(errRec.ctx, { Suited: { suit: 'Wan', rank: 10 } }, 'traditional');
    }).toThrow(RangeError);
    expect(() => {
      drawTileFaceVector(errRec.ctx, { Suited: { suit: 'Tong', rank: 10 } }, 'traditional');
    }).toThrow(RangeError);
    expect(() => {
      drawTileFaceVector(errRec.ctx, { Suited: { suit: 'Tiao', rank: 10 } }, 'traditional');
    }).toThrow(RangeError);

    // TileArtCache caches per (kind, style, quantized/clamped DPR) and invalidates on clear().
    const cacheCtx = createRecordingCanvas2d();
    const ctxSpy = vi
      .spyOn(HTMLCanvasElement.prototype, 'getContext')
      .mockReturnValue(cacheCtx.ctx);
    try {
      const cache = createTileArtCache();
      const wan5: TileKind = { Suited: { suit: 'Wan', rank: 5, red: false } };
      const bmp1 = cache.getTileBitmap(wan5, 'traditional', 5);
      const bmp2 = cache.getTileBitmap(wan5, 'traditional', 4);
      expect(bmp1).not.toBeNull();
      expect(bmp1).toBe(bmp2);
      expect(bmp1?.width).toBe(72 * 3);
      expect(bmp1?.height).toBe(96 * 3);

      cache.clear();
      const bmp3 = cache.getTileBitmap(wan5, 'traditional', 1.26);
      expect(bmp3).not.toBeNull();
      expect(bmp3).not.toBe(bmp1);
      expect(bmp3?.width).toBe(Math.round(72 * 1.5));
    } finally {
      ctxSpy.mockRestore();
    }
  });

  it('computes 1-row and 2-row hit layouts, renders melds/discards/compass, and handles fallback and null context', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const oneRow = await bridge.loadFixture({ fixture_id: 'manual-sorting' });
    const oneScene = makeScene(oneRow, 'corner');

    const canvas = document.createElement('canvas');
    const mockRec = createRecordingCanvas2d();
    const ctxSpy = vi
      .spyOn(HTMLCanvasElement.prototype, 'getContext')
      .mockReturnValue(mockRec.ctx);

    const renderer = createTableCanvasRenderer(canvas);
    const hit1 = renderer.render(oneScene, EMPTY_PREVIEW, { x: 0, y: 0, width: 1440, height: 900 }, 2);
    expect(hit1.canvas_frame_seq).toBe(1);
    expect(hit1.hand_rows).toHaveLength(1);
    expect(hit1.drawn_tile?.row).toBe(0);
    expect(hit1.drawn_tile?.is_drawn).toBe(true);
    expect(hit1.gap_targets.some((g) => g.kind === 'promote_upper')).toBe(true);
    expect(hit1.gap_targets.some((g) => g.kind === 'split')).toBe(true);
    expect(hit1.visible_texts).toContain('掷骰子');
    expect(mockRec.drawImage.mock.calls.length).toBeGreaterThan(0);

    // Two-row fixture: visual row 0 is lower row (with drawn tile), visual row 1 is upper row.
    const twoRow = await bridge.loadFixture({ fixture_id: 'two-row-hand' });
    const twoScene = makeScene(twoRow, 'numbers');
    const dragTile = twoRow.seat_view.layout.rows[1]?.[0] ?? 0;
    const hit2 = renderer.render(
      twoScene,
      {
        ...EMPTY_PREVIEW,
        selected_handle: dragTile,
        dragging_handle: dragTile,
        drag_point: { x: 700, y: 500 },
        drag_offset: { x: 30, y: 40 },
        hover_gap: hit1.gap_targets[0] ?? null,
        swipe_discard_armed: true,
      },
      { x: 0, y: 0, width: 1440, height: 900 },
      2,
    );
    expect(hit2.canvas_frame_seq).toBe(2);
    expect(hit2.hand_rows).toHaveLength(2);
    expect(hit2.drawn_tile?.row).toBe(0);
    expect(hit2.gap_targets.some((g) => g.kind === 'merge')).toBe(true);
    expect(renderer.getHitLayout()?.canvas_frame_seq).toBe(2);

    // 3-seat preset renders exactly 3 compass winds without crashing.
    const sanma = await bridge.loadFixture({
      fixture_id: 'multi-ruleset-smoke',
      preset_id: 'sanma-nuki',
    });
    const sanmaRec = createRecordingCanvas2d();
    const sanmaLayout = computeTableHitLayout(
      makeScene(sanma),
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      3,
    );
    drawTableFrame(sanmaRec.ctx, createTileArtCache(), makeScene(sanma), sanmaLayout, EMPTY_PREVIEW, 1);
    const sanmaWinds = sanmaRec.texts.filter((text) => ['东', '南', '西', '北'].includes(text));
    expect(sanmaWinds).toHaveLength(3);

    // Discards across all 4 seats + human & opponent melds + selected tile + rect() fallback (no roundRect).
    const baseTable = twoRow.seat_view.table;
    const richProjection: SeatProjectionResponse = {
      ...twoRow,
      seat_view: {
        ...twoRow.seat_view,
        table: baseTable.map((seatPub, idx) => ({
          ...seatPub,
          discards: [
            {
              tile: { Suited: { suit: 'Wan', rank: (idx % 9) + 1 } },
              claimed: false,
              riichi_declaration: false,
            },
          ],
          melds: [
            {
              id: idx + 1,
              kind: idx === 0 ? 'OpenKong' : 'Pong',
              tiles:
                idx === 0
                  ? [
                      { Suited: { suit: 'Tong', rank: 3 } },
                      { Suited: { suit: 'Tong', rank: 3 } },
                      null,
                      { Suited: { suit: 'Tong', rank: 3 } },
                    ]
                  : [
                      { Suited: { suit: 'Tiao', rank: 2 } },
                      { Suited: { suit: 'Tiao', rank: 2 } },
                      { Suited: { suit: 'Tiao', rank: 2 } },
                    ],
              from: (idx + 1) % 4,
            },
          ],
        })),
      },
    };
    const richScene: TableRenderScene = {
      ...makeScene(richProjection, 'corner'),
      exchange_selected: [twoRow.seat_view.hand[0]?.handle ?? 0],
    };
    const richLayout = computeTableHitLayout(
      richScene,
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      4,
    );
    expect(richLayout.meld_targets).toHaveLength(4);
    expect(richLayout.meld_targets.map((m) => m.seat)).toEqual([0, 1, 2, 3]);
    const fallbackRec = createRecordingCanvas2d();
    (fallbackRec.ctx as unknown as { roundRect?: unknown }).roundRect = undefined;
    ctxSpy.mockReturnValue(null);
    drawTableFrame(fallbackRec.ctx, createTileArtCache(), richScene, richLayout, EMPTY_PREVIEW, 1);
    expect(fallbackRec.rect.mock.calls.length).toBeGreaterThan(0);
    ctxSpy.mockReturnValue(mockRec.ctx);

    // Default render args, null timer/animation, reduce_motion, and drag overlay without offset.
    const quietHit = renderer.render({
      ...oneScene,
      timer_label: null,
      timer_fraction: null,
      timer_urgent: false,
      animation: { kind: 'dice', progress: 0.5, label: '掷骰子' },
      reduce_motion: true,
    });
    expect(quietHit.visible_texts).not.toContain('掷骰子');
    expect(quietHit.visible_texts).toContain(`余牌 ${String(oneRow.seat_view.remaining)}`);

    const dragHit = renderer.render(
      { ...twoScene, timer_urgent: false },
      {
        ...EMPTY_PREVIEW,
        dragging_handle: dragTile,
        drag_point: { x: 600, y: 500 },
        drag_offset: null,
        hover_gap: hit1.gap_targets[0] ?? null,
        swipe_discard_armed: false,
      },
    );
    expect(dragHit.canvas_frame_seq).toBeGreaterThan(quietHit.canvas_frame_seq);

    // Missing tile handle in layout fails fast rather than fabricating a 1-Wan placeholder.
    expect(() =>
      computeTableHitLayout(
        {
          ...oneScene,
          projection: {
            ...oneRow,
            seat_view: {
              ...oneRow.seat_view,
              hand: [],
              layout: { rows: [[999]] },
              drawn: null,
              table: [],
            },
          },
        },
        EMPTY_PREVIEW,
        { x: 0, y: 0, width: 1440, height: 900 },
        1,
        5,
      ),
    ).toThrow(/Tile handle 999/);

    const zeroRowLayout = computeTableHitLayout(
      {
        ...oneScene,
        projection: {
          ...oneRow,
          seat_view: {
            ...oneRow.seat_view,
            hand: [],
            layout: { rows: [] },
            drawn: null,
            table: [],
          },
        },
      },
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      6,
    );
    expect(zeroRowLayout.hand_rows[0]).toEqual([]);
    expect(zeroRowLayout.drawn_tile).toBeNull();
    expect(zeroRowLayout.meld_targets).toEqual([]);

    // Null 2D context gracefully skips canvas draw while still returning valid hit layout.
    ctxSpy.mockReturnValue(null);
    const nullCtxHit = renderer.render(oneScene);
    expect(nullCtxHit.hand_rows[0]?.length).toBe(oneRow.seat_view.hand.length);
    renderer.clear();
    expect(renderer.getHitLayout()).toBeNull();
    ctxSpy.mockReturnValue(mockRec.ctx);

    const clearCallsBefore = mockRec.clearRect.mock.calls.length;
    renderer.clear();
    expect(mockRec.clearRect.mock.calls.length).toBe(clearCallsBefore + 1);
    expect(renderer.getHitLayout()).toBeNull();
    renderer.dispose();
    expect(renderer.getHitLayout()).toBeNull();
    ctxSpy.mockRestore();
    await bridge.dispose();
  });
});
