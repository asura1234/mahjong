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

describe('mahjong-app composition facade and read-only QA bridge', () => {
  it('mounts Home -> Setup -> Table -> gestures/hotkeys/modals -> QA inspect without leaking private data', async () => {
    const ctxSpy = vi
      .spyOn(HTMLCanvasElement.prototype, 'getContext')
      .mockReturnValue(createMockCtx() as unknown as RenderingContext);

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

    await act(async () => {
      root.render(
        <MahjongApp host={host} getRecordedLogs={() => records} disableLiveTicker={false} />,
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

    const homeSnap = qa?.inspect({ includeText: true });
    expect(homeSnap?.screen).toBe('home');

    // Open Settings & Rules from Home.
    await act(async () => {
      (container.querySelector('[data-testid="home-settings-btn"]') as HTMLButtonElement).click();
    });
    expect(container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    await act(async () => {
      (container.querySelector('[data-testid="settings-close-btn"]') as HTMLButtonElement).click();
    });
    await act(async () => {
      (container.querySelector('[data-testid="home-rules-btn"]') as HTMLButtonElement).click();
    });
    expect(container.querySelector('[data-testid="rules-modal"]')).not.toBeNull();
    await act(async () => {
      (container.querySelector('[data-testid="rules-close-btn"]') as HTMLButtonElement).click();
    });

    // Navigate Home -> Match Setup -> select/expand -> start match!
    await act(async () => {
      (container.querySelector('[data-testid="home-start-match-btn"]') as HTMLButtonElement).click();
    });
    expect(qa?.inspect().screen).toBe('setup');
    const searchInput = container.querySelector('[data-testid="setup-search-input"]') as HTMLInputElement | null;
    if (searchInput !== null) {
      await act(async () => {
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
        setter?.call(searchInput, '四川');
        searchInput.dispatchEvent(new Event('input', { bubbles: true }));
      });
    }
    const presetBtn = container.querySelector('[data-testid="preset-card-sichuan-xuezhan"]') as HTMLButtonElement | null;
    if (presetBtn !== null) {
      await act(async () => {
        presetBtn.click();
      });
    }
    const expandBtn = container.querySelector('[data-testid="preset-expand-sichuan-xuezhan"]') as HTMLButtonElement | null;
    if (expandBtn !== null) {
      await act(async () => {
        expandBtn.click();
      });
    }
    await act(async () => {
      (container.querySelector('[data-testid="setup-start-btn"]') as HTMLButtonElement).click();
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(qa?.inspect().screen).toBe('table');

    // Load response-window fixture briefly so response timer formatting is exercised.
    await act(async () => {
      await qa?.loadFixture('response-window-no-legal-call');
    });
    expect(qa?.inspect().phase).toBe('response');

    // Load two-row fixture and inspect without private leaks.
    await act(async () => {
      await qa?.loadFixture('two-row-hand');
    });

    const tableSnap = qa?.inspect({ includeText: true });
    expect(tableSnap?.screen).toBe('table');
    expect(tableSnap?.phase).toBe('discard');
    expect(tableSnap?.layout?.hand_rows).toHaveLength(2);
    expect(tableSnap?.layout?.drawn_tile?.row).toBe(0);
    expect(tableSnap?.canvas_frame_seq).toBeGreaterThanOrEqual(1);
    const serialized = JSON.stringify(tableSnap);
    expect(serialized).not.toContain('wall_remaining');
    expect(serialized).not.toContain('wall_order');

    // Exercise canvas pointer events (tap raise + tap discard + cancel), keyboard Esc & Ctrl+Z, blur, resize.
    const canvas = container.querySelector('[data-testid="mahjong-table-canvas"]') as HTMLCanvasElement;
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
    const firstTile = tableSnap?.layout?.hand_rows[0]?.[0];
    if (firstTile !== undefined) {
      const cx = firstTile.viewport_bbox.x + firstTile.viewport_bbox.width / 2;
      const cy = firstTile.viewport_bbox.y + firstTile.viewport_bbox.height / 2;
      await act(async () => {
        canvas.dispatchEvent(
          new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }),
        );
        canvas.dispatchEvent(
          new MouseEvent('pointermove', { bubbles: true, clientX: cx + 2, clientY: cy, buttons: 1 }),
        );
        canvas.dispatchEvent(
          new MouseEvent('pointerup', { bubbles: true, clientX: cx + 2, clientY: cy, buttons: 0 }),
        );
        // Second tap on raised tile commits Discard!
        canvas.dispatchEvent(
          new MouseEvent('pointerdown', { bubbles: true, clientX: cx, clientY: cy, buttons: 1 }),
        );
        canvas.dispatchEvent(
          new MouseEvent('pointerup', { bubbles: true, clientX: cx, clientY: cy, buttons: 0 }),
        );
        canvas.dispatchEvent(new MouseEvent('pointercancel', { bubbles: true }));
        await new Promise((r) => setTimeout(r, 30));
      });
    }

    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true }));
      window.dispatchEvent(new Event('blur'));
      window.dispatchEvent(new Event('resize'));
      document.dispatchEvent(new Event('visibilitychange'));
      window.dispatchEvent(new Event('offline'));
      window.dispatchEvent(new Event('online'));
    });

    // Toggle God View open and close (clearing canvas frame).
    await act(async () => {
      (container.querySelector('[data-testid="hud-god-view-btn"]') as HTMLButtonElement).click();
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(container.querySelector('[data-testid="god-view-overlay"]')).not.toBeNull();
    await act(async () => {
      (container.querySelector('[data-testid="god-view-exit-btn"]') as HTMLButtonElement).click();
    });
    expect(container.querySelector('[data-testid="god-view-overlay"]')).toBeNull();

    // Open table settings and rules from HUD.
    await act(async () => {
      (container.querySelector('[data-testid="hud-settings-btn"]') as HTMLButtonElement).click();
    });
    expect(container.querySelector('[data-testid="settings-modal"]')).not.toBeNull();
    await act(async () => {
      (container.querySelector('[data-testid="settings-close-btn"]') as HTMLButtonElement).click();
    });

    // Load settlement fixture -> click 胡 (Win) -> remaining bots finish -> SettlementModal renders.
    await act(async () => {
      await qa?.loadFixture('sichuan-multi-win-settlement');
    });
    await act(async () => {
      (container.querySelector('[data-testid="call-btn-win"]') as HTMLButtonElement).click();
      await new Promise((r) => setTimeout(r, 80));
    });
    expect(container.querySelector('[data-testid="settlement-modal"]')).not.toBeNull();

    // Return Home and open Replay modal.
    await act(async () => {
      (container.querySelector('[data-testid="settlement-home-btn"]') as HTMLButtonElement).click();
    });
    expect(qa?.inspect().screen).toBe('home');
    await act(async () => {
      (container.querySelector('[data-testid="home-replay-btn"]') as HTMLButtonElement).click();
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(container.querySelector('[data-testid="replay-modal"]')).not.toBeNull();
    await act(async () => {
      (container.querySelector('[data-testid="replay-close-btn"]') as HTMLButtonElement).click();
    });

    await act(async () => {
      qa?.setOffline(true);
      nowMs += 1000;
      await qa?.advanceClock(1000);
    });
    expect(qa?.inspect().offline).toBe(true);
    expect(qa?.getLogs().length).toBeGreaterThan(0);

    act(() => {
      root.unmount();
    });
    container.remove();
    ctxSpy.mockRestore();
    await engine.dispose();
  });
});
