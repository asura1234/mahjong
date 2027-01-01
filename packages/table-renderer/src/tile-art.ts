import type { Suit, TileFaceStyle, TileKind } from '@mahjong/ui-contract';

import {
  HONOR_ART,
  MAX_RENDER_DPR,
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
const WIND_CHAR: Readonly<Record<string, string>> = {
  East: '東',
  South: '南',
  West: '西',
  North: '北',
};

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
    ctx.fillText(WIND_CHAR[kind.Wind] ?? '北', TILE_CENTER_X, HONOR_ART.windY);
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
  ctx.font = '900 32px "Kaiti SC", serif';
  ctx.fillStyle = TILE_GOLD;
  ctx.fillText('百搭', TILE_CENTER_X, TILE_CENTER_Y);
}

function drawSuitBadge(ctx: CanvasRenderingContext2D, suit: Suit, rank: number, red: boolean): void {
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(
      HONOR_ART.badgePillX,
      HONOR_ART.badgePillY,
      HONOR_ART.badgePillW,
      HONOR_ART.badgePillH,
      HONOR_ART.badgePillR,
    );
  } else {
    ctx.rect(
      HONOR_ART.badgePillX,
      HONOR_ART.badgePillY,
      HONOR_ART.badgePillW,
      HONOR_ART.badgePillH,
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
  ctx.fillStyle = red ? TILE_RED : SUIT_COLOR[suit];
  ctx.fillText(`${String(rank)}${SUIT_CHAR[suit]}`, HONOR_ART.badgeX, HONOR_ART.badgeY);
}

function drawNumbersStyle(ctx: CanvasRenderingContext2D, kind: TileKind): void {
  if (!('Suited' in kind)) {
    drawHonorOrBonusFace(ctx, kind);
    return;
  }
  const { suit, rank, red } = kind.Suited;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.font = '800 44px system-ui, sans-serif';
  ctx.fillStyle = red === true ? TILE_RED : SUIT_COLOR[suit];
  ctx.fillText(String(rank), TILE_CENTER_X, HONOR_ART.numbersRankY);
  ctx.font = '700 26px "PingFang SC", sans-serif';
  ctx.fillText(SUIT_CHAR[suit], TILE_CENTER_X, HONOR_ART.numbersSuitY);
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
