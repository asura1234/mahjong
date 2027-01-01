import type { GameStore, GameStoreState } from '@mahjong/game-store';
import type { MahjongI18n } from '@mahjong/i18n';
import type { TableRenderScene } from '@mahjong/ui-contract';
import type { RefObject } from 'react';

import {
  DISCARD_TIMER_BASE_MS,
  DISCARD_URGENT_SECONDS,
  MS_PER_SECOND,
  RESPONSE_TIMER_BASE_MS,
  RESPONSE_URGENT_SECONDS,
} from './constants.js';

function formatTimerLabel(
  phase: string | null,
  discardTimerSeconds: number,
  discardRemainingMs: number | null,
  responseRemainingMs: number | null,
): { readonly label: string | null; readonly fraction: number | null; readonly urgent: boolean } {
  if (responseRemainingMs !== null) {
    const sec = Math.ceil(responseRemainingMs / MS_PER_SECOND);
    return {
      label: `${String(sec)}s`,
      fraction: Math.min(1, responseRemainingMs / RESPONSE_TIMER_BASE_MS),
      urgent: sec <= RESPONSE_URGENT_SECONDS,
    };
  }
  if (discardRemainingMs !== null) {
    const sec = Math.ceil(discardRemainingMs / MS_PER_SECOND);
    const budgetMs =
      discardTimerSeconds > 0 ? discardTimerSeconds * MS_PER_SECOND : DISCARD_TIMER_BASE_MS;
    return {
      label: `${String(sec)}s`,
      fraction: Math.min(1, discardRemainingMs / budgetMs),
      urgent: sec <= DISCARD_URGENT_SECONDS,
    };
  }
  if (phase === 'discard' && discardTimerSeconds === 0) {
    return { label: '∞', fraction: null, urgent: false };
  }
  return { label: null, fraction: null, urgent: false };
}

export function buildTableScene(
  state: GameStoreState,
  i18n: MahjongI18n,
): TableRenderScene | null {
  if (state.projection === null) {
    return null;
  }
  const timer = formatTimerLabel(
    state.projection.phase,
    state.preferences.discardTimerSeconds,
    state.timers.discardRemainingMs,
    state.timers.responseRemainingMs,
  );
  const winds: readonly [string, string, string, string] = [
    i18n.t('table.winds.0'),
    i18n.t('table.winds.1'),
    i18n.t('table.winds.2'),
    i18n.t('table.winds.3'),
  ];
  const animation =
    state.animation !== null
      ? {
          ...state.animation,
          label:
            state.animation.kind === 'dice'
              ? i18n.t('table.diceRolling')
              : state.animation.label,
        }
      : null;
  return {
    projection: state.projection,
    appearance: {
      felt_color: state.preferences.feltColor,
      tile_back_color: state.preferences.tileBackColor,
      tile_face_style: state.preferences.tileFaceStyle,
    },
    seat_names: [
      i18n.t('setup.names.self'),
      i18n.t('setup.names.right'),
      i18n.t('setup.names.across'),
      i18n.t('setup.names.left'),
    ],
    remaining_label: i18n.t('table.remaining'),
    wind_labels: winds,
    timer_label: timer.label,
    timer_fraction: timer.fraction,
    timer_urgent: timer.urgent,
    exchange_selected: state.exchangeSelected,
    animation,
    reduce_motion: false,
  };
}

export function handleEscapeKey(
  store: GameStore,
  cancelGesturesRef: RefObject<(() => void) | null>,
): void {
  const cur = store.getSnapshot();
  if (cur.godView !== null) {
    store.closeGodView();
    return;
  }
  if (cur.modal !== null) {
    store.closeModal();
    return;
  }
  if (cur.animation !== null) {
    store.skipAnimation();
    return;
  }
  if (cur.gestureDiagnostics.active_pointer_owners.length > 0) {
    cancelGesturesRef.current?.();
    return;
  }
  if (
    cur.screen === 'table' &&
    cur.projection?.phase === 'draw' &&
    cur.projection.human_decision !== null
  ) {
    void store.submitAction('Draw', true);
    return;
  }
  cancelGesturesRef.current?.();
}
