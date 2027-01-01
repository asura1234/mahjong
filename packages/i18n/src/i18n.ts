import type { LocaleCode, Suit, TileKind } from '@mahjong/ui-contract';
import i18next, { type i18n as I18nInstance } from 'i18next';
import { initReactI18next } from 'react-i18next';

import { en } from './locales/en.js';
import { ja } from './locales/ja.js';
import { ko } from './locales/ko.js';
import { zhHans } from './locales/zh-Hans.js';
import { zhHant } from './locales/zh-Hant.js';

export const SUPPORTED_LOCALES: readonly LocaleCode[] = [
  'zh-Hans',
  'zh-Hant',
  'en',
  'ja',
  'ko',
];

export const LOCALE_DISPLAY_NAMES: Readonly<Record<LocaleCode, string>> = {
  'zh-Hans': '简体中文',
  'zh-Hant': '繁體中文',
  en: 'English',
  ja: '日本語',
  ko: '한국어',
};

export const RESOURCES = {
  'zh-Hans': { translation: zhHans },
  'zh-Hant': { translation: zhHant },
  en: { translation: en },
  ja: { translation: ja },
  ko: { translation: ko },
} as const;

export const FORBIDDEN_COPY_PATTERNS: readonly RegExp[] = [
  /\bAI\b/i,
  /人工智能/,
  /人工智慧/,
  /人工知能/,
  /인공지능/,
  /\b(?:LLM|WASM|IPC|JSONL|GPT|Claude|DeepSeek|Gemini|AlphaGo|Suphx|Mortal|Botzone)\b/i,
];

export type MahjongI18n = I18nInstance;

export function createMahjongI18n(initialLocale: LocaleCode = 'zh-Hans'): I18nInstance {
  const instance = i18next.createInstance();
  void instance.use(initReactI18next).init({
    lng: initialLocale,
    fallbackLng: 'zh-Hans',
    resources: RESOURCES,
    interpolation: { escapeValue: false },
    initAsync: false,
    showSupportNotice: false,
  });
  return instance;
}

const ZH_NUMERALS = ['一', '二', '三', '四', '五', '六', '七', '八', '九'] as const;

const SUIT_LABELS: Readonly<Record<LocaleCode, Readonly<Record<Suit, string>>>> = {
  'zh-Hans': { Wan: '万', Tong: '筒', Tiao: '条' },
  'zh-Hant': { Wan: '萬', Tong: '筒', Tiao: '條' },
  en: { Wan: 'm', Tong: 'p', Tiao: 's' },
  ja: { Wan: '萬', Tong: '筒', Tiao: '索' },
  ko: { Wan: '만', Tong: '통', Tiao: '삭' },
};

const WIND_LABELS: Readonly<Record<LocaleCode, Readonly<Record<string, string>>>> = {
  'zh-Hans': { East: '东风', South: '南风', West: '西风', North: '北风' },
  'zh-Hant': { East: '東風', South: '南風', West: '西風', North: '北風' },
  en: { East: 'East', South: 'South', West: 'West', North: 'North' },
  ja: { East: '東', South: '南', West: '西', North: '北' },
  ko: { East: '동', South: '남', West: '서', North: '북' },
};

const DRAGON_LABELS: Readonly<Record<LocaleCode, Readonly<Record<string, string>>>> = {
  'zh-Hans': { Red: '红中', Green: '发财', White: '白板' },
  'zh-Hant': { Red: '紅中', Green: '發財', White: '白板' },
  en: { Red: 'Red Dragon', Green: 'Green Dragon', White: 'White Dragon' },
  ja: { Red: '中', Green: '發', White: '白' },
  ko: { Red: '중', Green: '발', White: '백' },
};

function formatSuitedTile(
  suited: { readonly suit: Suit; readonly rank: number; readonly red?: boolean },
  locale: LocaleCode,
): string {
  const suitLabel = SUIT_LABELS[locale][suited.suit];
  let redPrefix = '';
  if (suited.red === true) {
    redPrefix = locale === 'en' ? 'Red ' : '赤';
  }
  if (locale === 'en' || locale === 'ko') {
    return `${redPrefix}${String(suited.rank)}${suitLabel}`;
  }
  const numeral = ZH_NUMERALS[suited.rank - 1] ?? String(suited.rank);
  return `${redPrefix}${numeral}${suitLabel}`;
}

export function getTileDisplayName(kind: TileKind, locale: LocaleCode = 'zh-Hans'): string {
  if ('Suited' in kind) {
    return formatSuitedTile(kind.Suited, locale);
  }
  if ('Wind' in kind) {
    return WIND_LABELS[locale][kind.Wind] ?? kind.Wind;
  }
  if ('Dragon' in kind) {
    return DRAGON_LABELS[locale][kind.Dragon] ?? kind.Dragon;
  }
  if ('Flower' in kind) {
    return typeof kind.Flower === 'string' ? kind.Flower : `Flower ${String(kind.Flower.Extra + 1)}`;
  }
  if ('Animal' in kind) {
    return kind.Animal;
  }
  return locale === 'en' ? 'Joker' : '百搭';
}

export { en, ja, ko, zhHans, zhHant };
