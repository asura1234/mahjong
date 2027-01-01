import type { SeatProjectionResponse, UserPreferences } from '@mahjong/ui-contract';

import { MS_PER_SECOND } from './constants.js';
import {
  MAX_RESPONSE_TIMER_SECONDS,
  MIN_RESPONSE_TIMER_SECONDS,
  type ActiveTimers,
} from './types.js';

export function clampResponseTimerSeconds(seconds: number): number {
  const rounded = Math.round(seconds);
  if (rounded < MIN_RESPONSE_TIMER_SECONDS) {
    return MIN_RESPONSE_TIMER_SECONDS;
  }
  if (rounded > MAX_RESPONSE_TIMER_SECONDS) {
    return MAX_RESPONSE_TIMER_SECONDS;
  }
  return rounded;
}

export function createEmptyTimers(): ActiveTimers {
  return {
    keyId: null,
    discardRemainingMs: null,
    responseRemainingMs: null,
    discardExpiredFired: false,
  };
}

function decisionKeyToken(projection: SeatProjectionResponse): string | null {
  const dec = projection.human_decision;
  if (dec === null) {
    return null;
  }
  return `${dec.key.game}:${String(dec.key.branch)}:${String(dec.key.window)}:${String(dec.obligation)}`;
}

export function syncTimersForProjection(
  previous: ActiveTimers,
  projection: SeatProjectionResponse | null,
  preferences: UserPreferences,
): ActiveTimers {
  if (projection === null || projection.human_decision === null) {
    return createEmptyTimers();
  }
  const keyId = decisionKeyToken(projection);
  if (keyId === previous.keyId) {
    return previous;
  }
  if (projection.phase === 'discard') {
    const discardMs =
      preferences.discardTimerSeconds > 0 ? preferences.discardTimerSeconds * MS_PER_SECOND : null;
    return {
      keyId,
      discardRemainingMs: discardMs,
      responseRemainingMs: null,
      discardExpiredFired: false,
    };
  }
  if (projection.phase === 'response' || projection.phase === 'rob_kong') {
    const responseMs = clampResponseTimerSeconds(preferences.responseTimerSeconds) * MS_PER_SECOND;
    return {
      keyId,
      discardRemainingMs: null,
      responseRemainingMs: responseMs,
      discardExpiredFired: false,
    };
  }
  return {
    keyId,
    discardRemainingMs: null,
    responseRemainingMs: null,
    discardExpiredFired: false,
  };
}

export function syncTimersForPreferenceChange(
  previous: ActiveTimers,
  projection: SeatProjectionResponse | null,
  preferences: UserPreferences,
): ActiveTimers {
  if (projection === null || projection.human_decision === null) {
    return previous;
  }
  const keyId = decisionKeyToken(projection);
  if (projection.phase === 'discard') {
    const discardMs =
      preferences.discardTimerSeconds > 0 ? preferences.discardTimerSeconds * MS_PER_SECOND : null;
    return {
      keyId,
      discardRemainingMs: discardMs,
      responseRemainingMs: null,
      discardExpiredFired: false,
    };
  }
  if (projection.phase === 'response' || projection.phase === 'rob_kong') {
    const responseMs = clampResponseTimerSeconds(preferences.responseTimerSeconds) * MS_PER_SECOND;
    return {
      keyId,
      discardRemainingMs: null,
      responseRemainingMs: responseMs,
      discardExpiredFired: false,
    };
  }
  return previous;
}

export interface TimerTickOutcome {
  readonly next: ActiveTimers;
  readonly expired: 'discard' | 'response' | null;
}

export function tickActiveTimers(
  timers: ActiveTimers,
  deltaMs: number,
  paused: boolean,
): TimerTickOutcome {
  if (paused || deltaMs <= 0) {
    return { next: timers, expired: null };
  }
  if (timers.responseRemainingMs !== null) {
    const remaining = Math.max(0, timers.responseRemainingMs - deltaMs);
    return {
      next: {
        ...timers,
        responseRemainingMs: remaining,
      },
      expired: remaining === 0 && timers.responseRemainingMs > 0 ? 'response' : null,
    };
  }
  if (timers.discardRemainingMs !== null) {
    const remaining = Math.max(0, timers.discardRemainingMs - deltaMs);
    const shouldFire = remaining === 0 && !timers.discardExpiredFired;
    return {
      next: {
        ...timers,
        discardRemainingMs: remaining,
        discardExpiredFired: timers.discardExpiredFired || shouldFire,
      },
      expired: shouldFire ? 'discard' : null,
    };
  }
  return { next: timers, expired: null };
}
