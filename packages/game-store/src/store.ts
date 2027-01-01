import type {
  Action,
  GestureDiagnosticsSnapshot,
  RearrangeRequest,
  SavedGameSummary,
  SeatProjectionResponse,
  StoredGamePayload,
  Suit,
  UserPreferences,
} from '@mahjong/ui-contract';

import {
  BOT_STEP_BATCH_DEFAULT,
  BOT_STEP_BATCH_FOLLOWUP,
  EXCHANGE_TILE_COUNT,
  INITIAL_SEED,
  MAX_BOT_STEP_LOOPS,
} from './constants.js';
import {
  bareCallAction,
  buildInitialState,
  isTimerPaused,
  matchesCallKind,
  toggleSameSuitSelection,
} from './store-helpers.js';
import { buildLifecycleMethods, type StoreRuntime } from './store-lifecycle.js';
import {
  clampResponseTimerSeconds,
  syncTimersForProjection,
  tickActiveTimers,
} from './timers.js';
import type {
  ActiveModal,
  CallButtonKind,
  CreateGameStoreOptions,
  GameStore,
  GameStoreState,
} from './types.js';

function createStoreRuntime(
  options: CreateGameStoreOptions,
  listeners: Set<() => void>,
): StoreRuntime {
  let state = buildInitialState(options.initialPreferences);
  let seedCounter = INITIAL_SEED;

  const emit = (next: GameStoreState): void => {
    state = next;
    for (const listener of listeners) {
      listener();
    }
  };

  const persistCurrentGame = async (projection: SeatProjectionResponse): Promise<void> => {
    try {
      const exported = await options.engine.exportReplay();
      const summary: SavedGameSummary = {
        game_id: projection.game_id,
        preset_id: projection.preset_id,
        preset_name: projection.preset_name,
        status: projection.result !== null ? 'finished' : 'in_progress',
        updated_at: options.clock.nowIso(),
        branch_count: projection.branches.length,
        active_branch: projection.branch,
        practice_god_view_used: exported.practice_god_view_used,
      };
      const payload: StoredGamePayload = {
        summary,
        meta: exported.meta,
        events_jsonl: exported.events_jsonl,
      };
      await options.storage.saveGame(payload);
      const savedGames = await options.storage.listGames();
      emit({ ...state, savedGames });
    } catch (error: unknown) {
      options.logger.warn('game-store', 'failed to persist replay bundle', {
        reason: error instanceof Error ? error.message : String(error),
      });
    }
  };

  const applyProjection = (projection: SeatProjectionResponse, keepGodView: boolean): void => {
    const timers = syncTimersForProjection(state.timers, projection, state.preferences);
    const nextModal: ActiveModal =
      projection.phase === 'settlement' || projection.result !== null
        ? { kind: 'settlement' }
        : state.modal;
    emit({
      ...state,
      screen: 'table',
      loading: false,
      projection,
      godView: keepGodView ? state.godView : null,
      modal: nextModal,
      timers,
      exchangeSelected: projection.phase === 'exchange' ? state.exchangeSelected : [],
      lastError: null,
    });
  };

  return {
    options,
    getState: () => state,
    emit,
    persistCurrentGame,
    applyProjection,
    nextSeed: (override?: number) => {
      seedCounter += 1;
      return override ?? seedCounter;
    },
  };
}

