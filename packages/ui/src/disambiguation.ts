import { getTileDisplayName } from '@mahjong/i18n';
import type { Action, KongArg, LocaleCode, TileKind, TileRef } from '@mahjong/ui-contract';

type TranslateFn = (key: string) => string;

const NON_SUITED_SORT_RANK = 99;

function sortTileKinds(kinds: readonly TileKind[]): TileKind[] {
  return [...kinds].sort((a, b) => {
    const rankA = 'Suited' in a ? a.Suited.rank : NON_SUITED_SORT_RANK;
    const rankB = 'Suited' in b ? b.Suited.rank : NON_SUITED_SORT_RANK;
    return rankA - rankB;
  });
}

function formatWithTile(label: string, tile: TileKind | null, locale: LocaleCode): string {
  return tile !== null ? `${label} · ${getTileDisplayName(tile, locale)}` : label;
}

function formatKongOption(
  kong: KongArg,
  handMap: ReadonlyMap<number, TileKind>,
  offeredTile: TileKind | null,
  locale: LocaleCode,
  t: TranslateFn,
): string {
  if (kong === 'Unspecified') {
    return t('table.actions.kong');
  }
  if ('Open' in kong) {
    const tile = handMap.get(kong.Open[0]) ?? offeredTile;
    return formatWithTile(t('table.meldKind.OpenKong'), tile, locale);
  }
  if ('Concealed' in kong) {
    const tile = handMap.get(kong.Concealed[0]) ?? null;
    return formatWithTile(t('table.meldKind.ConcealedKong'), tile, locale);
  }
  if ('Added' in kong) {
    const tile = handMap.get(kong.Added[1]) ?? null;
    return formatWithTile(t('table.meldKind.AddedKong'), tile, locale);
  }
  const tile = handMap.get(kong.SpecialSingle) ?? null;
  return formatWithTile(t('table.meldKind.SpecialSingleKong'), tile, locale);
}

export function formatDisambiguationOption(
  kind: 'chooseChi' | 'chooseKong',
  option: Action,
  hand: readonly TileRef[],
  offeredTile: TileKind | null,
  locale: LocaleCode,
  t: TranslateFn,
): string {
  const handMap = new Map<number, TileKind>(hand.map((tile) => [tile.handle, tile.kind]));

  if (typeof option === 'object' && 'Chi' in option) {
    if (option.Chi !== null) {
      const resolved = option.Chi.map((handle) => handMap.get(handle)).filter(
        (tile): tile is TileKind => tile !== undefined,
      );
      if (resolved.length > 0) {
        return sortTileKinds(resolved)
          .map((tile) => getTileDisplayName(tile, locale))
          .join(' · ');
      }
    }
    return t('table.actions.chi');
  }

  if (typeof option === 'object' && 'Kong' in option) {
    return formatKongOption(option.Kong, handMap, offeredTile, locale, t);
  }

  return kind === 'chooseChi' ? t('table.actions.chi') : t('table.actions.kong');
}
