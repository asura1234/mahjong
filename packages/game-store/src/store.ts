import type {
  Action,
  GestureDiagnosticsSnapshot,
  RearrangeRequest,
  SavedGameSummary,
  SeatProjectionResponse,
  StoredGamePayload,
  Suit,
  TableNotice,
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
  extractViolationNotice,
  isTimerPaused,
  matchesCallKind,
  parseEngineErrorNotice,
  toggleSameSuitSelection,
} from './store-helpers.js';
import { buildLifecycleMethods, type StoreRuntime } from './store-lifecycle.js';
import {
  clampResponseTimerSeconds,
  syncTimersForPreferenceChange,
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
  let rejectedGestureCount = 0;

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

  const applyProjection = (
    projection: SeatProjectionResponse,
    keepGodView: boolean,
    notice: TableNotice | null = null,
  ): void => {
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
      notice,
      toastMessage: null,
      lastError: null,
    });
  };

  const recordEngineRejection = (fromGesture: boolean): void => {
    if (fromGesture) {
      rejectedGestureCount += 1;
    }
    const prev = state.gestureDiagnostics;
    emit({
      ...state,
      gestureDiagnostics: {
        ...prev,
        committed_commands_count: fromGesture
          ? Math.max(0, prev.committed_commands_count - 1)
          : prev.committed_commands_count,
        rejected_commands_count: (prev.rejected_commands_count ?? 0) + 1,
      },
    });
  };

  return {
    options,
    getState: () => state,
    emit,
    persistCurrentGame,
    applyProjection,
    recordEngineRejection,
    nextSeed: (override?: number) => {
      seedCounter += 1;
      return override ?? seedCounter;
    },
    getRejectedGestureCount: () => rejectedGestureCount,
  };
}

async function submitActionOnRuntime(
  rt: StoreRuntime,
  action: Action,
  stepBotsAfter: boolean,
  fromGesture: boolean,
): Promise<void> {
  const { engine } = rt.options;
  try {
    const result = await engine.submitAction({
      action,
      step_bots_after: stepBotsAfter,
      max_bot_steps: BOT_STEP_BATCH_DEFAULT,
    });
    let latestView = result.view;
    let violationNotice = extractViolationNotice(result.visible_delta.events);
    if (stepBotsAfter) {
      for (let i = 0; i < MAX_BOT_STEP_LOOPS; i += 1) {
        if (latestView.result !== null || latestView.human_decision !== null || latestView.pending_bot_seats.length === 0) {
          break;
        }
        const followUp = await engine.stepBots({ max_steps: BOT_STEP_BATCH_FOLLOWUP, auto_draw_human: false });
        latestView = followUp.view;
        violationNotice = extractViolationNotice(followUp.visible_delta.events) ?? violationNotice;
      }
    }
    const cur = rt.getState();
    if (cur.modal?.kind === 'chooseChi' || cur.modal?.kind === 'chooseKong') {
      rt.emit({ ...cur, modal: null });
    }
    rt.applyProjection(latestView, false, violationNotice);
    await rt.persistCurrentGame(latestView);
  } catch (error: unknown) {
    rt.recordEngineRejection(fromGesture);
    rt.emit({
      ...rt.getState(),
      lastError: error instanceof Error ? error.message : String(error),
      notice: parseEngineErrorNotice(error),
      toastMessage: null,
    });
  }
}

function buildGameplayMethods(rt: StoreRuntime) {
  const { engine, logger } = rt.options;
  const submitAction = (action: Action, stepBotsAfter = true, fromGesture = false): Promise<void> =>
    submitActionOnRuntime(rt, action, stepBotsAfter, fromGesture);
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
      const sorted = [...rt.getState().exchangeSelected].sort((a, b) => a - b);
      const [h0, h1, h2] = sorted;
      if (
        sorted.length !== EXCHANGE_TILE_COUNT ||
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
        const liveRevision = rt.getState().projection?.layout_revision;
        const effectiveRequest: RearrangeRequest =
          request.expected_revision === undefined && liveRevision !== undefined
            ? { operation: request.operation, expected_revision: liveRevision }
            : request;
        const result = await engine.rearrange(effectiveRequest);
        rt.applyProjection(result.view, rt.getState().godView !== null, null);
        await rt.persistCurrentGame(result.view);
      } catch (error: unknown) {
        rt.recordEngineRejection(true);
        rt.emit({ ...rt.getState(), lastError: error instanceof Error ? error.message : String(error), notice: parseEngineErrorNotice(error), toastMessage: null });
      }
    },
    undo: async (steps = 1) => {
      try {
        const result = await engine.undo({ steps });
        rt.emit({ ...rt.getState(), modal: null, godView: null });
        rt.applyProjection(result.view, false, null);
        await rt.persistCurrentGame(result.view);
      } catch (error: unknown) {
        rt.emit({ ...rt.getState(), lastError: error instanceof Error ? error.message : String(error), notice: parseEngineErrorNotice(error), toastMessage: null });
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
          const violationNotice = extractViolationNotice(result.visible_delta.events);
          rt.applyProjection(result.view, false, violationNotice);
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
      const nextPreferences: UserPreferences = {
        ...cur.preferences,
        ...patch,
        responseTimerSeconds: clampResponseTimerSeconds(
          patch.responseTimerSeconds ?? cur.preferences.responseTimerSeconds,
        ),
      };
      const timersChanged =
        patch.discardTimerSeconds !== undefined || patch.responseTimerSeconds !== undefined;
      rt.emit({
        ...cur,
        preferences: nextPreferences,
        timers: timersChanged
          ? syncTimersForPreferenceChange(cur.timers, cur.projection, nextPreferences)
          : cur.timers,
      });
    },
    openModal: (modal: ActiveModal) => { rt.emit({ ...rt.getState(), modal }); },
    closeModal: () => { rt.emit({ ...rt.getState(), modal: null }); },
    setOffline: (offline: boolean) => { rt.emit({ ...rt.getState(), offline }); },
    setBackgroundPaused: (paused: boolean) => { rt.emit({ ...rt.getState(), backgroundPaused: paused }); },
    recordGestureDiagnostics: (diagnostics: GestureDiagnosticsSnapshot) => {
      const cur = rt.getState();
      const rejectedCount = cur.gestureDiagnostics.rejected_commands_count ?? 0;
      rt.emit({
        ...cur,
        gestureDiagnostics: {
          ...diagnostics,
          committed_commands_count: Math.max(
            0,
            diagnostics.committed_commands_count - rt.getRejectedGestureCount(),
          ),
          rejected_commands_count: rejectedCount,
        },
      });
    },
    returnHome: () => { rt.emit({
        ...rt.getState(),
        screen: 'home',
        godView: null,
        modal: null,
        animation: null,
        notice: null,
        toastMessage: null,
      }); },
  };
}
