import { createGameStore, type GameStore, type GameStoreState } from '@mahjong/game-store';
import { createMahjongI18n } from '@mahjong/i18n';
import type { GestureCommand } from '@mahjong/table-gestures';
import {
  DisambiguationModal,
  GodViewOverlay,
  HomeScreen,
  MatchSetupScreen,
  ReplayModal,
  RulesModal,
  SettingsModal,
  SettlementModal,
  TableHud,
} from '@mahjong/ui';
import '@mahjong/ui/styles.css';
import type {
  HitLayoutSnapshot,
  LogRecord,
  MahjongHostBindings,
  PresetCatalogEntry,
  QaBridge,
  TableRenderScene,
} from '@mahjong/ui-contract';
import { useEffect, useMemo, useRef, useSyncExternalStore } from 'react';
import { I18nextProvider } from 'react-i18next';

import { createReadOnlyQaBridge } from './qa-bridge.js';
import { TableStage } from './TableStage.js';

declare global {
  interface Window {
    __MAHJONG_QA__?: QaBridge;
  }
}

export interface MahjongAppProps {
  readonly host: MahjongHostBindings;
  readonly getRecordedLogs?: () => readonly LogRecord[];
  readonly disableLiveTicker?: boolean;
}

function formatTimerLabel(
  discardRemainingMs: number | null,
  responseRemainingMs: number | null,
): { readonly label: string | null; readonly fraction: number | null; readonly urgent: boolean } {
  if (responseRemainingMs !== null) {
    const sec = Math.ceil(responseRemainingMs / 1000);
    return { label: `${String(sec)}s`, fraction: Math.min(1, responseRemainingMs / 3000), urgent: sec <= 2 };
  }
  if (discardRemainingMs !== null) {
    const sec = Math.ceil(discardRemainingMs / 1000);
    return { label: `${String(sec)}s`, fraction: Math.min(1, discardRemainingMs / 60000), urgent: sec <= 5 };
  }
  return { label: null, fraction: null, urgent: false };
}

function buildTableScene(state: GameStoreState): TableRenderScene | null {
  if (state.projection === null) {
    return null;
  }
  const timer = formatTimerLabel(state.timers.discardRemainingMs, state.timers.responseRemainingMs);
  return {
    projection: state.projection,
    appearance: {
      felt_color: state.preferences.feltColor,
      tile_back_color: state.preferences.tileBackColor,
      tile_face_style: state.preferences.tileFaceStyle,
    },
    seat_names: ['我', '阿柴', '小满', '团子'],
    timer_label: timer.label,
    timer_fraction: timer.fraction,
    timer_urgent: timer.urgent,
    exchange_selected: state.exchangeSelected,
    animation: state.animation,
    reduce_motion: false,
  };
}

function useAppHostEffects(
  host: MahjongHostBindings,
  store: GameStore,
  latestLayoutRef: React.RefObject<HitLayoutSnapshot | null>,
  rootRef: React.RefObject<HTMLDivElement | null>,
  getRecordedLogs: (() => readonly LogRecord[]) | undefined,
  disableLiveTicker: boolean,
): void {
  useEffect(() => {
    void store.initialize().then(() => {
      if (host.initialFixtureId !== undefined) {
        return store.loadFixture(host.initialFixtureId, host.initialSeed);
      }
      return undefined;
    });

    const qaBridge = createReadOnlyQaBridge({
      store,
      getLatestLayout: () => latestLayoutRef.current,
      getLogs: getRecordedLogs ?? (() => []),
      collectDomText: () =>
        (rootRef.current?.innerText ?? '')
          .split('\n')
          .map((line) => line.trim())
          .filter((line) => line.length > 0),
    });
    if (typeof window !== 'undefined') {
      window.__MAHJONG_QA__ = qaBridge;
    }

    const onVisibility = (): void => {
      if (typeof document !== 'undefined') {
        store.setBackgroundPaused(document.hidden);
      }
    };
    const onOffline = (): void => store.setOffline(true);
    const onOnline = (): void => store.setOffline(false);

    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibility);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('offline', onOffline);
      window.addEventListener('online', onOnline);
    }

    return () => {
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', onVisibility);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('offline', onOffline);
        window.removeEventListener('online', onOnline);
      }
    };
  }, [host, store, getRecordedLogs, latestLayoutRef, rootRef]);

  useEffect(() => {
    if (disableLiveTicker) {
      return;
    }
    let lastMs = host.clock.nowMs();
    const timer = setInterval(() => {
      const nowMs = host.clock.nowMs();
      const delta = nowMs - lastMs;
      lastMs = nowMs;
      if (delta > 0) {
        void store.advanceClock(delta);
      }
    }, 250);
    return () => {
      clearInterval(timer);
    };
  }, [disableLiveTicker, host.clock, store]);
}

