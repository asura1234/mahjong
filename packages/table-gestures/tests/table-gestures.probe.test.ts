import type { HitLayoutSnapshot, HitTileTarget } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { createTableGestureController, type GestureCommand } from '../src/index.js';

function makeTile(handle: number, row: 0 | 1, slot: number, x: number, y: number, isDrawn = false): HitTileTarget {
  const bbox = { x, y, width: 62, height: 94 };
  return {
    index: slot + 1,
    handle,
    tile_kind: { Suited: { suit: 'Wan', rank: (slot % 9) + 1 } },
    row,
    slot,
    is_drawn: isDrawn,
    selected: false,
    raised: false,
    bbox,
    viewport_bbox: bbox,
  };
}

function makeOneRowLayout(): HitLayoutSnapshot {
  const t0 = makeTile(1, 0, 0, 400, 766);
  const t1 = makeTile(2, 0, 1, 464, 766);
  const t2 = makeTile(3, 0, 2, 550, 766, true);
  return {
    canvas_frame_seq: 1,
    canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
    dpr: 1,
    hand_rows: [[t0, t1, t2]],
    drawn_tile: t2,
    gap_targets: [
      { row: 0, gap: 0, kind: 'insert', bbox: { x: 390, y: 758, width: 20, height: 110 }, viewport_bbox: { x: 390, y: 758, width: 20, height: 110 } },
      { row: 0, gap: 2, kind: 'insert', bbox: { x: 520, y: 758, width: 20, height: 110 }, viewport_bbox: { x: 520, y: 758, width: 20, height: 110 } },
      { row: 1, gap: 0, kind: 'promote_upper', bbox: { x: 240, y: 656, width: 960, height: 94 }, viewport_bbox: { x: 240, y: 656, width: 960, height: 94 } },
      { row: 0, gap: 1, kind: 'split', after_handle: 1, bbox: { x: 458, y: 754, width: 10, height: 16 }, viewport_bbox: { x: 458, y: 754, width: 10, height: 16 } },
    ],
    meld_targets: [],
    visible_texts: [],
  };
}

describe('table-gestures edge-case state transitions', () => {
  it('commits rearrange instead of exchange_toggle when dragging a tile to a gap in exchange mode', () => {
    const commits: GestureCommand[] = [];
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: (cmd) => commits.push(cmd),
    });
    ctrl.setLayout(makeOneRowLayout());
    ctrl.setMode('exchange');

    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 10 });
    ctrl.pointerMove({ pointerId: 1, clientX: 530, clientY: 800, buttons: 1, timeMs: 40 });
    expect(ctrl.getPreview().dragging_handle).toBe(1);
    expect(ctrl.getPreview().hover_gap?.kind).toBe('insert');

    ctrl.pointerUp({ pointerId: 1, clientX: 530, clientY: 800, buttons: 0, timeMs: 60 });
    expect(commits).toEqual([
      {
        kind: 'rearrange',
        operation: { kind: 'edit', edit: { Move: { tile: 1, row: 0, gap: 1 } } },
      },
    ]);
  });

  it('cancels stale drag after missed pointerUp on zero-button move or same-pointerId empty-space press', () => {
    const commits: GestureCommand[] = [];
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: (cmd) => commits.push(cmd),
    });
    ctrl.setLayout(makeOneRowLayout());

    // Press tile 1, then release outside the uncaptured canvas (no pointerUp delivered).
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 10 });
    // Cursor re-enters table with no button held down.
    ctrl.pointerMove({ pointerId: 1, clientX: 420, clientY: 500, buttons: 0, timeMs: 80 });
    const ownersAfterHover = ctrl.getDiagnostics().active_pointer_owners;
    const draggingAfterHover = ctrl.getPreview().dragging_handle;

    // Clicking empty table space with the same mouse pointerId must not discard tile 1.
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 500, buttons: 1, timeMs: 120 });
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 500, buttons: 0, timeMs: 150 });

    expect({ ownersAfterHover, draggingAfterHover, commits }).toEqual({
      ownersAfterHover: [],
      draggingAfterHover: null,
      commits: [],
    });
  });

  it('ignores non-primary mouse button presses on tiles', () => {
    const commits: GestureCommand[] = [];
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: (cmd) => commits.push(cmd),
    });
    ctrl.setLayout(makeOneRowLayout());

    // Secondary (right-click) button = 2.
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 2, timeMs: 10 });
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 800, buttons: 0, timeMs: 30 });
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 2, timeMs: 60 });
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 800, buttons: 0, timeMs: 80 });

    expect({ selectedHandle: ctrl.getPreview().selected_handle, commits }).toEqual({
      selectedHandle: null,
      commits: [],
    });
  });

  it('clears active gesture session when setLayout(null) happens mid-drag', () => {
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: () => undefined,
    });
    ctrl.setLayout(makeOneRowLayout());

    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 10 });
    ctrl.pointerMove({ pointerId: 1, clientX: 420, clientY: 500, buttons: 1, timeMs: 30 });
    expect(ctrl.getDiagnostics().active_pointer_owners).toEqual([1]);

    ctrl.setLayout(null);
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 500, buttons: 0, timeMs: 50 });
    const ownersAfterNullUp = ctrl.getDiagnostics().active_pointer_owners;
    const draggingAfterNullUp = ctrl.getPreview().dragging_handle;

    // Restoring layout allows a new pointer to start a clean gesture without being swallowed.
    ctrl.setLayout(makeOneRowLayout());
    ctrl.pointerDown({ pointerId: 2, clientX: 480, clientY: 800, buttons: 1, timeMs: 100 });
    const ownersAfterNextDown = ctrl.getDiagnostics().active_pointer_owners;

    expect({ ownersAfterNullUp, draggingAfterNullUp, ownersAfterNextDown }).toEqual({
      ownersAfterNullUp: [],
      draggingAfterNullUp: null,
      ownersAfterNextDown: [2],
    });
  });

  it('treats pointerUp past drag threshold without intermediate pointerMove as drag rather than tap-discard', () => {
    const commits: GestureCommand[] = [];
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: (cmd) => commits.push(cmd),
    });
    ctrl.setLayout(makeOneRowLayout());

    // First tap raises tile 1.
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 10 });
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 800, buttons: 0, timeMs: 30 });
    expect(ctrl.getPreview().selected_handle).toBe(1);

    // Press tile 1 and release on empty space 220px away without intermediate pointerMove.
    ctrl.pointerDown({ pointerId: 2, clientX: 420, clientY: 800, buttons: 1, timeMs: 100 });
    ctrl.pointerUp({ pointerId: 2, clientX: 200, clientY: 800, buttons: 0, timeMs: 140 });
    expect(commits).toEqual([]);
  });
});
