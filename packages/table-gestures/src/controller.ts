import {
  distance,
  hitTestGap,
  hitTestTile,
  pointInRect,
  screenToTablePoint,
  type GestureDiagnosticsSnapshot,
  type GesturePreviewState,
  type HitGapTarget,
  type HitLayoutSnapshot,
  type HitTileTarget,
  type Point,
  type RearrangeOperation,
} from '@mahjong/ui-contract';

import type {
  GestureCallbacks,
  GestureCommand,
  PointerSample,
  TableGestureController,
} from './types.js';

const DRAG_THRESHOLD_PX = 12;
const SWIPE_DISCARD_DELTA_Y = 88;
const SWIPE_DISCARD_MIN_Y = 580;

interface ActiveDragSession {
  readonly pointerId: number;
  readonly startTable: Point;
  readonly startTimeMs: number;
  readonly tile: HitTileTarget | null;
  readonly gap: HitGapTarget | null;
  readonly offset: Point;
  dragging: boolean;
}

const IDLE_PREVIEW: GesturePreviewState = {
  selected_handle: null,
  dragging_handle: null,
  drag_point: null,
  drag_offset: null,
  hover_gap: null,
  swipe_discard_armed: false,
  split_preview_after: null,
  merge_preview_active: false,
};

/**
 * Translate visual row (`0` = lower, `1` = upper) into `HandLayout.rows` index.
 * When 1 row: engine row 0 is visual row 0.
 * When 2 rows: engine row 0 is upper (visual 1), engine row 1 is lower (visual 0).
 */
function visualRowToEngineRow(visualRow: 0 | 1, rowCount: number): number {
  if (rowCount <= 1) {
    return 0;
  }
  return visualRow === 1 ? 0 : 1;
}

function buildMoveOperation(
  tile: HitTileTarget,
  target: HitGapTarget,
  rowCount: number,
): RearrangeOperation | null {
  if (target.kind === 'promote_upper') {
    return { kind: 'move_to_upper_row', tile: tile.handle };
  }
  if (target.kind === 'split' && target.after_handle !== undefined) {
    return { kind: 'edit', edit: { Split: { after: target.after_handle } } };
  }
  if (target.kind === 'merge') {
    return { kind: 'edit', edit: 'Merge' };
  }
  if (target.kind !== 'insert') {
    return null;
  }
  const engineRow = visualRowToEngineRow(target.row, rowCount);
  const adjustedGap =
    target.row === tile.row && target.gap > tile.slot ? target.gap - 1 : target.gap;
  if (target.row === tile.row && adjustedGap === tile.slot) {
    return null;
  }
  return {
    kind: 'edit',
    edit: { Move: { tile: tile.handle, row: engineRow, gap: Math.max(0, adjustedGap) } },
  };
}

function isSwipeDiscard(
  mode: 'play' | 'exchange',
  startY: number,
  tablePoint: Point,
  hoverGap: HitGapTarget | null,
): boolean {
  return (
    mode === 'play' &&
    startY - tablePoint.y >= SWIPE_DISCARD_DELTA_Y &&
    tablePoint.y <= SWIPE_DISCARD_MIN_Y &&
    hoverGap?.kind !== 'promote_upper'
  );
}

function buildGapCommit(gap: HitGapTarget): GestureCommand | null {
  if (gap.kind === 'split' && gap.after_handle !== undefined) {
    return { kind: 'rearrange', operation: { kind: 'edit', edit: { Split: { after: gap.after_handle } } } };
  }
  if (gap.kind === 'merge') {
    return { kind: 'rearrange', operation: { kind: 'edit', edit: 'Merge' } };
  }
  return null;
}

interface ResolveUpOutcome {
  readonly clearSelection: boolean;
  readonly nextSelectedHandle?: number;
  readonly command: GestureCommand | null;
}

