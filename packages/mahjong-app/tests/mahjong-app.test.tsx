import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMemoryGameStorage } from '@mahjong/game-storage';
import {
  createStructuredLogger,
  type LogRecord,
  type MahjongHostBindings,
} from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { MahjongApp } from '../src/index.js';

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

function createHarness() {
  const ctxSpy = vi
    .spyOn(HTMLCanvasElement.prototype, 'getContext')
    .mockReturnValue(createMockCtx());
  const records: LogRecord[] = [];
  const adapter = { emit: (r: LogRecord) => records.push(r) };
  let nowMs = 1_700_000_000_000;
  const clock = {
    nowMs: () => nowMs,
    nowIso: () => new Date(nowMs).toISOString(),
  };
  const logger = createStructuredLogger({
    sessionId: 'app-test',
    platform: 'web',
    source: 'renderer',
    nowIso: clock.nowIso,
    adapter,
  });
  let seq = 0;
  const engine = createNodeWasmEngineBridge(logger);
  const storage = createMemoryGameStorage();
  const host: MahjongHostBindings = {
    platform: 'web',
    sessionId: 'app-test',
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
  };
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  return {
    ctxSpy,
    records,
    engine,
    host,
    container,
    root,
    bumpClock: (delta: number) => {
      nowMs += delta;
    },
    cleanup: async () => {
      act(() => {
        root.unmount();
      });
      container.remove();
      ctxSpy.mockRestore();
      await engine.dispose();
    },
  };
}

function dispatchTapDiscardSequence(
  canvas: HTMLCanvasElement,
  bbox: { readonly x: number; readonly y: number; readonly width: number; readonly height: number },
): void {
  vi.spyOn(canvas, 'getBoundingClientRect').mockReturnValue({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 1440,
    bottom: 900,
    width: 1440,
    height: 900,
    toJSON: () => ({}),
  });
  const cx = bbox.x + bbox.width / 2;
  const cy = bbox.y + bbox.height / 2;
  canvas.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent('pointermove', { bubbles: true, clientX: cx + 2, clientY: cy, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent('pointerup', { bubbles: true, clientX: cx + 2, clientY: cy, buttons: 0 }));
  canvas.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent('pointerup', { bubbles: true, clientX: cx, clientY: cy, buttons: 0 }));
  canvas.dispatchEvent(new MouseEvent('pointercancel', { bubbles: true }));
}

function dispatchWindowEvents(): void {
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }));
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true }));
  window.dispatchEvent(new Event('blur'));
  const origDpr = window.devicePixelRatio;
  Object.defineProperty(window, 'devicePixelRatio', { configurable: true, value: 0 });
  window.dispatchEvent(new Event('resize'));
  Object.defineProperty(window, 'devicePixelRatio', { configurable: true, value: origDpr });
  document.dispatchEvent(new Event('visibilitychange'));
  window.dispatchEvent(new Event('offline'));
  window.dispatchEvent(new Event('online'));
}

function clickThreeSameSuitExchangeTiles(
  canvas: HTMLCanvasElement | null,
  handTiles: readonly {
    readonly tile_kind: object;
    readonly viewport_bbox: { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
  }[],
): void {
  if (canvas === null) {
    return;
  }
  const bySuit = new Map<string, typeof handTiles>();
  for (const tile of handTiles) {
    if ('Suited' in tile.tile_kind) {
      const s = (tile.tile_kind as { readonly Suited: { readonly suit: string } }).Suited.suit;
      bySuit.set(s, [...(bySuit.get(s) ?? []), tile]);
    }
  }
  const three = [...bySuit.values()].find((list) => list.length >= 3) ?? [];
  for (const tile of three.slice(0, 3)) {
    const cx = tile.viewport_bbox.x + tile.viewport_bbox.width / 2;
    const cy = tile.viewport_bbox.y + tile.viewport_bbox.height / 2;
    act(() => {
      canvas.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }));
      canvas.dispatchEvent(new MouseEvent('pointerup', { bubbles: true, clientX: cx, clientY: cy, buttons: 0 }));
    });
  }
}

