import { createNodeWasmEngineBridge, loadNodeWasmModule } from '@mahjong/engine-bridge/host';
import { createNoopLogger, type LogRecord } from '@mahjong/ui-contract';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { bootEngineWorker } from '../src/host/engine.worker.js';
import { createWebHostBindings } from '../src/host/web-host.js';

class DuplexWorkerEndpoint {
  public readonly listeners = new Set<(event: { readonly data: unknown }) => void>();
  public readonly posted: unknown[] = [];
  public peer: DuplexWorkerEndpoint | null = null;

  public addEventListener(_type: 'message', fn: (event: { readonly data: unknown }) => void): void {
    this.listeners.add(fn);
  }

  public removeEventListener(_type: 'message', fn: (event: { readonly data: unknown }) => void): void {
    this.listeners.delete(fn);
  }

  public postMessage(data: unknown): void {
    this.posted.push(data);
    if (this.peer !== null) {
      const target = this.peer;
      queueMicrotask(() => {
        target.emit(data);
      });
    }
  }

  public terminate(): void {
    this.listeners.clear();
  }

  public emit(data: unknown): void {
    for (const fn of this.listeners) {
      fn({ data });
    }
  }
}

describe('apps/web host and worker contract probes', () => {
  const origWorker = globalThis.Worker;

  afterEach(() => {
    globalThis.Worker = origWorker;
    vi.restoreAllMocks();
    window.history.replaceState({}, '', '/');
  });

  it('propagates the active web sessionId to forwarded worker log records', async () => {
    const workerSide = new DuplexWorkerEndpoint();
    class PairedMockWorker extends DuplexWorkerEndpoint {
      public constructor() {
        super();
        this.peer = workerSide;
        workerSide.peer = this;
      }
    }
    globalThis.Worker = PairedMockWorker as unknown as typeof Worker;
    vi.spyOn(console, 'info').mockImplementation(() => undefined);

    const wasm = loadNodeWasmModule();
    const detach = await bootEngineWorker(workerSide, () =>
      Promise.resolve({ ...wasm, default: () => Promise.resolve() }),
    );

    window.history.replaceState({}, '', '/?sessionId=web-session-probe');
    const bundle = createWebHostBindings();

    try {
      await bundle.host.engine.loadFixture({ fixture_id: 'manual-sorting' });
      const workerSessionIds = bundle
        .getRecordedLogs()
        .filter((record) => record.source === 'worker')
        .map((record) => record.sessionId);
      expect(workerSessionIds.length).toBeGreaterThan(0);
      expect(workerSessionIds).toEqual(workerSessionIds.map(() => 'web-session-probe'));
    } finally {
      await bundle.host.engine.dispose();
      detach();
    }
  });

  it('cleans up listener, rejects queued RPCs, and logs an error when worker WASM boot fails', async () => {
    const workerScope = new DuplexWorkerEndpoint();
    let rejectWasm: ((reason: Error) => void) | null = null;
    const bootPromise = bootEngineWorker(
      workerScope,
      () =>
        new Promise((_, reject) => {
          rejectWasm = reject;
        }),
    );

    workerScope.emit({ id: 1, method: 'listPresets', payload: undefined });
    (rejectWasm as ((reason: Error) => void) | null)?.(new Error('wasm fetch failed'));

    await expect(bootPromise).rejects.toThrow('wasm fetch failed');

    const errorRpcReply = workerScope.posted.find(
      (msg) =>
        msg !== null &&
        typeof msg === 'object' &&
        'id' in msg &&
        msg.id === 1 &&
        'ok' in msg &&
        msg.ok === false,
    );
    const errorLog = workerScope.posted.find((msg) => {
      if (msg === null || typeof msg !== 'object' || !('__mahjong_log__' in msg)) {
        return false;
      }
      return (msg as { readonly __mahjong_log__: LogRecord }).__mahjong_log__.level === 'error';
    });

    expect({
      remainingListeners: workerScope.listeners.size,
      hasErrorRpcReply: errorRpcReply !== undefined,
      hasErrorLog: errorLog !== undefined,
    }).toEqual({
      remainingListeners: 0,
      hasErrorRpcReply: true,
      hasErrorLog: true,
    });
  });

  it('falls back on empty sessionId and omits empty seed query parameters', () => {
    globalThis.Worker = DuplexWorkerEndpoint as unknown as typeof Worker;
    vi.spyOn(console, 'info').mockImplementation(() => undefined);

    window.history.replaceState({}, '', '/?sessionId=&fixture=manual-sorting&seed=');
    const bundle = createWebHostBindings();

    expect({
      hasNonEmptySessionId: bundle.host.sessionId.length > 0,
      initialSeed: bundle.host.initialSeed,
    }).toEqual({
      hasNonEmptySessionId: true,
      initialSeed: undefined,
    });
  });

  it('omits negative or fractional seed query parameters so initial loadFixture succeeds against Rust WASM', async () => {
    globalThis.Worker = DuplexWorkerEndpoint as unknown as typeof Worker;
    vi.spyOn(console, 'info').mockImplementation(() => undefined);

    window.history.replaceState({}, '', '/?fixture=manual-sorting&seed=-1');
    const negativeSeedBundle = createWebHostBindings();
    window.history.replaceState({}, '', '/?fixture=manual-sorting&seed=1.5');
    const fractionalSeedBundle = createWebHostBindings();

    const engine = createNodeWasmEngineBridge(createNoopLogger());
    try {
      const view = await engine.loadFixture({
        fixture_id: negativeSeedBundle.host.initialFixtureId ?? 'manual-sorting',
        ...(negativeSeedBundle.host.initialSeed !== undefined
          ? { seed: negativeSeedBundle.host.initialSeed }
          : {}),
      });
      expect(view.game_id.length).toBeGreaterThan(0);
      expect(fractionalSeedBundle.host.initialSeed).toBeUndefined();
    } finally {
      await engine.dispose();
    }
  });
});
