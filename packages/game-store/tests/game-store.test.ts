import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMemoryGameStorage } from '@mahjong/game-storage';
import {
  createNoopLogger,
  type Action,
  type ClockPort,
  type IdGeneratorPort,
  type StepResult,
} from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { createGameStore } from '../src/index.js';
import { clampResponseTimerSeconds } from '../src/timers.js';
import {
  DEFAULT_DISCARD_TIMER_SECONDS,
  DEFAULT_RESPONSE_TIMER_SECONDS,
} from '../src/types.js';

function createTestStore() {
  let nowMs = 1_700_000_000_000;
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
  return {
    store,
    storage,
    engine,
    bumpClock: (ms: number) => {
      nowMs += ms;
    },
  };
}

function pickThreeSameSuitHandles(
  hand: readonly { readonly handle: number; readonly kind: object }[],
): readonly number[] {
  const bySuit = new Map<string, number[]>();
  for (const tile of hand) {
    if ('Suited' in tile.kind) {
      const suited = (tile.kind as { readonly Suited: { readonly suit: string } }).Suited;
      const list = bySuit.get(suited.suit) ?? [];
      list.push(tile.handle);
      bySuit.set(suited.suit, list);
    }
  }
  return [...bySuit.values()].find((list) => list.length >= 3) ?? [];
}

