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

export const HAND_TILE_WIDTH = 62;
export const HAND_TILE_HEIGHT = 94;
export const HAND_TILE_GAP = 2;
export const DRAWN_TILE_GAP = 22;
export const LOWER_ROW_Y = 766;
export const UPPER_ROW_Y = 656;
export const SELECTED_RAISE_PX = 16;

function findTileKind(
  hand: ReadonlyArray<{ readonly handle: number; readonly kind: TileKind }>,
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
      x: cursorX - 10,
      y: yBase - 8,
      width: 20,
      height: HAND_TILE_HEIGHT + 16,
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
    x: cursorX - 10,
    y: yBase - 8,
    width: 24,
    height: HAND_TILE_HEIGHT + 16,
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
    const width = meld.tiles.length * 44 + 12;
    const x = 1380 - (idx + 1) * (width + 14);
    targets.push({
      seat: scene.projection.human_seat,
      meld_id: meld.id,
      label: meld.kind,
      bbox: { x, y: 785, width, height: 68 },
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
  const promoteBbox: Rect = { x: 240, y: UPPER_ROW_Y, width: 960, height: HAND_TILE_HEIGHT };
  const targets: HitGapTarget[] = [
    {
      row: 1,
      gap: 0,
      kind: 'promote_upper',
      bbox: promoteBbox,
      viewport_bbox: tableRectToViewport(promoteBbox, canvasBounds),
    },
  ];
  for (let i = 0; i < tiles.length - 1; i += 1) {
    const tile = tiles[i];
    if (tile === undefined) {
      continue;
    }
    const seamBbox: Rect = {
      x: tile.bbox.x + HAND_TILE_WIDTH - 4,
      y: LOWER_ROW_Y - 12,
      width: 10,
      height: 16,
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

function findDrawnTarget(handRows: ReadonlyArray<readonly HitTileTarget[]>): HitTileTarget | null {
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

  const handRows: Array<readonly HitTileTarget[]> = [];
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
    const mergeBbox: Rect = { x: 520, y: 748, width: 400, height: 18 };
    gapTargets.push({
      row: 0,
      gap: 0,
      kind: 'merge',
      bbox: mergeBbox,
      viewport_bbox: tableRectToViewport(mergeBbox, canvasBounds),
    });
  } else {
    gapTargets.push(...buildOneRowSplitTargets(lowerBuilt.tiles, canvasBounds));
  }

  const drawnTile = findDrawnTarget(handRows);

  const visibleTexts: string[] = [
    scene.projection.preset_name,
    String(scene.projection.seat_view.remaining),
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