function resolveTileRelease(
  session: ActiveDragSession,
  tile: HitTileTarget,
  mode: 'play' | 'exchange',
  selectedHandle: number | null,
  layout: HitLayoutSnapshot,
  tablePoint: Point,
): ResolveUpOutcome {
  const isDragging = session.dragging || distance(session.startTable, tablePoint) >= DRAG_THRESHOLD_PX;
  if (!isDragging) {
    if (mode === 'exchange') {
      return { clearSelection: false, command: { kind: 'exchange_toggle', handle: tile.handle } };
    }
    if (selectedHandle === tile.handle) {
      return { clearSelection: true, command: { kind: 'discard', handle: tile.handle } };
    }
    return { clearSelection: false, nextSelectedHandle: tile.handle, command: null };
  }
  const hoverGap = hitTestGap(layout, tablePoint);
  if (isSwipeDiscard(mode, session.startTable.y, tablePoint, hoverGap)) {
    return { clearSelection: true, command: { kind: 'discard', handle: tile.handle } };
  }
  const op = hoverGap !== null ? buildMoveOperation(tile, hoverGap, layout.hand_rows.length) : null;
  return {
    clearSelection: false,
    command: op !== null ? { kind: 'rearrange', operation: op } : null,
  };
}

function startSessionAtPoint(
  sample: PointerSample,
  layout: HitLayoutSnapshot,
): { readonly session: ActiveDragSession; readonly gapPreview?: GesturePreviewState } | null {
  const tablePoint = screenToTablePoint({ x: sample.clientX, y: sample.clientY }, layout.canvas_bounds);
  const hitTile = hitTestTile(layout, tablePoint);
  if (hitTile !== null) {
    return {
      session: {
        pointerId: sample.pointerId,
        startTable: tablePoint,
        startTimeMs: sample.timeMs,
        tile: hitTile,
        gap: null,
        offset: { x: tablePoint.x - hitTile.bbox.x, y: tablePoint.y - hitTile.bbox.y },
        dragging: false,
      },
    };
  }
  const hitGap =
    layout.gap_targets.find(
      (g) => (g.kind === 'split' || g.kind === 'merge') && pointInRect(tablePoint, g.bbox),
    ) ?? null;
  if (hitGap !== null) {
    return {
      session: {
        pointerId: sample.pointerId,
        startTable: tablePoint,
        startTimeMs: sample.timeMs,
        tile: null,
        gap: hitGap,
        offset: { x: 0, y: 0 },
        dragging: false,
      },
      gapPreview: {
        ...IDLE_PREVIEW,
        split_preview_after: hitGap.kind === 'split' ? (hitGap.after_handle ?? null) : null,
        merge_preview_active: hitGap.kind === 'merge',
      },
    };
  }
  return null;
}

function buildDragPreview(
  mode: 'play' | 'exchange',
  session: ActiveDragSession,
  tileHandle: number,
  selectedHandle: number | null,
  layout: HitLayoutSnapshot,
  tablePoint: Point,
): GesturePreviewState {
  const hoverGap = hitTestGap(layout, tablePoint);
  const swipeArmed = isSwipeDiscard(mode, session.startTable.y, tablePoint, hoverGap);
  return {
    ...IDLE_PREVIEW,
    selected_handle: selectedHandle,
    dragging_handle: tileHandle,
    drag_point: tablePoint,
    drag_offset: session.offset,
    hover_gap: swipeArmed ? null : hoverGap,
    swipe_discard_armed: swipeArmed,
  };
}

function shouldIgnoreMove(
  sample: PointerSample,
  cancelledPointerIds: ReadonlySet<number>,
  activeSession: ActiveDragSession | null,
  layout: HitLayoutSnapshot | null,
): boolean {
  return (
    cancelledPointerIds.has(sample.pointerId) ||
    activeSession?.pointerId !== sample.pointerId ||
    activeSession.tile === null ||
    layout === null
  );
}

