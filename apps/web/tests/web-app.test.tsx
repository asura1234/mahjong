import { createMemoryGameStorage } from '@mahjong/game-storage';
import { createNodeWasmEngineBridge, loadNodeWasmModule } from '@mahjong/engine-bridge/host';
import {
  createNoopLogger,
  type LogRecord,
  type MahjongHostBindings,
} from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import '../src/host/boot.js';
import { bootEngineWorker } from '../src/host/engine.worker.js';
import { createWebHostBindings } from '../src/host/web-host.js';
import { AppRoot } from '../src/renderer/AppRoot.js';
import { mountWebApp } from '../src/renderer/main.js';

function createMockCtx(): CanvasRenderingContext2D {
  const noop = vi.fn();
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
    createRadialGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
  } as unknown as CanvasRenderingContext2D;
}

class FakeWorker {
  public readonly listeners = new Set<(event: MessageEvent<unknown>) => void>();
  public readonly posted: unknown[] = [];

  public addEventListener(_type: string, fn: (event: MessageEvent<unknown>) => void): void {
    this.listeners.add(fn);
  }

  public removeEventListener(_type: string, fn: (event: MessageEvent<unknown>) => void): void {
    this.listeners.delete(fn);
  }

  public postMessage(data: unknown): void {
    this.posted.push(data);
  }

  public terminate(): void {
    this.listeners.clear();
  }

  public emit(data: unknown): void {
    for (const fn of this.listeners) {
      fn({ data } as MessageEvent<unknown>);
    }
  }
}

