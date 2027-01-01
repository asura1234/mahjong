import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { createMahjongI18n } from '@mahjong/i18n';
import type { SeatProjectionResponse } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { SettlementModal } from '../src/index.js';

function renderWithLocale(
  element: React.ReactElement,
  locale: 'zh-Hans' | 'zh-Hant' | 'en' | 'ja' | 'ko' = 'zh-Hans',
): { container: HTMLDivElement; unmount: () => void } {
  const i18n = createMahjongI18n(locale);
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

function makeSettledProjection(
  transfers: NonNullable<SeatProjectionResponse['settlement']>['transfers'],
): SeatProjectionResponse {
  return {
    game_id: 'g-settlement-probe',
    preset_id: 'riichi-wrc-2025',
    preset_name: '日本四人立直',
    branch: 0,
    branches: [{ branch: 0, parent: null, fork_point: null }],
    hand: 0,
    seat_count: 4,
    human_seat: 0,
    layout_revision: 1,
    phase: 'finished',
    raw_phase: 'Settlement',
    exchange_direction: null,
    dice_rolls: [],
    practice_god_view_used: false,
    undo_points: [],
    seat_view: {
      seat: 0,
      phase: 'Settlement',
      dealer: 0,
      turn: null,
      hand: [],
      drawn: null,
      own: {
        missing_suit: null,
        in_furiten: false,
        missed_win_pass: false,
        post_chi_forbidden: null,
        declared: [],
        riichi_locked: false,
        arrange_edits_remaining: null,
      },
      layout: { rows: [[]] },
      others: [],
      table: [],
      remaining: 0,
      public_indicator_faces: [],
      history: [],
    },
    drawn_slot: null,
    human_decision: null,
    pending_bot_seats: [],
    status: {
      Finished: {
        final_scores: [
          [0, 26000],
          [1, 24000],
          [2, 25000],
          [3, 25000],
        ],
        net_beans: [
          [0, { num: 100, den: 1 }],
          [1, { num: -100, den: 1 }],
          [2, { num: 0, den: 1 }],
          [3, { num: 0, den: 1 }],
        ],
        hands_played: 1,
        abandoned: false,
      },
    },
    result: {
      final_scores: [
        [0, 26000],
        [1, 24000],
        [2, 25000],
        [3, 25000],
      ],
      net_beans: [
        [0, { num: 100, den: 1 }],
        [1, { num: -100, den: 1 }],
        [2, { num: 0, den: 1 }],
        [3, { num: 0, den: 1 }],
      ],
      hands_played: 1,
      abandoned: false,
    },
    settlement: {
      reason: 'WallExhausted',
      transfers,
      final_hand_scores: [
        [0, 26000],
        [1, 24000],
        [2, 25000],
        [3, 25000],
      ],
    },
    seat_controllers: [
      [0, 'Human'],
      [1, { Bot: 'tree_search_beginner_1' }],
      [2, { Bot: 'tree_search_beginner_2' }],
      [3, { Bot: 'tree_search_beginner_3' }],
    ],
  };
}

describe('SettlementModal transfer breakdown probes', () => {
  it('renders a distinct deposit-pool account label instead of the generic Seat column header in SettlementModal', () => {
    const projection = makeSettledProjection([
      {
        from: { Seat: 0 },
        to: 'DepositPool',
        reason: { Deposit: 'Riichi' },
        native: { num: 1000, den: 1 },
        beans: { num: 100, den: 1 },
      },
      {
        from: 'DepositPool',
        to: { Seat: 0 },
        reason: { Win: 'deposits' },
        native: { num: 1000, den: 1 },
        beans: { num: 100, den: 1 },
      },
    ]);

    const zhView = renderWithLocale(
      <SettlementModal projection={projection} onPlayAgain={vi.fn()} onReturnHome={vi.fn()} />,
      'zh-Hans',
    );
    const zhBreakdown = zhView.container.querySelector('[data-testid="settlement-breakdown"]')?.textContent ?? '';
    zhView.unmount();

    const enView = renderWithLocale(
      <SettlementModal projection={projection} onPlayAgain={vi.fn()} onReturnHome={vi.fn()} />,
      'en',
    );
    const enBreakdown = enView.container.querySelector('[data-testid="settlement-breakdown"]')?.textContent ?? '';
    enView.unmount();

    expect(zhBreakdown).not.toContain('我 → 座位');
    expect(zhBreakdown).not.toContain('座位 → 我');
    expect(zhBreakdown).toContain('供托池');
    expect(enBreakdown).not.toContain('You → Seat');
    expect(enBreakdown).not.toContain('Seat → You');
    expect(enBreakdown).toContain('Deposit Pool');
  });

  it('localizes engine PaymentReason variants without leaking raw enum names in SettlementModal', () => {
    const projection = makeSettledProjection([
      {
        from: { Seat: 0 },
        to: 'DepositPool',
        reason: { Deposit: 'Riichi' },
        native: { num: 1000, den: 1 },
        beans: { num: 100, den: 1 },
      },
      {
        from: 'DepositPool',
        to: { Seat: 0 },
        reason: { DepositRefund: 'Riichi' },
        native: { num: 1000, den: 1 },
        beans: { num: 100, den: 1 },
      },
      {
        from: { Seat: 1 },
        to: { Seat: 0 },
        reason: { Other: 'noten' },
        native: { num: 1000, den: 1 },
        beans: { num: 100, den: 1 },
      },
      {
        from: { Seat: 2 },
        to: { Seat: 0 },
        reason: 'AnimalPairBonus',
        native: { num: 2, den: 1 },
        beans: { num: 20, den: 1 },
      },
      {
        from: { Seat: 3 },
        to: { Seat: 0 },
        reason: 'OpeningHandBonus',
        native: { num: 2, den: 1 },
        beans: { num: 20, den: 1 },
      },
      {
        from: { Seat: 1 },
        to: { Seat: 0 },
        reason: 'PostWinFlip',
        native: { num: 2, den: 1 },
        beans: { num: 20, den: 1 },
      },
    ]);

    const zhView = renderWithLocale(
      <SettlementModal projection={projection} onPlayAgain={vi.fn()} onReturnHome={vi.fn()} />,
      'zh-Hans',
    );
    const breakdownText = zhView.container.querySelector('[data-testid="settlement-breakdown"]')?.textContent ?? '';
    zhView.unmount();

    expect(breakdownText).not.toContain('Deposit');
    expect(breakdownText).not.toContain('DepositRefund');
    expect(breakdownText).not.toContain('Other');
    expect(breakdownText).not.toContain('AnimalPairBonus');
    expect(breakdownText).not.toContain('OpeningHandBonus');
    expect(breakdownText).not.toContain('PostWinFlip');
    expect(breakdownText).toContain('流局罚分');
  });

  it('renders localized Undo button in SettlementModal footer only when canUndo and onUndo are provided', () => {
    const projection = makeSettledProjection([]);
    const onUndo = vi.fn();

    const withUndo = renderWithLocale(
      <SettlementModal
        projection={projection}
        canUndo={true}
        onUndo={onUndo}
        onPlayAgain={vi.fn()}
        onReturnHome={vi.fn()}
      />,
      'en',
    );
    const undoBtn = withUndo.container.querySelector<HTMLButtonElement>('[data-testid="settlement-undo-btn"]');
    expect(undoBtn).not.toBeNull();
    expect(undoBtn?.textContent).toBe('Undo');
    act(() => {
      undoBtn?.click();
    });
    expect(onUndo).toHaveBeenCalledTimes(1);
    withUndo.unmount();

    const withoutUndo = renderWithLocale(
      <SettlementModal projection={projection} onPlayAgain={vi.fn()} onReturnHome={vi.fn()} />,
      'zh-Hans',
    );
    expect(withoutUndo.container.querySelector('[data-testid="settlement-undo-btn"]')).toBeNull();
    withoutUndo.unmount();
  });

  it('applies package stylesheet button styling to the SettlementModal undo button', () => {
    const stylesCssPath = resolve(dirname(fileURLToPath(import.meta.url)), '../src/styles.css');
    const styleEl = document.createElement('style');
    styleEl.textContent = readFileSync(stylesCssPath, 'utf8');
    document.head.appendChild(styleEl);

    const view = renderWithLocale(
      <SettlementModal
        projection={makeSettledProjection([])}
        canUndo={true}
        onUndo={vi.fn()}
        onPlayAgain={vi.fn()}
        onReturnHome={vi.fn()}
      />,
      'en',
    );
    try {
      const undoBtn = view.container.querySelector<HTMLButtonElement>('[data-testid="settlement-undo-btn"]');
      const homeBtn = view.container.querySelector<HTMLButtonElement>('[data-testid="settlement-home-btn"]');
      if (undoBtn === null || homeBtn === null) {
        throw new Error('Expected settlement-undo-btn and settlement-home-btn to be rendered');
      }
      const homeStyle = window.getComputedStyle(homeBtn);
      const undoStyle = window.getComputedStyle(undoBtn);
      expect(homeStyle.cursor).toBe('pointer');
      expect(homeStyle.borderRadius).toBe('14px');
      expect(undoStyle.cursor).toBe('pointer');
      expect(undoStyle.borderRadius).toBe('14px');
    } finally {
      view.unmount();
      styleEl.remove();
    }
  });
});
