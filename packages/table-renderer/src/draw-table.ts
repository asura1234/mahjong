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

import { HAND_TILE_HEIGHT, HAND_TILE_WIDTH } from './layout.js';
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
    ctx.lineWidth = 1.2;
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
  drawRoundedBox(ctx, x, y + 6, w, h, 7, '#062c24');
  drawRoundedBox(ctx, x, y + 3, w, h, 7, backColor);
  drawRoundedBox(ctx, x, y, w, h, 7, '#fff9e8', '#b8a782');

  const bitmap = cache.getTileBitmap(kind, style, dpr);
  if (bitmap !== null) {
    ctx.drawImage(bitmap, x + 2, y + 2, w - 4, h - 4);
    return;
  }
  ctx.save();
  ctx.translate(x + 2, y + 2);
  ctx.scale((w - 4) / 72, (h - 4) / 96);
  drawTileFaceVector(ctx, kind, style);
  ctx.restore();
}

function drawCompass(ctx: CanvasRenderingContext2D, scene: TableRenderScene): void {
  const cx = 720;
  const cy = 370;
  drawRoundedBox(ctx, cx - 82, cy - 82, 164, 164, 22, '#0e322c', '#c7ab70');
  ctx.beginPath();
  ctx.arc(cx, cy, 52, 0, Math.PI * 2);
  ctx.fillStyle = '#09221f';
  ctx.fill();
  ctx.strokeStyle = '#cfb688';
  ctx.lineWidth = 1.5;
  ctx.stroke();

  if (scene.timer_fraction !== null) {
    ctx.beginPath();
    ctx.arc(
      cx,
      cy,
      46,
      -Math.PI / 2,
      -Math.PI / 2 + Math.PI * 2 * Math.max(0, Math.min(1, scene.timer_fraction)),
    );
    ctx.strokeStyle = scene.timer_urgent ? '#ff9875' : '#ffdc8d';
    ctx.lineWidth = 4;
    ctx.stroke();
  }

  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = scene.timer_urgent ? '#ff9875' : '#fff1be';
  ctx.font = '700 34px Georgia, serif';
  const centerValue = scene.timer_label ?? String(scene.projection.seat_view.remaining);
  ctx.fillText(centerValue, cx, cy - 4);
  ctx.fillStyle = '#e4cf99';
  ctx.font = '600 13px "PingFang SC", sans-serif';
  ctx.fillText(`余牌 ${String(scene.projection.seat_view.remaining)}`, cx, cy + 28);

  const seatCount = scene.projection.seat_count;
  const turn = scene.projection.seat_view.turn;
  const offsets: ReadonlyArray<readonly [number, number]> = [
    [0, 64],
    [64, 0],
    [0, -64],
    [-64, 0],
  ];
  for (let i = 0; i < 4; i += 1) {
    if (seatCount === 3 && i === 2) {
      continue;
    }
    const pos = offsets[i];
    if (pos === undefined) {
      continue;
    }
    const isActive = turn === i;
    ctx.fillStyle = isActive ? '#ffdf80' : '#d8c89c';
    ctx.font = '700 18px "Songti SC", serif';
    ctx.fillText(WIND_CHARS[i] ?? '', cx + pos[0], cy + pos[1]);
  }
}

function drawOpponentBacks(ctx: CanvasRenderingContext2D, scene: TableRenderScene): void {
  const { tile_back_color: backColor } = scene.appearance;
  const seats = scene.projection.seat_view.table;
  const seatCount = scene.projection.seat_count;

  for (const pub of seats) {
    if (pub.seat === scene.projection.human_seat) {
      continue;
    }
    const rel = (pub.seat - scene.projection.human_seat + seatCount) % seatCount;
    const count = Math.min(16, pub.concealed_count);
    if (seatCount === 4 && rel === 2) {
      const startX = 720 - (count * 36) / 2;
      for (let i = 0; i < count; i += 1) {
        drawRoundedBox(ctx, startX + i * 36, 98, 32, 46, 5, backColor, '#0b382c');
      }
    } else if (rel === 1) {
      const startY = 360 - (count * 26) / 2;
      for (let i = 0; i < count; i += 1) {
        drawRoundedBox(ctx, 1185, startY + i * 26, 38, 22, 4, backColor, '#0b382c');
      }
    } else {
      const startY = 360 - (count * 26) / 2;
      for (let i = 0; i < count; i += 1) {
        drawRoundedBox(ctx, 217, startY + i * 26, 38, 22, 4, backColor, '#0b382c');
      }
    }
  }
}

