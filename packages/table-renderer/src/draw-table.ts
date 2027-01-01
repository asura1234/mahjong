import {
  LOGICAL_STAGE_HEIGHT,
  LOGICAL_STAGE_WIDTH,
  type GesturePreviewState,
  type HitLayoutSnapshot,
  type HitTileTarget,
  type TableRenderScene,
  type TileFaceStyle,
  type TileKind,
} from '@mahjong/ui-contract';

import {
  ANIMATION_BANNER,
  COMPASS,
  DISCARD_GRID,
  DRAG_ALPHA_ARMED,
  DRAG_ALPHA_NORMAL,
  FULL_CIRCLE_RAD,
  HALF_PI,
  HAND_TILE_HEIGHT,
  HAND_TILE_WIDTH,
  MELD_RADIUS,
  MELD_TILE_H,
  MELD_TILE_STEP_X,
  MELD_TILE_W,
  OPP_MELD,
  OPPONENT_BACKS,
  TABLE_BG_GRADIENT,
  TILE_BACK_Y,
  TILE_CANVAS_H,
  TILE_CANVAS_W,
  TILE_FACE_RADIUS,
  TILE_HIGHLIGHT_W,
  TILE_INSET,
  TILE_INSET_DOUBLE,
  TILE_SHADOW_Y,
  TILE_STROKE_W,
} from './constants.js';
import { drawTileFaceVector, type TileArtCache } from './tile-art.js';

const WIND_CHARS = ['东', '南', '西', '北'] as const;

function drawRoundedBox(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
  fill: string,
  stroke?: string,
): void {
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(x, y, w, h, r);
  } else {
    ctx.rect(x, y, w, h);
  }
  ctx.fillStyle = fill;
  ctx.fill();
  if (stroke !== undefined) {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = TILE_STROKE_W;
    ctx.stroke();
  }
}

function drawTileFaceIntoRect(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  kind: TileKind,
  style: TileFaceStyle,
  dpr: number,
  x: number,
  y: number,
  w: number,
  h: number,
  backColor: string,
): void {
  drawRoundedBox(ctx, x, y + TILE_SHADOW_Y, w, h, TILE_FACE_RADIUS, '#062c24');
  drawRoundedBox(ctx, x, y + TILE_BACK_Y, w, h, TILE_FACE_RADIUS, backColor);
  drawRoundedBox(ctx, x, y, w, h, TILE_FACE_RADIUS, '#fff9e8', '#b8a782');

  const bitmap = cache.getTileBitmap(kind, style, dpr);
  if (bitmap !== null) {
    ctx.drawImage(bitmap, x + TILE_INSET, y + TILE_INSET, w - TILE_INSET_DOUBLE, h - TILE_INSET_DOUBLE);
    return;
  }
  ctx.save();
  ctx.translate(x + TILE_INSET, y + TILE_INSET);
  ctx.scale((w - TILE_INSET_DOUBLE) / TILE_CANVAS_W, (h - TILE_INSET_DOUBLE) / TILE_CANVAS_H);
  drawTileFaceVector(ctx, kind, style);
  ctx.restore();
}

