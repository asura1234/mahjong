import {
  EXCHANGE_TILE_COUNT,
  type Action,
  type ActiveAnimationState,
  type CallButtonKind,
  type EngineHostPort,
  type SeatProjectionResponse,
  type TableNotice,
  type UserPreferences,
  type VisibleEvent,
} from '@mahjong/ui-contract';

import {
  BOT_STEP_BATCH_FOLLOWUP,
  MAX_BOT_STEP_LOOPS,
  OPENING_ANIMATION_DURATION_MS,
} from './constants.js';
import { createEmptyGestureDiagnostics } from './gesture-tracker.js';
import { clampResponseTimerSeconds, createEmptyTimers } from './timers.js';
import {
  DEFAULT_PREFERENCES,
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
    notice: null,
    lastError: null,
    gestureDiagnostics: createEmptyGestureDiagnostics(),
  };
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

export function isNonAnimationPaused(state: GameStoreState): boolean {
  return (
    state.screen !== 'table' ||
    state.modal !== null ||
    state.godView !== null ||
    state.backgroundPaused
  );
}

export function isTimerPaused(state: GameStoreState): boolean {
  return isNonAnimationPaused(state) || state.animation !== null;
}

export function advanceAnimationState(
  animation: ActiveAnimationState | null,
  deltaMs: number,
  paused: boolean,
): { readonly animation: ActiveAnimationState | null; readonly remainingDeltaMs: number } {
  if (animation === null || paused || !Number.isFinite(deltaMs) || deltaMs <= 0) {
    return { animation, remainingDeltaMs: deltaMs };
  }
  const remainingAnimMs = Math.max(0, (1 - animation.progress) * OPENING_ANIMATION_DURATION_MS);
  if (deltaMs >= remainingAnimMs) {
    return { animation: null, remainingDeltaMs: deltaMs - remainingAnimMs };
  }
  return {
    animation: {
      ...animation,
      progress: animation.progress + deltaMs / OPENING_ANIMATION_DURATION_MS,
    },
    remainingDeltaMs: 0,
  };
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

export function extractViolationNotice(events: readonly VisibleEvent[]): TableNotice | null {
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const ev = events[i];
    if (ev === undefined || !('Private' in ev)) {
      continue;
    }
    const priv = ev.Private;
    if (!('Violation' in priv)) {
      continue;
    }
    const violation = priv['Violation'] as {
      readonly plan?: { readonly code?: string; readonly recovery?: string };
    } | undefined;
    const code = violation?.plan?.code;
    if (typeof code === 'string' && code.length > 0) {
      const recovery = violation?.plan?.recovery;
      return {
        kind: 'violation',
        code,
        ...(typeof recovery === 'string' ? { recovery } : {}),
      };
    }
  }
  return null;
}

const RULE_ID_RE = /RestrictedBy\(RuleId\("([^"]+)"\)\)/;

const ERROR_PATTERNS: readonly (readonly [readonly string[], TableNotice])[] = [
  [['ding_que'], { kind: 'error', code: 'impossible_action', ruleId: 'ding_que' }],
  [['missed_win'], { kind: 'error', code: 'impossible_action', ruleId: 'missed_win' }],
  [['stale_decision', 'StaleDecision', 'stale decision'], { kind: 'error', code: 'stale_decision' }],
  [['WrongPhase', 'wrong_phase'], { kind: 'error', code: 'wrong_phase' }],
  [['nothing_to_undo', 'nothing to undo'], { kind: 'error', code: 'nothing_to_undo' }],
  [['no_pending_decision', 'no pending human decision'], { kind: 'error', code: 'no_pending_decision' }],
  [['invalid_argument', 'InvalidArgument', 'invalid action'], { kind: 'error', code: 'invalid_argument' }],
];

export function parseEngineErrorNotice(error: unknown): TableNotice {
  const raw = error instanceof Error ? error.message : String(error);
  const ruleMatch = RULE_ID_RE.exec(raw);
  if (ruleMatch?.[1] !== undefined) {
    return { kind: 'error', code: 'impossible_action', ruleId: ruleMatch[1] };
  }
  for (const [needles, notice] of ERROR_PATTERNS) {
    if (needles.some((needle) => raw.includes(needle))) {
      return notice;
    }
  }
  return { kind: 'error', code: 'generic' };
}

export function resolveRearrangeErrorNotice(error: unknown, state: GameStoreState): TableNotice {
  const parsed = parseEngineErrorNotice(error);
  const decision = state.projection?.human_decision;
  const canArrangeOnTurn =
    decision?.legal_actions.some((a) => typeof a === 'object' && 'Arrange' in a) ?? false;
  if (
    parsed.kind === 'error' &&
    parsed.code === 'wrong_phase' &&
    state.projection?.phase === 'discard' &&
    decision !== null &&
    decision !== undefined &&
    !canArrangeOnTurn
  ) {
    return { kind: 'error', code: 'auto_sort_locked' };
  }
  return parsed;
}

export async function stepRemainingBots(
  engine: EngineHostPort,
  initialView: SeatProjectionResponse,
  initialNotice: TableNotice | null,
): Promise<{ readonly view: SeatProjectionResponse; readonly notice: TableNotice | null }> {
  let latestView = initialView;
  let notice = initialNotice;
  for (let i = 0; i < MAX_BOT_STEP_LOOPS; i += 1) {
    if (
      latestView.result !== null ||
      latestView.human_decision !== null ||
      latestView.pending_bot_seats.length === 0
    ) {
      break;
    }
    const followUp = await engine.stepBots({
      max_steps: BOT_STEP_BATCH_FOLLOWUP,
      auto_draw_human: false,
    });
    latestView = followUp.view;
    notice = extractViolationNotice(followUp.visible_delta.events) ?? notice;
  }
  return { view: latestView, notice };
}
