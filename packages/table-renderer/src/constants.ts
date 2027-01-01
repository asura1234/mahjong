export const TILE_RED = '#c32720';
export const TILE_BLUE = '#102c4c';
export const TILE_GREEN = '#08724e';
export const TILE_INK = '#151f26';
export const TILE_IVORY = '#fff8e8';
export const TILE_GOLD = '#996515';

export const MAX_RENDER_DPR = 3;
export const TILE_CANVAS_W = 72;
export const TILE_CANVAS_H = 96;
export const TILE_CENTER_X = 36;
export const TILE_CENTER_Y = 48;
export const FULL_CIRCLE_RAD = Math.PI * 2;
export const HALF_PI = Math.PI / 2;
export const DEG_HALF_TURN = 180;

export const HAND_TILE_WIDTH = 62;
export const HAND_TILE_HEIGHT = 94;
export const HAND_TILE_GAP = 2;
export const DRAWN_TILE_GAP = 22;
export const LOWER_ROW_Y = 766;
export const UPPER_ROW_Y = 640;
export const SELECTED_RAISE_PX = 16;

export const GAP_HIT_LEFT_OFFSET = 10;
export const GAP_HIT_WIDTH = 20;
export const GAP_HIT_END_WIDTH = 24;
export const GAP_HIT_EXTRA_HEIGHT = 8;

export const MELD_TILE_STEP_X = 44;
export const MELD_BOX_PAD_W = 12;
export const MELD_RIGHT_EDGE_X = 1380;
export const MELD_GAP_X = 14;
export const MELD_ROW_Y = 785;
export const MELD_BOX_H = 68;
export const MELD_TILE_W = 42;
export const MELD_TILE_H = 60;
export const MELD_RADIUS = 5;

export const OPP_MELD = {
  tileW: 30,
  tileH: 42,
  stepX: 32,
  padW: 8,
  boxH: 46,
  gap: 10,
  topStartX: 980,
  topY: 96,
  rightX: 1240,
  leftX: 60,
  sideStartY: 160,
} as const;

export const PROMOTE_BBOX = { x: 240, y: UPPER_ROW_Y, width: 960, height: HAND_TILE_HEIGHT } as const;
export const MERGE_BBOX = { x: 520, y: 736, width: 400, height: 12 } as const;
export const SEAM_OFFSET_X = 4;
export const SEAM_OFFSET_Y = 30;
export const SEAM_WIDTH = 12;
export const SEAM_HEIGHT = 12;

export const TILE_FACE_RADIUS = 7;
export const TILE_SHADOW_Y = 6;
export const TILE_BACK_Y = 3;
export const TILE_INSET = 2;
export const TILE_INSET_DOUBLE = 4;
export const TILE_STROKE_W = 1.2;
export const TILE_HIGHLIGHT_W = 3;
export const DRAG_ALPHA_ARMED = 0.92;
export const DRAG_ALPHA_NORMAL = 0.98;

export const COMPASS = {
  cx: 720,
  cy: 370,
  boxHalf: 82,
  boxSize: 164,
  boxRadius: 22,
  ringR: 52,
  ringStroke: 1.5,
  arcR: 46,
  arcStroke: 4,
  valueOffsetY: -4,
  remOffsetY: 28,
  windOffset: 64,
  seatCount3: 3,
  seatCount4: 4,
  seatAcrossIdx: 2,
} as const;

export const OPPONENT_BACKS = {
  maxShown: 16,
  centerX: 720,
  centerY: 360,
  topStep: 36,
  topY: 98,
  topW: 32,
  topH: 46,
  topRadius: 5,
  sideStep: 26,
  rightX: 1185,
  leftX: 217,
  sideW: 38,
  sideH: 22,
  sideRadius: 4,
} as const;

export const DISCARD_GRID = {
  cols: 6,
  tileW: 34,
  tileH: 42,
  bottomX: 613,
  bottomY: 460,
  bottomStepX: 36,
  bottomStepY: 44,
  rightX: 842,
  rightY: 459,
  rightStepX: 36,
  rightStepY: 44,
  topX: 793,
  topY: 238,
  leftX: 564,
  leftY: 239,
  seatRightRel: 1,
  seatAcrossRel: 2,
  seatLeftRel: 3,
} as const;

export const TABLE_BG_GRADIENT = {
  x0: 720,
  y0: 420,
  r0: 90,
  x1: 720,
  y1: 450,
  r1: 760,
} as const;

export const ANIMATION_BANNER = {
  x: 560,
  y: 290,
  w: 320,
  h: 90,
  r: 18,
  textX: 720,
  textY: 335,
} as const;