describe('game-store deterministic lifecycle, timers, undo, and god-view isolation', () => {
  it('enforces default timers (60s discard, 3s response clamped 3..60) and setup cancel creates zero saves', async () => {
    expect(DEFAULT_DISCARD_TIMER_SECONDS).toBe(60);
    expect(DEFAULT_RESPONSE_TIMER_SECONDS).toBe(3);
    expect(clampResponseTimerSeconds(1)).toBe(3);
    expect(clampResponseTimerSeconds(99)).toBe(60);
    expect(clampResponseTimerSeconds(12)).toBe(12);

    const { store, storage, engine } = createTestStore();
    await store.initialize();
    expect(store.getSnapshot().presets).toHaveLength(48);

    // Open Match Setup, switch 4 -> 3 -> 4 seats, verify seat 2 persists, and cancel without saving!
    store.openSetup();
    expect(store.getSnapshot().screen).toBe('setup');
    store.setSeatDifficulty(2, 'beginner');
    store.setSeatDifficulty(2, 'zhuji'); // untrained difficulty ignored
    expect(store.getSnapshot().setupDraft.seatDifficulties[2]).toBe('beginner');

    store.updateSetupDraft({ presetId: 'sanma-nuki' });
    store.updateSetupDraft({ presetId: 'sichuan-xuezhan' });
    expect(store.getSnapshot().setupDraft.seatDifficulties[2]).toBe('beginner');

    store.cancelSetup();
    expect(store.getSnapshot().screen).toBe('home');
    expect(await storage.listGames()).toHaveLength(0);

    await engine.dispose();
  });

  it('runs exchange, missing suit, rearrange, and false calls', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.startMatch(42);

    const started = store.getSnapshot();
    expect(started.screen).toBe('table');
    expect(started.projection?.phase).toBe('exchange');
    expect(started.animation?.kind).toBe('dice');
    store.skipAnimation();
    expect(store.getSnapshot().animation).toBeNull();

    const hand = store.getSnapshot().projection?.seat_view.hand ?? [];
    const threeHandles = pickThreeSameSuitHandles(hand);
    const firstHandle = threeHandles[0];
    if (firstHandle === undefined) {
      throw new Error('Expected at least 3 suited tiles');
    }
    store.toggleExchangeTile(firstHandle);
    store.toggleExchangeTile(firstHandle);
    for (const h of threeHandles.slice(0, 3)) {
      store.toggleExchangeTile(h);
    }
    await store.confirmExchange();
    expect(store.getSnapshot().projection?.phase).toBe('missing_suit');

    await store.chooseMissingSuit('Tiao');
    expect(store.getSnapshot().projection?.phase).toBe('discard');

    const firstTile = store.getSnapshot().projection?.seat_view.layout.rows[0]?.[0];
    if (firstTile === undefined) {
      throw new Error('Expected first hand tile');
    }
    await store.rearrange({ operation: { kind: 'move_to_upper_row', tile: firstTile } });
    expect(store.getSnapshot().projection?.seat_view.layout.rows).toHaveLength(2);

    for (const callKind of ['pong', 'chi', 'kong', 'win', 'pass'] as const) {
      await store.triggerCallButton(callKind);
    }
    expect(store.getSnapshot().projection?.phase).toBe('discard');
    await engine.dispose();
  });

  it('handles error guards, gesture diagnostics, settlement, and exchange suit switching', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('manual-sorting');

    await store.rearrange({ operation: { kind: 'move_to_upper_row', tile: 999_999 } });
    expect(store.getSnapshot().lastError).not.toBeNull();
    await store.undo(999);
    expect(store.getSnapshot().lastError).not.toBeNull();
    await store.resumeSavedGame('does-not-exist');
    expect(store.getSnapshot().lastError).toContain('Saved game not found');

    store.recordGestureDiagnostics({
      committed_commands_count: 2,
      cancelled_gestures_count: 1,
      active_pointer_owners: [],
    });
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(1);
    expect(store.getSnapshot().gestureDiagnostics.rejected_commands_count).toBe(1);

    await store.loadFixture('sichuan-multi-win-settlement');
    await store.triggerCallButton('win');
    expect(store.getSnapshot().modal?.kind).toBe('settlement');

    await store.loadFixture('sichuan-opening-setup');
    const exHand = store.getSnapshot().projection?.seat_view.hand ?? [];
    const firstSuited = exHand.find((t) => 'Suited' in t.kind);
    const firstSuit = firstSuited !== undefined && 'Suited' in firstSuited.kind ? firstSuited.kind.Suited.suit : null;
    const otherSuited = exHand.find((t) => 'Suited' in t.kind && t.kind.Suited.suit !== firstSuit);
    if (firstSuited !== undefined && otherSuited !== undefined) {
      store.toggleExchangeTile(firstSuited.handle);
      store.toggleExchangeTile(otherSuited.handle);
      expect(store.getSnapshot().exchangeSelected).toEqual([otherSuited.handle]);
      await store.confirmExchange();
      expect(store.getSnapshot().projection?.phase).toBe('exchange');
    }
    await engine.dispose();
  });

  it('handles timer pause/expiry, god view isolation, undo branching, and replay resume', async () => {
    const { store, storage, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('undo-and-branching');
    store.skipAnimation();

    store.openModal({ kind: 'settings', scope: 'table' });
    const beforePausedMs = store.getSnapshot().timers.discardRemainingMs;
    await store.advanceClock(5000);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(beforePausedMs);
    store.closeModal();

    store.setBackgroundPaused(true);
    await store.advanceClock(5000);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(beforePausedMs);
    store.setBackgroundPaused(false);

    await store.advanceClock(65_000);
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(true);
    expect(store.getSnapshot().projection?.phase).toBe('discard');

    await store.toggleGodView();
    expect(store.getSnapshot().godView?.practice_god_view_used).toBe(true);
    await store.toggleGodView();
    expect(store.getSnapshot().godView).toBeNull();
    expect(store.getSnapshot().projection?.practice_god_view_used).toBe(true);

    await store.undo(1);
    expect(store.getSnapshot().projection?.branch).toBe(1);
    expect(store.getSnapshot().projection?.practice_god_view_used).toBe(true);

    const savedId = store.getSnapshot().projection?.game_id;
    if (savedId === undefined) {
      throw new Error('Expected saved game id');
    }
    await store.openReplayHistory();
    expect(store.getSnapshot().modal?.kind).toBe('replay');
    expect((await storage.listGames()).some((g) => g.game_id === savedId)).toBe(true);
    await store.resumeSavedGame(savedId);
    expect(store.getSnapshot().projection?.game_id).toBe(savedId);
    expect(store.getSnapshot().projection?.practice_god_view_used).toBe(true);

    const exportedPos = await engine.exportReplay();
    if (exportedPos.saved_position_jsonl !== null) {
      await store.loadPosition(exportedPos.saved_position_jsonl);
      expect(store.getSnapshot().screen).toBe('table');
    }
    await engine.dispose();
  });

  it('auto-expires 3s response timer and updates preferences/offline/home state', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('response-window-no-legal-call');
    const beforeWindow = store.getSnapshot().projection?.human_decision?.key.window;
    expect(store.getSnapshot().projection?.phase).toBe('response');
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(3000);
    await store.advanceClock(3000);
    expect(store.getSnapshot().projection?.human_decision?.key.window).not.toBe(beforeWindow);

    store.updatePreferences({ responseTimerSeconds: 15, promptsEnabled: true });
    expect(store.getSnapshot().preferences.responseTimerSeconds).toBe(15);
    store.setOffline(true);
    expect(store.getSnapshot().offline).toBe(true);
    store.returnHome();
    expect(store.getSnapshot().screen).toBe('home');

    await engine.dispose();
  });

  it('covers disambiguation modals, no-limit timer, exchange guards, and engine error branches', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    store.updatePreferences({ diceAnimation: false, discardTimerSeconds: 0 });
    await store.startMatch();
    expect(store.getSnapshot().animation).toBeNull();

    // Load fixture with explicit seed and presetId.
    await store.loadFixture('multi-ruleset-smoke', 77, 'mcr-144');
    expect(store.getSnapshot().projection?.preset_id).toBe('mcr-144');
    expect(store.getSnapshot().timers.discardRemainingMs).toBeNull();
    // Advancing clock with <= 0 or no active timer is a safe no-op.
    await store.advanceClock(0);
    await store.advanceClock(500);
    expect(store.getSnapshot().timers.discardRemainingMs).toBeNull();
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(false);
    // toggleExchangeTile outside exchange phase is a safe no-op.
    store.toggleExchangeTile(1);
    expect(store.getSnapshot().exchangeSelected).toEqual([]);

    // Exercise chooseChi / chooseKong disambiguation and error recovery using a stubbed engine.
    const proj = store.getSnapshot().projection;
    if (proj === null || proj.human_decision === null) {
      throw new Error('Expected active projection and decision');
    }
    const multiActions: readonly Action[] = [
      { Chi: [0, 1] },
      { Chi: [1, 2] },
      { Kong: { Concealed: [1, 2, 3, 4] } },
      { Kong: { Concealed: [5, 6, 7, 8] } },
    ];
    const multiDecisionProj = {
      ...proj,
      human_decision: {
        ...proj.human_decision,
        legal_actions: multiActions,
      },
    };
    const stubEngine = {
      ...engine,
      listPresets: () => Promise.resolve([]),
      loadFixture: () => Promise.resolve(multiDecisionProj),
      submitAction: () => Promise.reject(new Error('submit failed')),
      expireHuman: () => Promise.reject(new Error('expire skipped')),
      exportReplay: () => Promise.reject(new Error('export failed')),
    };
    const stubStore = createGameStore({
      engine: stubEngine,
      storage: createMemoryGameStorage(),
      clock: { nowMs: () => 0, nowIso: () => '2027-01-01T00:00:00.000Z' },
      idGen: { nextId: (p) => `${p}-1` },
      logger: createNoopLogger(),
    });
    await stubStore.initialize();
    await stubStore.loadFixture('manual-sorting');
    await stubStore.triggerCallButton('chi');
    expect(stubStore.getSnapshot().modal?.kind).toBe('chooseChi');
    await stubStore.triggerCallButton('kong');
    expect(stubStore.getSnapshot().modal?.kind).toBe('chooseKong');
    await stubStore.submitAction({ Chi: [0, 1] }, false);
    expect(stubStore.getSnapshot().lastError).toBe('submit failed');
    stubStore.closeModal();
    expect(stubStore.getSnapshot().modal).toBeNull();
    await stubStore.advanceClock(65_000);
    expect(stubStore.getSnapshot().timers.discardExpiredFired).toBe(true);
    expect(stubStore.getSnapshot().timers.discardRemainingMs).toBe(0);

    // Also cover triggerCallButton when human_decision is null.
    let noDecSubmitCalls = 0;
    const noDecStore = createGameStore({
      engine: {
        ...engine,
        loadFixture: () => Promise.resolve({ ...proj, human_decision: null }),
        submitAction: (): Promise<StepResult> => {
          noDecSubmitCalls += 1;
          return Promise.resolve({
            view: proj,
            bot_steps: [],
            visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
          });
        },
        exportReplay: () => Promise.reject(new Error('persist warn')),
      },
      storage: createMemoryGameStorage(),
      clock: { nowMs: () => 0, nowIso: () => '2027-01-01T00:00:00.000Z' },
      idGen: { nextId: (p) => `${p}-2` },
      logger: createNoopLogger(),
    });
    await noDecStore.loadFixture('manual-sorting');
    await noDecStore.triggerCallButton('pong');
    expect(noDecSubmitCalls).toBe(0);
    noDecStore.openModal({ kind: 'chooseChi', options: [] });
    await noDecStore.submitAction({ Discard: 1 }, false);
    expect(noDecSubmitCalls).toBe(1);
    expect(noDecStore.getSnapshot().modal).toBeNull();

    await engine.dispose();
  });

  it('handles unsorted exchange selection, violation notices, and mid-turn discard timer updates', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('sichuan-opening-setup', 1003);
    const exHand = store.getSnapshot().projection?.seat_view.hand ?? [];
    const three = pickThreeSameSuitHandles(exHand).slice(0, 3);
    // Select in reverse/unsorted order -> store sorts ascending before submitting.
    for (const h of [...three].reverse()) {
      store.toggleExchangeTile(h);
    }
    await store.confirmExchange();
    expect(store.getSnapshot().projection?.phase).toBe('missing_suit');

    // Illegal pong in response-window-no-legal-call emits structured violation notice.
    await store.loadFixture('response-window-no-legal-call');
    await store.triggerCallButton('pong');
    expect(store.getSnapshot().notice?.kind).toBe('violation');
    expect(store.getSnapshot().notice?.code).toBe('wrong_pong');

    // Mid-turn discardTimerSeconds=0 disables active countdown immediately; reload resets timer.
    await store.loadFixture('own-turn-violations');
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(60_000);
    store.updatePreferences({ discardTimerSeconds: 0 });
    expect(store.getSnapshot().timers.discardRemainingMs).toBeNull();
    await store.advanceClock(120_000);
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(false);
    store.updatePreferences({ discardTimerSeconds: 15 });
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(15_000);
    await store.loadFixture('own-turn-violations');
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(15_000);

    // Discard timeout emits missed_discard violation notice.
    await store.advanceClock(20_000);
    expect(store.getSnapshot().notice?.kind).toBe('violation');
    expect(store.getSnapshot().notice?.code).toBe('missed_discard');
    await engine.dispose();
  });

  it('parses engine error notices accurately and handles mid-turn response timer updates and explicit rearrange revision', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();
    await store.loadFixture('manual-sorting');

    const errorCases: readonly (readonly [string, { readonly kind: 'error'; readonly code: string; readonly ruleId?: string }])[] = [
      ['RestrictedBy(RuleId("ding_que"))', { kind: 'error', code: 'impossible_action', ruleId: 'ding_que' }],
      ['ding_que', { kind: 'error', code: 'impossible_action', ruleId: 'ding_que' }],
      ['missed_win', { kind: 'error', code: 'impossible_action', ruleId: 'missed_win' }],
      ['stale_decision', { kind: 'error', code: 'stale_decision' }],
      ['WrongPhase', { kind: 'error', code: 'wrong_phase' }],
      ['nothing_to_undo', { kind: 'error', code: 'nothing_to_undo' }],
      ['no_pending_decision', { kind: 'error', code: 'no_pending_decision' }],
      ['invalid_argument', { kind: 'error', code: 'invalid_argument' }],
      ['unknown failure', { kind: 'error', code: 'generic' }],
    ];
    for (const [msg, expectedNotice] of errorCases) {
      const errStore = createGameStore({
        engine: {
          ...engine,
          submitAction: () => Promise.reject(new Error(msg)),
        },
        storage: createMemoryGameStorage(),
        clock: { nowMs: () => 0, nowIso: () => '2027-01-01T00:00:00.000Z' },
        idGen: { nextId: (p) => `${p}-err` },
        logger: createNoopLogger(),
      });
      await errStore.submitAction({ Discard: 1 }, false, true);
      expect(errStore.getSnapshot().notice).toEqual(expectedNotice);
    }

    // Response timer mid-turn update during response phase + non-timer preference update.
    await store.loadFixture('response-window-legal-peng');
    store.updatePreferences({ responseTimerSeconds: 10 });
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(10_000);
    store.updatePreferences({ feltColor: '#1b4f5c' });
    expect(store.getSnapshot().preferences.feltColor).toBe('#1b4f5c');

    // Explicit expected_revision rearrange branch succeeds and updates layout.
    await store.loadFixture('manual-sorting');
    const rev = store.getSnapshot().projection?.layout_revision ?? 0;
    const tile = store.getSnapshot().projection?.seat_view.layout.rows[0]?.[0];
    expect(tile).toBeDefined();
    if (tile !== undefined) {
      await store.rearrange({
        operation: { kind: 'move_to_upper_row', tile },
        expected_revision: rev,
      });
      expect(store.getSnapshot().lastError).toBeNull();
      expect(store.getSnapshot().projection?.layout_revision).toBeGreaterThan(rev);
      expect(store.getSnapshot().projection?.seat_view.layout.rows).toHaveLength(2);
    }

    await engine.dispose();
  });

  it('maps auto-sort rearrange rejections to auto_sort_locked and resets gesture rejection tracking across reloads and returnHome', async () => {
    const { store, engine } = createTestStore();
    await store.initialize();

    // Auto-sort fixture rejects rearrange during discard turn with auto_sort_locked.
    await store.loadFixture('own-turn-violations');
    const autoTile = store.getSnapshot().projection?.seat_view.layout.rows[0]?.[0];
    if (autoTile === undefined) {
      throw new Error('Expected tile in own-turn-violations');
    }
    store.recordGestureDiagnostics({
      committed_commands_count: 1,
      cancelled_gestures_count: 1,
      active_pointer_owners: [],
    });
    await store.rearrange({ operation: { kind: 'move_to_upper_row', tile: autoTile } });
    expect(store.getSnapshot().notice).toEqual({ kind: 'error', code: 'auto_sort_locked' });
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(0);
    expect(store.getSnapshot().gestureDiagnostics.rejected_commands_count).toBe(1);

    // In-place loadFixture resets rejection tracking while preserving raw gesture baseline.
    await store.loadFixture('manual-sorting');
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(0);
    expect(store.getSnapshot().gestureDiagnostics.rejected_commands_count).toBe(0);
    store.recordGestureDiagnostics({
      committed_commands_count: 2,
      cancelled_gestures_count: 1,
      active_pointer_owners: [],
    });
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(1);
    expect(store.getSnapshot().gestureDiagnostics.cancelled_gestures_count).toBe(0);

    // Simulate TableStage remount (raw counters drop below previous baseline) -> resets baselines cleanly.
    store.recordGestureDiagnostics({
      committed_commands_count: 1,
      cancelled_gestures_count: 0,
      active_pointer_owners: [],
    });
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(1);

    // Navigate home -> loadFixture resets all gesture tracking cleanly.
    store.returnHome();
    await store.loadFixture('manual-sorting');
    store.recordGestureDiagnostics({
      committed_commands_count: 1,
      cancelled_gestures_count: 0,
      active_pointer_owners: [],
    });
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(1);

    await engine.dispose();
  });
});
