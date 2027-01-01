import { describe, expect, it } from 'vitest';

import { RESOURCES } from '../src/i18n.js';
import {
  createMahjongI18n,
  formatTableNotice,
  getPresetDisplayName,
  getTileDisplayName,
  LOCALE_DISPLAY_NAMES,
  SUPPORTED_LOCALES,
} from '../src/index.js';
import { getAllLocalizedPresetNames } from '../src/preset-names.js';

const FORBIDDEN_COPY_PATTERNS: readonly RegExp[] = [
  /\bAI\b/i,
  /人工智能/,
  /人工智慧/,
  /人工知能/,
  /인공지능/,
  /\b(?:LLM|WASM|IPC|JSONL|GPT|Claude|DeepSeek|Gemini|AlphaGo|Suphx|Mortal|Botzone)\b/i,
];

function collectStrings(value: unknown, pathPrefix = ''): { path: string; text: string }[] {
  if (typeof value === 'string') {
    return [{ path: pathPrefix, text: value }];
  }
  if (value !== null && typeof value === 'object') {
    const results: { path: string; text: string }[] = [];
    for (const [key, entry] of Object.entries(value)) {
      results.push(...collectStrings(entry, pathPrefix.length > 0 ? `${pathPrefix}.${key}` : key));
    }
    return results;
  }
  return [];
}

