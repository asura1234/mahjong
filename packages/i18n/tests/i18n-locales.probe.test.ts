import { describe, expect, it } from 'vitest';

import { createMahjongI18n, formatTableNotice } from '../src/index.js';

const REVIEWED_LOCALES = ['en', 'ja', 'ko'] as const;

const ENGINE_EMITTED_PAYMENT_REASONS = [
  'Deposit',
  'DepositRefund',
  'AnimalPairBonus',
  'OpeningHandBonus',
  'Other',
] as const;

const VIOLATION_CODES = [
  'wrong_pong',
  'wrong_kong',
  'wrong_chi',
  'false_win',
  'missed_discard',
  'unknown_code',
] as const;

describe('en/ja/ko locale contract probes', () => {
  it('localizes all engine-emitted settlement PaymentReason variants in en, ja, and ko', () => {
    const missing: string[] = [];
    for (const locale of REVIEWED_LOCALES) {
      const i18n = createMahjongI18n(locale);
      for (const reason of ENGINE_EMITTED_PAYMENT_REASONS) {
        const key = `settlement.transferReason.${reason}`;
        if (!i18n.exists(key, { lng: locale })) {
          missing.push(`${locale}:${reason}`);
        }
      }
    }
    expect(missing).toEqual([]);
  });

  it('does not hardcode the 4-player 200-bean per-seat split in seat-count-agnostic violation copy', () => {
    const hardcoded: string[] = [];
    for (const locale of REVIEWED_LOCALES) {
      const i18n = createMahjongI18n(locale);
      for (const code of VIOLATION_CODES) {
        const notice = formatTableNotice(
          { kind: 'violation', code, recovery: 'ForfeitClaim' },
          i18n,
        );
        expect(notice).not.toBeNull();
        if (notice?.includes('200') === true) {
          hardcoded.push(`${locale}:${code}`);
        }
      }
    }
    expect(hardcoded).toEqual([]);
  });
});
