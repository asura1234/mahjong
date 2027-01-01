import type { GameStore, GameStoreState } from '@mahjong/game-store';
import type {
  HitLayoutSnapshot,
  LogRecord,
  QaBridge,
  QaInspectOptions,
  QaInspectSnapshot,
} from '@mahjong/ui-contract';

export interface CreateQaBridgeOptions {
  readonly store: GameStore;
  readonly getLatestLayout: () => HitLayoutSnapshot | null;
  readonly getLocalizedNotice?: () => string | null;
  readonly getLogs: () => readonly LogRecord[];
  readonly collectDomText?: () => readonly string[];
}

function isTimerPausedState(state: GameStoreState): boolean {
  return (
    state.screen !== 'table' ||
    state.modal !== null ||
    state.godView !== null ||
    state.backgroundPaused ||
    state.animation !== null
  );
}

function extractProjectionSummary(proj: GameStoreState['projection']) {
  if (proj === null) {
    return {
      phase: null,
      game_id: null,
      preset_id: null,
      branch: null,
      practice_god_view_used: false,
    };
  }
  return {
    phase: proj.phase,
    game_id: proj.game_id,
    preset_id: proj.preset_id,
    branch: proj.branch,
    practice_god_view_used: proj.practice_god_view_used,
  };
}

function buildInspectBase(
  state: GameStoreState,
  layout: HitLayoutSnapshot | null,
  localizedNotice: string | null,
): QaInspectSnapshot {
  const summary = extractProjectionSummary(state.projection);
  return {
    screen: state.screen,
    ...summary,
    offline: state.offline,
    modal_kind: state.modal?.kind ?? null,
    locale: state.preferences.locale,
    last_notice: localizedNotice ?? state.toastMessage,
    presets_count: state.presets.length,
    saved_games_count: state.savedGames.length,
    god_view_open: state.godView !== null,
    canvas_frame_seq: layout?.canvas_frame_seq ?? 0,
    layout,
    timers: {
      discard_remaining_ms: state.timers.discardRemainingMs,
      response_remaining_ms: state.timers.responseRemainingMs,
      paused: isTimerPausedState(state),
    },
    gesture_diagnostics: state.gestureDiagnostics,
    seat_view: state.projection,
    god_view: state.godView,
  };
}

export function createReadOnlyQaBridge(options: CreateQaBridgeOptions): QaBridge {
  const { store, getLatestLayout, getLocalizedNotice, getLogs, collectDomText } = options;

  const inspect = (inspectOptions?: QaInspectOptions): QaInspectSnapshot => {
    const layout = getLatestLayout();
    const base = buildInspectBase(store.getSnapshot(), layout, getLocalizedNotice?.() ?? null);

    if (inspectOptions?.includeText === true) {
      const texts: string[] = [];
      if (layout !== null) {
        texts.push(...layout.visible_texts);
      }
      if (collectDomText !== undefined) {
        texts.push(...collectDomText());
      }
      return { ...base, visible_text: texts };
    }

    return base;
  };

  return {
    inspect,
    loadFixture: async (fixtureId, seed, presetId) => {
      await store.loadFixture(fixtureId, seed, presetId);
      return inspect();
    },
    loadPosition: async (positionJsonl) => {
      await store.loadPosition(positionJsonl);
      return inspect();
    },
    advanceClock: async (deltaMs) => {
      await store.advanceClock(deltaMs);
      return inspect();
    },
    setOffline: (offline) => {
      store.setOffline(offline);
    },
    getLogs,
  };
}
