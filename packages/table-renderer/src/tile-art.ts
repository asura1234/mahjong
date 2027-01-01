import type { JokerSlot, Suit, TileFaceStyle, TileKind, Wind } from '@mahjong/ui-contract';

import {
  FULL_CIRCLE_RAD,
  HONOR_ART,
  MAX_RENDER_DPR,
  SUITED_STYLE_ART,
  TILE_BLUE,
  TILE_CANVAS_H,
  TILE_CANVAS_W,
  TILE_CENTER_X,
  TILE_CENTER_Y,
  TILE_GOLD,
  TILE_GREEN,
  TILE_INK,
  TILE_RED,
} from './constants.js';
import { drawTiaoFace, drawTongFace, drawWanFace } from './tile-art-suited.js';

const SUIT_PREFIX: Readonly<Record<Suit, string>> = { Wan: 'w', Tong: 'p', Tiao: 's' };
const SUIT_CHAR: Readonly<Record<Suit, string>> = { Wan: '万', Tong: '筒', Tiao: '条' };
const SUIT_COLOR: Readonly<Record<Suit, string>> = {
  Wan: TILE_RED,
  Tong: TILE_BLUE,
  Tiao: TILE_GREEN,
};
const WIND_CHAR: Readonly<Record<Wind, string>> = {
  East: '東',
  South: '南',
  West: '西',
  North: '北',
};

const DAI_HOA_JOKER_SLOT = 7;

function resolveJokerLabel(slot: JokerSlot): string {
  if (slot === 'General') {
    return '百搭';
  }
  if (slot === 'HonorRestricted') {
    return '字搭';
  }
  if ('SuitRestricted' in slot) {
    return `${SUIT_CHAR[slot.SuitRestricted]}搭`;
  }
  return slot.Specific === DAI_HOA_JOKER_SLOT ? '大花' : `搭${String(slot.Specific + 1)}`;
}

export function tileKindCacheKey(kind: TileKind): string {
  if ('Suited' in kind) {
    const prefix = SUIT_PREFIX[kind.Suited.suit];
    const redTag = kind.Suited.red === true ? 'r' : '';
    return `${prefix}${String(kind.Suited.rank)}${redTag}`;
  }
  if ('Wind' in kind) {
    return `wind_${kind.Wind}`;
  }
  if ('Dragon' in kind) {
    return `dragon_${kind.Dragon}`;
  }
  if ('Flower' in kind) {
    return typeof kind.Flower === 'string'
      ? `flower_${kind.Flower}`
      : `flower_extra_${String(kind.Flower.Extra)}`;
  }
  if ('Animal' in kind) {
    return `animal_${kind.Animal}`;
  }
  if (typeof kind.Joker === 'string') {
    return `joker_${kind.Joker}`;
  }
  return 'SuitRestricted' in kind.Joker
    ? `joker_suit_${kind.Joker.SuitRestricted}`
    : `joker_spec_${String(kind.Joker.Specific)}`;
}

function drawHonorOrBonusFace(ctx: CanvasRenderingContext2D, kind: TileKind): void {
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  if ('Wind' in kind) {
    ctx.font = '900 50px "Kaiti SC", "STKaiti", "Songti SC", serif';
    ctx.fillStyle = TILE_INK;
    ctx.fillText(WIND_CHAR[kind.Wind], TILE_CENTER_X, HONOR_ART.windY);
    return;
  }
  if ('Dragon' in kind) {
    if (kind.Dragon === 'White') {
      ctx.strokeStyle = TILE_BLUE;
      ctx.lineWidth = HONOR_ART.whiteOuter.lw;
      ctx.strokeRect(
        HONOR_ART.whiteOuter.x,
        HONOR_ART.whiteOuter.y,
        HONOR_ART.whiteOuter.w,
        HONOR_ART.whiteOuter.h,
      );
      ctx.lineWidth = HONOR_ART.whiteInner.lw;
      ctx.strokeRect(
        HONOR_ART.whiteInner.x,
        HONOR_ART.whiteInner.y,
        HONOR_ART.whiteInner.w,
        HONOR_ART.whiteInner.h,
      );
      return;
    }
    ctx.font = '900 52px "Kaiti SC", "STKaiti", "Songti SC", serif';
    ctx.fillStyle = kind.Dragon === 'Red' ? TILE_RED : TILE_GREEN;
    ctx.fillText(kind.Dragon === 'Red' ? '中' : '發', TILE_CENTER_X, HONOR_ART.windY);
    return;
  }
  if ('Flower' in kind) {
    const label =
      typeof kind.Flower === 'string'
        ? kind.Flower.slice(0, 2)
        : `花${String(kind.Flower.Extra + 1)}`;
    ctx.font = '700 26px "PingFang SC", sans-serif';
    ctx.fillStyle = TILE_RED;
    ctx.fillText(label, TILE_CENTER_X, TILE_CENTER_Y);
    return;
  }
  if ('Animal' in kind) {
    ctx.font = '700 24px "PingFang SC", sans-serif';
    ctx.fillStyle = TILE_GREEN;
    ctx.fillText(kind.Animal.slice(0, HONOR_ART.animalPrefixLen), TILE_CENTER_X, TILE_CENTER_Y);
    return;
  }
  if ('Joker' in kind) {
    ctx.font = '900 32px "Kaiti SC", serif';
    ctx.fillStyle = TILE_GOLD;
    ctx.fillText(resolveJokerLabel(kind.Joker), TILE_CENTER_X, TILE_CENTER_Y);
  }
}

