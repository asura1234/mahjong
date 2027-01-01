import { describe, expect, it } from 'vitest';

import {
  clamp,
  createNoopLogger,
  createStructuredLogger,
  distance,
  formatNdjsonLine,
  hitTestGap,
  hitTestTile,
  LOGICAL_STAGE_HEIGHT,
  LOGICAL_STAGE_WIDTH,
  pointInRect,
  sanitizeLogData,
  screenToTablePoint,
  tableRectToViewport,
  type HitLayoutSnapshot,
  type LogRecord,
} from '../src/index.js';

describe('ui-contract geometry and logging', () => {
  it('computes deterministic geometry helpers without throwing', () => {
    expect(clamp(-5, 0, 10)).toBe(0);
    expect(clamp(15, 0, 10)).toBe(10);
    expect(clamp(4, 0, 10)).toBe(4);
    expect(distance({ x: 0, y: 0 }, { x: 3, y: 4 })).toBe(5);
    expect(pointInRect({ x: 5, y: 5 }, { x: 0, y: 0, width: 10, height: 10 })).toBe(true);
    expect(pointInRect({ x: 15, y: 5 }, { x: 0, y: 0, width: 10, height: 10 })).toBe(false);

    const bounds = { x: 100, y: 50, width: 720, height: 450 };
    expect(screenToTablePoint({ x: 460, y: 275 }, bounds)).toEqual({
      x: LOGICAL_STAGE_WIDTH / 2,
      y: LOGICAL_STAGE_HEIGHT / 2,
    });
    expect(screenToTablePoint({ x: 10, y: 10 }, { x: 0, y: 0, width: 0, height: 0 })).toEqual({
      x: 0,
      y: 0,
    });
    expect(tableRectToViewport({ x: 0, y: 0, width: 144, height: 90 }, bounds)).toEqual({
      x: 100,
      y: 50,
      width: 72,
      height: 45,
    });
    expect(
      tableRectToViewport({ x: 0, y: 0, width: 10, height: 10 }, { x: 0, y: 0, width: 0, height: 0 }),
    ).toEqual({ x: 0, y: 0, width: 0, height: 0 });
  });

  it('hit-tests tiles and gaps cleanly', () => {
    const tile = {
      index: 1,
      handle: 10,
      tile_kind: { Suited: { suit: 'Wan' as const, rank: 5 } },
      row: 0 as const,
      slot: 0,
      is_drawn: false,
      selected: false,
      raised: false,
      bbox: { x: 100, y: 760, width: 62, height: 94 },
      viewport_bbox: { x: 100, y: 760, width: 62, height: 94 },
    };
    const gap = {
      row: 0 as const,
      gap: 0,
      kind: 'insert' as const,
      bbox: { x: 90, y: 752, width: 20, height: 110 },
      viewport_bbox: { x: 90, y: 752, width: 20, height: 110 },
    };
    const layout: HitLayoutSnapshot = {
      canvas_frame_seq: 1,
      canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
      dpr: 2,
      hand_rows: [[tile]],
      drawn_tile: null,
      gap_targets: [gap],
      meld_targets: [],
      visible_texts: [],
    };
    expect(hitTestTile(layout, { x: 120, y: 800 })?.handle).toBe(10);
    expect(hitTestTile(layout, { x: 10, y: 10 })).toBeNull();
    expect(hitTestGap(layout, { x: 95, y: 800 })?.gap).toBe(0);
    expect(hitTestGap(layout, { x: 5, y: 5 })).toBeNull();
  });

  it('sanitizes privileged fields from structured NDJSON logs', () => {
    const records: LogRecord[] = [];
    const logger = createStructuredLogger({
      sessionId: 'sess-1',
      platform: 'web',
      source: 'renderer',
      nowIso: () => '2027-01-01T00:00:00.000Z',
      adapter: { emit: (r) => records.push(r) },
    });

    logger.debug('cat', 'debug msg');
    logger.info('cat', 'info msg', {
      game_id: 'g1',
      wall_order: ['1m'],
      seed: 42,
      nested: { wall_remaining: ['2p'], ok: [1, true, null] },
    });
    logger.warn('cat', 'warn msg');
    logger.error('cat', 'error msg');

    expect(records).toHaveLength(4);
    expect(records[1]?.data).toEqual({
      game_id: 'g1',
      wall_order: '[redacted]',
      seed: '[redacted]',
      nested: { wall_remaining: '[redacted]', ok: [1, true, null] },
    });
    const firstRecord = records[0];
    expect(firstRecord).toBeDefined();
    if (firstRecord !== undefined) {
      expect(formatNdjsonLine(firstRecord).endsWith('\n')).toBe(true);
    }

    const deep = sanitizeLogData({
      a: { b: { c: { d: { e: { f: { g: 1 } } } } } },
      sym: Symbol('tag'),
      big: 42n,
      fn: () => 'x',
    });
    expect(JSON.stringify(deep)).toContain('[truncated]');
    expect(deep['sym']).toBe('Symbol(tag)');
    expect(deep['big']).toBe('42');
    expect(deep['fn']).toBe('[unserializable]');

    const noop = createNoopLogger();
    noop.debug('x', 'y');
    noop.info('x', 'y');
    noop.warn('x', 'y');
    noop.error('x', 'y');
  });
});
