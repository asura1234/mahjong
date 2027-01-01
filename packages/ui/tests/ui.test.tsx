import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMahjongI18n } from '@mahjong/i18n';
import { createNoopLogger } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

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

function getButton(container: HTMLElement, testId: string): HTMLButtonElement {
  const el = container.querySelector<HTMLButtonElement>(`[data-testid="${testId}"]`);
  if (el === null) {
    throw new Error(`Button not found: ${testId}`);
  }
  return el;
}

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
    const startBtn = getButton(home.container, 'home-start-match-btn');
    expect(startBtn.textContent).toBe('开始对局');
    const practiceBtn = getButton(home.container, 'home-practice-btn');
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
    expect(getButton(setup4.container, 'seat-1-diff-beginner').disabled).toBe(false);
    for (const diff of ['zhuji', 'xinzhuan', 'shangceng', 'guishen']) {
      expect(getButton(setup4.container, `seat-1-diff-${diff}`).disabled).toBe(true);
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
    const pengBtn = getButton(hud.container, 'call-btn-pong');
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
    expect(hudExchange.container.querySelector('.mj-offline-banner')?.textContent).toContain('离线');
    expect(hudExchange.container.querySelector('[data-testid="god-view-practice-badge"]')).not.toBeNull();
    expect(getButton(hudExchange.container, 'hud-god-view-btn').getAttribute('aria-pressed')).toBe('true');
    act(() => {
      getButton(hudExchange.container, 'exchange-confirm-btn').click();
      getButton(hudExchange.container, 'skip-animation-btn').click();
    });
    expect(onConfirmExchange).toHaveBeenCalledTimes(1);
    expect(onSkip).toHaveBeenCalledTimes(1);
    hudExchange.unmount();

    const missingSuits = ['Wan', 'Tong', 'Tiao', 'Tiao'] as const;
    const hudMissing = renderIntoDom(
      <TableHud
        projection={{
          ...projection,
          phase: 'missing_suit',
          seat_view: {
            ...projection.seat_view,
            table: projection.seat_view.table.map((p, i) => ({
              ...p,
              missing_suit: missingSuits[i] ?? 'Tiao',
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
      getButton(hudMissing.container, 'missing-suit-Wan').click();
      getButton(hudMissing.container, 'missing-suit-Tong').click();
      getButton(hudMissing.container, 'missing-suit-Tiao').click();
    });
    expect(onChooseMissingSuit).toHaveBeenNthCalledWith(1, 'Wan');
    expect(onChooseMissingSuit).toHaveBeenNthCalledWith(2, 'Tong');
    expect(onChooseMissingSuit).toHaveBeenNthCalledWith(3, 'Tiao');
    hudMissing.unmount();

    const hudDraw = renderIntoDom(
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
      />,
    );
    act(() => {
      getButton(hudDraw.container, 'hud-draw-btn').click();
    });
    expect(onDraw).toHaveBeenCalledTimes(1);
    hudDraw.unmount();

    const hudChi = renderIntoDom(
      <TableHud
        projection={{
          ...projection,
          phase: 'discard',
          human_decision:
            projection.human_decision !== null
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
      />,
    );
    const chiBtn = getButton(hudChi.container, 'call-btn-chi');
    expect(chiBtn.classList.contains('available')).toBe(true);
    expect(getButton(hudChi.container, 'call-btn-pong').classList.contains('available')).toBe(true);
    expect(getButton(hudChi.container, 'call-btn-kong').classList.contains('available')).toBe(true);
    expect(getButton(hudChi.container, 'call-btn-win').classList.contains('available')).toBe(true);
    expect(hudChi.container.querySelector('[data-testid="call-btn-pass"]')).toBeNull();
    hudChi.unmount();

    // Render all Modals cleanly and assert key content + callbacks.
    const onRulesClose = vi.fn();
    const onReplayResume = vi.fn();
    const onGodExit = vi.fn();
    const onPlayAgain = vi.fn();
    const onReturnHome = vi.fn();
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
        <RulesModal preset={sichuan} onClose={onRulesClose} />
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
          onResume={onReplayResume}
          onClose={vi.fn()}
        />
        <DisambiguationModal
          kind="chooseKong"
          options={[{ Kong: 'Unspecified' }]}
          onSelect={vi.fn()}
          onClose={vi.fn()}
        />
        <GodViewOverlay godView={godView} locale="zh-Hans" onExit={onGodExit} />
        <SettlementModal
          projection={{
            ...projection,
            settlement: {
              reason: 'TargetWinnersReached',
              transfers: [
                {
                  from: { Seat: 1 },
                  to: { Seat: 0 },
                  reason: 'SelfDrawWin',
                  native: { num: 4, den: 1 },
                  beans: { num: 400, den: 1 },
                },
                {
                  from: 'DepositPool',
                  to: { Seat: 0 },
                  reason: { Violation: 'wrong_pong' },
                  native: { num: 6, den: 1 },
                  beans: { num: 600, den: 1 },
                },
              ],
              final_hand_scores: [
                [0, 12],
                [1, -4],
                [2, -4],
                [3, -4],
              ],
            },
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
          onPlayAgain={onPlayAgain}
          onReturnHome={onReturnHome}
        />
      </>,
    );
    expect(modals.container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    expect(modals.container.querySelector('[data-testid="rules-modal"]')?.textContent).toContain('四川血战到底');
    expect(modals.container.querySelector('[data-testid="replay-modal"]')?.textContent).toContain('含神视角');
    expect(modals.container.querySelector('[data-testid="god-view-wall-count"]')?.textContent).toContain(
      String(godView.remaining_wall_count),
    );
    const settlementText = modals.container.querySelector('[data-testid="settlement-modal"]')?.textContent ?? '';
    expect(settlementText).toContain('血战结束');
    expect(settlementText).toContain('供托池');
    expect(settlementText).toContain('犯规罚分');
    act(() => {
      getButton(modals.container, 'rules-close-btn').click();
      getButton(modals.container, 'resume-game-g-1').click();
      getButton(modals.container, 'god-view-exit-btn').click();
      getButton(modals.container, 'settlement-play-again-btn').click();
      getButton(modals.container, 'settlement-home-btn').click();
    });
    expect(onRulesClose).toHaveBeenCalledTimes(1);
    expect(onReplayResume).toHaveBeenCalledWith('g-1');
    expect(onGodExit).toHaveBeenCalledTimes(1);
    expect(onPlayAgain).toHaveBeenCalledTimes(1);
    expect(onReturnHome).toHaveBeenCalledTimes(1);
    modals.unmount();

    await bridge.dispose();
  });

  it('exercises all interactive callbacks and empty/edge modal states', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const mcr = presets.find((p) => p.id === 'mcr-144') ?? null;
    const projection = await bridge.loadFixture({ fixture_id: 'manual-sorting' });

    const setControlValue = (el: HTMLInputElement | HTMLSelectElement | null, val: string): void => {
      if (el === null) {
        throw new Error('Expected form control element');
      }
      if (el instanceof HTMLInputElement) {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.bind(el)(val);
        el.dispatchEvent(new Event('input', { bubbles: true }));
      } else {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value')?.set?.bind(el)(val);
        el.dispatchEvent(new Event('change', { bubbles: true }));
      }
    };

    const onSearchEmpty = vi.fn();
    const emptySetup = renderIntoDom(
      <MatchSetupScreen
        presets={presets}
        selectedPresetId="mcr-144"
        searchQuery="no-such-preset-xyz"
        expandedPresetId="mcr-144"
        seatDifficulties={{ 1: 'beginner', 2: 'beginner', 3: 'beginner' }}
        loading={false}
        onSelectPreset={vi.fn()}
        onSearchChange={onSearchEmpty}
        onToggleExpand={vi.fn()}
        onSetDifficulty={vi.fn()}
        onBack={vi.fn()}
        onStart={vi.fn()}
      />,
    );
    expect(emptySetup.container.querySelector('.mj-empty-note')?.textContent).toContain('未找到');
    act(() => {
      setControlValue(emptySetup.container.querySelector<HTMLInputElement>('[data-testid="preset-search-input"]'), 'mcr');
    });
    expect(onSearchEmpty).toHaveBeenCalledWith('mcr');
    emptySetup.unmount();

    const onSelectPreset = vi.fn();
    const onToggleExpand = vi.fn();
    const onDiff = vi.fn();
    const singleSetup = renderIntoDom(
      <MatchSetupScreen
        presets={mcr !== null ? [mcr] : []}
        selectedPresetId="mcr-144"
        searchQuery=""
        expandedPresetId="mcr-144"
        seatDifficulties={{ 1: 'beginner', 2: 'beginner', 3: 'beginner' }}
        loading={false}
        onSelectPreset={onSelectPreset}
        onSearchChange={vi.fn()}
        onToggleExpand={onToggleExpand}
        onSetDifficulty={onDiff}
        onBack={vi.fn()}
        onStart={vi.fn()}
      />,
    );
    const ruleBullets = singleSetup.container.querySelector('.mj-rule-bullets');
    expect(ruleBullets).not.toBeNull();
    expect(ruleBullets?.querySelectorAll('li')).toHaveLength(4);
    expect(ruleBullets?.textContent).toContain('13');
    expect(ruleBullets?.textContent).toContain('关');
    act(() => {
      getButton(singleSetup.container, 'preset-card-mcr-144').click();
      getButton(singleSetup.container, 'preset-expand-mcr-144').click();
      getButton(singleSetup.container, 'seat-1-diff-beginner').click();
    });
    expect(onSelectPreset).toHaveBeenCalledWith('mcr-144');
    expect(onToggleExpand).toHaveBeenCalledWith('mcr-144');
    expect(onDiff).toHaveBeenCalledWith(1, 'beginner');
    singleSetup.unmount();

    const onUpdate = vi.fn();
    const onSelect = vi.fn();
    const onResume = vi.fn();
    const setEl = renderIntoDom(
      <>
        <SettingsModal
          scope="table"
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
          onUpdate={onUpdate}
          onClose={vi.fn()}
        />
        <RulesModal preset={null} onClose={vi.fn()} />
        <RulesModal preset={mcr} onClose={vi.fn()} />
        <ReplayModal savedGames={[]} onResume={onResume} onClose={vi.fn()} />
        <ReplayModal
          savedGames={[
            {
              game_id: 'g-done',
              preset_id: 'sichuan-xuezhan',
              preset_name: '四川血战到底',
              status: 'finished',
              updated_at: '2027-01-01T00:00:00Z',
              branch_count: 1,
              active_branch: 0,
              practice_god_view_used: false,
            },
          ]}
          onResume={onResume}
          onClose={vi.fn()}
        />
        <DisambiguationModal
          kind="chooseChi"
          options={[{ Chi: [0, 1] }]}
          onSelect={onSelect}
          onClose={vi.fn()}
        />
        <SettlementModal
          projection={{ ...projection, result: null }}
          onPlayAgain={vi.fn()}
          onReturnHome={vi.fn()}
        />
        <SettlementModal
          projection={{
            ...projection,
            result: {
              final_scores: [
                [0, 10],
                [1, -10],
              ],
              net_beans: [[0, { num: 5, den: 2 }]],
              hands_played: 1,
              abandoned: false,
            },
          }}
          onPlayAgain={vi.fn()}
          onReturnHome={vi.fn()}
        />
      </>,
    );

    act(() => {
      setControlValue(setEl.container.querySelector<HTMLSelectElement>('[data-testid="setting-discard-timer"]'), '30');
      setControlValue(setEl.container.querySelector<HTMLInputElement>('[data-testid="setting-response-timer"]'), '10');
      setEl.container.querySelector<HTMLInputElement>('[data-testid="setting-prompts"]')?.click();
      setControlValue(setEl.container.querySelector<HTMLSelectElement>('[data-testid="setting-tile-face-style"]'), 'corner');
      setControlValue(setEl.container.querySelector<HTMLSelectElement>('[data-testid="setting-language"]'), 'en');
      for (const swatch of setEl.container.querySelectorAll<HTMLButtonElement>('.mj-swatch')) {
        swatch.click();
      }
      getButton(setEl.container, 'resume-game-g-done').click();
      setEl.container.querySelector<HTMLButtonElement>('[data-testid="chooseChi-modal"] .mj-primary-btn')?.click();
    });

    expect(onUpdate).toHaveBeenCalledWith({ discardTimerSeconds: 30 });
    expect(onUpdate).toHaveBeenCalledWith({ responseTimerSeconds: 10 });
    expect(onUpdate).toHaveBeenCalledWith({ promptsEnabled: true });
    expect(onUpdate).toHaveBeenCalledWith({ tileFaceStyle: 'corner' });
    expect(onUpdate).toHaveBeenCalledWith({ locale: 'en' });
    expect(onUpdate).toHaveBeenCalledWith({ feltColor: '#14634b' });
    expect(onUpdate).toHaveBeenCalledWith({ tileBackColor: '#1d806d' });
    expect(onResume).toHaveBeenCalledWith('g-done');
    expect(onSelect).toHaveBeenCalledWith({ Chi: [0, 1] });
    const replayModals = setEl.container.querySelectorAll('[data-testid="replay-modal"]');
    expect(replayModals).toHaveLength(2);
    expect(replayModals[0]?.querySelector('.mj-empty-note')?.textContent).toContain('暂无');
    expect(replayModals[1]?.querySelector('.mj-empty-note')).toBeNull();
    expect(setEl.container.querySelectorAll('[data-testid="settlement-modal"]')).toHaveLength(1);
    expect(setEl.container.querySelector('[data-testid="settlement-modal"]')?.textContent).toContain('5/2');
    const rulesModals = setEl.container.querySelectorAll('[data-testid="rules-modal"]');
    expect(rulesModals).toHaveLength(2);
    expect(rulesModals[1]?.textContent).toContain('国标麻将');
    setEl.unmount();

    // Cover 3-seat sanma plaque mapping (seat 2 -> pos-left / 团子) and non-supported locale fallback.
    const sanmaProj = await bridge.loadFixture({ fixture_id: 'multi-ruleset-smoke', preset_id: 'sanma-nuki' });
    const i18nUnknown = createMahjongI18n('zh-Hans');
    await i18nUnknown.changeLanguage('fr');
    const c3 = document.createElement('div');
    document.body.appendChild(c3);
    const r3 = createRoot(c3);
    act(() => {
      r3.render(
        <I18nextProvider i18n={i18nUnknown}>
          <HomeScreen
            defaultPreset={null}
            offline={false}
            onStartMatch={vi.fn()}
            onOpenReplay={vi.fn()}
            onOpenSettings={vi.fn()}
            onOpenRules={vi.fn()}
          />
          <TableHud
            projection={sanmaProj}
            preset={null}
            locale="zh-Hans"
            promptsEnabled={false}
            godViewOpen={false}
            offline={false}
            exchangeSelectedCount={0}
            toastMessage={null}
            hasAnimation={false}
            onCall={vi.fn()}
            onDraw={vi.fn()}
            onConfirmExchange={vi.fn()}
            onChooseMissingSuit={vi.fn()}
            onUndo={vi.fn()}
            onToggleGodView={vi.fn()}
            onOpenTableSettings={vi.fn()}
            onOpenRules={vi.fn()}
            onReturnHome={vi.fn()}
            onSkipAnimation={vi.fn()}
          />
        </I18nextProvider>,
      );
    });
    expect(c3.querySelector('[data-testid="home-rules-btn"]')?.textContent).toBe('规则说明');
    expect(c3.querySelector('.mj-player-sub')?.textContent).toBe('四川血战到底');
    expect(c3.querySelector('[data-testid="plaque-seat-2"]')?.getAttribute('data-seat-pos')).toBe('left');
    expect(c3.querySelector('[data-seat-pos="top"]')).toBeNull();
    act(() => {
      r3.unmount();
    });
    c3.remove();
    await bridge.dispose();
  });

  it('formats chooseChi and chooseKong disambiguation options across all 5 locales with stable testids and zero raw JSON', () => {
    const sampleHand = [
      { handle: 10, kind: { Suited: { suit: 'Tong', rank: 1 } } },
      { handle: 11, kind: { Suited: { suit: 'Tong', rank: 3 } } },
      { handle: 12, kind: { Suited: { suit: 'Tong', rank: 4 } } },
      { handle: 20, kind: { Suited: { suit: 'Wan', rank: 5 } } },
      { handle: 21, kind: { Wind: 'East' } },
      { handle: 22, kind: { Dragon: 'Red' } },
    ] as const;
    const offeredTile = { Suited: { suit: 'Tong', rank: 2 } } as const;

    const assertLocaleRendering = (locale: 'zh-Hans' | 'zh-Hant' | 'en' | 'ja' | 'ko'): void => {
      const i18n = createMahjongI18n(locale);
      const container = document.createElement('div');
      document.body.appendChild(container);
      const root = createRoot(container);
      const onSelect = vi.fn();
      const onClose = vi.fn();

      act(() => {
        root.render(
          <I18nextProvider i18n={i18n}>
            <DisambiguationModal
              kind="chooseChi"
              options={[
                { Chi: [11, 10] },
                { Chi: [11, 12] },
                { Chi: null },
                { Chi: [999, 998] },
                'Pass',
              ]}
              hand={sampleHand}
              offeredTile={offeredTile}
              locale={locale}
              onSelect={onSelect}
              onClose={onClose}
            />
            <DisambiguationModal
              kind="chooseKong"
              options={[
                { Kong: 'Unspecified' },
                { Kong: { Open: [20, 20, 20] } },
                { Kong: { Open: [999, 998, 997] } },
                { Kong: { Concealed: [21, 21, 21, 21] } },
                { Kong: { Concealed: [999, 998, 997, 996] } },
                { Kong: { Added: [0, 22] } },
                { Kong: { Added: [0, 999] } },
                { Kong: { SpecialSingle: 21 } },
                { Kong: { SpecialSingle: 999 } },
                'Pass',
              ]}
              hand={sampleHand}
              offeredTile={offeredTile}
              locale={locale}
              onSelect={onSelect}
              onClose={onClose}
            />
          </I18nextProvider>,
        );
      });

      const chiModal = container.querySelector<HTMLElement>('[data-testid="chooseChi-modal"]');
      const kongModal = container.querySelector<HTMLElement>('[data-testid="chooseKong-modal"]');
      if (chiModal === null || kongModal === null) {
        throw new Error('Expected disambiguation modals to render');
      }

      const chiOpt0 = getButton(chiModal, 'disambiguation-option-0');
      const chiOpt1 = getButton(chiModal, 'disambiguation-option-1');
      expect(chiOpt0.textContent).toContain('·');
      expect(chiOpt1.textContent).toContain('·');

      const expectedByLocale: Partial<
        Record<
          typeof locale,
          { readonly chi0: string; readonly chi1: string; readonly kong1: string; readonly kong2: string; readonly kong3: string; readonly kong5: string; readonly kong7: string }
        >
      > = {
        'zh-Hans': {
          chi0: '一筒 · 三筒',
          chi1: '三筒 · 四筒',
          kong1: '明杠 · 五万',
          kong2: '明杠 · 二筒',
          kong3: '暗杠 · 东风',
          kong5: '补杠 · 红中',
          kong7: '杠 · 东风',
        },
        en: {
          chi0: '1p · 3p',
          chi1: '3p · 4p',
          kong1: 'Open Kong · 5m',
          kong2: 'Open Kong · 2p',
          kong3: 'Concealed Kong · East',
          kong5: 'Added Kong · Red Dragon',
          kong7: 'Kong · East',
        },
      };
      const expected = expectedByLocale[locale];
      if (expected !== undefined) {
        expect(chiOpt0.textContent).toBe(expected.chi0);
        expect(chiOpt1.textContent).toBe(expected.chi1);
        expect(getButton(kongModal, 'disambiguation-option-1').textContent).toBe(expected.kong1);
        expect(getButton(kongModal, 'disambiguation-option-2').textContent).toBe(expected.kong2);
        expect(getButton(kongModal, 'disambiguation-option-3').textContent).toBe(expected.kong3);
        expect(getButton(kongModal, 'disambiguation-option-5').textContent).toBe(expected.kong5);
        expect(getButton(kongModal, 'disambiguation-option-7').textContent).toBe(expected.kong7);
      }

      const fullText = container.textContent;
      expect(fullText).not.toContain('{"');
      expect(fullText).not.toContain('999');

      act(() => {
        chiOpt0.click();
        getButton(chiModal, 'disambiguation-cancel-btn').click();
      });
      expect(onSelect).toHaveBeenCalledWith({ Chi: [11, 10] });
      expect(onClose).toHaveBeenCalled();

      act(() => {
        root.unmount();
      });
      container.remove();
    };

    for (const locale of ['zh-Hans', 'zh-Hant', 'en', 'ja', 'ko'] as const) {
      assertLocaleRendering(locale);
    }
  });
});
