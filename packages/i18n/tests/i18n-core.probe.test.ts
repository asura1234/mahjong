import { describe, expect, it } from 'vitest';

import {
  createMahjongI18n,
  formatTableNotice,
  getTileDisplayName,
} from '../src/index.js';

describe('i18n core contract probes', () => {
  it('localizes_all_engine_payment_transfer_reasons_in_chinese_locales', () => {
    const enginePaymentReasons = [
      'Deposit',
      'DepositRefund',
      'AnimalPairBonus',
      'OpeningHandBonus',
      'PostWinFlip',
      'Other',
    ] as const;

    for (const locale of ['zh-Hans', 'zh-Hant'] as const) {
      const i18n = createMahjongI18n(locale);
      for (const variant of enginePaymentReasons) {
        const key = `settlement.transferReason.${variant}`;
        expect(i18n.exists(key), `Missing ${key} in ${locale}`).toBe(true);
        expect(i18n.t(key, { defaultValue: variant })).not.toBe(variant);
      }
    }
  });

  it('does_not_hardcode_four_seat_200_bean_split_in_violation_notices', () => {
    for (const locale of ['zh-Hans', 'zh-Hant'] as const) {
      const i18n = createMahjongI18n(locale);
      const noticeText = formatTableNotice(
        { kind: 'violation', code: 'WRONG_PONG', recovery: 'ForfeitClaim' },
        i18n,
      );
      expect(
        noticeText,
        `Hardcoded 4-seat 200-bean split in ${locale}: "${String(noticeText)}"`,
      ).not.toContain('200');
    }
  });

  it('localizes_flower_and_animal_tile_names_in_chinese_locales', () => {
    expect(getTileDisplayName({ Flower: 'Spring' }, 'zh-Hans')).not.toBe('Spring');
    expect(getTileDisplayName({ Flower: 'Spring' }, 'zh-Hant')).not.toBe('Spring');
    expect(getTileDisplayName({ Animal: 'Cat' }, 'zh-Hans')).not.toBe('Cat');
    expect(getTileDisplayName({ Animal: 'Cat' }, 'zh-Hant')).not.toBe('Cat');
  });

  it('uses_korean_script_for_red_five_and_joker_tiles', () => {
    expect(getTileDisplayName({ Suited: { suit: 'Wan', rank: 5, red: true } }, 'ko')).not.toContain(
      '赤',
    );
    expect(getTileDisplayName({ Joker: 'General' }, 'ko')).not.toBe('百搭');
  });
});
