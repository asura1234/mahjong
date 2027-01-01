import type { Animal, Dragon, Flower, LocaleCode, Suit, TileKind, Wind } from '@mahjong/ui-contract';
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

const WIND_LABELS: Readonly<Record<LocaleCode, Readonly<Record<Wind, string>>>> = {
  'zh-Hans': { East: '东风', South: '南风', West: '西风', North: '北风' },
  'zh-Hant': { East: '東風', South: '南風', West: '西風', North: '北風' },
  en: { East: 'East', South: 'South', West: 'West', North: 'North' },
  ja: { East: '東', South: '南', West: '西', North: '北' },
  ko: { East: '동', South: '남', West: '서', North: '북' },
};

const DRAGON_LABELS: Readonly<Record<LocaleCode, Readonly<Record<Dragon, string>>>> = {
  'zh-Hans': { Red: '红中', Green: '发财', White: '白板' },
  'zh-Hant': { Red: '紅中', Green: '發財', White: '白板' },
  en: { Red: 'Red Dragon', Green: 'Green Dragon', White: 'White Dragon' },
  ja: { Red: '中', Green: '發', White: '白' },
  ko: { Red: '중', Green: '발', White: '백' },
};

type NamedFlower = Exclude<Flower, { readonly Extra: number }>;

const FLOWER_LABELS: Readonly<Record<LocaleCode, Readonly<Record<NamedFlower, string>>>> = {
  'zh-Hans': { Spring: '春', Summer: '夏', Autumn: '秋', Winter: '冬', Plum: '梅', Orchid: '兰', Bamboo: '竹', Chrysanthemum: '菊' },
  'zh-Hant': { Spring: '春', Summer: '夏', Autumn: '秋', Winter: '冬', Plum: '梅', Orchid: '蘭', Bamboo: '竹', Chrysanthemum: '菊' },
  en: { Spring: 'Spring', Summer: 'Summer', Autumn: 'Autumn', Winter: 'Winter', Plum: 'Plum', Orchid: 'Orchid', Bamboo: 'Bamboo', Chrysanthemum: 'Chrysanthemum' },
  ja: { Spring: '春', Summer: '夏', Autumn: '秋', Winter: '冬', Plum: '梅', Orchid: '蘭', Bamboo: '竹', Chrysanthemum: '菊' },
  ko: { Spring: '봄', Summer: '여름', Autumn: '가을', Winter: '겨울', Plum: '매화', Orchid: '난초', Bamboo: '대나무', Chrysanthemum: '국화' },
};

const EXTRA_FLOWER_PREFIX: Readonly<Record<LocaleCode, string>> = {
  'zh-Hans': '花牌 ',
  'zh-Hant': '花牌 ',
  en: 'Flower ',
  ja: '花牌 ',
  ko: '화패 ',
};

const ANIMAL_LABELS: Readonly<Record<LocaleCode, Readonly<Record<Animal, string>>>> = {
  'zh-Hans': { Cat: '猫', Rat: '鼠', Rooster: '鸡', Centipede: '蜈蚣' },
  'zh-Hant': { Cat: '貓', Rat: '鼠', Rooster: '雞', Centipede: '蜈蚣' },
  en: { Cat: 'Cat', Rat: 'Rat', Rooster: 'Rooster', Centipede: 'Centipede' },
  ja: { Cat: '猫', Rat: '鼠', Rooster: '鶏', Centipede: '百足' },
  ko: { Cat: '고양이', Rat: '쥐', Rooster: '닭', Centipede: '지네' },
};

const RED_PREFIX: Readonly<Record<LocaleCode, string>> = {
  'zh-Hans': '赤',
  'zh-Hant': '赤',
  en: 'Red ',
  ja: '赤',
  ko: '적',
};

const JOKER_LABELS: Readonly<Record<LocaleCode, string>> = {
  'zh-Hans': '百搭',
  'zh-Hant': '百搭',
  en: 'Joker',
  ja: '百搭',
  ko: '백탑',
};

function formatSuitedTile(
  suited: { readonly suit: Suit; readonly rank: number; readonly red?: boolean },
  locale: LocaleCode,
): string {
  const suitLabel = SUIT_LABELS[locale][suited.suit];
  const redPrefix = suited.red === true ? RED_PREFIX[locale] : '';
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
    return WIND_LABELS[locale][kind.Wind];
  }
  if ('Dragon' in kind) {
    return DRAGON_LABELS[locale][kind.Dragon];
  }
  if ('Flower' in kind) {
    return typeof kind.Flower === 'string'
      ? FLOWER_LABELS[locale][kind.Flower]
      : `${EXTRA_FLOWER_PREFIX[locale]}${String(kind.Flower.Extra + 1)}`;
  }
  if ('Animal' in kind) {
    return ANIMAL_LABELS[locale][kind.Animal];
  }
  return JOKER_LABELS[locale];
}
