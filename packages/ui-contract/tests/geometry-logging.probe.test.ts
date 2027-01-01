import { describe, expect, it } from 'vitest';

import {
  createStructuredLogger,
  formatNdjsonLine,
  hitTestTile,
  sanitizeLogData,
  type HitLayoutSnapshot,
  type HitTileTarget,
  type LogRecord,
} from '../src/index.js';

function makeTileTarget(
  handle: number,
  row: 0 | 1,
  y: number,
  raised: boolean,
): HitTileTarget {
  const bbox = { x: 680, y, width: 62, height: 94 };
  return {
    index: row === 1 ? 1 : 2,
    handle,
    tile_kind: { Suited: { suit: 'Wan', rank: handle } },
    row,
    slot: 0,
    is_drawn: false,
    selected: raised,
    raised,
    bbox,
    viewport_bbox: bbox,
  };
}

describe('ui-contract geometry and logging behavioral invariants', () => {
  it('prefers foreground lower row over occluded upper row at shared boundary', () => {
    const lowerRaised = makeTileTarget(1, 0, 750, true);
    const upper = makeTileTarget(2, 1, 656, false);
    const layout: HitLayoutSnapshot = {
      canvas_frame_seq: 1,
      canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
      dpr: 1,
      hand_rows: [[lowerRaised], [upper]],
      drawn_tile: null,
      gap_targets: [],
      meld_targets: [],
      visible_texts: [],
    };

    expect(hitTestTile(layout, { x: 700, y: 750 })?.handle).toBe(lowerRaised.handle);
  });

  it('redacts concealed_tiles and related privileged keys enforced by leak detection', () => {
    const records: LogRecord[] = [];
    const logger = createStructuredLogger({
      sessionId: 'sess-1',
      platform: 'electron',
      source: 'utility',
      nowIso: () => '2027-01-01T00:00:00.000Z',
      adapter: { emit: (record) => records.push(record) },
    });

    logger.info('engine', 'snapshot', {
      concealed_tiles: ['1w', '2w'],
      concealed_hand: ['3w'],
      wall_tiles: ['4w'],
      rng_seed: 99,
      private_hand: ['5w'],
    });

    expect(records[0]?.data).toEqual({
      concealed_tiles: '[redacted]',
      concealed_hand: '[redacted]',
      wall_tiles: '[redacted]',
      rng_seed: '[redacted]',
      private_hand: '[redacted]',
    });
  });

  it('redacts privileged keys when formatNdjsonLine serializes a raw LogRecord', () => {
    const rawRecord: LogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'sess-1',
      platform: 'electron',
      source: 'renderer',
      level: 'info',
      category: 'ipc',
      msg: 'forwarded record',
      data: {
        wall_order: ['1m'],
        seed: 42,
      },
    };

    const parsed = JSON.parse(formatNdjsonLine(rawRecord)) as LogRecord;
    expect(parsed.data).toEqual({
      wall_order: '[redacted]',
      seed: '[redacted]',
    });
  });

  it('serializes non-JSON values safely when formatNdjsonLine formats a raw LogRecord', () => {
    const rawRecord: LogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 2,
      sessionId: 'sess-1',
      platform: 'electron',
      source: 'renderer',
      level: 'info',
      category: 'ipc',
      msg: 'bigint payload',
      data: {
        count: 7n,
      },
    };

    const parsed = JSON.parse(formatNdjsonLine(rawRecord)) as LogRecord;
    expect(parsed.data).toEqual({ count: '7' });
  });

  it('preserves Error details and Date values instead of emptying them to plain empty objects', () => {
    const sanitized = sanitizeLogData({
      err: new Error('WASM init failed'),
      at: new Date('2027-01-01T00:00:00.000Z'),
    });

    const serialized = JSON.stringify(sanitized);
    expect(serialized).toContain('WASM init failed');
    expect(serialized).toContain('2027-01-01T00:00:00.000Z');
  });
});