function drawCompass(ctx: CanvasRenderingContext2D, scene: TableRenderScene): void {
  const { cx, cy } = COMPASS;
  drawRoundedBox(ctx, cx - COMPASS.boxHalf, cy - COMPASS.boxHalf, COMPASS.boxSize, COMPASS.boxSize, COMPASS.boxRadius, '#0e322c', '#c7ab70');
  ctx.beginPath();
  ctx.arc(cx, cy, COMPASS.ringR, 0, FULL_CIRCLE_RAD);
  ctx.fillStyle = '#09221f';
  ctx.fill();
  ctx.strokeStyle = '#cfb688';
  ctx.lineWidth = COMPASS.ringStroke;
  ctx.stroke();

  if (scene.timer_fraction !== null) {
    ctx.beginPath();
    ctx.arc(cx, cy, COMPASS.arcR, -HALF_PI, -HALF_PI + FULL_CIRCLE_RAD * Math.max(0, Math.min(1, scene.timer_fraction)));
    ctx.strokeStyle = scene.timer_urgent ? '#ff9875' : '#ffdc8d';
    ctx.lineWidth = COMPASS.arcStroke;
    ctx.stroke();
  }

  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = scene.timer_urgent ? '#ff9875' : '#fff1be';
  ctx.font = '700 34px Georgia, serif';
  ctx.fillText(scene.timer_label ?? String(scene.projection.seat_view.remaining), cx, cy + COMPASS.valueOffsetY);
  ctx.fillStyle = '#e4cf99';
  ctx.font = '600 13px "PingFang SC", sans-serif';
  const remLabel = scene.remaining_label ?? '余牌';
  ctx.fillText(`${remLabel} ${String(scene.projection.seat_view.remaining)}`, cx, cy + COMPASS.remOffsetY);

  const winds = scene.wind_labels ?? WIND_CHARS;
  const offsets: readonly (readonly [number, number])[] = [
    [0, COMPASS.windOffset],
    [COMPASS.windOffset, 0],
    [0, -COMPASS.windOffset],
    [-COMPASS.windOffset, 0],
  ];
  const isThreeSeat = scene.projection.seat_count === COMPASS.seatCount3;
  const seatCount = isThreeSeat ? COMPASS.seatCount3 : COMPASS.seatCount4;
  const humanSeat = scene.projection.human_seat;
  const dealer = scene.projection.seat_view.dealer;
  for (let rel = 0; rel < seatCount; rel += 1) {
    const posIdx = isThreeSeat && rel === COMPASS.seatAcrossIdx ? DISCARD_GRID.seatLeftRel : rel;
    const pos = offsets[posIdx];
    if (pos === undefined) {
      continue;
    }
    const absSeat = (humanSeat + rel) % seatCount;
    const windIdx = (absSeat - dealer + seatCount) % seatCount;
    ctx.fillStyle = scene.projection.seat_view.turn === absSeat ? '#ffdf80' : '#d8c89c';
    ctx.font = '700 18px "Songti SC", serif';
    ctx.fillText(winds[windIdx] ?? '', cx + pos[0], cy + pos[1]);
  }
}

function drawOpponentRow(ctx: CanvasRenderingContext2D, count: number, rel: number, seatCount: number, backColor: string): void {
  if (seatCount === COMPASS.seatCount4 && rel === DISCARD_GRID.seatAcrossRel) {
    const startX = OPPONENT_BACKS.centerX - (count * OPPONENT_BACKS.topStep) / 2;
    for (let i = 0; i < count; i += 1) {
      drawRoundedBox(ctx, startX + i * OPPONENT_BACKS.topStep, OPPONENT_BACKS.topY, OPPONENT_BACKS.topW, OPPONENT_BACKS.topH, OPPONENT_BACKS.topRadius, backColor, '#0b382c');
    }
    return;
  }
  const sideX = rel === DISCARD_GRID.seatRightRel ? OPPONENT_BACKS.rightX : OPPONENT_BACKS.leftX;
  const startY = OPPONENT_BACKS.centerY - (count * OPPONENT_BACKS.sideStep) / 2;
  for (let i = 0; i < count; i += 1) {
    drawRoundedBox(ctx, sideX, startY + i * OPPONENT_BACKS.sideStep, OPPONENT_BACKS.sideW, OPPONENT_BACKS.sideH, OPPONENT_BACKS.sideRadius, backColor, '#0b382c');
  }
}

function drawOpponentBacks(ctx: CanvasRenderingContext2D, scene: TableRenderScene): void {
  const { tile_back_color: backColor } = scene.appearance;
  const seatCount = scene.projection.seat_count;
  for (const pub of scene.projection.seat_view.table) {
    if (pub.seat === scene.projection.human_seat) {
      continue;
    }
    const rel = (pub.seat - scene.projection.human_seat + seatCount) % seatCount;
    drawOpponentRow(ctx, Math.min(OPPONENT_BACKS.maxShown, pub.concealed_count), rel, seatCount, backColor);
  }
}

