import {
  EXCHANGE_TILE_COUNT,
  matchesCallKind,
  type Action,
  type CallButtonKind,
  type GestureDiagnosticsSnapshot,
  type RearrangeRequest,
  type SavedGameSummary,
  type SeatProjectionResponse,
  type StoredGamePayload,
  type Suit,
  type TableNotice,
  type UserPreferences,
} from '@mahjong/ui-contract';

import { BOT_STEP_BATCH_DEFAULT, INITIAL_SEED } from './constants.js';
import { createGestureTracker } from './gesture-tracker.js';
import {
  advanceAnimationState,
  bareCallAction,
  buildInitialState,
  extractViolationNotice,
  isNonAnimationPaused,
  isTimerPaused,
  parseEngineErrorNotice,
  resolveRearrangeErrorNotice,
  stepRemainingBots,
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
  const gestureTracker = createGestureTracker();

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
      lastError: null,
    });
  };

  const recordEngineRejection = (fromGesture: boolean): void => {
    emit({
      ...state,
      gestureDiagnostics: gestureTracker.recordEngineRejection(fromGesture, state.gestureDiagnostics),
    });
  };

  const reconcileGestureDiagnostics = (diagnostics: GestureDiagnosticsSnapshot): void => {
    emit({
      ...state,
      gestureDiagnostics: gestureTracker.reconcile(diagnostics, state.gestureDiagnostics),
    });
  };

  return {
    options,
    getState: () => state,
    emit,
    persistCurrentGame,
    applyProjection,
    recordEngineRejection,
    reconcileGestureDiagnostics,
    resetGestureTracking: (tableUnmounted) => gestureTracker.reset(tableUnmounted),
    nextSeed: (override?: number) => {
      seedCounter += 1;
      return override ?? seedCounter;
    },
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
    const initialNotice = extractViolationNotice(result.visible_delta.events);
    const settled = stepBotsAfter
      ? await stepRemainingBots(engine, result.view, initialNotice)
      : { view: result.view, notice: initialNotice };
    const cur = rt.getState();
    const clearModal = cur.modal?.kind === 'chooseChi' || cur.modal?.kind === 'chooseKong';
    if (clearModal || cur.animation !== null) {
      rt.emit({ ...cur, modal: clearModal ? null : cur.modal, animation: null });
    }
    rt.applyProjection(settled.view, false, settled.notice);
    await rt.persistCurrentGame(settled.view);
  } catch (error: unknown) {
    rt.recordEngineRejection(fromGesture);
    rt.emit({
      ...rt.getState(),
      lastError: error instanceof Error ? error.message : String(error),
      notice: parseEngineErrorNotice(error),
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
        const cur = rt.getState();
        rt.emit({
          ...cur,
          lastError: error instanceof Error ? error.message : String(error),
          notice: resolveRearrangeErrorNotice(error, cur),
        });
      }
    },
    undo: async (steps = 1) => {
      try {
        const result = await engine.undo({ steps });
        rt.emit({ ...rt.getState(), modal: null, godView: null });
        rt.applyProjection(result.view, false, null);
        await rt.persistCurrentGame(result.view);
      } catch (error: unknown) {
        rt.emit({ ...rt.getState(), lastError: error instanceof Error ? error.message : String(error), notice: parseEngineErrorNotice(error) });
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
      const animStep = advanceAnimationState(cur.animation, deltaMs, isNonAnimationPaused(cur));
      const afterAnim: GameStoreState = { ...cur, animation: animStep.animation };
      const outcome = tickActiveTimers(afterAnim.timers, animStep.remainingDeltaMs, isTimerPaused(afterAnim));
      rt.emit({ ...afterAnim, timers: outcome.next });
      if (outcome.expired !== null && rt.getState().projection?.human_decision !== null) {
        try {
          const stepBotsAfter = outcome.expired === 'response';
          const result = await engine.expireHuman({
            step_bots_after: stepBotsAfter,
            max_bot_steps: BOT_STEP_BATCH_DEFAULT,
          });
          const initialNotice = extractViolationNotice(result.visible_delta.events);
          const settled = stepBotsAfter
            ? await stepRemainingBots(engine, result.view, initialNotice)
            : { view: result.view, notice: initialNotice };
          rt.applyProjection(settled.view, false, settled.notice);
          await rt.persistCurrentGame(settled.view);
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
      const discardTimerChanged = patch.discardTimerSeconds !== undefined;
      const responseTimerChanged = patch.responseTimerSeconds !== undefined;
      rt.emit({
        ...cur,
        preferences: nextPreferences,
        timers:
          discardTimerChanged || responseTimerChanged
            ? syncTimersForPreferenceChange(cur.timers, cur.projection, nextPreferences, {
                discardTimerChanged,
                responseTimerChanged,
              })
            : cur.timers,
      });
    },
    openModal: (modal: ActiveModal) => { rt.emit({ ...rt.getState(), modal }); },
    closeModal: () => { rt.emit({ ...rt.getState(), modal: null }); },
    setOffline: (offline: boolean) => { rt.emit({ ...rt.getState(), offline }); },
    setBackgroundPaused: (paused: boolean) => { rt.emit({ ...rt.getState(), backgroundPaused: paused }); },
    recordGestureDiagnostics: (diagnostics: GestureDiagnosticsSnapshot) => {
      rt.reconcileGestureDiagnostics(diagnostics);
    },
    returnHome: () => {
      rt.emit({
        ...rt.getState(),
        screen: 'home',
        godView: null,
        modal: null,
        animation: null,
        exchangeSelected: [],
        notice: null,
        gestureDiagnostics: rt.resetGestureTracking(true),
      });
    },
  };
}
