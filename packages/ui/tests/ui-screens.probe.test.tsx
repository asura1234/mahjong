import { createMahjongI18n } from '@mahjong/i18n';
import type { SeatProjectionResponse } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { HomeScreen, TableHud } from '../src/index.js';

function renderWithLocale(
  element: React.ReactElement,
  locale: 'zh-Hans' | 'en' = 'zh-Hans',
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

function makeBaseProjection(
  overrides: Partial<SeatProjectionResponse> = {},
): SeatProjectionResponse {
  return {
    game_id: 'game-probe-1',
    preset_id: 'changsha',
    preset_name: '长沙麻将',
    branch: 0,
    branches: [{ branch: 0, parent: null, fork_point: null }],
    hand: 0,
    seat_count: 4,
    human_seat: 0,
    layout_revision: 0,
    phase: 'opening_bonus',
    raw_phase: 'Setup',
    exchange_direction: null,
    dice_rolls: [],
    practice_god_view_used: false,
    undo_points: [
      {
        point: { hand: 0, branch: 0, sequence: 1 },
        phase: 'opening_bonus',
        step_index: 0,
      },
    ],
    seat_view: {
      seat: 0,
      phase: 'Setup',
      dealer: 0,
      turn: 0,
      hand: [{ handle: 0, kind: { Suited: { suit: 'Wan', rank: 1 } } }],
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
      layout: { rows: [[0]] },
      others: [],
      table: [0, 1, 2, 3].map((seat) => ({
        seat,
        active: true,
        score: 0,
        concealed_count: 13,
        melds: [],
        discards: [],
        revealed: [],
        declared: [],
        missing_suit: null,
      })),
      remaining: 55,
      public_indicator_faces: [],
      history: [],
    },
    drawn_slot: null,
    human_decision: {
      key: { game: 'game-probe-1', hand: 0, branch: 0, window: 0, seat: 0, decision: 0 },
      obligation: 0,
      offered: null,
      legal_actions: ['OpeningWin', 'Pass'],
      attempts: ['OpeningWin', 'Pass'],
      punishable_attempts: [],
    },
    pending_bot_seats: [1, 2, 3],
    status: {
      Waiting: [
        { game: 'game-probe-1', hand: 0, branch: 0, window: 0, seat: 0, decision: 0 },
      ],
    },
    result: null,
    settlement: null,
    seat_controllers: [
      [0, 'Human'],
      [1, { Bot: 'tree_search_beginner_1' }],
      [2, { Bot: 'tree_search_beginner_2' }],
      [3, { Bot: 'tree_search_beginner_3' }],
    ],
    ...overrides,
  };
}

describe('UI screens behavioral probes', () => {
  it('renders opening_bonus action controls so the human player can pass or declare OpeningWin', () => {
    const onCall = vi.fn();
    const projection = makeBaseProjection({
      phase: 'opening_bonus',
      raw_phase: 'Setup',
    });

    const rendered = renderWithLocale(
      <TableHud
        projection={projection}
        preset={null}
        locale="zh-Hans"
        promptsEnabled={true}
        godViewOpen={false}
        offline={false}
        exchangeSelectedCount={0}
        toastMessage={null}
        hasAnimation={false}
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

    try {
      const passBtn = rendered.container.querySelector<HTMLButtonElement>('[data-testid="call-btn-pass"]');
      const winBtn = rendered.container.querySelector<HTMLButtonElement>('[data-testid="call-btn-win"]');
      expect(passBtn).not.toBeNull();
      expect(winBtn).not.toBeNull();
      expect(winBtn?.classList.contains('available')).toBe(true);
      expect(passBtn?.classList.contains('available')).toBe(true);
      act(() => {
        passBtn?.click();
        winBtn?.click();
      });
      expect(onCall).toHaveBeenCalledWith('pass');
      expect(onCall).toHaveBeenCalledWith('win');
    } finally {
      rendered.unmount();
    }
  });

  it('home rules button does not duplicate viewRules text when defaultPreset is null', () => {
    const rendered = renderWithLocale(
      <HomeScreen
        defaultPreset={null}
        offline={false}
        onStartMatch={vi.fn()}
        onOpenReplay={vi.fn()}
        onOpenSettings={vi.fn()}
        onOpenRules={vi.fn()}
      />,
      'en',
    );

    try {
      const rulesBtn = rendered.container.querySelector<HTMLButtonElement>('[data-testid="home-rules-btn"]');
      expect(rulesBtn).not.toBeNull();
      expect(rulesBtn?.textContent).toBe('Rules Guide');
    } finally {
      rendered.unmount();
    }
  });

  it('enables undo button on a finished hand with one recorded prior human decision boundary', () => {
    const onUndo = vi.fn();
    const projection = makeBaseProjection({
      phase: 'finished',
      raw_phase: 'Settlement',
      human_decision: null,
      pending_bot_seats: [],
      undo_points: [
        {
          point: { hand: 0, branch: 0, sequence: 5 },
          phase: 'discard',
          step_index: 0,
        },
      ],
      result: {
        final_scores: [
          [0, -4],
          [1, 4],
          [2, 0],
          [3, 0],
        ],
        net_beans: [
          [0, { num: -400, den: 1 }],
          [1, { num: 400, den: 1 }],
          [2, { num: 0, den: 1 }],
          [3, { num: 0, den: 1 }],
        ],
        hands_played: 1,
        abandoned: false,
      },
      status: {
        Finished: {
          final_scores: [
            [0, -4],
            [1, 4],
            [2, 0],
            [3, 0],
          ],
          net_beans: [
            [0, { num: -400, den: 1 }],
            [1, { num: 400, den: 1 }],
            [2, { num: 0, den: 1 }],
            [3, { num: 0, den: 1 }],
          ],
          hands_played: 1,
          abandoned: false,
        },
      },
    });

    const rendered = renderWithLocale(
      <TableHud
        projection={projection}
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
        onUndo={onUndo}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={vi.fn()}
      />,
    );

    try {
      const undoBtn = rendered.container.querySelector<HTMLButtonElement>('[data-testid="hud-undo-btn"]');
      expect(undoBtn).not.toBeNull();
      expect(undoBtn?.disabled).toBe(false);
      act(() => {
        undoBtn?.click();
      });
      expect(onUndo).toHaveBeenCalledTimes(1);
    } finally {
      rendered.unmount();
    }
  });
});