function computeDiscardCoords(rel: number, seatCount: number, idx: number): readonly [number, number] {
  const col = idx % DISCARD_GRID.cols;
  const row = Math.floor(idx / DISCARD_GRID.cols);
  if (rel === DISCARD_GRID.seatRightRel) {
    return [DISCARD_GRID.rightX + row * DISCARD_GRID.rightStepX, DISCARD_GRID.rightY - col * DISCARD_GRID.rightStepY];
  }
  if (seatCount === COMPASS.seatCount4 && rel === DISCARD_GRID.seatAcrossRel) {
    return [DISCARD_GRID.topX - col * DISCARD_GRID.bottomStepX, DISCARD_GRID.topY - row * DISCARD_GRID.bottomStepY];
  }
  if (rel === DISCARD_GRID.seatLeftRel || (seatCount === COMPASS.seatCount3 && rel === DISCARD_GRID.seatAcrossRel)) {
    return [DISCARD_GRID.leftX - row * DISCARD_GRID.rightStepX, DISCARD_GRID.leftY + col * DISCARD_GRID.rightStepY];
  }
  return [DISCARD_GRID.bottomX + col * DISCARD_GRID.bottomStepX, DISCARD_GRID.bottomY + row * DISCARD_GRID.bottomStepY];
}

function drawDiscards(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  scene: TableRenderScene,
  dpr: number,
): void {
  const seatCount = scene.projection.seat_count;
  const style = scene.appearance.tile_face_style;
  const backColor = scene.appearance.tile_back_color;

  for (const pub of scene.projection.seat_view.table) {
    const rel = (pub.seat - scene.projection.human_seat + seatCount) % seatCount;
    const visible = pub.discards.filter((d) => !d.claimed);
    visible.forEach((discard, idx) => {
      const [x, y] = computeDiscardCoords(rel, seatCount, idx);
      drawTileFaceIntoRect(ctx, cache, discard.tile, style, dpr, x, y, DISCARD_GRID.tileW, DISCARD_GRID.tileH, backColor);
    });
  }
}

function drawMelds(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  scene: TableRenderScene,
  layout: HitLayoutSnapshot,
  dpr: number,
): void {
  const style = scene.appearance.tile_face_style;
  const backColor = scene.appearance.tile_back_color;
  const targetsByKey = new Map(
    layout.meld_targets.map((target) => [`${String(target.seat)}:${String(target.meld_id)}`, target]),
  );

  for (const pub of scene.projection.seat_view.table) {
    const isHuman = pub.seat === scene.projection.human_seat;
    const stepX = isHuman ? MELD_TILE_STEP_X : OPP_MELD.stepX;
    const tileW = isHuman ? MELD_TILE_W : OPP_MELD.tileW;
    const tileH = isHuman ? MELD_TILE_H : OPP_MELD.tileH;
    for (const meld of pub.melds) {
      const target = targetsByKey.get(`${String(pub.seat)}:${String(meld.id)}`);
      if (target === undefined) {
        continue;
      }
      meld.tiles.forEach((tile, tIdx) => {
        const tx = target.bbox.x + tIdx * stepX;
        const ty = target.bbox.y;
        if (tile === null) {
          drawRoundedBox(ctx, tx, ty, tileW, tileH, MELD_RADIUS, backColor, '#082c23');
        } else {
          drawTileFaceIntoRect(ctx, cache, tile, style, dpr, tx, ty, tileW, tileH, backColor);
        }
      });
    }
  }
}

function drawDraggedOverlay(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  draggedTile: HitTileTarget,
  preview: GesturePreviewState,
  style: TileFaceStyle,
  backColor: string,
  dpr: number,
): void {
  if (preview.drag_point === null) {
    return;
  }
  const dx = preview.drag_point.x - (preview.drag_offset?.x ?? HAND_TILE_WIDTH / 2);
  const dy = preview.drag_point.y - (preview.drag_offset?.y ?? HAND_TILE_HEIGHT / 2);
  ctx.save();
  ctx.globalAlpha = preview.swipe_discard_armed ? DRAG_ALPHA_ARMED : DRAG_ALPHA_NORMAL;
  drawTileFaceIntoRect(ctx, cache, draggedTile.tile_kind, style, dpr, dx, dy, HAND_TILE_WIDTH, HAND_TILE_HEIGHT, backColor);
  ctx.strokeStyle = preview.swipe_discard_armed ? '#ff9875' : '#ffe6a2';
  ctx.lineWidth = TILE_HIGHLIGHT_W;
  ctx.strokeRect(dx, dy, HAND_TILE_WIDTH, HAND_TILE_HEIGHT);
  ctx.restore();
}

