import { createMemoryGameStorage } from '@mahjong/game-storage';
import {
  createNoopLogger,
  type ClockPort,
  type EngineHostPort,
  type ExportReplayResponse,
  type GodViewResponse,
  type IdGeneratorPort,
  type PresetCatalogEntry,
  type SeatProjectionResponse,
  type StepResult,
  type TileRef,
} from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import { createGameStore } from '../src/index.js';

function makeSuitedHand(startHandle: number, suit: 'Wan' | 'Tong' | 'Tiao'): readonly TileRef[] {
  return Array.from({ length: 13 }, (_, idx) => ({
    handle: startHandle + idx,
    kind: { Suited: { suit, rank: (idx % 9) + 1 } },
  }));
}

function makeProjection(overrides: {
  readonly gameId: string;
  readonly presetId?: string;
  readonly phase: SeatProjectionResponse['phase'];
  readonly hand: readonly TileRef[];
  readonly window?: number;
  readonly hasHumanDecision?: boolean;
  readonly pendingBotSeats?: readonly number[];
}): SeatProjectionResponse {
  const handles = overrides.hand.map((t) => t.handle);
  const windowNum = overrides.window ?? 1;
  const hasDecision = overrides.hasHumanDecision ?? true;
  let rawPhase: SeatProjectionResponse['raw_phase'] = 'Discard';
  if (overrides.phase === 'exchange') {
    rawPhase = 'Setup';
  } else if (overrides.phase === 'response') {
    rawPhase = 'DiscardClaims';
  }
  return {
    game_id: overrides.gameId,
    preset_id: overrides.presetId ?? 'sichuan-xuezhan',
    preset_name: 'Sichuan Xuezhan',
    branch: 0,
    branches: [{ branch: 0, parent: null, fork_point: null }],
    hand: 0,
    seat_count: 4,
    human_seat: 0,
    layout_revision: 1,
    phase: overrides.phase,
    raw_phase: rawPhase,
    exchange_direction: overrides.phase === 'exchange' ? 'Clockwise' : null,
    dice_rolls: [{ dice: [3, 4], sum: 7 }],
    practice_god_view_used: false,
    undo_points: [],
    seat_view: {
      seat: 0,
      phase: rawPhase,
      dealer: 0,
      turn: overrides.phase === 'response' ? 1 : 0,
      hand: overrides.hand,
      drawn: null,
      own: {
        missing_suit: null,
        in_furiten: false,
        missed_win_pass: false,
        post_chi_forbidden: null,
        declared: [],
        riichi_locked: false,
        arrange_edits_remaining: null,
      },
      layout: { rows: [handles] },
      others: [],
      table: [0, 1, 2, 3].map((seat) => ({
        seat,
        active: true,
        score: 0,
        concealed_count: 13,
        melds: [],
        discards: [],
        revealed: [],
        declared: [],
        missing_suit: null,
      })),
      remaining: 55,
      public_indicator_faces: [],
      history: [],
    },
    drawn_slot: null,
    human_decision: hasDecision
      ? {
          key: {
            game: overrides.gameId,
            hand: 0,
            branch: 0,
            window: windowNum,
            seat: 0,
            decision: 0,
          },
          obligation: 1,
          offered: null,
          legal_actions: overrides.phase === 'response' ? ['Pass'] : [{ Discard: handles[0] ?? 0 }],
          attempts: [],
          punishable_attempts: [],
        }
      : null,
    pending_bot_seats: overrides.pendingBotSeats ?? [],
    status: { Waiting: [] },
    result: null,
    settlement: null,
    seat_controllers: [
      [0, 'Human'],
      [1, { Bot: 'beginner_tree_search' }],
      [2, { Bot: 'beginner_tree_search' }],
      [3, { Bot: 'beginner_tree_search' }],
    ],
  };
}

function makePreset(id: string, isDefault: boolean): PresetCatalogEntry {
  return {
    id,
    version: '1',
    name: id,
    family: 'sichuan',
    seat_count: 4,
    is_default: isDefault,
    edition_status: 'Finalized',
    edition_note: '',
    rules_summary: {
      seat_count: 4,
      starting_hand_size: 13,
      total_tiles: 108,
      capabilities: {
        exchange_direction: null,
        missing_suit: false,
        wildcards: false,
        flowers: false,
        supported_calls: ['pong', 'kong', 'win'],
      },
      continuation: null,
      min_score_points: 0,
      max_fan: null,
      base_points: 1,
    },
  };
}