describe('i18n locales and forbidden copy checks', () => {
  it('supports all 5 offline locales with zero forbidden copy', () => {
    expect(SUPPORTED_LOCALES).toEqual(['zh-Hans', 'zh-Hant', 'en', 'ja', 'ko']);
    for (const locale of SUPPORTED_LOCALES) {
      expect(LOCALE_DISPLAY_NAMES[locale].length).toBeGreaterThan(0);
      const strings = collectStrings(RESOURCES[locale].translation);
      expect(strings.length).toBeGreaterThan(40);
      for (const { path, text } of strings) {
        for (const pattern of FORBIDDEN_COPY_PATTERNS) {
          expect(
            pattern.test(text),
            `Forbidden copy matched ${String(pattern)} in ${locale}:${path} = "${text}"`,
          ).toBe(false);
        }
      }
    }
  });

  it('initializes i18next offline and formats tile names across locales', async () => {
    const i18n = createMahjongI18n('zh-Hans');
    expect(i18n.t('home.startMatch')).toBe('开始对局');
    await i18n.changeLanguage('en');
    expect(i18n.t('home.startMatch')).toBe('Start Match');

    expect(getTileDisplayName({ Suited: { suit: 'Wan', rank: 5 } }, 'zh-Hans')).toBe('五万');
    expect(getTileDisplayName({ Suited: { suit: 'Wan', rank: 5, red: true } }, 'zh-Hans')).toBe('赤五万');
    expect(getTileDisplayName({ Suited: { suit: 'Wan', rank: 10 } }, 'zh-Hans')).toBe('10万');
    expect(getTileDisplayName({ Suited: { suit: 'Tong', rank: 5, red: true } }, 'en')).toBe('Red 5p');
    expect(getTileDisplayName({ Suited: { suit: 'Wan', rank: 5, red: true } }, 'ko')).toBe('적5만');
    expect(getTileDisplayName({ Suited: { suit: 'Tiao', rank: 9 } }, 'ko')).toBe('9삭');
    expect(getTileDisplayName({ Wind: 'East' }, 'zh-Hans')).toBe('东风');
    expect(getTileDisplayName({ Dragon: 'Red' }, 'zh-Hant')).toBe('紅中');
    expect(getTileDisplayName({ Flower: 'Spring' }, 'en')).toBe('Spring');
    expect(getTileDisplayName({ Flower: 'Spring' }, 'zh-Hans')).toBe('春');
    expect(getTileDisplayName({ Flower: { Extra: 2 } }, 'zh-Hans')).toBe('花牌 3');
    expect(getTileDisplayName({ Animal: 'Cat' }, 'en')).toBe('Cat');
    expect(getTileDisplayName({ Animal: 'Cat' }, 'zh-Hans')).toBe('猫');
    expect(getTileDisplayName({ Joker: 'General' }, 'zh-Hans')).toBe('百搭');
    expect(getTileDisplayName({ Joker: 'General' }, 'en')).toBe('Joker');
    expect(getTileDisplayName({ Joker: 'General' }, 'ko')).toBe('백탑');
    expect(i18n.t('replay.branches', { count: 1 })).toBe('1 branch');
    expect(i18n.t('replay.branches', { count: 3 })).toBe('3 branches');
    expect(i18n.t('settings.promptsDesc')).toBe('Turn off to hide legal call highlights for realistic practice');
    const jaI18n = createMahjongI18n('ja');
    expect(jaI18n.t('home.handPractice')).toBe('牌姿練習');
  });

  it('localizes all 48 preset names with zero forbidden copy and formats violations/errors', () => {
    const allNames = getAllLocalizedPresetNames();
    expect(allNames.length).toBe(48 * 5);
    for (const name of allNames) {
      for (const pattern of FORBIDDEN_COPY_PATTERNS) {
        expect(pattern.test(name), `Forbidden copy in preset name "${name}"`).toBe(false);
      }
    }
    expect(getPresetDisplayName('sichuan-xuezhan', 'fallback', 'en')).toBe('Sichuan Blood Battle');
    expect(getPresetDisplayName('sichuan-xuezhan', 'fallback', 'zh-Hant')).toBe('四川血戰到底');
    expect(getPresetDisplayName('sichuan-xuezhan', 'fallback', 'ja')).toBe('四川血戦到底');
    expect(getPresetDisplayName('sichuan-xuezhan', 'fallback', 'ko')).toBe('쓰촨 혈전도저');
    expect(getPresetDisplayName('mcr-botzone-136', 'fallback')).toBe('国标竞赛规则');
    expect(getPresetDisplayName('unknown-preset', 'Custom Name', 'ja')).toBe('Custom Name');

    const i18n = createMahjongI18n('zh-Hans');
    expect(formatTableNotice(null, i18n)).toBeNull();
    expect(formatTableNotice({ kind: 'violation', code: 'wrong_pong', recovery: 'ForfeitClaim' }, i18n)).toContain('错碰');
    expect(formatTableNotice({ kind: 'violation', code: 'wrong_chi', recovery: 'ForfeitClaim' }, i18n)).toContain('错吃');
    expect(formatTableNotice({ kind: 'violation', code: '错吃', recovery: 'ForfeitClaim' }, i18n)).toContain('错吃');
    expect(formatTableNotice({ kind: 'violation', code: 'WRONG_CHI', recovery: 'ForfeitClaim' }, i18n)).toContain('错吃');
    expect(formatTableNotice({ kind: 'violation', code: 'missed_discard', recovery: 'RetrySameObligation' }, i18n)).toContain('漏打');
    expect(formatTableNotice({ kind: 'violation', code: 'unknown_code' }, i18n)).toContain('600');
    expect(formatTableNotice({ kind: 'error', code: 'impossible_action', ruleId: 'ding_que' }, i18n)).toContain('定缺');
    expect(formatTableNotice({ kind: 'error', code: 'auto_sort_locked' }, i18n)).toContain('自动理牌');
    expect(formatTableNotice({ kind: 'error', code: 'stale_decision' }, i18n)).toContain('状态已更新');
    expect(formatTableNotice({ kind: 'error', code: 'unmapped_code', ruleId: 'unmapped_rule' }, i18n)).toContain('重试');

    for (const locale of SUPPORTED_LOCALES) {
      const locI18n = createMahjongI18n(locale);
      const chiMsg = formatTableNotice({ kind: 'violation', code: '错吃' }, locI18n);
      const autoSortMsg = formatTableNotice({ kind: 'error', code: 'auto_sort_locked' }, locI18n);
      expect(chiMsg).not.toBeNull();
      expect(autoSortMsg).not.toBeNull();
      expect(chiMsg).not.toBe(formatTableNotice({ kind: 'violation', code: 'unknown_code' }, locI18n));
      expect(autoSortMsg).not.toBe(formatTableNotice({ kind: 'error', code: 'generic' }, locI18n));
    }
  });
});