function drawPlayerHand(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  scene: TableRenderScene,
  layout: HitLayoutSnapshot,
  preview: GesturePreviewState,
  dpr: number,
): void {
  const style = scene.appearance.tile_face_style;
  const backColor = scene.appearance.tile_back_color;
  let draggedTile: HitTileTarget | null = null;

  for (let r = layout.hand_rows.length - 1; r >= 0; r -= 1) {
    for (const tile of layout.hand_rows[r] ?? []) {
      if (preview.dragging_handle === tile.handle && preview.drag_point !== null) {
        draggedTile = tile;
        continue;
      }
      drawTileFaceIntoRect(ctx, cache, tile.tile_kind, style, dpr, tile.bbox.x, tile.bbox.y, tile.bbox.width, tile.bbox.height, backColor);
      if (tile.selected) {
        ctx.strokeStyle = '#ffd576';
        ctx.lineWidth = TILE_HIGHLIGHT_W;
        ctx.strokeRect(tile.bbox.x, tile.bbox.y, tile.bbox.width, tile.bbox.height);
      }
    }
  }

  if (preview.hover_gap !== null) {
    ctx.strokeStyle = preview.swipe_discard_armed ? '#ff9875' : '#ffdf80';
    ctx.lineWidth = TILE_HIGHLIGHT_W;
    ctx.strokeRect(preview.hover_gap.bbox.x, preview.hover_gap.bbox.y, preview.hover_gap.bbox.width, preview.hover_gap.bbox.height);
  }

  if (draggedTile !== null) {
    drawDraggedOverlay(ctx, cache, draggedTile, preview, style, backColor, dpr);
  }
}

export function drawTableFrame(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  scene: TableRenderScene,
  layout: HitLayoutSnapshot,
  preview: GesturePreviewState,
  dpr: number,
): void {
  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = scene.appearance.felt_color;
  ctx.fillRect(0, 0, LOGICAL_STAGE_WIDTH, LOGICAL_STAGE_HEIGHT);

  const radial = ctx.createRadialGradient(TABLE_BG_GRADIENT.x0, TABLE_BG_GRADIENT.y0, TABLE_BG_GRADIENT.r0, TABLE_BG_GRADIENT.x1, TABLE_BG_GRADIENT.y1, TABLE_BG_GRADIENT.r1);
  radial.addColorStop(0, 'rgba(255, 245, 200, 0.08)');
  radial.addColorStop(1, 'rgba(0, 22, 16, 0.45)');
  ctx.fillStyle = radial;
  ctx.fillRect(0, 0, LOGICAL_STAGE_WIDTH, LOGICAL_STAGE_HEIGHT);

  drawCompass(ctx, scene);
  drawOpponentBacks(ctx, scene);
  drawDiscards(ctx, cache, scene, dpr);
  drawMelds(ctx, cache, scene, layout, dpr);
  drawPlayerHand(ctx, cache, scene, layout, preview, dpr);

  if (scene.animation !== null && !scene.reduce_motion) {
    drawRoundedBox(ctx, ANIMATION_BANNER.x, ANIMATION_BANNER.y, ANIMATION_BANNER.w, ANIMATION_BANNER.h, ANIMATION_BANNER.r, 'rgba(8, 38, 32, 0.88)', '#f4d597');
    ctx.fillStyle = '#ffedbc';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.font = '700 26px "Songti SC", serif';
    ctx.fillText(scene.animation.label, ANIMATION_BANNER.textX, ANIMATION_BANNER.textY);
  }
  ctx.restore();
}