function createFakeEngine(overrides: Partial<EngineHostPort> = {}): EngineHostPort {
  const defaultProj = makeProjection({
    gameId: 'game-default',
    phase: 'discard',
    hand: makeSuitedHand(1, 'Wan'),
  });
  const emptyStep = (view: SeatProjectionResponse): StepResult => ({
    bot_steps: [],
    visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
    view,
  });
  const defaultExport: ExportReplayResponse = {
    meta: { game_id: defaultProj.game_id },
    events_jsonl: '{"kind":"init"}\n',
    archive_jsonl: '',
    catalog_json: '{}',
    seat_export_jsonl: '',
    saved_position_jsonl: null,
    practice_god_view_used: false,
  };
  const defaultGodView: GodViewResponse = {
    game_id: defaultProj.game_id,
    branch: 0,
    phase: 'discard',
    practice_god_view_used: true,
    remaining_wall_count: 55,
    dice_rolls: [],
    seats: [],
    pending_offer: null,
  };
  return {
    engineVersion: () => Promise.resolve('0.1.0'),
    listPresets: () => Promise.resolve([makePreset('sichuan-xuezhan', true), makePreset('mcr-144', false)]),
    presetSummary: (id) => Promise.resolve(makePreset(id, id === 'sichuan-xuezhan')),
    listFixtures: () => Promise.resolve([]),
    newGame: () => Promise.resolve(defaultProj),
    loadReplay: () => Promise.resolve(defaultProj),
    loadPosition: () => Promise.resolve(defaultProj),
    loadFixture: () => Promise.resolve(defaultProj),
    seatView: () => Promise.resolve(defaultProj),
    godView: () => Promise.resolve(defaultGodView),
    visibleSince: () => Promise.resolve({ branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] }),
    classifyAction: () => Promise.resolve('Legal'),
    submitAction: () => Promise.resolve(emptyStep(defaultProj)),
    rearrange: () => Promise.resolve(emptyStep(defaultProj)),
    expireHuman: () => Promise.resolve(emptyStep(defaultProj)),
    stepBots: () => Promise.resolve(emptyStep(defaultProj)),
    undo: () => Promise.resolve(emptyStep(defaultProj)),
    exportReplay: () => Promise.resolve(defaultExport),
    dispose: () => Promise.resolve(),
    ...overrides,
  };
}

function createHarness(engineOverrides: Partial<EngineHostPort> = {}) {
  const nowMs = 1_700_000_000_000;
  let seq = 0;
  const clock: ClockPort = {
    nowMs: () => nowMs,
    nowIso: () => new Date(nowMs).toISOString(),
  };
  const idGen: IdGeneratorPort = {
    nextId: (prefix) => {
      seq += 1;
      return `${prefix}-${String(seq)}`;
    },
  };
  const storage = createMemoryGameStorage();
  const engine = createFakeEngine(engineOverrides);
  const store = createGameStore({
    engine,
    storage,
    clock,
    idGen,
    logger: createNoopLogger(),
  });
  return { store, storage, engine };
}