function drawSuitBadge(ctx: CanvasRenderingContext2D, suit: Suit, rank: number, red: boolean): void {
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(
      SUITED_STYLE_ART.badgePillX,
      SUITED_STYLE_ART.badgePillY,
      SUITED_STYLE_ART.badgePillW,
      SUITED_STYLE_ART.badgePillH,
      SUITED_STYLE_ART.badgePillR,
    );
  } else {
    ctx.rect(
      SUITED_STYLE_ART.badgePillX,
      SUITED_STYLE_ART.badgePillY,
      SUITED_STYLE_ART.badgePillW,
      SUITED_STYLE_ART.badgePillH,
    );
  }
  ctx.fillStyle = 'rgba(255, 251, 238, 0.94)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(130, 110, 72, 0.65)';
  ctx.lineWidth = 1;
  ctx.stroke();

  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.font = '700 13px system-ui, sans-serif';
  let badgeColor: string;
  if (red) {
    badgeColor = TILE_RED;
  } else {
    badgeColor = suit === 'Wan' ? TILE_INK : SUIT_COLOR[suit];
  }
  ctx.fillStyle = badgeColor;
  ctx.fillText(`${String(rank)}${SUIT_CHAR[suit]}`, SUITED_STYLE_ART.badgeX, SUITED_STYLE_ART.badgeY);
}

function drawNumbersStyle(ctx: CanvasRenderingContext2D, kind: TileKind): void {
  if (!('Suited' in kind)) {
    drawHonorOrBonusFace(ctx, kind);
    return;
  }
  const { suit, rank, red } = kind.Suited;
  const isRed = red === true;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.font = '800 44px system-ui, sans-serif';
  let rankColor: string;
  if (isRed) {
    rankColor = TILE_RED;
  } else {
    rankColor = suit === 'Wan' ? TILE_INK : SUIT_COLOR[suit];
  }
  ctx.fillStyle = rankColor;
  ctx.fillText(String(rank), TILE_CENTER_X, SUITED_STYLE_ART.numbersRankY);
  ctx.font = '700 26px "PingFang SC", sans-serif';
  ctx.fillStyle = isRed ? TILE_RED : SUIT_COLOR[suit];
  ctx.fillText(SUIT_CHAR[suit], TILE_CENTER_X, SUITED_STYLE_ART.numbersSuitY);
  if (isRed) {
    ctx.beginPath();
    ctx.arc(SUITED_STYLE_ART.redDotX, SUITED_STYLE_ART.redDotY, SUITED_STYLE_ART.redDotR, 0, FULL_CIRCLE_RAD);
    ctx.fillStyle = TILE_RED;
    ctx.fill();
  }
}

export function drawTileFaceVector(
  ctx: CanvasRenderingContext2D,
  kind: TileKind,
  style: TileFaceStyle,
): void {
  if (style === 'numbers') {
    drawNumbersStyle(ctx, kind);
    return;
  }
  if ('Suited' in kind) {
    const { suit, rank, red } = kind.Suited;
    const isRed = red === true;
    if (suit === 'Wan') {
      drawWanFace(ctx, rank, isRed);
    } else if (suit === 'Tong') {
      drawTongFace(ctx, rank, isRed);
    } else {
      drawTiaoFace(ctx, rank, isRed);
    }
    if (style === 'corner') {
      drawSuitBadge(ctx, suit, rank, isRed);
    }
    return;
  }
  drawHonorOrBonusFace(ctx, kind);
}

export interface TileArtCache {
  getTileBitmap(kind: TileKind, style: TileFaceStyle, dpr: number): HTMLCanvasElement | null;
  clear(): void;
}

export function createTileArtCache(): TileArtCache {
  const cache = new Map<string, HTMLCanvasElement>();

  return {
    getTileBitmap: (kind: TileKind, style: TileFaceStyle, dpr: number) => {
      if (typeof document === 'undefined') {
        return null;
      }
      const scale = Math.max(1, Math.min(MAX_RENDER_DPR, Math.round(dpr * 2) / 2));
      const key = `${tileKindCacheKey(kind)}:${style}:${String(scale)}`;
      const cached = cache.get(key);
      if (cached !== undefined) {
        return cached;
      }
      const canvas = document.createElement('canvas');
      canvas.width = Math.round(TILE_CANVAS_W * scale);
      canvas.height = Math.round(TILE_CANVAS_H * scale);
      const ctx = canvas.getContext('2d');
      if (ctx === null) {
        return null;
      }
      ctx.scale(scale, scale);
      drawTileFaceVector(ctx, kind, style);
      cache.set(key, canvas);
      return canvas;
    },
    clear: () => {
      cache.clear();
    },
  };
}
