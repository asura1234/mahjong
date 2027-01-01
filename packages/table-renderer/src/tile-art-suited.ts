import {
  BIRD_ART,
  DEG_HALF_TURN,
  FULL_CIRCLE_RAD,
  PIP_RATIOS,
  STICK_BASE_H,
  STICK_PTS,
  STICK_STROKE_W,
  TIAO_STICK_TABLE,
  TILE_BLUE,
  TILE_CENTER_X,
  TILE_CENTER_Y,
  TILE_GREEN,
  TILE_INK,
  TILE_IVORY,
  TILE_RED,
  TONG_ONE,
  TONG_PIP_TABLE,
  WAN_ART,
  type AccentTone,
} from './constants.js';

const NUMERALS = ['一', '二', '三', '四', '五', '六', '七', '八', '九'] as const;

function resolveTone(tone: AccentTone, red: boolean): string {
  if (red || tone === 'red') {
    return TILE_RED;
  }
  return tone === 'blue' ? TILE_BLUE : TILE_GREEN;
}

function drawCircle(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  fill: string,
): void {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, FULL_CIRCLE_RAD);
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
  drawCircle(ctx, x, y, r * PIP_RATIOS.inner1, TILE_IVORY);
  drawCircle(ctx, x, y, r * PIP_RATIOS.inner2, color);
  drawCircle(ctx, x, y, r * PIP_RATIOS.core, '#f6e4c6');
  for (let j = 0; j < PIP_RATIOS.dotsCount; j += 1) {
    const angle = PIP_RATIOS.dotStepRad * j;
    drawCircle(
      ctx,
      x + r * PIP_RATIOS.dotDist * Math.cos(angle),
      y + r * PIP_RATIOS.dotDist * Math.sin(angle),
      r * PIP_RATIOS.dotR,
      '#f9eccc',
    );
  }
}

function drawTongOne(ctx: CanvasRenderingContext2D): void {
  drawCircle(ctx, TILE_CENTER_X, TILE_CENTER_Y, TONG_ONE.r1, TILE_BLUE);
  drawCircle(ctx, TILE_CENTER_X, TILE_CENTER_Y, TONG_ONE.r2, '#fff9e7');
  drawCircle(ctx, TILE_CENTER_X, TILE_CENTER_Y, TONG_ONE.r3, TILE_GREEN);
  drawCircle(ctx, TILE_CENTER_X, TILE_CENTER_Y, TONG_ONE.r4, TILE_IVORY);
  for (let j = 0; j < TONG_ONE.petals; j += 1) {
    ctx.save();
    ctx.translate(TILE_CENTER_X, TILE_CENTER_Y);
    ctx.rotate(j * TONG_ONE.petalStepRad);
    ctx.beginPath();
    ctx.moveTo(0, TONG_ONE.petalTipY);
    ctx.quadraticCurveTo(-TONG_ONE.petalCtrlX, TONG_ONE.petalCtrlY, 0, TONG_ONE.petalBaseY);
    ctx.quadraticCurveTo(TONG_ONE.petalCtrlX, TONG_ONE.petalCtrlY, 0, TONG_ONE.petalTipY);
    ctx.fillStyle = j % 2 === 1 ? TILE_BLUE : TILE_GREEN;
    ctx.fill();
    ctx.restore();
  }
  drawPip(ctx, TILE_CENTER_X, TILE_CENTER_Y, TONG_ONE.centerPipR, TILE_RED);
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
  const scale = height / STICK_BASE_H;
  ctx.scale(scale, scale);
  ctx.beginPath();
  ctx.moveTo(-STICK_PTS.topX, STICK_PTS.topY);
  ctx.quadraticCurveTo(0, STICK_PTS.capY, STICK_PTS.topX, STICK_PTS.topY);
  ctx.lineTo(STICK_PTS.midX, STICK_PTS.midY);
  ctx.lineTo(STICK_PTS.notchX, 0);
  ctx.lineTo(STICK_PTS.midX, -STICK_PTS.midY);
  ctx.lineTo(STICK_PTS.topX, STICK_PTS.botY);
  ctx.quadraticCurveTo(0, STICK_PTS.botCapY, -STICK_PTS.topX, STICK_PTS.botY);
  ctx.lineTo(-STICK_PTS.midX, -STICK_PTS.midY);
  ctx.lineTo(-STICK_PTS.notchX, 0);
  ctx.lineTo(-STICK_PTS.midX, STICK_PTS.midY);
  ctx.closePath();
  ctx.fillStyle = color;
  ctx.fill();
  ctx.strokeStyle = '#f1ebc8';
  ctx.lineWidth = STICK_STROKE_W;
  ctx.beginPath();
  ctx.moveTo(-1, STICK_PTS.lineTopY);
  ctx.lineTo(-1, STICK_PTS.lineMidY);
  ctx.moveTo(-1, STICK_PTS.lineBotMidY);
  ctx.lineTo(-1, STICK_PTS.lineBotY);
  ctx.moveTo(-STICK_PTS.topX, 0);
  ctx.lineTo(STICK_PTS.topX, 0);
  ctx.stroke();
  ctx.restore();
}

