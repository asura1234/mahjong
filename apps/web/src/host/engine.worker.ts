import {
  attachWorkerEngineHost,
  type MessagePortLike,
  type WasmBindingsModuleLike,
} from '@mahjong/engine-bridge';
import { createStructuredLogger, type LogRecord } from '@mahjong/ui-contract';

export interface WorkerScopeLike {
  postMessage(message: unknown): void;
  addEventListener(type: 'message', listener: (event: { readonly data: unknown }) => void): void;
  removeEventListener(type: 'message', listener: (event: { readonly data: unknown }) => void): void;
}

export interface WasmWebExports extends WasmBindingsModuleLike {
  readonly default: () => Promise<unknown>;
}

export async function bootEngineWorker(
  workerScope: WorkerScopeLike,
  loadWasm: () => Promise<WasmWebExports>,
): Promise<() => void> {
  const queuedMessages: { readonly data: unknown }[] = [];
  let attachedListener: ((event: { readonly data: unknown }) => void) | null = null;

  const onIncoming = (event: { readonly data: unknown }): void => {
    if (attachedListener !== null) {
      attachedListener(event);
    } else {
      queuedMessages.push(event);
    }
  };
  workerScope.addEventListener('message', onIncoming);

  const proxyPort: MessagePortLike = {
    postMessage: (message: unknown) => {
      workerScope.postMessage(message);
    },
    addEventListener: (_type, listener) => {
      attachedListener = listener;
    },
    removeEventListener: () => {
      attachedListener = null;
    },
  };

  const logger = createStructuredLogger({
    sessionId: 'web-worker',
    platform: 'web',
    source: 'worker',
    nowIso: () => new Date().toISOString(),
    adapter: {
      emit: (record: LogRecord) => {
        workerScope.postMessage({ __mahjong_log__: record });
      },
    },
  });

  try {
    const wasmModule = await loadWasm();
    await wasmModule.default();
    const detach = attachWorkerEngineHost(wasmModule, proxyPort, logger);
    const backlog = queuedMessages.splice(0, queuedMessages.length);
    const currentListener = attachedListener as ((event: { readonly data: unknown }) => void) | null;
    for (const event of backlog) {
      currentListener?.(event);
    }
    return () => {
      workerScope.removeEventListener('message', onIncoming);
      detach();
    };
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    logger.error('engine-worker', 'Engine worker WASM boot failed', { message });
    workerScope.removeEventListener('message', onIncoming);
    const pending = queuedMessages.splice(0, queuedMessages.length);
    for (const event of pending) {
      const raw = event.data;
      if (raw !== null && typeof raw === 'object' && 'id' in raw && typeof raw.id === 'number') {
        workerScope.postMessage({
          id: raw.id,
          ok: false,
          error: { code: 'worker_boot_failed', message },
        });
      }
    }
    throw error;
  }
}

/* v8 ignore start -- Web Worker runtime bootstrap */
if (typeof process === 'undefined' || process.env['VITEST'] === undefined) {
  void bootEngineWorker(self, async () => {
    // @ts-expect-error Resolved by Vite alias @mahjong/wasm-web after scripts/build-wasm.mjs runs.
    const mod: unknown = await import('@mahjong/wasm-web');
    return mod as WasmWebExports;
  }).catch(() => undefined);
}
/* v8 ignore stop */
