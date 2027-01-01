import type {
  DifficultyId,
  GestureDiagnosticsSnapshot,
  OpponentSeat,
  SeatProjectionResponse,
  TableNotice,
} from '@mahjong/ui-contract';

import { DEFAULT_PRESET_ID, parseEngineErrorNotice } from './store-helpers.js';
import { createEmptyTimers } from './timers.js';
import type { CreateGameStoreOptions, GameStoreState } from './types.js';

export interface StoreRuntime {
  readonly options: CreateGameStoreOptions;
  getState(): GameStoreState;
  emit(next: GameStoreState): void;
  persistCurrentGame(projection: SeatProjectionResponse): Promise<void>;
  applyProjection(
    projection: SeatProjectionResponse,
    keepGodView: boolean,
    notice?: TableNotice | null,
  ): void;
  recordEngineRejection(fromGesture: boolean): void;
  reconcileGestureDiagnostics(diagnostics: GestureDiagnosticsSnapshot): void;
  resetGestureTracking(tableUnmounted: boolean): GestureDiagnosticsSnapshot;
  nextSeed(override?: number): number;
}

function resetLoadingState(rt: StoreRuntime, cur: GameStoreState): GameStoreState {
  return {
    ...cur,
    loading: true,
    modal: null,
    animation: null,
    exchangeSelected: [],
    lastError: null,
    notice: null,
    timers: createEmptyTimers(),
    gestureDiagnostics: rt.resetGestureTracking(cur.screen !== 'table'),
  };
}

function emitLoadFailure(rt: StoreRuntime, error: unknown): void {
  rt.emit({
    ...rt.getState(),
    loading: false,
    lastError: error instanceof Error ? error.message : String(error),
    notice: parseEngineErrorNotice(error),
  });
}

export function buildLifecycleMethods(rt: StoreRuntime) {
  const { engine, storage, idGen } = rt.options;
  return {
    initialize: async () => {
      rt.emit({ ...rt.getState(), loading: true, lastError: null });
      try {
        const [presets, savedGames] = await Promise.all([engine.listPresets(), storage.listGames()]);
        const defaultPreset = presets.find((p) => p.is_default)?.id ?? DEFAULT_PRESET_ID;
        const cur = rt.getState();
        rt.emit({
          ...cur,
          loading: false,
          presets,
          savedGames,
          setupDraft: { ...cur.setupDraft, presetId: defaultPreset },
        });
      } catch (error: unknown) {
        emitLoadFailure(rt, error);
      }
    },
    openSetup: () => {
      const cur = rt.getState();
      rt.emit({
        ...cur,
        screen: 'setup',
        modal: null,
        lastError: null,
        notice: null,
        setupDraft: { ...cur.setupDraft, searchQuery: '' },
      });
    },
    updateSetupDraft: (patch: Partial<GameStoreState['setupDraft']>) => {
      const cur = rt.getState();
      rt.emit({ ...cur, setupDraft: { ...cur.setupDraft, ...patch } });
    },
    setSeatDifficulty: (seat: OpponentSeat, difficulty: DifficultyId) => {
      if (difficulty !== 'beginner') {
        return;
      }
      const cur = rt.getState();
      rt.emit({
        ...cur,
        setupDraft: {
          ...cur.setupDraft,
          seatDifficulties: { ...cur.setupDraft.seatDifficulties, [seat]: difficulty },
        },
      });
    },
    cancelSetup: () => {
      const cur = rt.getState();
      rt.emit({
        ...cur,
        screen: 'home',
        modal: null,
        lastError: null,
        notice: null,
        setupDraft: { ...cur.setupDraft, searchQuery: '' },
      });
    },
    startMatch: async (seedOverride?: number) => {
      rt.emit(resetLoadingState(rt, rt.getState()));
      try {
        const cur = rt.getState();
        const projection = await engine.newGame({
          preset_id: cur.setupDraft.presetId,
          seed: rt.nextSeed(seedOverride),
          human_seat: 0,
          dealer: 0,
          human_sort_plan: cur.preferences.sortPlan,
          bot_profile: 'beginner_tree_search',
          game_id: idGen.nextId('game'),
        });
        const openingAnim = cur.preferences.diceAnimation
          ? { kind: 'dice' as const, progress: 0, label: 'dice' }
          : null;
        rt.emit({ ...rt.getState(), animation: openingAnim, modal: null });
        rt.applyProjection(projection, false, null);
        await rt.persistCurrentGame(projection);
      } catch (error: unknown) {
        emitLoadFailure(rt, error);
      }
    },
    loadFixture: async (fixtureId: string, seed?: number, presetId?: string) => {
      rt.emit(resetLoadingState(rt, rt.getState()));
      try {
        const projection = await engine.loadFixture({
          fixture_id: fixtureId,
          ...(seed !== undefined ? { seed } : {}),
          ...(presetId !== undefined ? { preset_id: presetId } : {}),
        });
        rt.emit({ ...rt.getState(), timers: createEmptyTimers() });
        rt.applyProjection(projection, false, null);
      } catch (error: unknown) {
        emitLoadFailure(rt, error);
      }
    },
    loadPosition: async (positionJsonl: string) => {
      rt.emit(resetLoadingState(rt, rt.getState()));
      try {
        const projection = await engine.loadPosition({
          position_jsonl: positionJsonl,
          human_seat: 0,
          bot_profile: 'beginner_tree_search',
        });
        rt.emit({ ...rt.getState(), timers: createEmptyTimers() });
        rt.applyProjection(projection, false, null);
      } catch (error: unknown) {
        emitLoadFailure(rt, error);
      }
    },
    openReplayHistory: async () => {
      const savedGames = await storage.listGames();
      rt.emit({ ...rt.getState(), savedGames, modal: { kind: 'replay' } });
    },
    resumeSavedGame: async (gameId: string) => {
      try {
        const stored = await storage.loadGame(gameId);
        if (stored === null) {
          rt.emit({
            ...rt.getState(),
            lastError: `Saved game not found: ${gameId}`,
            notice: { kind: 'error', code: 'saved_game_not_found' },
          });
          return;
        }
        rt.emit(resetLoadingState(rt, rt.getState()));
        const projection = await engine.loadReplay({
          meta: stored.meta,
          events_jsonl: stored.events_jsonl,
          human_seat: 0,
          bot_profile: 'beginner_tree_search',
          practice_god_view_used: stored.summary.practice_god_view_used,
        });
        rt.applyProjection(projection, false, null);
      } catch (error: unknown) {
        emitLoadFailure(rt, error);
      }
    },
  };
}
