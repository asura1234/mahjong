import { describe, expect, it } from 'vitest';

import {
  createMahjongI18n,
  FORBIDDEN_COPY_PATTERNS,
  getTileDisplayName,
  LOCALE_DISPLAY_NAMES,
  RESOURCES,
  SUPPORTED_LOCALES,
} from '../src/index.js';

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
    expect(getTileDisplayName({ Suited: { suit: 'Tiao', rank: 9 } }, 'ko')).toBe('9삭');
    expect(getTileDisplayName({ Wind: 'East' }, 'zh-Hans')).toBe('东风');
    expect(getTileDisplayName({ Wind: 'Unknown' as 'East' }, 'zh-Hans')).toBe('Unknown');
    expect(getTileDisplayName({ Dragon: 'Red' }, 'zh-Hant')).toBe('紅中');
    expect(getTileDisplayName({ Dragon: 'Unknown' as 'Red' }, 'zh-Hant')).toBe('Unknown');
    expect(getTileDisplayName({ Flower: 'Spring' }, 'en')).toBe('Spring');
    expect(getTileDisplayName({ Flower: { Extra: 2 } }, 'zh-Hans')).toBe('Flower 3');
    expect(getTileDisplayName({ Animal: 'Cat' }, 'en')).toBe('Cat');
    expect(getTileDisplayName({ Joker: 'General' }, 'zh-Hans')).toBe('百搭');
    expect(getTileDisplayName({ Joker: 'General' }, 'en')).toBe('Joker');
  });
});
