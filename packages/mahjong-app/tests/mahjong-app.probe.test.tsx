import { createMemoryGameStorage } from '@mahjong/game-storage';
import { createMahjongI18n } from '@mahjong/i18n';
import {
  createStructuredLogger,
  type EngineHostPort,
  type GodViewResponse,
  type LogRecord,
  type MahjongHostBindings,
  type PresetCatalogEntry,
  type SeatProjectionResponse,
  type SessionPhase,
} from '@mahjong/ui-contract';
import { act, StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { MahjongApp } from '../src/index.js';
import { buildTableScene } from '../src/scene-helpers.js';

function createMockCtx(): CanvasRenderingContext2D {
  const noop = vi.fn();
  const gradient = { addColorStop: vi.fn() };
  return {
    save: noop,
    restore: noop,
    setTransform: noop,
    translate: noop,
    rotate: noop,
    scale: noop,
    clearRect: noop,
    fillRect: noop,
    strokeRect: noop,
    beginPath: noop,
    closePath: noop,
    moveTo: noop,
    lineTo: noop,
    quadraticCurveTo: noop,
    arc: noop,
    rect: noop,
    roundRect: noop,
    fill: noop,
    stroke: noop,
    fillText: noop,
    drawImage: noop,
    createRadialGradient: vi.fn(() => gradient),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;
}

function clickTestId(container: HTMLElement, testId: string): void {
  const el = container.querySelector<HTMLElement>(`[data-testid="${testId}"]`);
  if (el === null) {
    throw new Error(`Element not found: ${testId}`);
  }
  el.click();
}

function makePointerEvent(
  type: 'pointerdown' | 'pointermove' | 'pointerup' | 'pointercancel',
  init: { readonly clientX: number; readonly clientY: number; readonly buttons: number; readonly pointerId: number },
): MouseEvent {
  const event = new MouseEvent(type, {
    bubbles: true,
    clientX: init.clientX,
    clientY: init.clientY,
    buttons: init.buttons,
  });
  Object.defineProperty(event, 'pointerId', { value: init.pointerId });
  return event;
}

const DEFAULT_PRESET: PresetCatalogEntry = {
  id: 'sichuan-xuezhan',
  version: '1.0',
  name: '四川血战到底',
  family: 'sichuan',
  seat_count: 4,
  is_default: true,
  edition_status: 'Finalized',
  edition_note: '',
  rules_summary: {
    seat_count: 4,
    starting_hand_size: 13,
    total_tiles: 108,
    capabilities: {
      exchange_direction: 'clockwise',
      missing_suit: true,
      wildcards: false,
      flowers: false,
      supported_calls: ['pong', 'kong', 'win'],
    },
    continuation: null,
    min_score_points: 1,
    max_fan: null,
    base_points: 1,
  },
};

function makeProjection(
  phase: SessionPhase,
  windowSeq = 1,
  branch = 0,
): SeatProjectionResponse {
  const hand = [
    { handle: 1, kind: { Suited: { suit: 'Wan' as const, rank: 1 } } },
    { handle: 2, kind: { Suited: { suit: 'Wan' as const, rank: 2 } } },
    { handle: 3, kind: { Suited: { suit: 'Wan' as const, rank: 3 } } },
    { handle: 4, kind: { Suited: { suit: 'Tong' as const, rank: 4 } } },
  ];
  const decisionKey = {
    game: 'game-1',
    hand: 0,
    branch,
    window: windowSeq,
    seat: 0,
    decision: 1,
  };
  return {
    game_id: 'game-1',
    preset_id: DEFAULT_PRESET.id,
    preset_name: DEFAULT_PRESET.name,
    branch,
    branches: [{ branch, parent: null, fork_point: null }],
    hand: 0,
    seat_count: 4,
    human_seat: 0,
    layout_revision: 1,
    phase,
    raw_phase: phase === 'response' ? 'DiscardClaims' : 'Discard',
    exchange_direction: phase === 'exchange' ? 'clockwise' : null,
    dice_rolls: [],
    practice_god_view_used: false,
    undo_points: [
      { point: { hand: 0, branch, sequence: 0 }, phase: 'draw', step_index: 0 },
      { point: { hand: 0, branch, sequence: 1 }, phase, step_index: 1 },
    ],
    seat_view: {
      seat: 0,
      phase: phase === 'response' ? 'DiscardClaims' : 'Discard',
      dealer: 0,
      turn: 0,
      hand,
      drawn: 4,
      own: {
        missing_suit: null,
        in_furiten: false,
        missed_win_pass: false,
        post_chi_forbidden: null,
        declared: [],
        riichi_locked: false,
        arrange_edits_remaining: null,
      },
      layout: { rows: [[1, 2, 3, 4]] },
      others: [],
      table: [0, 1, 2, 3].map((seat) => ({
        seat,
        active: true,
        score: 0,
        concealed_count: 4,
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
    drawn_slot: { handle: 4, row: 0, slot: 3, row_count: 1, is_lower_row: true },
    human_decision: {
      key: decisionKey,
      obligation: 0,
      offered: null,
      legal_actions: phase === 'response' ? ['Pass'] : [{ Discard: 1 }, { Discard: 2 }],
      attempts: [],
      punishable_attempts: [],
    },
    pending_bot_seats: [],
    status: { Waiting: [decisionKey] },
    result: null,
    settlement: null,
    seat_controllers: [
      [0, 'Human'],
      [1, { Bot: 'beginner_tree_search' }],
      [2, { Bot: 'beginner_tree_search' }],
      [3, { Bot: 'beginner_tree_search' }],
    ],
  };
}

function createStubEngine(): {
  readonly engine: EngineHostPort;
  readonly undoCalls: () => number;
} {
  let current = makeProjection('discard', 1, 0);
  let undoCount = 0;

  const engine: EngineHostPort = {
    engineVersion: () => Promise.resolve('0.1.0-stub'),
    listPresets: () => Promise.resolve([DEFAULT_PRESET]),
    presetSummary: () => Promise.resolve(DEFAULT_PRESET),
    listFixtures: () => Promise.resolve([]),
    newGame: () => {
      current = makeProjection('discard', 1, 0);
      return Promise.resolve(current);
    },
    loadReplay: () => Promise.resolve(current),
    loadPosition: () => Promise.resolve(current),
    loadFixture: (req) => {
      if (req.fixture_id === 'sichuan-opening-setup') {
        current = makeProjection('exchange', 1, 0);
      } else if (req.fixture_id === 'response-window-no-legal-call') {
        current = makeProjection('response', 2, 0);
      } else {
        current = makeProjection('discard', 3, 0);
      }
      return Promise.resolve(current);
    },
    seatView: () => Promise.resolve(current),
    godView: (): Promise<GodViewResponse> =>
      Promise.resolve({
        game_id: current.game_id,
        branch: current.branch,
        phase: current.phase,
        practice_god_view_used: true,
        remaining_wall_count: 55,
        dice_rolls: [],
        seats: [],
        pending_offer: null,
      }),
    visibleSince: () => Promise.resolve({ branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] }),
    classifyAction: () => Promise.resolve('Legal'),
    submitAction: () => {
      current = makeProjection('discard', (current.human_decision?.key.window ?? 0) + 1, current.branch);
      return Promise.resolve({
        bot_steps: [],
        visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
        view: current,
      });
    },
    rearrange: () =>
      Promise.resolve({
        bot_steps: [],
        visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
        view: current,
      }),
    expireHuman: () =>
      Promise.resolve({
        bot_steps: [],
        visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
        view: current,
      }),
    stepBots: () =>
      Promise.resolve({
        bot_steps: [],
        visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
        view: current,
      }),
    undo: () => {
      undoCount += 1;
      current = makeProjection('draw', 1, current.branch + 1);
      return Promise.resolve({
        bot_steps: [],
        visible_delta: { branch: current.branch, hand: 0, seat: 0, cursor_offset: 0, events: [] },
        view: current,
      });
    },
    exportReplay: () =>
      Promise.resolve({
        meta: {},
        events_jsonl: '',
        archive_jsonl: '',
        catalog_json: '{}',
        seat_export_jsonl: '',
        saved_position_jsonl: null,
        practice_god_view_used: false,
      }),
    dispose: () => Promise.resolve(),
  };
  return { engine, undoCalls: () => undoCount };
}

const cleanups: (() => Promise<void>)[] = [];

afterEach(async () => {
  while (cleanups.length > 0) {
    const fn = cleanups.pop();
    if (fn !== undefined) {
      await fn();
    }
  }
  delete window.__MAHJONG_QA__;
});

function createHarness(initialFixtureId?: MahjongHostBindings['initialFixtureId']) {
  const ctxSpy = vi
    .spyOn(HTMLCanvasElement.prototype, 'getContext')
    .mockReturnValue(createMockCtx());
  const records: LogRecord[] = [];
  const adapter = { emit: (r: LogRecord) => records.push(r) };
  const nowMs = 1_700_000_000_000;
  const clock = {
    nowMs: () => nowMs,
    nowIso: () => new Date(nowMs).toISOString(),
  };
  const logger = createStructuredLogger({
    sessionId: 'probe-test',
    platform: 'web',
    source: 'renderer',
    nowIso: clock.nowIso,
    adapter,
  });
  let seq = 0;
  const { engine, undoCalls } = createStubEngine();
  const storage = createMemoryGameStorage();
  const host: MahjongHostBindings = {
    platform: 'web',
    sessionId: 'probe-test',
    engine,
    storage,
    clock,
    idGen: {
      nextId: (p) => {
        seq += 1;
        return `${p}-${String(seq)}`;
      },
    },
    logger,
    logAdapter: adapter,
    ...(initialFixtureId !== undefined ? { initialFixtureId } : {}),
  };
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  let cleaned = false;
  const cleanup = async (): Promise<void> => {
    if (cleaned) {
      return;
    }
    cleaned = true;
    act(() => {
      root.unmount();
    });
    container.remove();
    ctxSpy.mockRestore();
    await engine.dispose();
  };
  cleanups.push(cleanup);
  return {
    records,
    engine,
    undoCalls,
    host,
    container,
    root,
    cleanup,
  };
}

describe('mahjong-app behavioral probes', () => {
  it('scales response timer fraction against configured responseTimerSeconds', async () => {
    const h = createHarness();
    const proj = await h.engine.loadFixture({ fixture_id: 'response-window-no-legal-call' });
    const i18n = createMahjongI18n('en');

    const scene = buildTableScene(
      {
        screen: 'table',
        loading: false,
        offline: false,
        backgroundPaused: false,
        presets: [DEFAULT_PRESET],
        savedGames: [],
        setupDraft: {
          presetId: proj.preset_id,
          searchQuery: '',
          expandedPresetId: null,
          seatDifficulties: { 1: 'beginner', 2: 'beginner', 3: 'beginner' },
        },
        projection: proj,
        godView: null,
        modal: null,
        preferences: {
          locale: 'en',
          feltColor: '#14634b',
          tileBackColor: '#1d806d',
          tileFaceStyle: 'traditional',
          discardTimerSeconds: 60,
          responseTimerSeconds: 10,
          promptsEnabled: false,
          sortPlan: 'Manual',
          diceAnimation: true,
          drawAnimation: false,
          winAnimation: true,
        },
        timers: {
          keyId: 'k',
          discardRemainingMs: null,
          responseRemainingMs: 5000,
          discardExpiredFired: false,
        },
        exchangeSelected: [],
        animation: null,
        notice: null,
        lastError: null,
        gestureDiagnostics: {
          committed_commands_count: 0,
          rejected_commands_count: 0,
          cancelled_gestures_count: 0,
          active_pointer_owners: [],
        },
      },
      i18n,
    );

    expect(scene?.timer_label).toBe('5s');
    expect(scene?.timer_fraction).toBeCloseTo(0.5, 5);
  });

  it('updates canvas table scene labels immediately when locale preference changes', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    expect(qa.inspect().layout?.visible_texts[0]).toContain('余牌');

    act(() => {
      clickTestId(h.container, 'hud-settings-btn');
    });
    const langSelect = h.container.querySelector<HTMLSelectElement>('[data-testid="setting-language"]');
    expect(langSelect).not.toBeNull();
    await act(async () => {
      if (langSelect !== null) {
        langSelect.value = 'en';
        langSelect.dispatchEvent(new Event('change', { bubbles: true }));
      }
      await new Promise((r) => setTimeout(r, 20));
    });

    const hudRem = h.container.querySelector('[data-testid="hud-remaining"]')?.textContent ?? '';
    expect(hudRem).not.toContain('余牌');
    expect(qa.inspect().layout?.visible_texts[0]).toBe(hudRem);
  });

  it('preserves reset gesture diagnostics on Home after TableStage unmounts', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('two-row-hand');
    });
    const canvas = h.container.querySelector<HTMLCanvasElement>('[data-testid="mahjong-table-canvas"]');
    const firstTile = qa.inspect().layout?.hand_rows[0]?.[0];
    if (canvas === null || firstTile === undefined) {
      throw new Error('Expected canvas and hand tile');
    }
    const cx = firstTile.viewport_bbox.x + firstTile.viewport_bbox.width / 2;
    const cy = firstTile.viewport_bbox.y + firstTile.viewport_bbox.height / 2;
    await act(async () => {
      canvas.dispatchEvent(makePointerEvent('pointerdown', { clientX: cx, clientY: cy, buttons: 1, pointerId: 1 }));
      canvas.dispatchEvent(makePointerEvent('pointerup', { clientX: cx, clientY: cy, buttons: 0, pointerId: 1 }));
      canvas.dispatchEvent(makePointerEvent('pointerdown', { clientX: cx, clientY: cy, buttons: 1, pointerId: 1 }));
      canvas.dispatchEvent(makePointerEvent('pointerup', { clientX: cx, clientY: cy, buttons: 0, pointerId: 1 }));
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(qa.inspect().gesture_diagnostics.committed_commands_count).toBe(1);

    act(() => {
      clickTestId(h.container, 'hud-home-btn');
    });
    expect(qa.inspect().screen).toBe('home');
    expect(qa.inspect().gesture_diagnostics.committed_commands_count).toBe(0);
  });

  it('does not re-run initialFixtureId load when parent re-renders with a new getRecordedLogs callback', async () => {
    const h = createHarness('sichuan-opening-setup');
    await act(async () => {
      h.root.render(
        <MahjongApp host={h.host} getRecordedLogs={() => h.records} disableLiveTicker={true} />,
      );
      await new Promise((r) => setTimeout(r, 30));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }
    expect(qa.inspect().phase).toBe('exchange');

    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    expect(qa.inspect().phase).toBe('discard');

    await act(async () => {
      h.root.render(
        <MahjongApp host={h.host} getRecordedLogs={() => h.records} disableLiveTicker={true} />,
      );
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(qa.inspect().phase).toBe('discard');
  });

  it('removes window.__MAHJONG_QA__ when MahjongApp unmounts', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(window.__MAHJONG_QA__).toBeDefined();

    await h.cleanup();
    expect(window.__MAHJONG_QA__).toBeUndefined();
  });

  it('blocks Ctrl+Z undo hotkey while a modal overlay is open', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('undo-and-branching');
    });
    const beforePhase = qa.inspect().phase;
    act(() => {
      clickTestId(h.container, 'hud-settings-btn');
    });
    expect(qa.inspect().modal_kind).toBe('settings');

    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true }));
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(h.undoCalls()).toBe(0);
    expect(qa.inspect().modal_kind).toBe('settings');
    expect(qa.inspect().phase).toBe(beforePhase);
  });

  it('closes the topmost modal before GodViewOverlay when both are open and Escape is pressed', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    await act(async () => {
      clickTestId(h.container, 'hud-god-view-btn');
      await new Promise((r) => setTimeout(r, 20));
    });
    act(() => {
      clickTestId(h.container, 'hud-settings-btn');
    });
    expect(qa.inspect().god_view_open).toBe(true);
    expect(qa.inspect().modal_kind).toBe('settings');

    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    expect(qa.inspect().modal_kind).toBeNull();
    expect(qa.inspect().god_view_open).toBe(true);
  });

  it('releases active pointer drag when pointerup occurs outside the canvas element', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 20));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    const canvas = h.container.querySelector<HTMLCanvasElement>('[data-testid="mahjong-table-canvas"]');
    const firstTile = qa.inspect().layout?.hand_rows[0]?.[0];
    if (canvas === null || firstTile === undefined) {
      throw new Error('Expected canvas and hand tile');
    }
    const cx = firstTile.viewport_bbox.x + firstTile.viewport_bbox.width / 2;
    const cy = firstTile.viewport_bbox.y + firstTile.viewport_bbox.height / 2;
    act(() => {
      canvas.dispatchEvent(makePointerEvent('pointerdown', { clientX: cx, clientY: cy, buttons: 1, pointerId: 1 }));
      canvas.dispatchEvent(makePointerEvent('pointermove', { clientX: cx, clientY: cy - 40, buttons: 1, pointerId: 1 }));
    });
    expect(qa.inspect().gesture_diagnostics.active_pointer_owners).toEqual([1]);

    act(() => {
      window.dispatchEvent(makePointerEvent('pointerup', { clientX: cx, clientY: 10, buttons: 0, pointerId: 1 }));
    });
    expect(qa.inspect().gesture_diagnostics.active_pointer_owners).toEqual([]);
  });

  it('skips initialFixtureId load when MahjongApp unmounts before initialize resolves', async () => {
    const h = createHarness();
    let resolvePresets: ((presets: readonly PresetCatalogEntry[]) => void) | null = null;
    let loadFixtureCalls = 0;
    const controlledHost: MahjongHostBindings = {
      ...h.host,
      initialFixtureId: 'sichuan-opening-setup',
      engine: {
        ...h.host.engine,
        listPresets: () =>
          new Promise((resolve) => {
            resolvePresets = resolve;
          }),
        loadFixture: (req) => {
          loadFixtureCalls += 1;
          return h.host.engine.loadFixture(req);
        },
      },
    };

    await act(async () => {
      h.root.render(<MahjongApp host={controlledHost} disableLiveTicker={true} />);
      await Promise.resolve();
    });
    await h.cleanup();

    await act(async () => {
      resolvePresets?.([DEFAULT_PRESET]);
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(loadFixtureCalls).toBe(0);
  });

  it('loads initialFixtureId only once when mounted inside React StrictMode', async () => {
    const h = createHarness();
    let loadFixtureCalls = 0;
    const controlledHost: MahjongHostBindings = {
      ...h.host,
      initialFixtureId: 'sichuan-opening-setup',
      engine: {
        ...h.host.engine,
        loadFixture: (req) => {
          loadFixtureCalls += 1;
          return h.host.engine.loadFixture(req);
        },
      },
    };

    await act(async () => {
      h.root.render(
        <StrictMode>
          <MahjongApp host={controlledHost} disableLiveTicker={true} />
        </StrictMode>,
      );
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(loadFixtureCalls).toBe(1);
  });

  it('exposes settlement-undo-btn in SettlementModal and dispatches store.undo(1)', async () => {
    const h = createHarness();
    const settled = {
      ...makeProjection('finished', 2, 0),
      result: {
        final_scores: [
          [0, 12],
          [1, -4],
          [2, -4],
          [3, -4],
        ] as readonly (readonly [number, number])[],
        net_beans: [[0, { num: 12, den: 1 }]] as readonly (readonly [number, { readonly num: number; readonly den: number }])[],
        hands_played: 1,
        abandoned: false,
      },
    };
    const undoSpy = vi.fn(() => h.host.engine.undo({ steps: 1 }));
    const settledHost: MahjongHostBindings = {
      ...h.host,
      initialFixtureId: 'sichuan-multi-win-settlement',
      engine: {
        ...h.host.engine,
        loadFixture: () => Promise.resolve(settled),
        undo: undoSpy,
      },
    };

    await act(async () => {
      h.root.render(<MahjongApp host={settledHost} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 30));
    });
    const undoBtn = h.container.querySelector<HTMLButtonElement>('[data-testid="settlement-undo-btn"]');
    expect(undoBtn).not.toBeNull();
    await act(async () => {
      undoBtn?.click();
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(undoSpy).toHaveBeenCalledTimes(1);
  });
});
