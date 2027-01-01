import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import {
  createNoopLogger,
  type SeatProjectionResponse,
  type TableRenderScene,
  type TileFaceStyle,
  type TileKind,
} from '@mahjong/ui-contract';
import { describe, expect, it, vi } from 'vitest';

import {
  computeTableHitLayout,
  createTableCanvasRenderer,
  createTileArtCache,
  drawTableFrame,
  drawTileFaceVector,
  EMPTY_PREVIEW,
  tileKindCacheKey,
} from '../src/index.js';

function createMockCanvas2dContext(): CanvasRenderingContext2D {
  const noop = vi.fn();
  const gradient = { addColorStop: vi.fn() };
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
    createRadialGradient: vi.fn(() => gradient),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;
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
  it('draws all 27 suited tiles, honors, flowers, animals, jokers, and red fives across all 3 face styles', () => {
    const ctx = createMockCanvas2dContext();
    const kinds: TileKind[] = [];
    for (const suit of ['Wan', 'Tong', 'Tiao'] as const) {
      for (let rank = 1; rank <= 9; rank += 1) {
        kinds.push({ Suited: { suit, rank, red: rank === 5 } });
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
      { Joker: { SuitRestricted: 'Wan' } },
      { Joker: { Specific: 2 } },
    );

    for (const style of ['traditional', 'corner', 'numbers'] as const) {
      for (const kind of kinds) {
        expect(tileKindCacheKey(kind).length).toBeGreaterThan(0);
        drawTileFaceVector(ctx, kind, style);
      }
    }
    // Exercise out-of-range rank fallbacks for suited faces.
    drawTileFaceVector(ctx, { Suited: { suit: 'Wan', rank: 10 } }, 'traditional');
    drawTileFaceVector(ctx, { Suited: { suit: 'Tong', rank: 10 } }, 'traditional');
    drawTileFaceVector(ctx, { Suited: { suit: 'Tiao', rank: 10 } }, 'traditional');

    const cache = createTileArtCache();
    cache.clear();
  });

  it('computes 1-row and 2-row hit layouts with drawn tile in lower row and renders frames', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const oneRow = await bridge.loadFixture({ fixture_id: 'manual-sorting' });
    const oneScene = makeScene(oneRow, 'corner');

    const canvas = document.createElement('canvas');
    const mockCtx = createMockCanvas2dContext();
    const ctxSpy = vi
      .spyOn(HTMLCanvasElement.prototype, 'getContext')
      .mockReturnValue(mockCtx);

    const renderer = createTableCanvasRenderer(canvas);
    const hit1 = renderer.render(oneScene, EMPTY_PREVIEW, { x: 0, y: 0, width: 1440, height: 900 }, 2);
    expect(hit1.canvas_frame_seq).toBe(1);
    expect(hit1.hand_rows).toHaveLength(1);
    expect(hit1.drawn_tile?.row).toBe(0);
    expect(hit1.drawn_tile?.is_drawn).toBe(true);
    expect(hit1.gap_targets.some((g) => g.kind === 'promote_upper')).toBe(true);
    expect(hit1.gap_targets.some((g) => g.kind === 'split')).toBe(true);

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

    // 3-seat preset renders cleanly.
    const sanma = await bridge.loadFixture({
      fixture_id: 'multi-ruleset-smoke',
      preset_id: 'sanma-nuki',
    });
    const sanmaLayout = computeTableHitLayout(
      makeScene(sanma),
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      3,
    );
    drawTableFrame(mockCtx, createTileArtCache(), makeScene(sanma), sanmaLayout, EMPTY_PREVIEW, 1);

    // Draw discards across all 4 seats + open/concealed melds + selected tile + vector fallback (no roundRect).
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
              tsumogiri: false,
              riichi_declaration: false,
            },
          ],
          melds:
            idx === 0
              ? [
                  {
                    id: 1,
                    kind: 'OpenKong',
                    tiles: [
                      { Suited: { suit: 'Tong', rank: 3 } },
                      { Suited: { suit: 'Tong', rank: 3 } },
                      null,
                      { Suited: { suit: 'Tong', rank: 3 } },
                    ],
                    from: 1,
                  },
                ]
              : seatPub.melds,
        })),
      },
    };
    const richScene: TableRenderScene = {
      ...makeScene(richProjection, 'traditional'),
      exchange_selected: [twoRow.seat_view.hand[0]?.handle ?? 0],
    };
    const richLayout = computeTableHitLayout(
      richScene,
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      4,
    );
    const fallbackCtx = createMockCanvas2dContext();
    (fallbackCtx as unknown as { roundRect?: unknown }).roundRect = undefined;
    ctxSpy.mockReturnValue(null);
    drawTableFrame(fallbackCtx, createTileArtCache(), richScene, richLayout, EMPTY_PREVIEW, 1);
    ctxSpy.mockReturnValue(mockCtx);

    // Exercise default render args, null timer/animation, drag_point null, reduce_motion, empty/single-tile layout, and null 2D context.
    renderer.render({
      ...oneScene,
      timer_label: null,
      timer_fraction: null,
      timer_urgent: false,
      animation: null,
      reduce_motion: true,
    });
    renderer.render(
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
    renderer.render(twoScene, {
      ...EMPTY_PREVIEW,
      dragging_handle: dragTile,
      drag_point: null,
    });

    const emptyLayout = computeTableHitLayout(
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
    );
    expect(emptyLayout.drawn_tile).toBeNull();
    expect(emptyLayout.meld_targets).toEqual([]);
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
          },
        },
      },
      EMPTY_PREVIEW,
      { x: 0, y: 0, width: 1440, height: 900 },
      1,
      6,
    );
    expect(zeroRowLayout.hand_rows[0]).toEqual([]);

    ctxSpy.mockReturnValue(null);
    renderer.render(oneScene);
    renderer.clear();
    ctxSpy.mockReturnValue(mockCtx);

    renderer.clear();
    expect(renderer.getHitLayout()).toBeNull();
    renderer.dispose();
    ctxSpy.mockRestore();
    await bridge.dispose();
  });
});