export function createTableGestureController(
  callbacks: GestureCallbacks,
): TableGestureController {
  let layout: HitLayoutSnapshot | null = null;
  let mode: 'play' | 'exchange' = 'play';
  let overlayBlocked = false;
  let selectedHandle: number | null = null;
  let activeSession: ActiveDragSession | null = null;
  const cancelledPointerIds = new Set<number>();
  let committedCount = 0;
  let cancelledCount = 0;
  let preview = IDLE_PREVIEW;

  const getDiagnostics = (): GestureDiagnosticsSnapshot => ({
    committed_commands_count: committedCount,
    cancelled_gestures_count: cancelledCount,
    active_pointer_owners: activeSession !== null ? [activeSession.pointerId] : [],
  });
  const setPreview = (next: GesturePreviewState): void => {
    preview = next;
    callbacks.onPreviewChange(next);
  };
  const resetActive = (clearSelection: boolean): void => {
    activeSession = null;
    if (clearSelection) {
      selectedHandle = null;
    }
    setPreview({ ...IDLE_PREVIEW, selected_handle: selectedHandle });
    callbacks.onDiagnosticsChange?.(getDiagnostics());
  };
  const cancelActive = (clearSelection: boolean): void => {
    if (activeSession !== null) {
      cancelledPointerIds.add(activeSession.pointerId);
      cancelledCount += 1;
    }
    resetActive(clearSelection);
  };
  const commit = (command: GestureCommand): void => {
    committedCount += 1;
    callbacks.onCommit(command);
    callbacks.onDiagnosticsChange?.(getDiagnostics());
  };

  return {
    setLayout: (nextLayout) => {
      layout = nextLayout;
      if (nextLayout === null && activeSession !== null) {
        cancelActive(false);
      }
    },
    setMode: (nextMode) => {
      if (mode !== nextMode) {
        mode = nextMode;
        cancelActive(true);
      }
    },
    setOverlayBlocked: (blocked) => {
      overlayBlocked = blocked;
      if (blocked && activeSession !== null) {
        cancelActive(false);
      }
    },
    pointerDown: (sample) => {
      if ((sample.buttons & 1) === 0) {
        return;
      }
      cancelledPointerIds.delete(sample.pointerId);
      if (overlayBlocked || layout === null) {
        return;
      }
      if (activeSession !== null) {
        const differentPointer = activeSession.pointerId !== sample.pointerId;
        cancelActive(false);
        if (differentPointer) {
          return;
        }
        cancelledPointerIds.delete(sample.pointerId);
      }
      const started = startSessionAtPoint(sample, layout);
      if (started === null) {
        return;
      }
      activeSession = started.session;
      if (started.gapPreview !== undefined) {
        setPreview({ ...started.gapPreview, selected_handle: selectedHandle });
      }
      callbacks.onDiagnosticsChange?.(getDiagnostics());
    },
    pointerMove: (sample) => {
      if (shouldIgnoreMove(sample, cancelledPointerIds, activeSession, layout) || activeSession?.tile === null || activeSession === null || layout === null) {
        return;
      }
      if ((sample.buttons & 1) === 0) {
        cancelActive(false);
        return;
      }
      const tablePoint = screenToTablePoint({ x: sample.clientX, y: sample.clientY }, layout.canvas_bounds);
      if (!activeSession.dragging && distance(activeSession.startTable, tablePoint) >= DRAG_THRESHOLD_PX) {
        activeSession.dragging = true;
      }
      if (!activeSession.dragging) {
        return;
      }
      setPreview(buildDragPreview(mode, activeSession, activeSession.tile.handle, selectedHandle, layout, tablePoint));
    },
    pointerUp: (sample) => {
      if (cancelledPointerIds.delete(sample.pointerId) || activeSession?.pointerId !== sample.pointerId || layout === null) {
        return;
      }
      const session = activeSession;
      if (session.gap !== null) {
        const gapCmd = buildGapCommit(session.gap);
        resetActive(false);
        if (gapCmd !== null) {
          commit(gapCmd);
        }
        return;
      }
      if (session.tile === null) {
        resetActive(false);
        return;
      }
      const tablePoint = screenToTablePoint({ x: sample.clientX, y: sample.clientY }, layout.canvas_bounds);
      const outcome = resolveTileRelease(session, session.tile, mode, selectedHandle, layout, tablePoint);
      if (outcome.nextSelectedHandle !== undefined) {
        selectedHandle = outcome.nextSelectedHandle;
      }
      resetActive(outcome.clearSelection);
      if (outcome.command !== null) {
        commit(outcome.command);
      }
    },
    pointerCancel: (pointerId) => {
      if (activeSession?.pointerId === pointerId) {
        cancelActive(false);
      }
    },
    cancelAll: () => { cancelActive(true); },
    getPreview: () => preview,
    getDiagnostics,
  };
}
