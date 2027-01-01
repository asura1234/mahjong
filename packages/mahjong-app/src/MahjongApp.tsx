import { createGameStore, type GameStore, type GameStoreState } from '@mahjong/game-store';
import { createMahjongI18n, formatTableNotice, type MahjongI18n } from '@mahjong/i18n';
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
import type {
  HitLayoutSnapshot,
  LogRecord,
  MahjongHostBindings,
  PresetCatalogEntry,
  QaBridge,
} from '@mahjong/ui-contract';
import { useEffect, useMemo, useRef, useSyncExternalStore } from 'react';
import { I18nextProvider } from 'react-i18next';

import { LIVE_TICKER_INTERVAL_MS } from './constants.js';
import { createReadOnlyQaBridge } from './qa-bridge.js';
import { buildTableScene, handleEscapeKey } from './scene-helpers.js';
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

function useAppHostEffects(
  host: MahjongHostBindings,
  store: GameStore,
  i18n: MahjongI18n,
  latestLayoutRef: React.RefObject<HitLayoutSnapshot | null>,
  cancelGesturesRef: React.RefObject<(() => void) | null>,
  rootRef: React.RefObject<HTMLDivElement | null>,
  getRecordedLogsRef: React.RefObject<(() => readonly LogRecord[]) | undefined>,
  disableLiveTicker: boolean,
): void {
  useEffect(() => {
    let cancelled = false;
    void store.initialize().then(() => {
      if (!cancelled && host.initialFixtureId !== undefined) {
        return store.loadFixture(host.initialFixtureId, host.initialSeed);
      }
      return undefined;
    });
    return () => {
      cancelled = true;
    };
  }, [host, store]);

  useEffect(() => {
    const qaBridge = createReadOnlyQaBridge({
      store,
      getLatestLayout: () => latestLayoutRef.current,
      getLocalizedNotice: () => formatTableNotice(store.getSnapshot().notice, i18n),
      getLogs: () => getRecordedLogsRef.current?.() ?? [],
      collectDomText: () =>
        (rootRef.current?.innerText ?? '')
          .split('\n')
          .map((line) => line.trim())
          .filter((line) => line.length > 0),
    });
    window.__MAHJONG_QA__ = qaBridge;

    const onVisibility = (): void => {
      store.setBackgroundPaused(document.hidden);
    };
    const onOffline = (): void => { store.setOffline(true); };
    const onOnline = (): void => { store.setOffline(false); };
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        handleEscapeKey(store, cancelGesturesRef);
      }
    };

    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('offline', onOffline);
    window.addEventListener('online', onOnline);
    window.addEventListener('keydown', onKeyDown);

    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('offline', onOffline);
      window.removeEventListener('online', onOnline);
      window.removeEventListener('keydown', onKeyDown);
      if (window.__MAHJONG_QA__ === qaBridge) {
        delete window.__MAHJONG_QA__;
      }
    };
  }, [store, i18n, latestLayoutRef, cancelGesturesRef, rootRef, getRecordedLogsRef]);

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
    }, LIVE_TICKER_INTERVAL_MS);
    return () => {
      clearInterval(timer);
    };
  }, [disableLiveTicker, host.clock, store]);
}

function ActiveModalDialog({
  state,
  activePreset,
  store,
}: {
  readonly state: GameStoreState;
  readonly activePreset: PresetCatalogEntry | null;
  readonly store: GameStore;
}) {
  const modal = state.modal;
  if (modal === null) {
    return null;
  }
  switch (modal.kind) {
    case 'settings':
      return (
        <SettingsModal
          scope={modal.scope}
          preferences={state.preferences}
          onUpdate={store.updatePreferences}
          onClose={store.closeModal}
        />
      );
    case 'rules':
      return <RulesModal preset={activePreset} onClose={store.closeModal} />;
    case 'replay':
      return (
        <ReplayModal
          savedGames={state.savedGames}
          onResume={(gameId) => void store.resumeSavedGame(gameId)}
          onClose={store.closeModal}
        />
      );
    case 'settlement':
      return state.projection !== null ? (
        <SettlementModal
          projection={state.projection}
          canUndo={state.projection.undo_points.length > 0}
          onUndo={() => void store.undo(1)}
          onPlayAgain={() => void store.startMatch()}
          onReturnHome={store.returnHome}
        />
      ) : null;
    case 'chooseChi':
    case 'chooseKong':
      return state.projection !== null ? (
        <DisambiguationModal
          kind={modal.kind}
          options={modal.options}
          hand={state.projection.seat_view.hand}
          offeredTile={state.projection.human_decision?.offered?.kind ?? null}
          locale={state.preferences.locale}
          onSelect={(action) => void store.submitAction(action, true)}
          onClose={store.closeModal}
        />
      ) : null;
  }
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
      <ActiveModalDialog state={state} activePreset={activePreset} store={store} />
    </>
  );
}

