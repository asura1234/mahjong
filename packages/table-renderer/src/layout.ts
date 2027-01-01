import {
  LOGICAL_STAGE_WIDTH,
  tableRectToViewport,
  type GesturePreviewState,
  type HitGapTarget,
  type HitLayoutSnapshot,
  type HitMeldTarget,
  type HitTileTarget,
  type Rect,
  type TableRenderScene,
  type TileKind,
} from '@mahjong/ui-contract';

import {
  DRAWN_TILE_GAP,
  GAP_HIT_END_WIDTH,
  GAP_HIT_EXTRA_HEIGHT,
  GAP_HIT_LEFT_OFFSET,
  GAP_HIT_WIDTH,
  HAND_TILE_GAP,
  HAND_TILE_HEIGHT,
  HAND_TILE_WIDTH,
  LOWER_ROW_Y,
  MELD_BOX_H,
  MELD_BOX_PAD_W,
  MELD_GAP_X,
  MELD_RIGHT_EDGE_X,
  MELD_ROW_Y,
  MELD_TILE_STEP_X,
  MERGE_BBOX,
  PROMOTE_BBOX,
  SEAM_HEIGHT,
  SEAM_OFFSET_X,
  SEAM_OFFSET_Y,
  SEAM_WIDTH,
  SELECTED_RAISE_PX,
  UPPER_ROW_Y,
} from './constants.js';

export {
  DRAWN_TILE_GAP,
  HAND_TILE_GAP,
  HAND_TILE_HEIGHT,
  HAND_TILE_WIDTH,
  LOWER_ROW_Y,
  SELECTED_RAISE_PX,
  UPPER_ROW_Y,
} from './constants.js';

function findTileKind(
  hand: readonly { readonly handle: number; readonly kind: TileKind }[],
  handle: number,
): TileKind {
  const found = hand.find((t) => t.handle === handle);
  if (found !== undefined) {
    return found.kind;
  }
  return { Suited: { suit: 'Wan', rank: 1 } };
}

function rowWidth(length: number, hasTrailingDrawn: boolean): number {
  if (length <= 0) {
    return 0;
  }
  const base = length * HAND_TILE_WIDTH + (length - 1) * HAND_TILE_GAP;
  return hasTrailingDrawn && length > 1 ? base + DRAWN_TILE_GAP : base;
}

function buildRowTargets(
  handles: readonly number[],
  visualRow: 0 | 1,
  yBase: number,
  drawnHandle: number | null,
  startIndex: number,
  scene: TableRenderScene,
  preview: GesturePreviewState,
  canvasBounds: Rect,
): { readonly tiles: readonly HitTileTarget[]; readonly gaps: readonly HitGapTarget[] } {
  const hasTrailingDrawn =
    visualRow === 0 &&
    drawnHandle !== null &&
    handles.length > 0 &&
    handles[handles.length - 1] === drawnHandle;
  const totalWidth = rowWidth(handles.length, hasTrailingDrawn);
  const startX = (LOGICAL_STAGE_WIDTH - totalWidth) / 2;

  const tiles: HitTileTarget[] = [];
  const gaps: HitGapTarget[] = [];
  let cursorX = startX;

  for (let slot = 0; slot < handles.length; slot += 1) {
    const handle = handles[slot];
    if (handle === undefined) {
      continue;
    }
    const isDrawn = handle === drawnHandle;
    if (isDrawn && slot > 0 && hasTrailingDrawn) {
      cursorX += DRAWN_TILE_GAP;
    }
    const gapBbox: Rect = {
      x: cursorX - GAP_HIT_LEFT_OFFSET,
      y: yBase,
      width: GAP_HIT_WIDTH,
      height: HAND_TILE_HEIGHT + GAP_HIT_EXTRA_HEIGHT,
    };
    gaps.push({
      row: visualRow,
      gap: slot,
      kind: 'insert',
      bbox: gapBbox,
      viewport_bbox: tableRectToViewport(gapBbox, canvasBounds),
    });

    const isSelected =
      preview.selected_handle === handle || scene.exchange_selected.includes(handle);
    const tileBbox: Rect = {
      x: cursorX,
      y: isSelected ? yBase - SELECTED_RAISE_PX : yBase,
      width: HAND_TILE_WIDTH,
      height: HAND_TILE_HEIGHT,
    };
    tiles.push({
      index: startIndex + slot,
      handle,
      tile_kind: findTileKind(scene.projection.seat_view.hand, handle),
      row: visualRow,
      slot,
      is_drawn: isDrawn,
      selected: isSelected,
      raised: isSelected,
      bbox: tileBbox,
      viewport_bbox: tableRectToViewport(tileBbox, canvasBounds),
    });

    cursorX += HAND_TILE_WIDTH + HAND_TILE_GAP;
  }

  const endGapBbox: Rect = {
    x: cursorX - GAP_HIT_LEFT_OFFSET,
    y: yBase,
    width: GAP_HIT_END_WIDTH,
    height: HAND_TILE_HEIGHT + GAP_HIT_EXTRA_HEIGHT,
  };
  gaps.push({
    row: visualRow,
    gap: handles.length,
    kind: 'insert',
    bbox: endGapBbox,
    viewport_bbox: tableRectToViewport(endGapBbox, canvasBounds),
  });

  return { tiles, gaps };
}

