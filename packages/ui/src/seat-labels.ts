import type { LocaleCode } from '@mahjong/ui-contract';

import { SEAT_COUNT_3 } from './constants.js';

export type SeatVisualPosition = 'bottom' | 'right' | 'top' | 'left';

export function getSeatVisualPosition(seat: number, seatCount: number): SeatVisualPosition {
  if (seat === 0) {
    return 'bottom';
  }
  if (seat === 1) {
    return 'right';
  }
  if (seat === 2 && seatCount !== SEAT_COUNT_3) {
    return 'top';
  }
  return 'left';
}

export function getSeatNameKey(
  seat: number,
  seatCount: number,
): 'setup.names.self' | 'setup.names.right' | 'setup.names.across' | 'setup.names.left' {
  const pos = getSeatVisualPosition(seat, seatCount);
  if (pos === 'bottom') {
    return 'setup.names.self';
  }
  if (pos === 'right') {
    return 'setup.names.right';
  }
  if (pos === 'top') {
    return 'setup.names.across';
  }
  return 'setup.names.left';
}

export function resolveUiLocale(language: string): LocaleCode {
  if (
    language === 'zh-Hans' ||
    language === 'zh-Hant' ||
    language === 'en' ||
    language === 'ja' ||
    language === 'ko'
  ) {
    return language;
  }
  return 'zh-Hans';
}