describe('game-store core state and lifecycle probes', () => {
  it('opening_dice_animation_completes_and_releases_timers_as_clock_advances', async () => {
    let expireCalls = 0;
    const discardProj = makeProjection({
      gameId: 'game-1',
      presetId: 'mcr-144',
      phase: 'discard',
      hand: makeSuitedHand(1, 'Wan'),
    });
    const { store } = createHarness({
      newGame: () => Promise.resolve(discardProj),
      expireHuman: () => {
        expireCalls += 1;
        return Promise.resolve({
          bot_steps: [],
          visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
          view: discardProj,
        });
      },
    });

    await store.initialize();
    store.updateSetupDraft({ presetId: 'mcr-144' });
    await store.startMatch(101);
    expect(store.getSnapshot().animation?.kind).toBe('dice');
    expect(store.getSnapshot().timers.discardRemainingMs).toBe(60_000);

    // Advance wall-clock time across 70 seconds without manual Skip Animation.
    for (let i = 0; i < 70; i += 1) {
      await store.advanceClock(1_000);
    }

    const snap = store.getSnapshot();
    expect({
      animation: snap.animation,
      discardRemainingMs: snap.timers.discardRemainingMs,
      expireCalls,
    }).toEqual({
      animation: null,
      discardRemainingMs: 0,
      expireCalls: 1,
    });
  });

  it('resume_saved_game_clears_stale_exchange_selection_from_previous_match', async () => {
    const matchA = makeProjection({
      gameId: 'game-1',
      phase: 'exchange',
      hand: makeSuitedHand(100, 'Wan'),
    });
    const matchB = makeProjection({
      gameId: 'game-2',
      phase: 'exchange',
      hand: makeSuitedHand(200, 'Tong'),
    });
    let current = matchA;
    const { store } = createHarness({
      newGame: (req) => {
        current = req.game_id === 'game-1' ? matchA : matchB;
        return Promise.resolve(current);
      },
      exportReplay: () =>
        Promise.resolve({
          meta: { game_id: current.game_id },
          events_jsonl: `{"game":"${current.game_id}"}\n`,
          archive_jsonl: '',
          catalog_json: '{}',
          seat_export_jsonl: '',
          saved_position_jsonl: null,
          practice_god_view_used: false,
        }),
      loadReplay: (req) => {
        const gid = req.meta?.['game_id'];
        current = gid === 'game-1' ? matchA : matchB;
        return Promise.resolve(current);
      },
    });

    await store.initialize();
    await store.startMatch(1);
    await store.startMatch(2);

    // Select 3 tiles from Match B during exchange phase.
    store.toggleExchangeTile(200);
    store.toggleExchangeTile(201);
    store.toggleExchangeTile(202);
    expect(store.getSnapshot().exchangeSelected).toEqual([200, 201, 202]);

    // Return home and resume Match A (also in exchange phase).
    store.returnHome();
    await store.resumeSavedGame('game-1');

    expect(store.getSnapshot().projection?.game_id).toBe('game-1');
    expect(store.getSnapshot().exchangeSelected).toEqual([]);
  });

  it('failed_lifecycle_load_resets_loading_state_and_records_error', async () => {
    const matchA = makeProjection({
      gameId: 'game-1',
      phase: 'discard',
      hand: makeSuitedHand(1, 'Wan'),
    });
    const { store } = createHarness({
      newGame: () => Promise.resolve(matchA),
      loadReplay: () => Promise.reject(new Error('corrupt replay jsonl')),
    });

    await store.initialize();
    await store.startMatch(1);
    store.returnHome();

    await store.resumeSavedGame('game-1').catch(() => undefined);
    const afterFailure = store.getSnapshot();
    // Navigating to setup afterwards must not keep Start Table disabled via stuck loading=true.
    store.openSetup();
    const afterOpenSetup = store.getSnapshot();
    expect({
      loadingAfterFailure: afterFailure.loading,
      loadingAfterOpenSetup: afterOpenSetup.loading,
      lastErrorAfterFailure: afterFailure.lastError,
    }).toEqual({
      loadingAfterFailure: false,
      loadingAfterOpenSetup: false,
      lastErrorAfterFailure: 'corrupt replay jsonl',
    });
  });

  it('response_timer_expiry_steps_remaining_bots_until_next_human_decision', async () => {
    const responseProj = makeProjection({
      gameId: 'game-resp',
      phase: 'response',
      hand: makeSuitedHand(1, 'Wan'),
      window: 5,
    });
    const midBotProj = makeProjection({
      gameId: 'game-resp',
      phase: 'discard',
      hand: makeSuitedHand(1, 'Wan'),
      window: 6,
      hasHumanDecision: false,
      pendingBotSeats: [1],
    });
    const nextHumanProj = makeProjection({
      gameId: 'game-resp',
      phase: 'discard',
      hand: makeSuitedHand(1, 'Wan'),
      window: 7,
      hasHumanDecision: true,
      pendingBotSeats: [],
    });

    let stepBotsCalls = 0;
    const { store } = createHarness({
      loadFixture: () => Promise.resolve(responseProj),
      expireHuman: () =>
        Promise.resolve({
          bot_steps: [{ seat: 1, phase: 'discard', action_kind: 'Discard' }],
          visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 1, events: [] },
          view: midBotProj,
        }),
      stepBots: () => {
        stepBotsCalls += 1;
        return Promise.resolve({
          bot_steps: [{ seat: 2, phase: 'discard', action_kind: 'Discard' }],
          visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 2, events: [] },
          view: nextHumanProj,
        });
      },
    });

    await store.initialize();
    await store.loadFixture('response-window-no-legal-call');
    expect(store.getSnapshot().timers.responseRemainingMs).toBe(3_000);

    await store.advanceClock(3_000);

    expect(stepBotsCalls).toBe(1);
    expect(store.getSnapshot().projection?.human_decision).not.toBeNull();
    expect(store.getSnapshot().projection?.pending_bot_seats).toEqual([]);
  });
});
