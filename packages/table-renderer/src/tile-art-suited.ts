export const TILE_RED = '#c32720';
export const TILE_BLUE = '#102c4c';
export const TILE_GREEN = '#08724e';
export const TILE_INK = '#151f26';

const IVORY = '#fff8e8';
const NUMERALS = ['一', '二', '三', '四', '五', '六', '七', '八', '九'] as const;

export function drawCircle(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  fill: string,
): void {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, Math.PI * 2);
  ctx.fillStyle = fill;
  ctx.fill();
}

function drawPip(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  color: string,
): void {
  drawCircle(ctx, x, y, r, color);
  drawCircle(ctx, x, y, r * 0.79, IVORY);
  drawCircle(ctx, x, y, r * 0.67, color);
  drawCircle(ctx, x, y, r * 0.24, '#f6e4c6');
  for (let j = 0; j < 6; j += 1) {
    const angle = (Math.PI * j) / 3;
    drawCircle(
      ctx,
      x + r * 0.47 * Math.cos(angle),
      y + r * 0.47 * Math.sin(angle),
      r * 0.102,
      '#f9eccc',
    );
  }
}

function drawTongOne(ctx: CanvasRenderingContext2D): void {
  drawCircle(ctx, 36, 48, 31, TILE_BLUE);
  drawCircle(ctx, 36, 48, 29, '#fff9e7');
  drawCircle(ctx, 36, 48, 27, TILE_GREEN);
  drawCircle(ctx, 36, 48, 25, IVORY);
  for (let j = 0; j < 12; j += 1) {
    ctx.save();
    ctx.translate(36, 48);
    ctx.rotate((j * Math.PI) / 6);
    ctx.beginPath();
    ctx.moveTo(0, -25);
    ctx.quadraticCurveTo(-10, -16, 0, -12);
    ctx.quadraticCurveTo(10, -16, 0, -25);
    ctx.fillStyle = j % 2 === 1 ? TILE_BLUE : TILE_GREEN;
    ctx.fill();
    ctx.restore();
  }
  drawPip(ctx, 36, 48, 13, TILE_RED);
}

function drawStick(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  color: string,
  height: number,
): void {
  ctx.save();
  ctx.translate(x, y);
  const scale = height / 33;
  ctx.scale(scale, scale);
  ctx.beginPath();
  ctx.moveTo(-5, -15);
  ctx.quadraticCurveTo(0, -18, 5, -15);
  ctx.lineTo(4, -2);
  ctx.lineTo(6, 0);
  ctx.lineTo(4, 2);
  ctx.lineTo(5, 15);
  ctx.quadraticCurveTo(0, 18, -5, 15);
  ctx.lineTo(-4, 2);
  ctx.lineTo(-6, 0);
  ctx.lineTo(-4, -2);
  ctx.closePath();
  ctx.fillStyle = color;
  ctx.fill();
  ctx.strokeStyle = '#f1ebc8';
  ctx.lineWidth = 1.6;
  ctx.beginPath();
  ctx.moveTo(-1, -13);
  ctx.lineTo(-1, -3);
  ctx.moveTo(-1, 3);
  ctx.lineTo(-1, 13);
  ctx.moveTo(-5, 0);
  ctx.lineTo(5, 0);
  ctx.stroke();
  ctx.restore();
}

export function drawWanFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  const numeral = NUMERALS[rank - 1] ?? String(rank);
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.font = '900 42px "Kaiti SC", "STKaiti", "Songti SC", serif';
  ctx.fillStyle = red ? TILE_RED : TILE_INK;
  ctx.fillText(numeral, 36, 41);
  ctx.font = '900 44px "Kaiti SC", "STKaiti", "Songti SC", serif';
  ctx.fillStyle = TILE_RED;
  ctx.fillText('萬', 36, 86);
}

function drawTongLow(
  ctx: CanvasRenderingContext2D,
  rank: number,
  accent: (normal: string) => string,
): void {
  if (rank === 1) {
    drawTongOne(ctx);
    return;
  }
  if (rank === 2) {
    drawPip(ctx, 36, 28, 18, accent(TILE_BLUE));
    drawPip(ctx, 36, 68, 18, accent(TILE_GREEN));
    return;
  }
  if (rank === 3) {
    drawPip(ctx, 17, 20, 14, accent(TILE_BLUE));
    drawPip(ctx, 36, 48, 14, TILE_RED);
    drawPip(ctx, 55, 76, 14, accent(TILE_GREEN));
    return;
  }
  for (let i = 0; i < 4; i += 1) {
    const col = i === 0 || i === 3 ? TILE_GREEN : TILE_BLUE;
    drawPip(ctx, i % 2 === 1 ? 54 : 18, i < 2 ? 25 : 71, rank === 4 ? 16 : 14, accent(col));
  }
  if (rank === 5) {
    drawPip(ctx, 36, 48, 14, TILE_RED);
  }
}