function MahjongModalHost({
  state,
  activePreset,
  store,
}: {
  readonly state: GameStoreState;
  readonly activePreset: PresetCatalogEntry | null;
  readonly store: GameStore;
}) {
  return (
    <>
      {state.godView !== null ? (
        <GodViewOverlay
          godView={state.godView}
          locale={state.preferences.locale}
          onExit={store.closeGodView}
        />
      ) : null}

      {state.modal?.kind === 'settings' ? (
        <SettingsModal
          scope={state.modal.scope}
          preferences={state.preferences}
          onUpdate={store.updatePreferences}
          onClose={store.closeModal}
        />
      ) : null}

      {state.modal?.kind === 'rules' ? (
        <RulesModal preset={activePreset} onClose={store.closeModal} />
      ) : null}

      {state.modal?.kind === 'replay' ? (
        <ReplayModal
          savedGames={state.savedGames}
          onResume={(gameId) => void store.resumeSavedGame(gameId)}
          onClose={store.closeModal}
        />
      ) : null}

      {state.modal?.kind === 'settlement' && state.projection !== null ? (
        <SettlementModal
          projection={state.projection}
          onPlayAgain={() => void store.startMatch()}
          onReturnHome={store.returnHome}
        />
      ) : null}

      {state.modal?.kind === 'chooseChi' || state.modal?.kind === 'chooseKong' ? (
        <DisambiguationModal
          kind={state.modal.kind}
          options={state.modal.options}
          onSelect={(action) => void store.submitAction(action, true)}
          onClose={store.closeModal}
        />
      ) : null}
    </>
  );
}

export function MahjongApp({
  host,
  getRecordedLogs,
  disableLiveTicker = false,
}: MahjongAppProps) {
  const storeRef = useRef<GameStore | null>(null);
  if (storeRef.current === null) {
    storeRef.current = createGameStore({
      engine: host.engine,
      storage: host.storage,
      clock: host.clock,
      idGen: host.idGen,
      logger: host.logger,
    });
  }
  const store = storeRef.current;
  const i18n = useMemo(() => createMahjongI18n('zh-Hans'), []);
  const latestLayoutRef = useRef<HitLayoutSnapshot | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);

  const state = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getSnapshot);

  useEffect(() => {
    void i18n.changeLanguage(state.preferences.locale);
  }, [i18n, state.preferences.locale]);

  useAppHostEffects(host, store, latestLayoutRef, rootRef, getRecordedLogs, disableLiveTicker);

  const activePreset =
    state.presets.find((p) => p.id === (state.projection?.preset_id ?? state.setupDraft.presetId)) ??
    state.presets[0] ??
    null;
  const tableScene = buildTableScene(state);

  const handleGestureCommit = (command: GestureCommand): void => {
    if (command.kind === 'discard') {
      void store.submitAction({ Discard: command.handle }, true);
    } else if (command.kind === 'rearrange') {
      void store.rearrange({
        operation: command.operation,
        ...(state.projection !== null ? { expected_revision: state.projection.layout_revision } : {}),
      });
    } else {
      store.toggleExchangeTile(command.handle);
    }
  };

  return (
    <I18nextProvider i18n={i18n}>
      <div ref={rootRef} className="mj-root">
        {state.screen === 'home' ? (
          <HomeScreen
            defaultPreset={activePreset}
            offline={state.offline}
            onStartMatch={store.openSetup}
            onOpenReplay={() => void store.openReplayHistory()}
            onOpenSettings={() => store.openModal({ kind: 'settings', scope: 'game' })}
            onOpenRules={() => store.openModal({ kind: 'rules' })}
          />
        ) : null}

        {state.screen === 'setup' ? (
          <MatchSetupScreen
            presets={state.presets}
            selectedPresetId={state.setupDraft.presetId}
            searchQuery={state.setupDraft.searchQuery}
            expandedPresetId={state.setupDraft.expandedPresetId}
            seatDifficulties={state.setupDraft.seatDifficulties}
            loading={state.loading}
            onSelectPreset={(presetId) => store.updateSetupDraft({ presetId })}
            onSearchChange={(searchQuery) => store.updateSetupDraft({ searchQuery })}
            onToggleExpand={(presetId) =>
              store.updateSetupDraft({
                expandedPresetId: state.setupDraft.expandedPresetId === presetId ? null : presetId,
              })
            }
            onSetDifficulty={store.setSeatDifficulty}
            onBack={store.cancelSetup}
            onStart={() => void store.startMatch()}
          />
        ) : null}

        {state.screen === 'table' && state.projection !== null && tableScene !== null ? (
          <div className="mj-table-wrapper" data-screen="table">
            <TableStage
              scene={tableScene}
              overlayBlocked={state.modal !== null || state.godView !== null}
              godViewOpen={state.godView !== null}
              onCommit={handleGestureCommit}
              onUndoHotkey={() => void store.undo(1)}
              onLayoutPublished={(layout) => {
                latestLayoutRef.current = layout;
              }}
              onDiagnosticsChange={store.recordGestureDiagnostics}
            />
            <TableHud
              projection={state.projection}
              preset={activePreset}
              locale={state.preferences.locale}
              promptsEnabled={state.preferences.promptsEnabled}
              godViewOpen={state.godView !== null}
              offline={state.offline}
              exchangeSelectedCount={state.exchangeSelected.length}
              toastMessage={state.toastMessage}
              hasAnimation={state.animation !== null}
              onCall={(kind) => void store.triggerCallButton(kind)}
              onDraw={() => void store.submitAction('Draw', true)}
              onConfirmExchange={() => void store.confirmExchange()}
              onChooseMissingSuit={(suit) => void store.chooseMissingSuit(suit)}
              onUndo={() => void store.undo(1)}
              onToggleGodView={() => void store.toggleGodView()}
              onOpenTableSettings={() => store.openModal({ kind: 'settings', scope: 'table' })}
              onOpenRules={() => store.openModal({ kind: 'rules' })}
              onReturnHome={store.returnHome}
              onSkipAnimation={store.skipAnimation}
            />
          </div>
        ) : null}

        <MahjongModalHost state={state} activePreset={activePreset} store={store} />
      </div>
    </I18nextProvider>
  );
}