export const HONOR_ART = {
  windY: 50,
  whiteOuter: { x: 14, y: 16, w: 44, h: 64, lw: 4 },
  whiteInner: { x: 19, y: 21, w: 34, h: 54, lw: 1.5 },
  animalPrefixLen: 3,
} as const;

export const SUITED_STYLE_ART = {
  badgeX: 6,
  badgeY: 5,
  badgePillX: 3,
  badgePillY: 3,
  badgePillW: 30,
  badgePillH: 18,
  badgePillR: 4,
  numbersRankY: 36,
  numbersSuitY: 74,
  redDotX: 58,
  redDotY: 14,
  redDotR: 4.5,
} as const;

export const WAN_ART = {
  numeralY: 41,
  wanY: 86,
} as const;

export const PIP_RATIOS = {
  inner1: 0.79,
  inner2: 0.67,
  core: 0.24,
  dotDist: 0.47,
  dotR: 0.102,
  dotsCount: 6,
  dotStepRad: Math.PI / 3,
} as const;

export const TONG_ONE = {
  r1: 31,
  r2: 29,
  r3: 27,
  r4: 25,
  petals: 12,
  petalStepRad: Math.PI / 6,
  petalTipY: -25,
  petalCtrlX: 10,
  petalCtrlY: -16,
  petalBaseY: -12,
  centerPipR: 13,
} as const;

export const STICK_BASE_H = 33;
export const STICK_STROKE_W = 1.6;
export const STICK_PTS = {
  topX: 5,
  topY: -15,
  capY: -18,
  midX: 4,
  midY: -2,
  notchX: 6,
  botY: 15,
  botCapY: 18,
  lineTopY: -13,
  lineMidY: -3,
  lineBotMidY: 3,
  lineBotY: 13,
} as const;

export const BIRD_ART = {
  eyeX: 34,
  eyeY: 17,
  eyeR: 3,
  legStroke: 3,
  body: [
    [37, 10],
    [8, 13, 23, 45],
    [4, 85],
    [27, 62],
    [22, 89],
    [39, 56],
    [56, 49, 59, 29],
    [38, 42],
    [26, 17, 40, 23],
    [55, 21],
  ],
  leg1: [
    [30, 64],
    [36, 80],
    [46, 80],
  ],
  leg2: [
    [37, 62],
    [48, 75],
    [54, 75],
  ],
} as const;

export type AccentTone = 'red' | 'blue' | 'green';

export interface PipSpec {
  readonly x: number;
  readonly y: number;
  readonly r: number;
  readonly tone: AccentTone;
}

export interface StickSpec {
  readonly x: number;
  readonly y: number;
  readonly h: number;
  readonly tone: AccentTone;
  readonly tiltDeg?: number;
}

export const TONG_PIP_TABLE: Readonly<Record<number, readonly PipSpec[]>> = {
  2: [
    { x: 36, y: 28, r: 18, tone: 'blue' },
    { x: 36, y: 68, r: 18, tone: 'green' },
  ],
  3: [
    { x: 17, y: 20, r: 14, tone: 'blue' },
    { x: 36, y: 48, r: 14, tone: 'red' },
    { x: 55, y: 76, r: 14, tone: 'green' },
  ],
  4: [
    { x: 18, y: 25, r: 16, tone: 'green' },
    { x: 54, y: 25, r: 16, tone: 'blue' },
    { x: 18, y: 71, r: 16, tone: 'blue' },
    { x: 54, y: 71, r: 16, tone: 'green' },
  ],
  5: [
    { x: 18, y: 25, r: 14, tone: 'green' },
    { x: 54, y: 25, r: 14, tone: 'blue' },
    { x: 18, y: 71, r: 14, tone: 'blue' },
    { x: 54, y: 71, r: 14, tone: 'green' },
    { x: 36, y: 48, r: 14, tone: 'red' },
  ],
  6: [
    { x: 19, y: 17, r: 14, tone: 'green' },
    { x: 53, y: 17, r: 14, tone: 'green' },
    { x: 19, y: 48, r: 14, tone: 'red' },
    { x: 53, y: 48, r: 14, tone: 'red' },
    { x: 19, y: 79, r: 14, tone: 'red' },
    { x: 53, y: 79, r: 14, tone: 'red' },
  ],
  7: [
    { x: 13, y: 15, r: 11, tone: 'green' },
    { x: 36, y: 26, r: 11, tone: 'green' },
    { x: 59, y: 37, r: 11, tone: 'green' },
    { x: 21, y: 56, r: 11.5, tone: 'red' },
    { x: 51, y: 56, r: 11.5, tone: 'red' },
    { x: 21, y: 81, r: 11.5, tone: 'red' },
    { x: 51, y: 81, r: 11.5, tone: 'red' },
  ],
  8: [
    { x: 22, y: 14, r: 10.7, tone: 'blue' },
    { x: 50, y: 14, r: 10.7, tone: 'blue' },
    { x: 22, y: 36.7, r: 10.7, tone: 'blue' },
    { x: 50, y: 36.7, r: 10.7, tone: 'blue' },
    { x: 22, y: 59.4, r: 10.7, tone: 'blue' },
    { x: 50, y: 59.4, r: 10.7, tone: 'blue' },
    { x: 22, y: 82.1, r: 10.7, tone: 'blue' },
    { x: 50, y: 82.1, r: 10.7, tone: 'blue' },
  ],
  9: [
    { x: 13, y: 20, r: 11, tone: 'blue' },
    { x: 36, y: 20, r: 11, tone: 'blue' },
    { x: 59, y: 20, r: 11, tone: 'blue' },
    { x: 13, y: 48, r: 11, tone: 'red' },
    { x: 36, y: 48, r: 11, tone: 'red' },
    { x: 59, y: 48, r: 11, tone: 'red' },
    { x: 13, y: 76, r: 11, tone: 'green' },
    { x: 36, y: 76, r: 11, tone: 'green' },
    { x: 59, y: 76, r: 11, tone: 'green' },
  ],
};

