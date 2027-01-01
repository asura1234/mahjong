import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMemoryGameStorage } from '@mahjong/game-storage';
import { createNoopLogger, type ClockPort, type IdGeneratorPort } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import {
  clampResponseTimerSeconds,
  createGameStore,
  DEFAULT_DISCARD_TIMER_SECONDS,
  DEFAULT_RESPONSE_TIMER_SECONDS,
} from '../src/index.js';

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

  it('runs exchange, missing suit, rearrange, false call, timer pause/expiry, undo, god view, and replay resume', async () => {
    const { store, storage, engine } = createTestStore();
    await store.initialize();
    await store.startMatch(42);

    const started = store.getSnapshot();
    expect(started.screen).toBe('table');
    expect(started.projection?.phase).toBe('exchange');
    expect(started.animation?.kind).toBe('dice');
    store.skipAnimation();
    expect(store.getSnapshot().animation).toBeNull();

    // Select 3 same-suit tiles for 换三张 and confirm.
    const hand = store.getSnapshot().projection?.seat_view.hand ?? [];
    const bySuit = new Map<string, number[]>();
    for (const tile of hand) {
      if ('Suited' in tile.kind) {
        const list = bySuit.get(tile.kind.Suited.suit) ?? [];
        list.push(tile.handle);
        bySuit.set(tile.kind.Suited.suit, list);
      }
    }
    const threeHandles = [...bySuit.values()].find((list) => list.length >= 3) ?? [];
    store.toggleExchangeTile(threeHandles[0] as number);
    store.toggleExchangeTile(threeHandles[0] as number); // toggle off
    for (const h of threeHandles.slice(0, 3)) {
      store.toggleExchangeTile(h);
    }
    await store.confirmExchange();
    expect(store.getSnapshot().projection?.phase).toBe('missing_suit');

    await store.chooseMissingSuit('Tiao');
    expect(store.getSnapshot().projection?.phase).toBe('discard');

    // Rearrange into 2 rows.
    const firstTile = store.getSnapshot().projection?.seat_view.layout.rows[0]?.[0] as number;
    await store.rearrange({ operation: { kind: 'move_to_upper_row', tile: firstTile } });
    expect(store.getSnapshot().projection?.seat_view.layout.rows).toHaveLength(2);

    // Trigger illegal call (own-turn Pong/Chi/Kong/Win/Pass) -> adjudicated by Rust without crashing.
    await store.triggerCallButton('pong');
    await store.triggerCallButton('chi');
    await store.triggerCallButton('kong');
    await store.triggerCallButton('win');
    await store.triggerCallButton('pass');
    expect(store.getSnapshot().projection?.phase).toBe('discard');

    // Error handling paths: invalid rearrange, impossible undo, missing saved game.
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
    expect(store.getSnapshot().gestureDiagnostics.committed_commands_count).toBe(2);

    // Load settlement fixture -> win via 自摸 -> remaining bots finish -> opens settlement modal.
    await store.loadFixture('sichuan-multi-win-settlement');
    await store.triggerCallButton('win');
    expect(store.getSnapshot().modal?.kind).toBe('settlement');

    // Verify exchange switching suits and incomplete confirm guard.
    await store.loadFixture('sichuan-opening-setup');
    const exHand = store.getSnapshot().projection?.seat_view.hand ?? [];
    const firstSuited = exHand.find((t) => 'Suited' in t.kind);
    const otherSuited = exHand.find(
      (t) =>
        'Suited' in t.kind &&
        firstSuited !== undefined &&
        'Suited' in firstSuited.kind &&
        t.kind.Suited.suit !== firstSuited.kind.Suited.suit,
    );
    if (firstSuited !== undefined && otherSuited !== undefined) {
      store.toggleExchangeTile(firstSuited.handle);
      store.toggleExchangeTile(otherSuited.handle);
      expect(store.getSnapshot().exchangeSelected).toEqual([otherSuited.handle]);
      await store.confirmExchange(); // < 3 tiles -> no-op
      expect(store.getSnapshot().projection?.phase).toBe('exchange');
    }

    // Reload a playable discard state for timer/god-view/undo/replay assertions.
    await store.loadFixture('undo-and-branching');
    store.skipAnimation();

    // Timers pause while modal or background is active, and expire when unpaused.
    store.openModal({ kind: 'settings', scope: 'table' });
    const beforePausedMs = store.getSnapshot().timers.discardRemainingMs;
    await store.advanceClock(5000);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(beforePausedMs);
    store.closeModal();

    store.setBackgroundPaused(true);
    await store.advanceClock(5000);
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(beforePausedMs);
    store.setBackgroundPaused(false);

    // Expire discard timer (60s) -> 漏打 recorded once, discard remains due.
    await store.advanceClock(65_000);
    expect(store.getSnapshot().timers.discardExpiredFired).toBe(true);
    expect(store.getSnapshot().projection?.phase).toBe('discard');

    // God view sets practice flag; closing hides godView immediately while retaining flag.
    await store.toggleGodView();
    expect(store.getSnapshot().godView?.practice_god_view_used).toBe(true);
    await store.toggleGodView();
    expect(store.getSnapshot().godView).toBeNull();
    expect(store.getSnapshot().projection?.practice_god_view_used).toBe(true);

    // Undo preserves practice flag and forks branch 1.
    await store.undo(1);
    expect(store.getSnapshot().projection?.branch).toBe(1);
    expect(store.getSnapshot().projection?.practice_god_view_used).toBe(true);

    // Saved games list and resume work end-to-end.
    const savedId = store.getSnapshot().projection?.game_id as string;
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

    // Response window timer defaults to 3s and auto-expires as Pass (advancing past the old window).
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
});
