import type { TileFaceStyle, TileKind } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { drawTileFaceVector } from '../src/tile-art.js';

interface RecordedDrawOp {
  readonly op: string;
  readonly args: readonly unknown[];
  readonly fillStyle: string;
  readonly strokeStyle: string;
  readonly font: string;
  readonly lineWidth: number;
}

function recordTileFaceDraw(kind: TileKind, style: TileFaceStyle): readonly RecordedDrawOp[] {
  const ops: RecordedDrawOp[] = [];
  const state = {
    fillStyle: '',
    strokeStyle: '',
    font: '',
    lineWidth: 1,
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  };
  const push = (op: string, ...args: unknown[]): void => {
    ops.push({
      op,
      args,
      fillStyle: state.fillStyle,
      strokeStyle: state.strokeStyle,
      font: state.font,
      lineWidth: state.lineWidth,
    });
  };
  const noop = (): void => undefined;
  const ctx = {
    get fillStyle() {
      return state.fillStyle;
    },
    set fillStyle(value: string) {
      state.fillStyle = value;
    },
    get strokeStyle() {
      return state.strokeStyle;
    },
    set strokeStyle(value: string) {
      state.strokeStyle = value;
    },
    get font() {
      return state.font;
    },
    set font(value: string) {
      state.font = value;
    },
    get lineWidth() {
      return state.lineWidth;
    },
    set lineWidth(value: number) {
      state.lineWidth = value;
    },
    get textAlign() {
      return state.textAlign;
    },
    set textAlign(value: string) {
      state.textAlign = value;
    },
    get textBaseline() {
      return state.textBaseline;
    },
    set textBaseline(value: string) {
      state.textBaseline = value;
    },
    get globalAlpha() {
      return state.globalAlpha;
    },
    set globalAlpha(value: number) {
      state.globalAlpha = value;
    },
    save: noop,
    restore: noop,
    translate: noop,
    rotate: noop,
    scale: noop,
    beginPath: noop,
    closePath: noop,
    moveTo: noop,
    lineTo: noop,
    quadraticCurveTo: noop,
    arc: (...args: unknown[]) => {
      push('arc', ...args);
    },
    rect: (...args: unknown[]) => {
      push('rect', ...args);
    },
    roundRect: (...args: unknown[]) => {
      push('roundRect', ...args);
    },
    fill: () => {
      push('fill');
    },
    stroke: () => {
      push('stroke');
    },
    fillRect: (...args: unknown[]) => {
      push('fillRect', ...args);
    },
    strokeRect: (...args: unknown[]) => {
      push('strokeRect', ...args);
    },
    fillText: (...args: unknown[]) => {
      push('fillText', ...args);
    },
  } as unknown as CanvasRenderingContext2D;

  drawTileFaceVector(ctx, kind, style);
  return ops;
}

describe('tile-art visual distinctness for playable variants', () => {
  it('distinguishes red five Wan from normal five Wan in numbers tile face style', () => {
    const normalFiveWan = recordTileFaceDraw(
      { Suited: { suit: 'Wan', rank: 5, red: false } },
      'numbers',
    );
    const redFiveWan = recordTileFaceDraw(
      { Suited: { suit: 'Wan', rank: 5, red: true } },
      'numbers',
    );

    expect(redFiveWan).not.toEqual(normalFiveWan);
  });

  it('distinguishes different JokerSlot variants when rendering tile faces', () => {
    const tongWildcard = recordTileFaceDraw({ Joker: { Specific: 1 } }, 'traditional');
    const mandatoryDaiHoaBonus = recordTileFaceDraw({ Joker: { Specific: 7 } }, 'traditional');
    const wanRestricted = recordTileFaceDraw({ Joker: { SuitRestricted: 'Wan' } }, 'traditional');
    const generalJoker = recordTileFaceDraw({ Joker: 'General' }, 'traditional');

    expect(tongWildcard).not.toEqual(mandatoryDaiHoaBonus);
    expect(wanRestricted).not.toEqual(generalJoker);
  });
});
