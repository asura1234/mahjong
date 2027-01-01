import { describe, expect, it, vi } from 'vitest';

import {
  clamp,
  createNoopLogger,
  createStructuredLogger,
  distance,
  EXCHANGE_TILE_COUNT,
  formatNdjsonLine,
  hitTestGap,
  hitTestTile,
  LOGICAL_STAGE_HEIGHT,
  LOGICAL_STAGE_WIDTH,
  matchesCallKind,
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
    expect(records[0]).toEqual({
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'sess-1',
      platform: 'web',
      source: 'renderer',
      level: 'debug',
      category: 'cat',
      msg: 'debug msg',
    });
    expect(records[0]?.data).toBeUndefined();
    expect(records[1]).toEqual({
      ts: '2027-01-01T00:00:00.000Z',
      seq: 2,
      sessionId: 'sess-1',
      platform: 'web',
      source: 'renderer',
      level: 'info',
      category: 'cat',
      msg: 'info msg',
      data: {
        game_id: 'g1',
        wall_order: '[redacted]',
        seed: '[redacted]',
        nested: { wall_remaining: '[redacted]', ok: [1, true, null] },
      },
    });
    expect(records[2]).toEqual({
      ts: '2027-01-01T00:00:00.000Z',
      seq: 3,
      sessionId: 'sess-1',
      platform: 'web',
      source: 'renderer',
      level: 'warn',
      category: 'cat',
      msg: 'warn msg',
    });
    expect(records[3]).toEqual({
      ts: '2027-01-01T00:00:00.000Z',
      seq: 4,
      sessionId: 'sess-1',
      platform: 'web',
      source: 'renderer',
      level: 'error',
      category: 'cat',
      msg: 'error msg',
    });

    const firstRecord = records[0];
    expect(firstRecord).toBeDefined();
    if (firstRecord !== undefined) {
      const line = formatNdjsonLine(firstRecord);
      expect(line.endsWith('\n')).toBe(true);
      expect(JSON.parse(line)).toEqual(firstRecord);
    }

    const deep = sanitizeLogData({
      a: { b: { c: { d: { e: { f: { g: 1 } } } } } },
      sym: Symbol('tag'),
      big: 42n,
      fn: () => 'x',
      badDate: new Date('not-a-date'),
      nestedErr: new Error('outer', { cause: new Error('inner') }),
    });
    expect(JSON.stringify(deep)).toContain('[truncated]');
    expect(deep['sym']).toBe('Symbol(tag)');
    expect(deep['big']).toBe('42');
    expect(deep['fn']).toBe('[unserializable]');
    expect(deep['badDate']).toBe('Invalid Date');
    expect(deep['nestedErr']).toEqual({
      name: 'Error',
      message: 'outer',
      cause: { name: 'Error', message: 'inner' },
    });

    const debugSpy = vi.spyOn(console, 'debug').mockImplementation(() => undefined);
    const infoSpy = vi.spyOn(console, 'info').mockImplementation(() => undefined);
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const logSpy = vi.spyOn(console, 'log').mockImplementation(() => undefined);
    try {
      const noop = createNoopLogger();
      const payload = { step: 1 };
      noop.debug('x', 'y', payload);
      noop.info('x', 'y', payload);
      noop.warn('x', 'y', payload);
      noop.error('x', 'y', payload);
      expect(payload).toEqual({ step: 1 });
      expect(debugSpy).not.toHaveBeenCalled();
      expect(infoSpy).not.toHaveBeenCalled();
      expect(warnSpy).not.toHaveBeenCalled();
      expect(errorSpy).not.toHaveBeenCalled();
      expect(logSpy).not.toHaveBeenCalled();
    } finally {
      debugSpy.mockRestore();
      infoSpy.mockRestore();
      warnSpy.mockRestore();
      errorSpy.mockRestore();
      logSpy.mockRestore();
    }
  });

  it('matches call button kinds against wire actions and exports exchange count', () => {
    expect(EXCHANGE_TILE_COUNT).toBe(3);
    expect(matchesCallKind('Pass', 'pass')).toBe(true);
    expect(matchesCallKind('Win', 'pass')).toBe(false);
    expect(matchesCallKind('Win', 'win')).toBe(true);
    expect(matchesCallKind('FlowerWin', 'win')).toBe(true);
    expect(matchesCallKind('OpeningWin', 'win')).toBe(true);
    expect(matchesCallKind({ WinKongCandidate: 'First' }, 'win')).toBe(true);
    expect(matchesCallKind('Draw', 'pong')).toBe(false);
    expect(matchesCallKind({ Chi: [1, 2] }, 'chi')).toBe(true);
    expect(matchesCallKind({ Pong: [1, 2] }, 'chi')).toBe(false);
    expect(matchesCallKind({ Pong: [1, 2] }, 'pong')).toBe(true);
    expect(matchesCallKind({ Kong: { Open: [1, 2, 3] } }, 'kong')).toBe(true);
    expect(matchesCallKind({ Discard: 1 }, 'kong')).toBe(false);
  });
});
