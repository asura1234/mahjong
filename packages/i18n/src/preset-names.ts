import type { LocaleCode } from '@mahjong/ui-contract';

type PresetNameTuple = readonly [
  zhHans: string,
  zhHant: string,
  en: string,
  ja: string,
  ko: string,
];

const PRESET_NAMES: Readonly<Record<string, PresetNameTuple>> = {
  'sichuan-xuezhan': ['四川血战到底', '四川血戰到底', 'Sichuan Blood Battle', '四川血戦到底', '쓰촨 혈전도저'],
  'sichuan-xueliu': ['四川血流成河', '四川血流成河', 'Sichuan Flowing River', '四川血流成河', '쓰촨 혈류성하'],
  'sichuan-hongzhong': ['四川红中麻将', '四川紅中麻將', 'Sichuan Red Dragon', '四川紅中麻雀', '쓰촨 홍중 마작'],
  'mcr-144': ['国标麻将', '國標麻將', 'Chinese Official (144)', '国標麻雀 (144枚)', '국표 마작 (144장)'],
  'mcr-botzone-136': ['国标竞赛规则', '國標競賽規則', 'Competition Official (136)', '競技国標麻雀 (136枚)', '경기 국표 마작 (136장)'],
  'hong-kong-qingzhang': ['香港清章', '香港清章', 'Hong Kong Old Style', '香港麻雀', '홍콩 마작'],
  'taiwan-16': ['台湾十六张', '台灣十六張', 'Taiwanese 16-Tile', '台湾十六張麻雀', '대만 16장 마작'],
  'riichi-wrc-2025': ['日本四人立直', '日本四人立直', 'Japanese Riichi (4P)', '日本四人立直', '일본 4인 리치'],
  'riichi-red-five': ['日本四人立直（赤宝牌）', '日本四人立直（赤寶牌）', 'Japanese Riichi (Red Fives)', '日本四人立直（赤ドラ）', '일본 4인 리치 (적도라)'],
  'sanma-nuki': ['日本三人麻将（拔北）', '日本三人麻將（拔北）', 'Japanese 3-Player (Nukidora)', '日本三人麻雀（抜きドラ）', '일본 3인 마작 (북빼기)'],
  'sanma-kita': ['日本三人麻将（在手北）', '日本三人麻將（在手北）', 'Japanese 3-Player (Hand North)', '日本三人麻雀（在手北）', '일본 3인 마작 (수패 북)'],
  'guangdong-jipinghu': ['广东鸡平胡', '廣東雞平胡', 'Guangdong Ji-Ping-Hu', '広東鶏平胡', '광둥 계평호'],
  'guangdong-tuidaohu': ['广东推倒胡', '廣東推倒胡', 'Guangdong Tui-Dao-Hu', '広東推倒胡', '광둥 추도호'],
  'guangdong-100': ['广东一百张', '廣東一百張', 'Guangdong 100-Tile', '広東100枚麻雀', '광둥 100장 마작'],
  'guangdong-huizhou': ['广东惠州麻将', '廣東惠州麻將', 'Huizhou Mahjong', '広東恵州麻雀', '광둥 혜주 마작'],
  'guangdong-hongzhong-wang': ['广东红中王', '廣東紅中王', 'Guangdong Red Dragon King', '広東紅中王', '광둥 홍중왕'],
  'wuhan-kaikoufan': ['武汉开口翻', '武漢開口翻', 'Wuhan Open-Meld', '武漢開口翻', '우한 개구번'],
  'wuhan-qipi-silai': ['武汉七皮四赖', '武漢七皮四賴', 'Wuhan Seven-Pi Four-Lai', '武漢七皮四頼', '우한 칠피사뢰'],
  'wuhan-hongzhong-gang': ['武汉红中杠', '武漢紅中槓', 'Wuhan Red-Dragon Kong', '武漢紅中槓', '우한 홍중깡'],
  'wuhan-hongzhong-facai-gang': ['武汉红中发财杠', '武漢紅中發財槓', 'Wuhan Red-Green Kong', '武漢紅中発財槓', '우한 홍중발재깡'],
  'hubei-kawuxing': ['湖北卡五星（襄阳）', '湖北卡五星（襄陽）', 'Hubei Ka-Wu-Xing (Xiangyang)', '湖北カ五星（襄陽）', '후베이 카오성 (샹양)'],
  'kawuxing-xiaogan': ['孝感卡五星', '孝感卡五星', 'Xiaogan Ka-Wu-Xing', '孝感カ五星', '샤오간 카오성'],
  'kawuxing-suizhou': ['随州卡五星', '隨州卡五星', 'Suizhou Ka-Wu-Xing', '随州カ五星', '쑤이저우 카오성'],
  'kawuxing-shiyan': ['十堰卡五星', '十堰卡五星', 'Shiyan Ka-Wu-Xing', '十堰カ五星', '스옌 카오성'],
  'kawuxing-yicheng': ['宜城卡五星', '宜城卡五星', 'Yicheng Ka-Wu-Xing', '宜城カ五星', '이청 카오성'],
  changsha: ['长沙麻将', '長沙麻將', 'Changsha Mahjong', '長沙麻雀', '창사 마작'],
  'hunan-hongzhong': ['湖南红中麻将', '湖南紅中麻將', 'Hunan Red Dragon', '湖南紅中麻雀', '후난 홍중 마작'],
  'hunan-zhuanzhuan': ['湖南转转麻将', '湖南轉轉麻將', 'Hunan Zhuan-Zhuan', '湖南転々麻雀', '후난 전전 마작'],
  'dazhong-jj': ['大众麻将', '大眾麻將', 'Popular Chinese Mahjong', '大衆麻雀', '대중 마작'],
  jilin: ['吉林麻将', '吉林麻將', 'Jilin Mahjong', '吉林麻雀', '지린 마작'],
  'shanghai-qiaoma': ['上海敲麻', '上海敲麻', 'Shanghai Qiao-Ma', '上海敲麻', '상하이 차오마'],
  'shanghai-baida': ['上海百搭', '上海百搭', 'Shanghai Wildcard', '上海百搭', '상하이 백탑'],
  'shanghai-qinghunpeng': ['上海清混碰', '上海清混碰', 'Shanghai Flush & Pong', '上海清混碰', '상하이 청혼펑'],
  'guiyang-shangji': ['贵阳捉鸡（上鸡）', '貴陽捉雞（上雞）', 'Guiyang Catch Chicken (Upper)', '貴陽捉鶏（上鶏）', '구이양 착계 (상계)'],
  'guiyang-shangxiaji': ['贵阳捉鸡（上下鸡）', '貴陽捉雞（上下雞）', 'Guiyang Catch Chicken (Dual)', '貴陽捉鶏（上下鶏）', '구이양 착계 (상하계)'],
  'hangzhou-white': ['杭州麻将（固定财神）', '杭州麻將（固定財神）', 'Hangzhou (Fixed White Wild)', '杭州麻雀（固定財神）', '항저우 마작 (고정 재신)'],
  'hangzhou-flip': ['杭州麻将（翻财神）', '杭州麻將（翻財神）', 'Hangzhou (Flipped Wild)', '杭州麻雀（翻財神）', '항저우 마작 (뒤집기 재신)'],
  shenyang: ['沈阳麻将', '瀋陽麻將', 'Shenyang Mahjong', '瀋陽麻雀', '선양 마작'],
  nanjing: ['南京麻将', '南京麻將', 'Nanjing Mahjong', '南京麻雀', '난징 마작'],
  nanchang: ['南昌麻将', '南昌麻將', 'Nanchang Mahjong', '南昌麻雀', '난창 마작'],
  fuzhou: ['福州麻将', '福州麻將', 'Fuzhou Mahjong', '福州麻雀', '푸저우 마작'],
  'ningbo-three': ['宁波三百搭', '寧波三百搭', 'Ningbo Three-Wildcard', '寧波三百搭', '닝보 삼백탑'],
  'ningbo-seven': ['宁波七百搭', '寧波七百搭', 'Ningbo Seven-Wildcard', '寧波七百搭', '닝보 칠백탑'],
  'ningbo-xueliu-seven': ['宁波血流七百搭', '寧波血流七百搭', 'Ningbo Flowing Seven-Wildcard', '寧波血流七百搭', '닝보 혈류 칠백탑'],
  harbin: ['哈尔滨麻将', '哈爾濱麻將', 'Harbin Mahjong', 'ハルビン麻雀', '하얼빈 마작'],
  singapore: ['新加坡麻将', '新加坡麻將', 'Singapore Mahjong', 'シンガポール麻雀', '싱가포르 마작'],
  'malaysia-3p': ['马来西亚三人麻将', '馬來西亞三人麻將', 'Malaysian 3-Player Mahjong', 'マレーシア三人麻雀', '말레이시아 3인 마작'],
  'vietnam-160': ['越南麻将', '越南麻將', 'Vietnamese Mahjong', 'ベトナム麻雀', '베트남 마작'],
};

function pickLocaleName(entry: PresetNameTuple, locale: LocaleCode): string {
  switch (locale) {
    case 'zh-Hans':
      return entry[0];
    case 'zh-Hant':
      return entry[1];
    case 'en':
      return entry[2];
    case 'ja':
      return entry[3];
    case 'ko':
      return entry[4];
  }
}

export function getPresetDisplayName(
  presetId: string,
  fallbackName: string,
  locale: LocaleCode = 'zh-Hans',
): string {
  const entry = PRESET_NAMES[presetId];
  if (entry === undefined) {
    return fallbackName;
  }
  return pickLocaleName(entry, locale);
}

export function getAllLocalizedPresetNames(): readonly string[] {
  const all: string[] = [];
  for (const tuple of Object.values(PRESET_NAMES)) {
    all.push(...tuple);
  }
  return all;
}