function drawTongHigh(
  ctx: CanvasRenderingContext2D,
  rank: number,
  accent: (normal: string) => string,
): void {
  if (rank === 6) {
    for (let i = 0; i < 6; i += 1) {
      drawPip(ctx, i % 2 === 1 ? 53 : 19, 17 + 31 * Math.floor(i / 2), 14, i < 2 ? accent(TILE_GREEN) : TILE_RED);
    }
    return;
  }
  if (rank === 7) {
    for (let i = 0; i < 3; i += 1) {
      drawPip(ctx, 13 + 23 * i, 15 + i * 11, 11, accent(TILE_GREEN));
    }
    for (let i = 0; i < 4; i += 1) {
      drawPip(ctx, i % 2 === 1 ? 51 : 21, i < 2 ? 56 : 81, 11.5, TILE_RED);
    }
    return;
  }
  if (rank === 8) {
    for (let i = 0; i < 8; i += 1) {
      drawPip(ctx, i % 2 === 1 ? 50 : 22, 14 + 22.7 * Math.floor(i / 2), 10.7, accent(TILE_BLUE));
    }
    return;
  }
  const rowColors = [accent(TILE_BLUE), TILE_RED, accent(TILE_GREEN)] as const;
  for (let i = 0; i < 9; i += 1) {
    const row = Math.floor(i / 3);
    drawPip(ctx, 13 + 23 * (i % 3), 20 + 28 * row, 11, rowColors[row] ?? TILE_BLUE);
  }
}

export function drawTongFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  const accent = (normal: string): string => (red ? TILE_RED : normal);
  if (rank <= 5) {
    drawTongLow(ctx, rank, accent);
  } else {
    drawTongHigh(ctx, rank, accent);
  }
}

function drawTiaoBird(ctx: CanvasRenderingContext2D): void {
  ctx.fillStyle = '#0c6b51';
  ctx.beginPath();
  ctx.moveTo(37, 10);
  ctx.quadraticCurveTo(8, 13, 23, 45);
  ctx.lineTo(4, 85);
  ctx.lineTo(27, 62);
  ctx.lineTo(22, 89);
  ctx.lineTo(39, 56);
  ctx.quadraticCurveTo(56, 49, 59, 29);
  ctx.lineTo(38, 42);
  ctx.quadraticCurveTo(26, 17, 40, 23);
  ctx.lineTo(55, 21);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = TILE_RED;
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.moveTo(30, 64);
  ctx.lineTo(36, 80);
  ctx.lineTo(46, 80);
  ctx.moveTo(37, 62);
  ctx.lineTo(48, 75);
  ctx.lineTo(54, 75);
  ctx.stroke();
  drawCircle(ctx, 34, 17, 3, '#fff6e4');
}

function drawTiaoLow(
  ctx: CanvasRenderingContext2D,
  rank: number,
  accent: (normal: string) => string,
): void {
  if (rank === 1) {
    drawTiaoBird(ctx);
    return;
  }
  if (rank === 2 || rank === 3) {
    drawStick(ctx, 36, 25, accent(TILE_GREEN), 38);
    if (rank === 2) {
      drawStick(ctx, 36, 71, accent(TILE_GREEN), 38);
    } else {
      drawStick(ctx, 20, 70, accent(TILE_BLUE), 38);
      drawStick(ctx, 52, 70, accent(TILE_BLUE), 38);
    }
    return;
  }
  for (let i = 0; i < 4; i += 1) {
    drawStick(ctx, i % 2 === 1 ? 55 : 17, i < 2 ? 26 : 70, accent(i < 2 ? TILE_BLUE : TILE_GREEN), 37);
  }
  if (rank === 5) {
    drawStick(ctx, 36, 48, TILE_RED, 38);
  }
}

function stickColorForGrid(idx: number, accent: (normal: string) => string): string {
  if (idx < 3) {
    return TILE_RED;
  }
  return idx % 3 === 1 ? accent(TILE_BLUE) : accent(TILE_GREEN);
}

function drawTiaoHigh(
  ctx: CanvasRenderingContext2D,
  rank: number,
  accent: (normal: string) => string,
): void {
  if (rank === 6) {
    for (let i = 0; i < 6; i += 1) {
      drawStick(ctx, 15 + (i % 3) * 21, i < 3 ? 26 : 70, accent(i < 3 ? TILE_GREEN : TILE_BLUE), 37);
    }
    return;
  }
  if (rank === 7 || rank === 9) {
    if (rank === 7) {
      drawStick(ctx, 36, 17, TILE_RED, 26);
    }
    for (let i = rank === 7 ? 3 : 0; i < 9; i += 1) {
      drawStick(ctx, 15 + (i % 3) * 21, 18 + Math.floor(i / 3) * 30, stickColorForGrid(i, accent), 26);
    }
    return;
  }
  const tilts = [23, -23, -23, 23, -23, 23, 23, -23] as const;
  for (let i = 0; i < 8; i += 1) {
    const cx = (i % 4) * 15 + 13;
    const cy = i < 4 ? 27 : 69;
    const col = i % 4 === 0 || i % 4 === 3 ? accent(TILE_GREEN) : accent(TILE_BLUE);
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(((tilts[i] ?? 0) * Math.PI) / 180);
    drawStick(ctx, 0, 0, col, 35);
    ctx.restore();
  }
}

export function drawTiaoFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  const accent = (normal: string): string => (red ? TILE_RED : normal);
  if (rank <= 5) {
    drawTiaoLow(ctx, rank, accent);
  } else {
    drawTiaoHigh(ctx, rank, accent);
  }
}