export function MahjongApp({
  host,
  getRecordedLogs,
  disableLiveTicker = false,
}: MahjongAppProps) {
  const storeRef = useRef<GameStore | null>(null);
  storeRef.current ??= createGameStore({
    engine: host.engine,
    storage: host.storage,
    clock: host.clock,
    idGen: host.idGen,
    logger: host.logger,
  });
  const store = storeRef.current;
  const i18n = useMemo(() => createMahjongI18n('zh-Hans'), []);
  const latestLayoutRef = useRef<HitLayoutSnapshot | null>(null);
  const cancelGesturesRef = useRef<(() => void) | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const getRecordedLogsRef = useRef(getRecordedLogs);
  getRecordedLogsRef.current = getRecordedLogs;

  const state = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getSnapshot);
  const getI18nLanguage = (): string => i18n.language;
  useSyncExternalStore(
    (onStoreChange) => {
      i18n.on('languageChanged', onStoreChange);
      return () => {
        i18n.off('languageChanged', onStoreChange);
      };
    },
    getI18nLanguage,
    getI18nLanguage,
  );

  useEffect(() => {
    void i18n.changeLanguage(state.preferences.locale);
  }, [i18n, state.preferences.locale]);

  useAppHostEffects(
    host,
    store,
    i18n,
    latestLayoutRef,
    cancelGesturesRef,
    rootRef,
    getRecordedLogsRef,
    disableLiveTicker,
  );

  const activePreset =
    state.presets.find((p) => p.id === (state.projection?.preset_id ?? state.setupDraft.presetId)) ??
    state.presets[0] ??
    null;
  const tableScene = buildTableScene(state, i18n);
  const localizedToast = formatTableNotice(state.notice, i18n);

  const handleGestureCommit = (command: GestureCommand): void => {
    if (command.kind === 'discard') {
      void store.submitAction({ Discard: command.handle }, true, true);
    } else if (command.kind === 'rearrange') {
      void store.rearrange({ operation: command.operation });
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
            onOpenSettings={() => { store.openModal({ kind: 'settings', scope: 'game' }); }}
            onOpenRules={() => { store.openModal({ kind: 'rules' }); }}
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
            onSelectPreset={(presetId) => { store.updateSetupDraft({ presetId }); }}
            onSearchChange={(searchQuery) => { store.updateSetupDraft({ searchQuery }); }}
            onToggleExpand={(presetId) => { store.updateSetupDraft({
                expandedPresetId: state.setupDraft.expandedPresetId === presetId ? null : presetId,
              }); }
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
              cancelRef={cancelGesturesRef}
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
              toastMessage={localizedToast}
              hasAnimation={state.animation !== null}
              onCall={(kind) => void store.triggerCallButton(kind)}
              onDraw={() => void store.submitAction('Draw', true)}
              onConfirmExchange={() => void store.confirmExchange()}
              onChooseMissingSuit={(suit) => void store.chooseMissingSuit(suit)}
              onUndo={() => void store.undo(1)}
              onToggleGodView={() => void store.toggleGodView()}
              onOpenTableSettings={() => { store.openModal({ kind: 'settings', scope: 'table' }); }}
              onOpenRules={() => { store.openModal({ kind: 'rules' }); }}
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
