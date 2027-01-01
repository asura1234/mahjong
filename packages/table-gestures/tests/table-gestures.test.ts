import type {
  GestureDiagnosticsSnapshot,
  GesturePreviewState,
  HitLayoutSnapshot,
  HitTileTarget,
} from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import {
  createTableGestureController,
  type GestureCommand,
} from '../src/index.js';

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

function makeTwoRowLayout(): HitLayoutSnapshot {
  const lower0 = makeTile(2, 0, 0, 464, 766);
  const upper0 = makeTile(1, 1, 0, 464, 656);
  return {
    canvas_frame_seq: 2,
    canvas_bounds: { x: 0, y: 0, width: 1440, height: 900 },
    dpr: 1,
    hand_rows: [[lower0], [upper0]],
    drawn_tile: null,
    gap_targets: [
      { row: 0, gap: 0, kind: 'merge', bbox: { x: 520, y: 748, width: 400, height: 18 }, viewport_bbox: { x: 520, y: 748, width: 400, height: 18 } },
      { row: 1, gap: 1, kind: 'insert', bbox: { x: 520, y: 648, width: 20, height: 94 }, viewport_bbox: { x: 520, y: 648, width: 20, height: 94 } },
      { row: 0, gap: 1, kind: 'insert', bbox: { x: 520, y: 766, width: 20, height: 94 }, viewport_bbox: { x: 520, y: 766, width: 20, height: 94 } },
    ],
    meld_targets: [],
    visible_texts: [],
  };
}

