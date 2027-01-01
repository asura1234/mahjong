import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMemoryGameStorage } from '@mahjong/game-storage';
import {
  createNoopLogger,
  type ClockPort,
  type IdGeneratorPort,
} from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { createGestureTracker } from '../src/gesture-tracker.js';
import { createGameStore } from '../src/index.js';
import { buildInitialState } from '../src/store-helpers.js';
import { clampResponseTimerSeconds, tickActiveTimers } from '../src/timers.js';

function createTestStore() {
  const nowMs = 1_700_000_000_000;
  let idSeq = 0;
  const clock: ClockPort = {
    nowMs: () => nowMs,
    nowIso: () => new Date(nowMs).toISOString(),
  };
  const idGen: IdGeneratorPort = {
    nextId: (prefix) => {
      idSeq += 1;
      return `${prefix}-${String(idSeq)}`;
    },
  };
  const logger = createNoopLogger();
  const engine = createNodeWasmEngineBridge(logger);
  const storage = createMemoryGameStorage();
  const store = createGameStore({ engine, storage, clock, idGen, logger });
  return { store, engine };
}

describe('game-store helpers, timers, and gesture tracker edge cases', () => {
  it('preserves active discard countdown when only responseTimerSeconds changes', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('own-turn-violations');

    expect(store.getSnapshot().projection?.phase).toBe('discard');
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(60_000);

    await store.advanceClock(25_000);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(35_000);

    store.updatePreferences({ responseTimerSeconds: 10 });
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(35_000);

    await engine.dispose();
  });

  it('does not re-arm discardExpiredFired when timer preferences change after discard timeout already fired', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('own-turn-violations');

    await store.advanceClock(60_000);
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(true);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(0);
    expect(store.getSnapshot().notice).toEqual({
      kind: 'violation',
      code: 'missed_discard',
      recovery: 'RetrySameObligation',
    });

    store.updatePreferences({ discardTimerSeconds: 15 });
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(true);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(0);

    await engine.dispose();
  });

  it('preserves active response countdown when only discardTimerSeconds changes', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('response-window-no-legal-call');

    expect(store.getSnapshot().projection?.phase).toBe('response');
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(3_000);

    await store.advanceClock(1_500);
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(1_500);

    store.updatePreferences({ discardTimerSeconds: 30 });
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(1_500);

    await engine.dispose();
  });

  it('clamps NaN responseTimerSeconds to a finite value within [3, 60] instead of propagating NaN', () => {
    const clamped = clampResponseTimerSeconds(Number.NaN);
    expect(Number.isFinite(clamped)).toBe(true);
    expect(clamped).toBeGreaterThanOrEqual(3);
    expect(clamped).toBeLessThanOrEqual(60);

    const state = buildInitialState({ responseTimerSeconds: Number.NaN });
    expect(Number.isFinite(state.preferences.responseTimerSeconds)).toBe(true);
  });

  it('treats NaN deltaMs in tickActiveTimers as a no-op instead of corrupting remaining time to NaN', () => {
    const active = {
      keyId: 'game-1:0:1:1',
      discardRemainingMs: 60_000,
      responseRemainingMs: null,
      discardExpiredFired: false,
    };
    const outcome = tickActiveTimers(active, Number.NaN, false);
    expect(outcome.next.discardRemainingMs).toBe(60_000);
    expect(outcome.expired).toBeNull();
  });

  it('does not swallow valid gesture commits after a mid-session TableStage remount following a rejected gesture', () => {
    const tracker = createGestureTracker();
    const initial = {
      committed_commands_count: 0,
      rejected_commands_count: 0,
      cancelled_gestures_count: 0,
      active_pointer_owners: [],
    };

    const afterRawCommit = tracker.reconcile(
      { committed_commands_count: 1, cancelled_gestures_count: 0, active_pointer_owners: [] },
      initial,
    );
    expect(afterRawCommit.committed_commands_count).toBe(1);

    const afterRejection = tracker.recordEngineRejection(true, afterRawCommit);
    expect(afterRejection.committed_commands_count).toBe(0);
    expect(afterRejection.rejected_commands_count).toBe(1);

    const afterRemountMount = tracker.reconcile(
      { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
      afterRejection,
    );
    expect(afterRemountMount.committed_commands_count).toBe(0);

    const afterValidCommit = tracker.reconcile(
      { committed_commands_count: 1, cancelled_gestures_count: 0, active_pointer_owners: [] },
      afterRemountMount,
    );
    expect(afterValidCommit.committed_commands_count).toBe(1);
    expect(afterValidCommit.rejected_commands_count).toBe(1);
  });
});