function buildGameplayMethods(rt: StoreRuntime) {
  const { engine, logger } = rt.options;
  const submitAction = async (action: Action, stepBotsAfter = true): Promise<void> => {
    try {
      const result = await engine.submitAction({
        action,
        step_bots_after: stepBotsAfter,
        max_bot_steps: BOT_STEP_BATCH_DEFAULT,
      });
      let latestView = result.view;
      if (stepBotsAfter) {
        for (let i = 0; i < MAX_BOT_STEP_LOOPS; i += 1) {
          if (
            latestView.result !== null ||
            latestView.human_decision !== null ||
            latestView.pending_bot_seats.length === 0
          ) {
            break;
          }
          latestView = (
            await engine.stepBots({ max_steps: BOT_STEP_BATCH_FOLLOWUP, auto_draw_human: false })
          ).view;
        }
      }
      const cur = rt.getState();
      if (cur.modal?.kind === 'chooseChi' || cur.modal?.kind === 'chooseKong') {
        rt.emit({ ...cur, modal: null });
      }
      rt.applyProjection(latestView, false);
      await rt.persistCurrentGame(latestView);
    } catch (error: unknown) {
      const message = error instanceof Error ? error.message : String(error);
      rt.emit({ ...rt.getState(), lastError: message, toastMessage: message });
    }
  };

  const closeGodView = (): void => { rt.emit({ ...rt.getState(), godView: null }); };

  return {
    submitAction,
    triggerCallButton: async (kind: CallButtonKind) => {
      const decision = rt.getState().projection?.human_decision;
      if (decision === null || decision === undefined) {
        return;
      }
      const legalMatches = decision.legal_actions.filter((action) => matchesCallKind(action, kind));
      if (legalMatches.length > 1 && (kind === 'chi' || kind === 'kong')) {
        const modalKind = kind === 'chi' ? 'chooseChi' : 'chooseKong';
        rt.emit({ ...rt.getState(), modal: { kind: modalKind, options: legalMatches } });
        return;
      }
      await submitAction(legalMatches[0] ?? bareCallAction(kind), true);
    },
    toggleExchangeTile: (handle: number) => {
      const cur = rt.getState();
      if (cur.projection?.phase !== 'exchange') {
        return;
      }
      rt.emit({
        ...cur,
        exchangeSelected: toggleSameSuitSelection(cur.projection, cur.exchangeSelected, handle),
      });
    },
    confirmExchange: async () => {
      const [h0, h1, h2] = rt.getState().exchangeSelected;
      if (
        rt.getState().exchangeSelected.length !== EXCHANGE_TILE_COUNT ||
        h0 === undefined ||
        h1 === undefined ||
        h2 === undefined
      ) {
        return;
      }
      await submitAction({ Exchange: [h0, h1, h2] }, true);
    },
    chooseMissingSuit: async (suit: Suit) => submitAction({ ChooseMissingSuit: suit }, true),
    rearrange: async (request: RearrangeRequest) => {
      try {
        const result = await engine.rearrange(request);
        rt.applyProjection(result.view, rt.getState().godView !== null);
        await rt.persistCurrentGame(result.view);
      } catch (error: unknown) {
        const message = error instanceof Error ? error.message : String(error);
        rt.emit({ ...rt.getState(), lastError: message });
      }
    },
    undo: async (steps = 1) => {
      try {
        const result = await engine.undo({ steps });
        rt.emit({ ...rt.getState(), modal: null, godView: null });
        rt.applyProjection(result.view, false);
        await rt.persistCurrentGame(result.view);
      } catch (error: unknown) {
        const message = error instanceof Error ? error.message : String(error);
        rt.emit({ ...rt.getState(), lastError: message, toastMessage: message });
      }
    },
    toggleGodView: async () => {
      if (rt.getState().godView !== null) {
        closeGodView();
        return;
      }
      const godView = await engine.godView();
      const seatView = await engine.seatView();
      rt.emit({ ...rt.getState(), godView, projection: seatView });
      await rt.persistCurrentGame(seatView);
    },
    closeGodView,
    advanceClock: async (deltaMs: number) => {
      const cur = rt.getState();
      const outcome = tickActiveTimers(cur.timers, deltaMs, isTimerPaused(cur));
      rt.emit({ ...cur, timers: outcome.next });
      if (outcome.expired !== null && rt.getState().projection?.human_decision !== null) {
        try {
          const result = await engine.expireHuman({
            step_bots_after: outcome.expired === 'response',
            max_bot_steps: 64,
          });
          rt.applyProjection(result.view, false);
          await rt.persistCurrentGame(result.view);
        } catch (error: unknown) {
          logger.warn('game-store', 'timer expiration skipped', {
            reason: error instanceof Error ? error.message : String(error),
          });
        }
      }
    },
  };
}

export function createGameStore(options: CreateGameStoreOptions): GameStore {
  const listeners = new Set<() => void>();
  const rt = createStoreRuntime(options, listeners);

  return {
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    getSnapshot: () => rt.getState(),
    ...buildLifecycleMethods(rt),
    ...buildGameplayMethods(rt),
    skipAnimation: () => { rt.emit({ ...rt.getState(), animation: null }); },
    updatePreferences: (patch: Partial<UserPreferences>) => {
      const cur = rt.getState();
      rt.emit({
        ...cur,
        preferences: {
          ...cur.preferences,
          ...patch,
          responseTimerSeconds: clampResponseTimerSeconds(
            patch.responseTimerSeconds ?? cur.preferences.responseTimerSeconds,
          ),
        },
      });
    },
    openModal: (modal: ActiveModal) => { rt.emit({ ...rt.getState(), modal }); },
    closeModal: () => { rt.emit({ ...rt.getState(), modal: null }); },
    setOffline: (offline: boolean) => { rt.emit({ ...rt.getState(), offline }); },
    setBackgroundPaused: (paused: boolean) => { rt.emit({ ...rt.getState(), backgroundPaused: paused }); },
    recordGestureDiagnostics: (diagnostics: GestureDiagnosticsSnapshot) => { rt.emit({ ...rt.getState(), gestureDiagnostics: diagnostics }); },
    returnHome: () => { rt.emit({
        ...rt.getState(),
        screen: 'home',
        godView: null,
        modal: null,
        animation: null,
        toastMessage: null,
      }); },
  };
}