function drawTiaoBird(ctx: CanvasRenderingContext2D): void {
  ctx.fillStyle = '#0c6b51';
  ctx.beginPath();
  const [p0, c1, p2, p3, p4, p5, c6, p7, c8, p9] = BIRD_ART.body;
  ctx.moveTo(p0[0], p0[1]);
  ctx.quadraticCurveTo(c1[0], c1[1], c1[2], c1[3]);
  ctx.lineTo(p2[0], p2[1]);
  ctx.lineTo(p3[0], p3[1]);
  ctx.lineTo(p4[0], p4[1]);
  ctx.lineTo(p5[0], p5[1]);
  ctx.quadraticCurveTo(c6[0], c6[1], c6[2], c6[3]);
  ctx.lineTo(p7[0], p7[1]);
  ctx.quadraticCurveTo(c8[0], c8[1], c8[2], c8[3]);
  ctx.lineTo(p9[0], p9[1]);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = TILE_RED;
  ctx.lineWidth = BIRD_ART.legStroke;
  ctx.beginPath();
  for (const leg of [BIRD_ART.leg1, BIRD_ART.leg2]) {
    ctx.moveTo(leg[0][0], leg[0][1]);
    ctx.lineTo(leg[1][0], leg[1][1]);
    ctx.lineTo(leg[2][0], leg[2][1]);
  }
  ctx.stroke();
  drawCircle(ctx, BIRD_ART.eyeX, BIRD_ART.eyeY, BIRD_ART.eyeR, '#fff6e4');
}

export function drawWanFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  const numeral = NUMERALS[rank - 1];
  if (numeral === undefined) {
    throw new RangeError(`Invalid Wan tile rank: ${String(rank)}`);
  }
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.font = '900 42px "Kaiti SC", "STKaiti", "Songti SC", serif';
  ctx.fillStyle = red ? TILE_RED : TILE_INK;
  ctx.fillText(numeral, TILE_CENTER_X, WAN_ART.numeralY);
  ctx.font = '900 44px "Kaiti SC", "STKaiti", "Songti SC", serif';
  ctx.fillStyle = TILE_RED;
  ctx.fillText('萬', TILE_CENTER_X, WAN_ART.wanY);
}

export function drawTongFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  if (rank === 1) {
    drawTongOne(ctx);
    return;
  }
  const pips = TONG_PIP_TABLE[rank];
  if (pips === undefined) {
    throw new RangeError(`Invalid Tong tile rank: ${String(rank)}`);
  }
  for (const pip of pips) {
    drawPip(ctx, pip.x, pip.y, pip.r, resolveTone(pip.tone, red));
  }
}

export function drawTiaoFace(ctx: CanvasRenderingContext2D, rank: number, red: boolean): void {
  if (rank === 1) {
    drawTiaoBird(ctx);
    return;
  }
  const sticks = TIAO_STICK_TABLE[rank];
  if (sticks === undefined) {
    throw new RangeError(`Invalid Tiao tile rank: ${String(rank)}`);
  }
  for (const stick of sticks) {
    const color = resolveTone(stick.tone, red);
    if (stick.tiltDeg !== undefined) {
      ctx.save();
      ctx.translate(stick.x, stick.y);
      ctx.rotate((stick.tiltDeg * Math.PI) / DEG_HALF_TURN);
      drawStick(ctx, 0, 0, color, stick.h);
      ctx.restore();
    } else {
      drawStick(ctx, stick.x, stick.y, color, stick.h);
    }
  }
}
