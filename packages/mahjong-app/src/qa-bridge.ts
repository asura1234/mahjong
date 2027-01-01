import type { GameStore } from '@mahjong/game-store';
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
  readonly getLogs: () => readonly LogRecord[];
  readonly collectDomText?: () => readonly string[];
}

export function createReadOnlyQaBridge(options: CreateQaBridgeOptions): QaBridge {
  const { store, getLatestLayout, getLogs, collectDomText } = options;

  const inspect = (inspectOptions?: QaInspectOptions): QaInspectSnapshot => {
    const state = store.getSnapshot();
    const layout = getLatestLayout();
    const paused =
      state.screen !== 'table' ||
      state.modal !== null ||
      state.godView !== null ||
      state.backgroundPaused ||
      state.animation !== null;

    const base: QaInspectSnapshot = {
      screen: state.screen,
      phase: state.projection?.phase ?? null,
      game_id: state.projection?.game_id ?? null,
      preset_id: state.projection?.preset_id ?? null,
      branch: state.projection?.branch ?? null,
      offline: state.offline,
      modal_kind: state.modal?.kind ?? null,
      locale: state.preferences.locale,
      last_notice: state.toastMessage ?? state.lastError,
      presets_count: state.presets.length,
      saved_games_count: state.savedGames.length,
      practice_god_view_used: state.projection?.practice_god_view_used ?? false,
      god_view_open: state.godView !== null,
      canvas_frame_seq: layout?.canvas_frame_seq ?? 0,
      layout,
      timers: {
        discard_remaining_ms: state.timers.discardRemainingMs,
        response_remaining_ms: state.timers.responseRemainingMs,
        paused,
      },
      gesture_diagnostics: state.gestureDiagnostics,
      seat_view: state.projection,
      god_view: state.godView,
    };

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