describe('mahjong-app composition facade and read-only QA bridge', () => {
  it('mounts Home -> Setup -> Table and verifies read-only QA bridge surface', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(
        <MahjongApp host={h.host} getRecordedLogs={() => h.records} disableLiveTicker={false} />,
      );
      await new Promise((r) => setTimeout(r, 15));
    });

    const qa = window.__MAHJONG_QA__;
    expect(qa).toBeDefined();
    expect(Object.keys(qa as object).sort()).toEqual([
      'advanceClock',
      'getLogs',
      'inspect',
      'loadFixture',
      'loadPosition',
      'setOffline',
    ]);
    expect(qa?.inspect({ includeText: true }).screen).toBe('home');

    act(() => {
      clickTestId(h.container, 'home-settings-btn');
    });
    expect(h.container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'settings-close-btn');
    });
    act(() => {
      clickTestId(h.container, 'home-rules-btn');
    });
    expect(h.container.querySelector('[data-testid="rules-modal"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'rules-close-btn');
    });

    act(() => {
      clickTestId(h.container, 'home-start-match-btn');
    });
    expect(qa?.inspect().screen).toBe('setup');
    const searchInput = h.container.querySelector<HTMLInputElement>('[data-testid="preset-search-input"]');
    if (searchInput !== null) {
      act(() => {
        searchInput.value = '四川';
        searchInput.dispatchEvent(new Event('input', { bubbles: true }));
      });
    }
    const presetBtn = h.container.querySelector<HTMLButtonElement>('[data-testid="preset-card-sichuan-xuezhan"]');
    if (presetBtn !== null) {
      act(() => {
        presetBtn.click();
      });
    }
    const expandBtn = h.container.querySelector<HTMLButtonElement>('[data-testid="preset-expand-sichuan-xuezhan"]');
    if (expandBtn !== null) {
      act(() => {
        expandBtn.click();
      });
    }
    await act(async () => {
      clickTestId(h.container, 'setup-start-btn');
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(qa?.inspect().screen).toBe('table');
    await h.cleanup();
  });

  it('exercises table gestures, hotkeys, and zero-leak inspection', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(
        <MahjongApp host={h.host} getRecordedLogs={() => h.records} disableLiveTicker={false} />,
      );
      await new Promise((r) => setTimeout(r, 15));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('response-window-no-legal-call');
    });
    expect(qa.inspect().phase).toBe('response');

    await act(async () => {
      await qa.loadFixture('two-row-hand');
    });
    const tableSnap = qa.inspect({ includeText: true });
    expect(tableSnap.screen).toBe('table');
    expect(tableSnap.phase).toBe('discard');
    expect(tableSnap.layout?.hand_rows).toHaveLength(2);
    expect(tableSnap.layout?.drawn_tile?.row).toBe(0);
    expect(tableSnap.canvas_frame_seq).toBeGreaterThanOrEqual(1);
    const serialized = JSON.stringify(tableSnap);
    expect(serialized).not.toContain('wall_remaining');
    expect(serialized).not.toContain('wall_order');

    const canvas = h.container.querySelector<HTMLCanvasElement>('[data-testid="mahjong-table-canvas"]');
    expect(canvas).not.toBeNull();
    const firstTile = tableSnap.layout?.hand_rows[0]?.[0];
    if (canvas === null || firstTile === undefined) {
      throw new Error('Expected canvas and first hand tile');
    }
    const initialCommits = tableSnap.gesture_diagnostics.committed_commands_count;
    await act(async () => {
      dispatchTapDiscardSequence(canvas, firstTile.viewport_bbox);
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(qa.inspect().gesture_diagnostics.committed_commands_count).toBeGreaterThan(initialCommits);

    const frameBeforeResize = qa.inspect().canvas_frame_seq;
    act(() => {
      window.dispatchEvent(new Event('offline'));
    });
    expect(qa.inspect().offline).toBe(true);
    act(() => {
      window.dispatchEvent(new Event('online'));
    });
    expect(qa.inspect().offline).toBe(false);
    act(dispatchWindowEvents);
    expect(qa.inspect().canvas_frame_seq).toBeGreaterThan(frameBeforeResize);
    expect(qa.inspect().offline).toBe(false);
    expect(qa.inspect().gesture_diagnostics.active_pointer_owners).toEqual([]);

    await h.cleanup();
  });

  it('exercises god-view isolation, table settings, settlement, replay modal, and clock advance', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(
        <MahjongApp host={h.host} getRecordedLogs={() => h.records} disableLiveTicker={false} />,
      );
      await new Promise((r) => setTimeout(r, 15));
    });
    const qa = window.__MAHJONG_QA__;
    await act(async () => {
      await qa?.loadFixture('two-row-hand');
    });

    await act(async () => {
      clickTestId(h.container, 'hud-god-view-btn');
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(h.container.querySelector('[data-testid="god-view-overlay"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'god-view-exit-btn');
    });
    expect(h.container.querySelector('[data-testid="god-view-overlay"]')).toBeNull();

    act(() => {
      clickTestId(h.container, 'hud-settings-btn');
    });
    expect(h.container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'settings-close-btn');
    });

    await act(async () => {
      await qa?.loadFixture('sichuan-multi-win-settlement');
    });
    await act(async () => {
      clickTestId(h.container, 'call-btn-win');
      await new Promise((r) => setTimeout(r, 80));
    });
    expect(h.container.querySelector('[data-testid="settlement-modal"]')).not.toBeNull();

    act(() => {
      clickTestId(h.container, 'settlement-home-btn');
    });
    expect(qa?.inspect().screen).toBe('home');
    await act(async () => {
      clickTestId(h.container, 'home-replay-btn');
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(h.container.querySelector('[data-testid="replay-modal"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'replay-close-btn');
    });

    await act(async () => {
      qa?.setOffline(true);
      h.bumpClock(1000);
      await qa?.advanceClock(1000);
    });
    expect(qa?.inspect().offline).toBe(true);
    expect(qa?.getLogs().length).toBeGreaterThan(0);

    await h.cleanup();
  });

  it('covers initialFixtureId, exchange/rearrange gestures, rules/undo/replay-resume/play-again, and loadPosition', async () => {
    const h = createHarness();
    const initHost: MahjongHostBindings = {
      ...h.host,
      initialFixtureId: 'sichuan-opening-setup',
      initialSeed: 12,
    };
    await act(async () => {
      h.root.render(<MahjongApp host={initHost} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 30));
    });

    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }
    expect(qa.inspect().phase).toBe('exchange');
    expect(qa.getLogs()).toEqual([]);

    const canvas = h.container.querySelector<HTMLCanvasElement>('[data-testid="mahjong-table-canvas"]');
    clickThreeSameSuitExchangeTiles(canvas, qa.inspect().layout?.hand_rows[0] ?? []);
    await act(async () => {
      clickTestId(h.container, 'exchange-confirm-btn');
      await new Promise((r) => setTimeout(r, 25));
    });
    expect(qa.inspect().phase).toBe('missing_suit');
    await act(async () => {
      clickTestId(h.container, 'missing-suit-Wan');
      await new Promise((r) => setTimeout(r, 25));
    });
    expect(qa.inspect().phase).toBe('discard');
    act(() => {
      clickTestId(h.container, 'hud-rules-btn');
    });
    expect(h.container.querySelector('[data-testid="rules-modal"]')).not.toBeNull();
    act(() => {
      clickTestId(h.container, 'rules-close-btn');
    });

    // Load manual-sorting -> click split seam to exercise rearrange commit + loadPosition!
    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    const splitGap = qa.inspect().layout?.gap_targets.find((g) => g.kind === 'split');
    if (canvas === null || splitGap === undefined) {
      throw new Error('Expected canvas and split gap target');
    }
    const revisionBeforeSplit = qa.inspect().seat_view?.layout_revision ?? 0;
    const gx = splitGap.viewport_bbox.x + splitGap.viewport_bbox.width / 2;
    const gy = splitGap.viewport_bbox.y + splitGap.viewport_bbox.height / 2;
    await act(async () => {
      canvas.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: gx, clientY: gy, buttons: 1 }));
      canvas.dispatchEvent(new MouseEvent('pointerup', { bubbles: true, clientX: gx, clientY: gy, buttons: 0 }));
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(qa.inspect().seat_view?.layout_revision ?? 0).toBeGreaterThan(revisionBeforeSplit);
    const exported = await h.engine.exportReplay();
    expect(exported.saved_position_jsonl).not.toBeNull();
    await act(async () => {
      await qa.loadPosition(exported.saved_position_jsonl ?? '');
    });
    expect(qa.inspect().screen).toBe('table');

    // Load undo-and-branching -> click undo button -> save -> resume via replay modal + play-again from settlement.
    await act(async () => {
      await qa.loadFixture('undo-and-branching');
    });
    const branchBeforeUndo = qa.inspect().branch;
    await act(async () => {
      clickTestId(h.container, 'hud-undo-btn');
      await new Promise((r) => setTimeout(r, 25));
    });
    expect(qa.inspect().branch).not.toBe(branchBeforeUndo);
    const savedGameId = qa.inspect().game_id;
    expect(savedGameId).not.toBeNull();
    await act(async () => {
      await qa.loadFixture('sichuan-multi-win-settlement');
    });
    await act(async () => {
      clickTestId(h.container, 'call-btn-win');
      await new Promise((r) => setTimeout(r, 80));
    });
    await act(async () => {
      clickTestId(h.container, 'settlement-play-again-btn');
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(qa.inspect().screen).toBe('table');
    if (h.container.querySelector('[data-testid="skip-animation-btn"]') !== null) {
      act(() => {
        clickTestId(h.container, 'skip-animation-btn');
      });
    }
    act(() => {
      clickTestId(h.container, 'hud-home-btn');
    });
    await act(async () => {
      clickTestId(h.container, 'home-replay-btn');
      await new Promise((r) => setTimeout(r, 15));
    });
    if (savedGameId === null) {
      throw new Error('Expected savedGameId');
    }
    await act(async () => {
      clickTestId(h.container, `resume-game-${savedGameId}`);
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(qa.inspect().screen).toBe('table');
    expect(qa.inspect().game_id).toBe(savedGameId);

    await h.cleanup();
  });

  it('handles unified Escape across modals, god-view, animations, active drags, and manual draw plus no-limit ∞ dial', async () => {
    const h = createHarness();
    await act(async () => {
      h.root.render(<MahjongApp host={h.host} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 25));
    });
    const qa = window.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('Expected QA bridge');
    }

    await act(async () => {
      await qa.loadFixture('manual-sorting');
    });
    act(() => {
      clickTestId(h.container, 'hud-settings-btn');
    });
    const discardSel = h.container.querySelector<HTMLSelectElement>('[data-testid="setting-discard-timer"]');
    if (discardSel !== null) {
      act(() => {
        discardSel.value = '0';
        discardSel.dispatchEvent(new Event('change', { bubbles: true }));
      });
    }
    expect(qa.inspect({ includeText: true }).visible_text).toContain('∞');

    // Escape closes settings modal
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    expect(qa.inspect().modal_kind).toBeNull();

    // Escape closes god view
    await act(async () => {
      clickTestId(h.container, 'hud-god-view-btn');
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(qa.inspect().god_view_open).toBe(true);
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    expect(qa.inspect().god_view_open).toBe(false);

    // Escape cancels active pointer drag on canvas
    const dragCanvas = h.container.querySelector<HTMLCanvasElement>('[data-testid="mahjong-table-canvas"]');
    const dragTile = qa.inspect().layout?.hand_rows[0]?.[0];
    if (dragCanvas !== null && dragTile !== undefined) {
      const cx = dragTile.viewport_bbox.x + dragTile.viewport_bbox.width / 2;
      const cy = dragTile.viewport_bbox.y + dragTile.viewport_bbox.height / 2;
      act(() => {
        dragCanvas.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }));
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      });
      expect(qa.inspect().gesture_diagnostics.cancelled_gestures_count).toBeGreaterThanOrEqual(1);
    }

    // Escape skips opening dice animation
    act(() => {
      clickTestId(h.container, 'hud-home-btn');
    });
    act(() => {
      clickTestId(h.container, 'home-start-match-btn');
    });
    await act(async () => {
      clickTestId(h.container, 'setup-start-btn');
      await new Promise((r) => setTimeout(r, 20));
    });
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    expect(h.container.querySelector('[data-testid="skip-animation-btn"]')).toBeNull();

    // Escape completes manual draw phase once without discard click-through
    await act(async () => {
      await qa.loadFixture('undo-and-branching');
    });
    await act(async () => {
      clickTestId(h.container, 'hud-undo-btn');
      await new Promise((r) => setTimeout(r, 25));
    });
    expect(qa.inspect().phase).toBe('draw');
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await new Promise((r) => setTimeout(r, 25));
    });
    expect(qa.inspect().phase).toBe('discard');

    await h.cleanup();
  });

  it('renders localized DisambiguationModal options with zero raw JSON when multiple chi choices exist', async () => {
    const h = createHarness();
    const baseLoad = h.engine.loadFixture.bind(h.engine);
    const wrappedHost: MahjongHostBindings = {
      ...h.host,
      engine: {
        ...h.engine,
        loadFixture: async (req) => {
          const proj = await baseLoad(req);
          const hand = proj.seat_view.hand;
          const h0 = hand[0]?.handle ?? 0;
          const h1 = hand[1]?.handle ?? 1;
          const h2 = hand[2]?.handle ?? 2;
          return {
            ...proj,
            phase: 'response',
            human_decision:
              proj.human_decision !== null
                ? {
                    ...proj.human_decision,
                    offered: {
                      source: 'Discard',
                      from: 3,
                      kind: { Suited: { suit: 'Tong', rank: 2 } },
                    },
                    legal_actions: [{ Chi: [h0, h1] }, { Chi: [h1, h2] }, 'Pass'],
                  }
                : null,
          };
        },
        submitAction: async () => ({
          bot_steps: [],
          visible_delta: { branch: 0, hand: 0, seat: 0, cursor_offset: 0, events: [] },
          view: await h.engine.seatView(),
        }),
      },
    };

    await act(async () => {
      h.root.render(<MahjongApp host={wrappedHost} disableLiveTicker={true} />);
      await new Promise((r) => setTimeout(r, 25));
    });
    const qa = window.__MAHJONG_QA__;
    await act(async () => {
      await qa?.loadFixture('multi-ruleset-smoke', 1010, 'mcr-144');
    });
    await act(async () => {
      clickTestId(h.container, 'call-btn-chi');
      await new Promise((r) => setTimeout(r, 20));
    });

    const modal = h.container.querySelector('[data-testid="chooseChi-modal"]');
    expect(modal).not.toBeNull();
    const opt0 = h.container.querySelector<HTMLButtonElement>('[data-testid="disambiguation-option-0"]');
    expect(opt0).not.toBeNull();
    expect(opt0?.textContent).toContain('·');
    expect(modal?.textContent).not.toContain('{"');
    await act(async () => {
      opt0?.click();
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(h.container.querySelector('[data-testid="chooseChi-modal"]')).toBeNull();

    // Unmounting does not delete window.__MAHJONG_QA__ if another owner already replaced it.
    const replacementBridge = { ...qa } as NonNullable<typeof window.__MAHJONG_QA__>;
    window.__MAHJONG_QA__ = replacementBridge;
    await h.cleanup();
    expect(window.__MAHJONG_QA__).toBe(replacementBridge);
    delete window.__MAHJONG_QA__;
  });
});