describe('apps/web host bindings, boot hook, AppRoot, and mountWebApp', () => {
  const origWorker = globalThis.Worker;

  afterEach(() => {
    globalThis.Worker = origWorker;
    vi.restoreAllMocks();
    document.body.innerHTML = '';
    window.history.replaceState({}, '', '/');
  });

  it('registers __MAHJONG_WEB_HOST_FACTORY__ and builds host bindings with logs & OPFS fallback', async () => {
    const workers: FakeWorker[] = [];
    class MockWorker extends FakeWorker {
      public constructor() {
        super();
        workers.push(this);
      }
    }
    globalThis.Worker = MockWorker as unknown as typeof Worker;
    vi.spyOn(console, 'info').mockImplementation(() => undefined);

    expect(window.__MAHJONG_WEB_HOST_FACTORY__).toBe(createWebHostBindings);

    window.history.replaceState({}, '', '/?sessionId=web-s1&fixture=manual-sorting&seed=42');
    const bundle = createWebHostBindings();
    expect(bundle.host.platform).toBe('web');
    expect(bundle.host.sessionId).toBe('web-s1');
    expect(bundle.host.initialFixtureId).toBe('manual-sorting');
    expect(bundle.host.initialSeed).toBe(42);
    expect(bundle.host.clock.nowMs()).toBeGreaterThan(0);
    expect(bundle.host.clock.nowIso().length).toBeGreaterThan(10);
    expect(bundle.host.idGen.nextId('game')).toContain('game-');

    const logSample: LogRecord = {
      ts: '2027-01-01T00:00:00.000Z',
      seq: 1,
      sessionId: 'web-s1',
      platform: 'web',
      source: 'worker',
      level: 'info',
      category: 'boot',
      msg: 'worker ready',
    };
    workers[0]?.emit({ __mahjong_log__: logSample });
    workers[0]?.emit('non-log-message');
    expect(bundle.getRecordedLogs()).toHaveLength(1);

    // Exercise OPFS path when navigator.storage is absent vs present.
    expect(await bundle.host.storage.listGames()).toEqual([]);

    const origStorage = Object.getOwnPropertyDescriptor(navigator, 'storage');
    const fakeDir = {
      getDirectoryHandle: vi.fn(() => Promise.resolve(fakeDir)),
      getFileHandle: vi.fn(),
      removeEntry: vi.fn(),
      entries: async function* () {
        await Promise.resolve();
        const empty: readonly [string, { readonly kind: 'file' | 'directory' }][] = [];
        for (const entry of empty) {
          yield entry;
        }
      },
    };
    const getDirectory = vi.fn(() => Promise.resolve(fakeDir));
    Object.defineProperty(navigator, 'storage', {
      configurable: true,
      value: { getDirectory },
    });
    window.history.replaceState({}, '', '/');
    const bundle2 = createWebHostBindings();
    expect(await bundle2.host.storage.listGames()).toEqual([]);
    expect(getDirectory).toHaveBeenCalledTimes(1);
    expect(fakeDir.getDirectoryHandle).toHaveBeenCalledWith('mahjong-games', { create: true });

    Object.defineProperty(navigator, 'storage', {
      configurable: true,
      value: {},
    });
    const bundle3 = createWebHostBindings();
    expect(await bundle3.host.storage.listGames()).toEqual([]);

    if (origStorage !== undefined) {
      Object.defineProperty(navigator, 'storage', origStorage);
    } else {
      delete (navigator as unknown as { storage?: unknown }).storage;
    }
  });

  it('renders AppRoot and mounts via mountWebApp when #root and factory exist', async () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(createMockCtx());
    const logger = createNoopLogger();
    const engine = createNodeWasmEngineBridge(logger);
    const storage = createMemoryGameStorage();
    const host: MahjongHostBindings = {
      platform: 'web',
      sessionId: 'web-mount',
      engine,
      storage,
      clock: { nowMs: () => 0, nowIso: () => '2027-01-01T00:00:00.000Z' },
      idGen: { nextId: (p) => `${p}-1` },
      logger,
      logAdapter: { emit: () => undefined },
    };

    expect(mountWebApp()).toBe(false);

    const directDiv = document.createElement('div');
    document.body.appendChild(directDiv);
    const directRoot = createRoot(directDiv);
    await act(async () => {
      directRoot.render(<AppRoot host={host} getRecordedLogs={() => []} />);
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(directDiv.querySelector('[data-testid="home-start-match-btn"]')).not.toBeNull();
    act(() => {
      directRoot.unmount();
    });

    const rootEl = document.createElement('div');
    rootEl.id = 'root';
    document.body.appendChild(rootEl);
    window.__MAHJONG_WEB_HOST_FACTORY__ = () => ({ host, getRecordedLogs: () => [] });
    await act(async () => {
      expect(mountWebApp()).toBe(true);
      await new Promise((r) => setTimeout(r, 15));
    });
    expect(rootEl.querySelector('[data-testid="home-start-match-btn"]')).not.toBeNull();
    window.__MAHJONG_WEB_HOST_FACTORY__ = createWebHostBindings;
    await engine.dispose();
  });

  it('boots engine.worker backlog, processes queued RPCs, emits worker logs, and detaches cleanly', async () => {
    const scope = new FakeWorker();
    const wasm = loadNodeWasmModule();
    let releaseWasm: (() => void) | null = null;
    const bootPromise = bootEngineWorker(scope, async () => {
      await new Promise<void>((r) => {
        releaseWasm = r;
      });
      return { ...wasm, default: () => Promise.resolve() };
    });

    // Queue a message before WASM finishes initializing!
    scope.emit({ id: 1, method: 'engineVersion', payload: undefined });
    (releaseWasm as (() => void) | null)?.();
    const detach = await bootPromise;

    // Send a live message after attach (loadFixture triggers logger.info -> __mahjong_log__).
    scope.emit({ id: 2, method: 'loadFixture', payload: { fixture_id: 'manual-sorting' } });
    await new Promise((r) => setTimeout(r, 20));
    expect(
      scope.posted.some(
        (m) => m !== null && typeof m === 'object' && 'id' in m && m.id === 1 && 'ok' in m && m.ok === true,
      ),
    ).toBe(true);
    expect(
      scope.posted.some(
        (m) => m !== null && typeof m === 'object' && 'id' in m && m.id === 2 && 'ok' in m && m.ok === true,
      ),
    ).toBe(true);
    expect(scope.posted.some((m) => m !== null && typeof m === 'object' && '__mahjong_log__' in m)).toBe(true);
    detach();
    expect(scope.listeners.size).toBe(0);
    const postedBefore = scope.posted.length;
    scope.emit({ id: 3, method: 'engineVersion', payload: undefined });
    await new Promise((r) => setTimeout(r, 10));
    expect(scope.posted.length).toBe(postedBefore);

    // Non-Error rejection and non-RPC queued payloads are handled cleanly during boot failure.
    const failingScope = new FakeWorker();
    let rejectNonError: ((reason: unknown) => void) | null = null;
    const failBoot = bootEngineWorker(
      failingScope,
      () =>
        new Promise((_, reject) => {
          rejectNonError = reject;
        }),
    );
    failingScope.emit('non-rpc-backlog');
    (rejectNonError as ((reason: unknown) => void) | null)?.('raw boot failure');
    await expect(failBoot).rejects.toBe('raw boot failure');
    expect(failingScope.listeners.size).toBe(0);
  });
});
