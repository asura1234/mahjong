import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMahjongI18n } from '@mahjong/i18n';
import { createNoopLogger } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it, vi } from 'vitest';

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
} from '../src/index.js';

function renderIntoDom(element: React.ReactElement): { container: HTMLDivElement; unmount: () => void } {
  const i18n = createMahjongI18n('zh-Hans');
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  act(() => {
    root.render(<I18nextProvider i18n={i18n}>{element}</I18nextProvider>);
  });
  return {
    container,
    unmount: () => {
      act(() => {
        root.unmount();
      });
      container.remove();
    },
  };
}

describe('ui React views (Home, MatchSetup, TableHud, Modals)', () => {
  it('renders Home with 开始对局 CTA and disabled 牌型练习, and MatchSetup with Beginner active & untrained disabled', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const sichuan = presets.find((p) => p.is_default) ?? null;

    const onStart = vi.fn();
    const home = renderIntoDom(
      <HomeScreen
        defaultPreset={sichuan}
        offline={true}
        onStartMatch={onStart}
        onOpenReplay={vi.fn()}
        onOpenSettings={vi.fn()}
        onOpenRules={vi.fn()}
      />,
    );
    const startBtn = home.container.querySelector('[data-testid="home-start-match-btn"]') as HTMLButtonElement;
    expect(startBtn.textContent).toBe('开始对局');
    const practiceBtn = home.container.querySelector('[data-testid="home-practice-btn"]') as HTMLButtonElement;
    expect(practiceBtn.disabled).toBe(true);
    home.unmount();

    // 4-seat setup shows 对家; 3-seat setup hides 对家; untrained difficulties disabled!
    const setup4 = renderIntoDom(
      <MatchSetupScreen
        presets={presets}
        selectedPresetId="sichuan-xuezhan"
        searchQuery=""
        expandedPresetId="sichuan-xuezhan"
        seatDifficulties={{ 1: 'beginner', 2: 'beginner', 3: 'beginner' }}
        loading={false}
        onSelectPreset={vi.fn()}
        onSearchChange={vi.fn()}
        onToggleExpand={vi.fn()}
        onSetDifficulty={vi.fn()}
        onBack={vi.fn()}
        onStart={vi.fn()}
      />,
    );
    expect(setup4.container.querySelector('[data-opponent-seat="2"]')).not.toBeNull();
    expect(
      (setup4.container.querySelector('[data-testid="seat-1-diff-beginner"]') as HTMLButtonElement).disabled,
    ).toBe(false);
    for (const diff of ['zhuji', 'xinzhuan', 'shangceng', 'guishen']) {
      expect(
        (setup4.container.querySelector(`[data-testid="seat-1-diff-${diff}"]`) as HTMLButtonElement).disabled,
      ).toBe(true);
    }
    setup4.unmount();

    const setup3 = renderIntoDom(
      <MatchSetupScreen
        presets={presets}
        selectedPresetId="sanma-nuki"
        searchQuery="sanma"
        expandedPresetId={null}
        seatDifficulties={{ 1: 'beginner', 2: 'beginner', 3: 'beginner' }}
        loading={false}
        onSelectPreset={vi.fn()}
        onSearchChange={vi.fn()}
        onToggleExpand={vi.fn()}
        onSetDifficulty={vi.fn()}
        onBack={vi.fn()}
        onStart={vi.fn()}
      />,
    );
    expect(setup3.container.querySelector('[data-opponent-seat="2"]')).toBeNull();
    setup3.unmount();
    await bridge.dispose();
  });

  it('renders TableHud omitting 吃 in Sichuan, direct 悔棋 button, zero teacher/audio controls, and all Modals', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const sichuan = presets.find((p) => p.is_default) ?? null;
    const projection = await bridge.loadFixture({ fixture_id: 'response-window-legal-peng' });
    const godView = await bridge.godView();

    const onCall = vi.fn();
    const hud = renderIntoDom(
      <TableHud
        projection={projection}
        preset={sichuan}
        locale="zh-Hans"
        promptsEnabled={false}
        godViewOpen={false}
        offline={false}
        exchangeSelectedCount={0}
        toastMessage="提示"
        hasAnimation={true}
        onCall={onCall}
        onDraw={vi.fn()}
        onConfirmExchange={vi.fn()}
        onChooseMissingSuit={vi.fn()}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={vi.fn()}
      />,
    );
    expect(hud.container.querySelector('[data-testid="call-btn-chi"]')).toBeNull();
    const pengBtn = hud.container.querySelector('[data-testid="call-btn-pong"]') as HTMLButtonElement;
    expect(pengBtn).not.toBeNull();
    // Prompts OFF -> zero spoiler highlight class!
    expect(pengBtn.classList.contains('available')).toBe(false);
    act(() => {
      pengBtn.click();
    });
    expect(onCall).toHaveBeenCalledWith('pong');
    expect(hud.container.querySelector('[data-testid="hud-undo-btn"]')).not.toBeNull();
    expect(hud.container.textContent).not.toContain('老师');
    hud.unmount();

    // MCR preset with promptsEnabled=true shows 吃 and exercises exchange, missing_suit, draw, and offline HUD states.
    const mcrPreset = presets.find((p) => p.id === 'mcr-144') ?? null;
    const onDraw = vi.fn();
    const onConfirmExchange = vi.fn();
    const onChooseMissingSuit = vi.fn();
    const onSkip = vi.fn();
    const exchangeProj = await bridge.loadFixture({ fixture_id: 'sichuan-opening-setup' });
    const hudExchange = renderIntoDom(
      <TableHud
        projection={{
          ...exchangeProj,
          phase: 'exchange',
          practice_god_view_used: true,
        }}
        preset={mcrPreset}
        locale="zh-Hans"
        promptsEnabled={true}
        godViewOpen={true}
        offline={true}
        exchangeSelectedCount={3}
        toastMessage={null}
        hasAnimation={true}
        onCall={onCall}
        onDraw={onDraw}
        onConfirmExchange={onConfirmExchange}
        onChooseMissingSuit={onChooseMissingSuit}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={onSkip}
      />,
    );
    act(() => {
      (hudExchange.container.querySelector('[data-testid="exchange-confirm-btn"]') as HTMLButtonElement).click();
      (hudExchange.container.querySelector('[data-testid="skip-animation-btn"]') as HTMLButtonElement).click();
    });
    expect(onConfirmExchange).toHaveBeenCalled();
    expect(onSkip).toHaveBeenCalled();
    hudExchange.unmount();

    const hudMissing = renderIntoDom(
      <TableHud
        projection={{
          ...projection,
          phase: 'missing_suit',
          seat_view: {
            ...projection.seat_view,
            table: projection.seat_view.table.map((p, i) => ({
              ...p,
              missing_suit: i === 0 ? 'Wan' : i === 1 ? 'Tong' : 'Tiao',
            })),
          },
        }}
        preset={mcrPreset}
        locale="zh-Hans"
        promptsEnabled={true}
        godViewOpen={false}
        offline={false}
        exchangeSelectedCount={0}
        toastMessage={null}
        hasAnimation={false}
        onCall={onCall}
        onDraw={onDraw}
        onConfirmExchange={onConfirmExchange}
        onChooseMissingSuit={onChooseMissingSuit}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={onSkip}
      />,
    );
    act(() => {
      (hudMissing.container.querySelector('[data-testid="missing-suit-Wan"]') as HTMLButtonElement).click();
      (hudMissing.container.querySelector('[data-testid="missing-suit-Tong"]') as HTMLButtonElement).click();
      (hudMissing.container.querySelector('[data-testid="missing-suit-Tiao"]') as HTMLButtonElement).click();
    });
    expect(onChooseMissingSuit).toHaveBeenCalledWith('Wan');
    hudMissing.unmount();

    const hudDrawAndChi = renderIntoDom(
      <>
        <TableHud
          projection={{ ...projection, phase: 'draw' }}
          preset={mcrPreset}
          locale="zh-Hans"
          promptsEnabled={true}
          godViewOpen={false}
          offline={false}
          exchangeSelectedCount={0}
          toastMessage={null}
          hasAnimation={false}
          onCall={onCall}
          onDraw={onDraw}
          onConfirmExchange={onConfirmExchange}
          onChooseMissingSuit={onChooseMissingSuit}
          onUndo={vi.fn()}
          onToggleGodView={vi.fn()}
          onOpenTableSettings={vi.fn()}
          onOpenRules={vi.fn()}
          onReturnHome={vi.fn()}
          onSkipAnimation={onSkip}
        />
        <TableHud
          projection={{
            ...projection,
            phase: 'discard',
            human_decision: projection.human_decision
              ? {
                  ...projection.human_decision,
                  legal_actions: [{ Chi: [0, 1] }, { Pong: null }, { Kong: 'Unspecified' }, 'Win'],
                }
              : null,
          }}
          preset={mcrPreset}
          locale="zh-Hans"
          promptsEnabled={true}
          godViewOpen={false}
          offline={false}
          exchangeSelectedCount={0}
          toastMessage={null}
          hasAnimation={false}
          onCall={onCall}
          onDraw={onDraw}
          onConfirmExchange={onConfirmExchange}
          onChooseMissingSuit={onChooseMissingSuit}
          onUndo={vi.fn()}
          onToggleGodView={vi.fn()}
          onOpenTableSettings={vi.fn()}
          onOpenRules={vi.fn()}
          onReturnHome={vi.fn()}
          onSkipAnimation={onSkip}
        />
      </>,
    );
    act(() => {
      (hudDrawAndChi.container.querySelector('[data-testid="hud-draw-btn"]') as HTMLButtonElement).click();
    });
    expect(onDraw).toHaveBeenCalled();
    expect(hudDrawAndChi.container.querySelector('[data-testid="call-btn-chi"]')).not.toBeNull();
    expect(hudDrawAndChi.container.querySelector('[data-testid="call-btn-pass"]')).toBeNull();
    hudDrawAndChi.unmount();

    // Render all Modals cleanly.
    const modals = renderIntoDom(
      <>
        <SettingsModal
          scope="game"
          preferences={{
            locale: 'zh-Hans',
            feltColor: '#14634b',
            tileBackColor: '#1d806d',
            tileFaceStyle: 'traditional',
            discardTimerSeconds: 60,
            responseTimerSeconds: 3,
            promptsEnabled: false,
            sortPlan: 'Manual',
            diceAnimation: true,
            drawAnimation: false,
            winAnimation: true,
          }}
          onUpdate={vi.fn()}
          onClose={vi.fn()}
        />
        <RulesModal preset={sichuan} onClose={vi.fn()} />
        <ReplayModal
          savedGames={[
            {
              game_id: 'g-1',
              preset_id: 'sichuan-xuezhan',
              preset_name: '四川血战到底',
              status: 'in_progress',
              updated_at: '2027-01-01T00:00:00Z',
              branch_count: 2,
              active_branch: 1,
              practice_god_view_used: true,
            },
          ]}
          onResume={vi.fn()}
          onClose={vi.fn()}
        />
        <DisambiguationModal
          kind="chooseKong"
          options={[{ Kong: 'Unspecified' }]}
          onSelect={vi.fn()}
          onClose={vi.fn()}
        />
        <GodViewOverlay godView={godView} locale="zh-Hans" onExit={vi.fn()} />
        <SettlementModal
          projection={{
            ...projection,
            result: {
              final_scores: [
                [0, 12],
                [1, -4],
                [2, -4],
                [3, -4],
              ],
              net_beans: [
                [0, { num: 300, den: 1 }],
                [1, { num: -100, den: 1 }],
                [2, { num: -100, den: 1 }],
                [3, { num: -100, den: 1 }],
              ],
              hands_played: 1,
              abandoned: false,
            },
          }}
          onPlayAgain={vi.fn()}
          onReturnHome={vi.fn()}
        />
      </>,
    );
    expect(modals.container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    expect(modals.container.querySelector('[data-testid="rules-modal"]')).not.toBeNull();
    expect(modals.container.querySelector('[data-testid="replay-modal"]')).not.toBeNull();
    expect(modals.container.querySelector('[data-testid="god-view-overlay"]')).not.toBeNull();
    expect(modals.container.querySelector('[data-testid="settlement-modal"]')).not.toBeNull();
    modals.unmount();

    await bridge.dispose();
  });
});