export const TIAO_STICK_TABLE: Readonly<Record<number, readonly StickSpec[]>> = {
  2: [
    { x: 36, y: 25, h: 38, tone: 'green' },
    { x: 36, y: 71, h: 38, tone: 'green' },
  ],
  3: [
    { x: 36, y: 25, h: 38, tone: 'green' },
    { x: 20, y: 70, h: 38, tone: 'blue' },
    { x: 52, y: 70, h: 38, tone: 'blue' },
  ],
  4: [
    { x: 17, y: 26, h: 37, tone: 'blue' },
    { x: 55, y: 26, h: 37, tone: 'blue' },
    { x: 17, y: 70, h: 37, tone: 'green' },
    { x: 55, y: 70, h: 37, tone: 'green' },
  ],
  5: [
    { x: 17, y: 26, h: 37, tone: 'blue' },
    { x: 55, y: 26, h: 37, tone: 'blue' },
    { x: 17, y: 70, h: 37, tone: 'green' },
    { x: 55, y: 70, h: 37, tone: 'green' },
    { x: 36, y: 48, h: 38, tone: 'red' },
  ],
  6: [
    { x: 15, y: 26, h: 37, tone: 'green' },
    { x: 36, y: 26, h: 37, tone: 'green' },
    { x: 57, y: 26, h: 37, tone: 'green' },
    { x: 15, y: 70, h: 37, tone: 'blue' },
    { x: 36, y: 70, h: 37, tone: 'blue' },
    { x: 57, y: 70, h: 37, tone: 'blue' },
  ],
  7: [
    { x: 36, y: 17, h: 26, tone: 'red' },
    { x: 15, y: 48, h: 26, tone: 'green' },
    { x: 36, y: 48, h: 26, tone: 'blue' },
    { x: 57, y: 48, h: 26, tone: 'green' },
    { x: 15, y: 78, h: 26, tone: 'green' },
    { x: 36, y: 78, h: 26, tone: 'blue' },
    { x: 57, y: 78, h: 26, tone: 'green' },
  ],
  8: [
    { x: 13, y: 27, h: 35, tone: 'green', tiltDeg: 23 },
    { x: 28, y: 27, h: 35, tone: 'blue', tiltDeg: -23 },
    { x: 43, y: 27, h: 35, tone: 'blue', tiltDeg: -23 },
    { x: 58, y: 27, h: 35, tone: 'green', tiltDeg: 23 },
    { x: 13, y: 69, h: 35, tone: 'green', tiltDeg: -23 },
    { x: 28, y: 69, h: 35, tone: 'blue', tiltDeg: 23 },
    { x: 43, y: 69, h: 35, tone: 'blue', tiltDeg: 23 },
    { x: 58, y: 69, h: 35, tone: 'green', tiltDeg: -23 },
  ],
  9: [
    { x: 15, y: 18, h: 26, tone: 'red' },
    { x: 36, y: 18, h: 26, tone: 'red' },
    { x: 57, y: 18, h: 26, tone: 'red' },
    { x: 15, y: 48, h: 26, tone: 'green' },
    { x: 36, y: 48, h: 26, tone: 'blue' },
    { x: 57, y: 48, h: 26, tone: 'green' },
    { x: 15, y: 78, h: 26, tone: 'green' },
    { x: 36, y: 78, h: 26, tone: 'blue' },
    { x: 57, y: 78, h: 26, tone: 'green' },
  ],
};