describe('table-gestures state machine, preview, and cancellation', () => {
  it('supports tap-raise, tap-discard, swipe-up discard, reorder, promote upper, split, merge, and clean cancel', () => {
    const commits: GestureCommand[] = [];
    const previews: GesturePreviewState[] = [];
    let latestDiag: GestureDiagnosticsSnapshot | null = null;

    const ctrl = createTableGestureController({
      onPreviewChange: (p) => previews.push(p),
      onCommit: (cmd) => commits.push(cmd),
      onDiagnosticsChange: (d) => {
        latestDiag = d;
      },
    });
    ctrl.setLayout(makeOneRowLayout());

    // 1. Tap raises tile 1, second tap discards tile 1.
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 10 });
    ctrl.pointerUp({ pointerId: 1, clientX: 420, clientY: 800, buttons: 0, timeMs: 40 });
    expect(ctrl.getPreview().selected_handle).toBe(1);
    expect(commits).toHaveLength(0);

    ctrl.pointerDown({ pointerId: 2, clientX: 420, clientY: 800, buttons: 1, timeMs: 100 });
    ctrl.pointerUp({ pointerId: 2, clientX: 420, clientY: 800, buttons: 0, timeMs: 140 });
    expect(commits.at(-1)).toEqual({ kind: 'discard', handle: 1 });

    // 2. Swipe-up discard from separate drawn slot (tile 3).
    ctrl.pointerDown({ pointerId: 3, clientX: 575, clientY: 800, buttons: 1, timeMs: 200 });
    ctrl.pointerMove({ pointerId: 3, clientX: 575, clientY: 500, buttons: 1, timeMs: 240 });
    expect(ctrl.getPreview().swipe_discard_armed).toBe(true);
    expect(commits).toHaveLength(1); // preview never commits on pointermove!
    ctrl.pointerUp({ pointerId: 3, clientX: 575, clientY: 500, buttons: 0, timeMs: 260 });
    expect(commits.at(-1)).toEqual({ kind: 'discard', handle: 3 });

    // 3. Drag tile 1 into promote_upper zone -> move_to_upper_row.
    ctrl.pointerDown({ pointerId: 4, clientX: 420, clientY: 800, buttons: 1, timeMs: 300 });
    ctrl.pointerMove({ pointerId: 4, clientX: 420, clientY: 700, buttons: 1, timeMs: 330 });
    ctrl.pointerUp({ pointerId: 4, clientX: 420, clientY: 700, buttons: 0, timeMs: 350 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'move_to_upper_row', tile: 1 },
    });

    // 4. Drag tile 1 to gap 2 within row 0 -> Move.
    ctrl.pointerDown({ pointerId: 5, clientX: 420, clientY: 800, buttons: 1, timeMs: 400 });
    ctrl.pointerMove({ pointerId: 5, clientX: 530, clientY: 800, buttons: 1, timeMs: 430 });
    ctrl.pointerUp({ pointerId: 5, clientX: 530, clientY: 800, buttons: 0, timeMs: 450 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: { Move: { tile: 1, row: 0, gap: 1 } } },
    });

    // 5. Seam split in 1-row mode.
    ctrl.pointerDown({ pointerId: 6, clientX: 462, clientY: 760, buttons: 1, timeMs: 500 });
    ctrl.pointerUp({ pointerId: 6, clientX: 462, clientY: 760, buttons: 0, timeMs: 530 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: { Split: { after: 1 } } },
    });

    // 6. Cancel mid-drag (Esc/blur/overlay): zero new commands + cancelled count increments + late up ignored.
    const committedBeforeCancel = commits.length;
    ctrl.pointerDown({ pointerId: 7, clientX: 420, clientY: 800, buttons: 1, timeMs: 600 });
    ctrl.pointerMove({ pointerId: 7, clientX: 420, clientY: 500, buttons: 1, timeMs: 620 });
    ctrl.cancelAll();
    ctrl.pointerUp({ pointerId: 7, clientX: 420, clientY: 500, buttons: 0, timeMs: 640 });
    expect(commits.length).toBe(committedBeforeCancel);
    expect(ctrl.getDiagnostics().cancelled_gestures_count).toBeGreaterThanOrEqual(1);

    // 7. Overlay-blocked ignores pointer down; multi-pointer cancels active drag.
    ctrl.setOverlayBlocked(true);
    ctrl.pointerDown({ pointerId: 8, clientX: 420, clientY: 800, buttons: 1, timeMs: 700 });
    expect(ctrl.getDiagnostics().active_pointer_owners).toEqual([]);
    ctrl.setOverlayBlocked(false);

    ctrl.pointerDown({ pointerId: 9, clientX: 420, clientY: 800, buttons: 1, timeMs: 710 });
    ctrl.pointerDown({ pointerId: 10, clientX: 480, clientY: 800, buttons: 1, timeMs: 720 });
    expect(ctrl.getDiagnostics().active_pointer_owners).toEqual([]);

    // 8. Two-row merge, cross-row moves (lower->upper engine row 0, upper->lower engine row 1), and exchange mode toggle.
    ctrl.setLayout(makeTwoRowLayout());
    ctrl.pointerDown({ pointerId: 11, clientX: 600, clientY: 755, buttons: 1, timeMs: 800 });
    ctrl.pointerUp({ pointerId: 11, clientX: 600, clientY: 755, buttons: 0, timeMs: 820 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: 'Merge' },
    });

    // Lower tile (handle 2, visual row 0) -> upper insert gap (visual row 1 => engine row 0).
    ctrl.pointerDown({ pointerId: 13, clientX: 480, clientY: 800, buttons: 1, timeMs: 840 });
    ctrl.pointerMove({ pointerId: 13, clientX: 530, clientY: 690, buttons: 1, timeMs: 850 });
    ctrl.pointerUp({ pointerId: 13, clientX: 530, clientY: 690, buttons: 0, timeMs: 860 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: { Move: { tile: 2, row: 0, gap: 1 } } },
    });

    // Upper tile (handle 1, visual row 1) -> lower insert gap (visual row 0 => engine row 1).
    ctrl.pointerDown({ pointerId: 14, clientX: 480, clientY: 690, buttons: 1, timeMs: 870 });
    ctrl.pointerMove({ pointerId: 14, clientX: 530, clientY: 800, buttons: 1, timeMs: 880 });
    ctrl.pointerUp({ pointerId: 14, clientX: 530, clientY: 800, buttons: 0, timeMs: 890 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: { Move: { tile: 1, row: 1, gap: 1 } } },
    });

    ctrl.setMode('exchange');
    ctrl.pointerDown({ pointerId: 12, clientX: 480, clientY: 800, buttons: 1, timeMs: 900 });
    ctrl.pointerUp({ pointerId: 12, clientX: 480, clientY: 800, buttons: 0, timeMs: 920 });
    expect(commits.at(-1)).toEqual({ kind: 'exchange_toggle', handle: 2 });

    expect(previews.length).toBeGreaterThan(0);
    expect(latestDiag).not.toBeNull();
  });

  it('covers no-op drops, empty-space presses, pointerCancel, and drag-onto-split/merge targets', () => {
    const commits: GestureCommand[] = [];
    const ctrl = createTableGestureController({
      onPreviewChange: () => undefined,
      onCommit: (cmd) => commits.push(cmd),
    });

    // Interactions before layout is set are safely ignored.
    ctrl.pointerDown({ pointerId: 1, clientX: 420, clientY: 800, buttons: 1, timeMs: 1 });
    ctrl.pointerMove({ pointerId: 1, clientX: 430, clientY: 800, buttons: 1, timeMs: 2 });
    ctrl.pointerUp({ pointerId: 1, clientX: 430, clientY: 800, buttons: 0, timeMs: 3 });
    ctrl.pointerCancel(1);

    ctrl.setLayout(makeOneRowLayout());

    // Press on empty space does not start a session.
    ctrl.pointerDown({ pointerId: 2, clientX: 50, clientY: 50, buttons: 1, timeMs: 10 });
    ctrl.pointerUp({ pointerId: 2, clientX: 50, clientY: 50, buttons: 0, timeMs: 20 });

    // Small movement below threshold stays non-dragging; pointerCancel cancels active session.
    ctrl.pointerDown({ pointerId: 3, clientX: 420, clientY: 800, buttons: 1, timeMs: 30 });
    ctrl.pointerMove({ pointerId: 3, clientX: 422, clientY: 800, buttons: 1, timeMs: 35 });
    ctrl.pointerCancel(999); // unrelated pointer id ignored
    ctrl.pointerCancel(3);
    expect(ctrl.getDiagnostics().cancelled_gestures_count).toBeGreaterThanOrEqual(1);

    // Drag tile 1 to its own slot (gap 0) -> no-op, zero commit.
    const beforeNoop = commits.length;
    ctrl.pointerDown({ pointerId: 4, clientX: 420, clientY: 800, buttons: 1, timeMs: 50 });
    ctrl.pointerMove({ pointerId: 4, clientX: 400, clientY: 800, buttons: 1, timeMs: 60 });
    ctrl.pointerUp({ pointerId: 4, clientX: 400, clientY: 800, buttons: 0, timeMs: 70 });
    expect(commits.length).toBe(beforeNoop);

    // Drag tile 1 to empty non-gap, non-swipe area -> no-op.
    ctrl.pointerDown({ pointerId: 5, clientX: 420, clientY: 800, buttons: 1, timeMs: 80 });
    ctrl.pointerMove({ pointerId: 5, clientX: 200, clientY: 800, buttons: 1, timeMs: 90 });
    ctrl.pointerUp({ pointerId: 5, clientX: 200, clientY: 800, buttons: 0, timeMs: 100 });
    expect(commits.length).toBe(beforeNoop);

    // Drag tile 1 onto split seam target -> Split edit.
    ctrl.pointerDown({ pointerId: 6, clientX: 420, clientY: 800, buttons: 1, timeMs: 110 });
    ctrl.pointerMove({ pointerId: 6, clientX: 462, clientY: 760, buttons: 1, timeMs: 120 });
    ctrl.pointerUp({ pointerId: 6, clientX: 462, clientY: 760, buttons: 0, timeMs: 130 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: { Split: { after: 1 } } },
    });

    // Drag tile 2 onto merge zone in 2-row layout -> Merge edit.
    ctrl.setLayout(makeTwoRowLayout());
    ctrl.pointerDown({ pointerId: 7, clientX: 480, clientY: 800, buttons: 1, timeMs: 140 });
    ctrl.pointerMove({ pointerId: 7, clientX: 600, clientY: 755, buttons: 1, timeMs: 150 });
    ctrl.pointerUp({ pointerId: 7, clientX: 600, clientY: 755, buttons: 0, timeMs: 160 });
    expect(commits.at(-1)).toEqual({
      kind: 'rearrange',
      operation: { kind: 'edit', edit: 'Merge' },
    });

    // Blocking overlay mid-drag cancels safely; clearing layout makes subsequent pointerUp a no-op.
    ctrl.pointerDown({ pointerId: 8, clientX: 480, clientY: 800, buttons: 1, timeMs: 170 });
    ctrl.setOverlayBlocked(true);
    expect(ctrl.getDiagnostics().active_pointer_owners).toEqual([]);
    ctrl.setOverlayBlocked(false);
    ctrl.setLayout(null);
    ctrl.pointerUp({ pointerId: 8, clientX: 480, clientY: 800, buttons: 0, timeMs: 180 });
  });
});
