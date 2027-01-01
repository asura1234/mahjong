import type {
  Action,
  SeatProjectionResponse,
  UserPreferences,
} from '@mahjong/ui-contract';

import { EXCHANGE_TILE_COUNT } from './constants.js';
import { clampResponseTimerSeconds, createEmptyTimers } from './timers.js';
import {
  DEFAULT_PREFERENCES,
  type CallButtonKind,
  type GameStoreState,
  type SetupDraft,
} from './types.js';

export const DEFAULT_PRESET_ID = 'sichuan-xuezhan';

function createInitialDraft(): SetupDraft {
  return {
    presetId: DEFAULT_PRESET_ID,
    searchQuery: '',
    expandedPresetId: null,
    seatDifficulties: {
      1: 'beginner',
      2: 'beginner',
      3: 'beginner',
    },
  };
}

export function buildInitialState(initialPreferences?: Partial<UserPreferences>): GameStoreState {
  const merged: UserPreferences = {
    ...DEFAULT_PREFERENCES,
    ...initialPreferences,
    responseTimerSeconds: clampResponseTimerSeconds(
      initialPreferences?.responseTimerSeconds ?? DEFAULT_PREFERENCES.responseTimerSeconds,
    ),
  };
  return {
    screen: 'home',
    loading: false,
    offline: false,
    backgroundPaused: false,
    presets: [],
    savedGames: [],
    setupDraft: createInitialDraft(),
    projection: null,
    godView: null,
    modal: null,
    preferences: merged,
    timers: createEmptyTimers(),
    exchangeSelected: [],
    animation: null,
    toastMessage: null,
    lastError: null,
    gestureDiagnostics: {
      committed_commands_count: 0,
      cancelled_gestures_count: 0,
      active_pointer_owners: [],
    },
  };
}

export function matchesCallKind(action: Action, kind: CallButtonKind): boolean {
  if (kind === 'win') {
    return action === 'Win' || action === 'FlowerWin' || action === 'OpeningWin';
  }
  if (kind === 'pass') {
    return action === 'Pass';
  }
  if (typeof action !== 'object') {
    return false;
  }
  if (kind === 'chi') {
    return 'Chi' in action;
  }
  if (kind === 'pong') {
    return 'Pong' in action;
  }
  return 'Kong' in action;
}

export function bareCallAction(kind: CallButtonKind): Action {
  switch (kind) {
    case 'chi':
      return { Chi: null };
    case 'pong':
      return { Pong: null };
    case 'kong':
      return { Kong: 'Unspecified' };
    case 'win':
      return 'Win';
    case 'pass':
      return 'Pass';
  }
}

export function isTimerPaused(state: GameStoreState): boolean {
  return (
    state.screen !== 'table' ||
    state.modal !== null ||
    state.godView !== null ||
    state.backgroundPaused ||
    state.animation !== null
  );
}

export function toggleSameSuitSelection(
  projection: SeatProjectionResponse,
  existing: readonly number[],
  handle: number,
): readonly number[] {
  if (existing.includes(handle)) {
    return existing.filter((h) => h !== handle);
  }
  const tile = projection.seat_view.hand.find((t) => t.handle === handle);
  if (tile === undefined || !('Suited' in tile.kind)) {
    return existing;
  }
  const suit = tile.kind.Suited.suit;
  const firstHandle = existing[0];
  if (firstHandle !== undefined) {
    const firstTile = projection.seat_view.hand.find((t) => t.handle === firstHandle);
    if (firstTile === undefined || !('Suited' in firstTile.kind) || firstTile.kind.Suited.suit !== suit) {
      return [handle];
    }
  }
  return existing.length < EXCHANGE_TILE_COUNT ? [...existing, handle] : existing;
}