function drawDiscards(
  ctx: CanvasRenderingContext2D,
  cache: TileArtCache,
  scene: TableRenderScene,
  dpr: number,
): void {
  const seats = scene.projection.seat_view.table;
  const seatCount = scene.projection.seat_count;
  const style = scene.appearance.tile_face_style;
  const backColor = scene.appearance.tile_back_color;

  for (const pub of seats) {
    const rel = (pub.seat - scene.projection.human_seat + seatCount) % seatCount;
    const visibleDiscards = pub.discards.filter((d) => !d.claimed);
    visibleDiscards.forEach((discard, idx) => {
      const col = idx % 6;
      const row = Math.floor(idx / 6);
      let x = 594 + col * 42;
      let y = 468 + row * 50;
      if (rel === 1) {
        x = 838 + row * 44;
        y = 460 - col * 46;
      } else if (seatCount === 4 && rel === 2) {
        x = 804 - col * 42;
        y = 222 - row * 50;
      } else if (rel === 3 || (seatCount === 3 && rel === 2)) {
        x = 528 - row * 44;
        y = 250 + col * 46;
      }
      drawTileFaceIntoRect(ctx, cache, discard.tile, style, dpr, x, y, 38, 48, backColor);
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
  const humanTable = scene.projection.seat_view.table[scene.projection.human_seat];
  if (humanTable === undefined) {
    return;
  }
  const style = scene.appearance.tile_face_style;
  const backColor = scene.appearance.tile_back_color;
  humanTable.melds.forEach((meld, idx) => {
    const target = layout.meld_targets[idx];
    if (target === undefined) {
      return;
    }
    meld.tiles.forEach((tile, tIdx) => {
      const tx = target.bbox.x + tIdx * 44;
      const ty = target.bbox.y;
      if (tile === null) {
        drawRoundedBox(ctx, tx, ty, 42, 60, 5, backColor, '#082c23');
      } else {
        drawTileFaceIntoRect(ctx, cache, tile, style, dpr, tx, ty, 42, 60, backColor);
      }
    });
  });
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
    const row = layout.hand_rows[r];
    if (row === undefined) {
      continue;
    }
    for (const tile of row) {
      if (preview.dragging_handle === tile.handle) {
        draggedTile = tile;
        continue;
      }
      drawTileFaceIntoRect(
        ctx,
        cache,
        tile.tile_kind,
        style,
        dpr,
        tile.bbox.x,
        tile.bbox.y,
        tile.bbox.width,
        tile.bbox.height,
        backColor,
      );
      if (tile.selected) {
        ctx.strokeStyle = '#ffd576';
        ctx.lineWidth = 3;
        ctx.strokeRect(tile.bbox.x, tile.bbox.y, tile.bbox.width, tile.bbox.height);
      }
    }
  }

  if (preview.hover_gap !== null) {
    ctx.strokeStyle = preview.swipe_discard_armed ? '#ff9875' : '#ffdf80';
    ctx.lineWidth = 3;
    ctx.strokeRect(
      preview.hover_gap.bbox.x,
      preview.hover_gap.bbox.y,
      preview.hover_gap.bbox.width,
      preview.hover_gap.bbox.height,
    );
  }

  if (draggedTile !== null && preview.drag_point !== null) {
    const dx = preview.drag_point.x - (preview.drag_offset?.x ?? HAND_TILE_WIDTH / 2);
    const dy = preview.drag_point.y - (preview.drag_offset?.y ?? HAND_TILE_HEIGHT / 2);
    ctx.save();
    ctx.globalAlpha = preview.swipe_discard_armed ? 0.92 : 0.98;
    drawTileFaceIntoRect(
      ctx,
      cache,
      draggedTile.tile_kind,
      style,
      dpr,
      dx,
      dy,
      HAND_TILE_WIDTH,
      HAND_TILE_HEIGHT,
      backColor,
    );
    ctx.strokeStyle = preview.swipe_discard_armed ? '#ff9875' : '#ffe6a2';
    ctx.lineWidth = 3;
    ctx.strokeRect(dx, dy, HAND_TILE_WIDTH, HAND_TILE_HEIGHT);
    ctx.restore();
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

  const radial = ctx.createRadialGradient(720, 420, 90, 720, 450, 760);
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
    drawRoundedBox(ctx, 560, 290, 320, 90, 18, 'rgba(8, 38, 32, 0.88)', '#f4d597');
    ctx.fillStyle = '#ffedbc';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.font = '700 26px "Songti SC", serif';
    ctx.fillText(scene.animation.label, 720, 335);
  }
  ctx.restore();
}
