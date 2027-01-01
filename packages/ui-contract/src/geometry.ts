import type { SeatProjectionResponse } from './wire-requests.js';
import type { TileKind } from './wire.js';

export const LOGICAL_STAGE_WIDTH = 1440;
export const LOGICAL_STAGE_HEIGHT = 900;

export type TileFaceStyle = 'traditional' | 'corner' | 'numbers';

export interface Point {
  readonly x: number;
  readonly y: number;
}

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface HitTileTarget {
  /** 1-based display index across the visible hand (left-to-right, upper row then lower row). */
  readonly index: number;
  readonly handle: number;
  readonly tile_kind: TileKind;
  /** Visual row index: 0 = lower/main row, 1 = upper row. */
  readonly row: 0 | 1;
  readonly slot: number;
  readonly is_drawn: boolean;
  readonly selected: boolean;
  readonly raised: boolean;
  readonly bbox: Rect;
  readonly viewport_bbox: Rect;
}

export interface HitGapTarget {
  /** Visual row index: 0 = lower/main row, 1 = upper row. */
  readonly row: 0 | 1;
  readonly gap: number;
  readonly kind: 'insert' | 'split' | 'merge' | 'promote_upper';
  readonly after_handle?: number;
  readonly bbox: Rect;
  readonly viewport_bbox: Rect;
}

export interface HitMeldTarget {
  readonly seat: number;
  readonly meld_id: number;
  readonly label: string;
  readonly bbox: Rect;
}

export interface HitLayoutSnapshot {
  readonly canvas_frame_seq: number;
  readonly canvas_bounds: Rect;
  readonly dpr: number;
  /** Ordered visual rows: lower row (`row: 0`) and optional upper row (`row: 1`). */
  readonly hand_rows: readonly (readonly HitTileTarget[])[];
  readonly drawn_tile: HitTileTarget | null;
  readonly gap_targets: readonly HitGapTarget[];
  readonly meld_targets: readonly HitMeldTarget[];
  readonly visible_texts: readonly string[];
}

export interface GesturePreviewState {
  readonly selected_handle: number | null;
  readonly dragging_handle: number | null;
  readonly drag_point: Point | null;
  readonly drag_offset: Point | null;
  readonly hover_gap: HitGapTarget | null;
  readonly swipe_discard_armed: boolean;
  readonly split_preview_after: number | null;
  readonly merge_preview_active: boolean;
}

export interface TableAppearance {
  readonly felt_color: string;
  readonly tile_back_color: string;
  readonly tile_face_style: TileFaceStyle;
}

export interface ActiveAnimationState {
  readonly kind: 'dice' | 'draw' | 'win';
  readonly progress: number;
  readonly label: string;
}

export interface TableRenderScene {
  readonly projection: SeatProjectionResponse;
  readonly appearance: TableAppearance;
  readonly seat_names: readonly string[];
  readonly remaining_label?: string;
  readonly wind_labels?: readonly [string, string, string, string];
  readonly timer_label: string | null;
  readonly timer_fraction: number | null;
  readonly timer_urgent: boolean;
  readonly exchange_selected: readonly number[];
  readonly animation: ActiveAnimationState | null;
  readonly reduce_motion: boolean;
}

export function clamp(value: number, min: number, max: number): number {
  if (value < min) {
    return min;
  }
  if (value > max) {
    return max;
  }
  return value;
}

export function pointInRect(point: Point, rect: Rect): boolean {
  return (
    point.x >= rect.x &&
    point.x <= rect.x + rect.width &&
    point.y >= rect.y &&
    point.y <= rect.y + rect.height
  );
}

export function distance(a: Point, b: Point): number {
  const dx = a.x - b.x;
  const dy = a.y - b.y;
  return Math.hypot(dx, dy);
}

export function screenToTablePoint(clientPoint: Point, canvasBounds: Rect): Point {
  if (canvasBounds.width <= 0 || canvasBounds.height <= 0) {
    return { x: 0, y: 0 };
  }
  const scaleX = LOGICAL_STAGE_WIDTH / canvasBounds.width;
  const scaleY = LOGICAL_STAGE_HEIGHT / canvasBounds.height;
  return {
    x: (clientPoint.x - canvasBounds.x) * scaleX,
    y: (clientPoint.y - canvasBounds.y) * scaleY,
  };
}

export function tableRectToViewport(rect: Rect, canvasBounds: Rect): Rect {
  if (canvasBounds.width <= 0 || canvasBounds.height <= 0) {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
  const scaleX = canvasBounds.width / LOGICAL_STAGE_WIDTH;
  const scaleY = canvasBounds.height / LOGICAL_STAGE_HEIGHT;
  return {
    x: canvasBounds.x + rect.x * scaleX,
    y: canvasBounds.y + rect.y * scaleY,
    width: rect.width * scaleX,
    height: rect.height * scaleY,
  };
}

export function hitTestTile(layout: HitLayoutSnapshot, tablePoint: Point): HitTileTarget | null {
  for (let r = layout.hand_rows.length - 1; r >= 0; r -= 1) {
    const row = layout.hand_rows[r];
    if (row === undefined) {
      continue;
    }
    for (let i = row.length - 1; i >= 0; i -= 1) {
      const tile = row[i];
      if (tile !== undefined && pointInRect(tablePoint, tile.bbox)) {
        return tile;
      }
    }
  }
  return null;
}

export function hitTestGap(layout: HitLayoutSnapshot, tablePoint: Point): HitGapTarget | null {
  for (const gap of layout.gap_targets) {
    if (pointInRect(tablePoint, gap.bbox)) {
      return gap;
    }
  }
  return null;
}