function buildMeldTargets(scene: TableRenderScene): readonly HitMeldTarget[] {
  const targets: HitMeldTarget[] = [];
  const humanTable = scene.projection.seat_view.table[scene.projection.human_seat];
  if (humanTable === undefined) {
    return targets;
  }
  humanTable.melds.forEach((meld, idx) => {
    const width = meld.tiles.length * MELD_TILE_STEP_X + MELD_BOX_PAD_W;
    const x = MELD_RIGHT_EDGE_X - (idx + 1) * (width + MELD_GAP_X);
    targets.push({
      seat: scene.projection.human_seat,
      meld_id: meld.id,
      label: meld.kind,
      bbox: { x, y: MELD_ROW_Y, width, height: MELD_BOX_H },
    });
  });
  return targets;
}

function buildOneRowSplitTargets(
  tiles: readonly HitTileTarget[],
  canvasBounds: Rect,
): HitGapTarget[] {
  if (tiles.length < 2) {
    return [];
  }
  const targets: HitGapTarget[] = [
    {
      row: 1,
      gap: 0,
      kind: 'promote_upper',
      bbox: PROMOTE_BBOX,
      viewport_bbox: tableRectToViewport(PROMOTE_BBOX, canvasBounds),
    },
  ];
  for (let i = 0; i < tiles.length - 1; i += 1) {
    const tile = tiles[i];
    if (tile === undefined) {
      continue;
    }
    const seamBbox: Rect = {
      x: tile.bbox.x + HAND_TILE_WIDTH - SEAM_OFFSET_X,
      y: LOWER_ROW_Y - SEAM_OFFSET_Y,
      width: SEAM_WIDTH,
      height: SEAM_HEIGHT,
    };
    targets.push({
      row: 0,
      gap: i + 1,
      kind: 'split',
      after_handle: tile.handle,
      bbox: seamBbox,
      viewport_bbox: tableRectToViewport(seamBbox, canvasBounds),
    });
  }
  return targets;
}

function findDrawnTarget(handRows: readonly (readonly HitTileTarget[])[]): HitTileTarget | null {
  for (const row of handRows) {
    for (const tile of row) {
      if (tile.is_drawn) {
        return tile;
      }
    }
  }
  return null;
}

export function computeTableHitLayout(
  scene: TableRenderScene,
  preview: GesturePreviewState,
  canvasBounds: Rect,
  dpr: number,
  frameSeq: number,
): HitLayoutSnapshot {
  const engineRows = scene.projection.seat_view.layout.rows;
  const drawnHandle = scene.projection.seat_view.drawn;
  const isTwoRow = engineRows.length >= 2;
  const lowerHandles = isTwoRow ? (engineRows[1] ?? []) : (engineRows[0] ?? []);
  const upperHandles = isTwoRow ? (engineRows[0] ?? []) : [];

  const handRows: (readonly HitTileTarget[])[] = [];
  const gapTargets: HitGapTarget[] = [];

  const lowerBuilt = buildRowTargets(
    lowerHandles,
    0,
    LOWER_ROW_Y,
    drawnHandle,
    isTwoRow ? upperHandles.length + 1 : 1,
    scene,
    preview,
    canvasBounds,
  );
  handRows.push(lowerBuilt.tiles);
  gapTargets.push(...lowerBuilt.gaps);

  if (isTwoRow) {
    const upperBuilt = buildRowTargets(
      upperHandles,
      1,
      UPPER_ROW_Y,
      drawnHandle,
      1,
      scene,
      preview,
      canvasBounds,
    );
    handRows.push(upperBuilt.tiles);
    gapTargets.push(...upperBuilt.gaps);
    gapTargets.push({
      row: 0,
      gap: 0,
      kind: 'merge',
      bbox: MERGE_BBOX,
      viewport_bbox: tableRectToViewport(MERGE_BBOX, canvasBounds),
    });
  } else {
    gapTargets.push(...buildOneRowSplitTargets(lowerBuilt.tiles, canvasBounds));
  }

  const drawnTile = findDrawnTarget(handRows);
  const remLabel = scene.remaining_label ?? '余牌';
  const visibleTexts: string[] = [
    `${remLabel} ${String(scene.projection.seat_view.remaining)}`,
  ];
  if (scene.timer_label !== null) {
    visibleTexts.push(scene.timer_label);
  }
  if (scene.animation !== null) {
    visibleTexts.push(scene.animation.label);
  }

  return {
    canvas_frame_seq: frameSeq,
    canvas_bounds: canvasBounds,
    dpr,
    hand_rows: handRows,
    drawn_tile: drawnTile,
    gap_targets: gapTargets,
    meld_targets: buildMeldTargets(scene),
    visible_texts: visibleTexts,
  };
}
