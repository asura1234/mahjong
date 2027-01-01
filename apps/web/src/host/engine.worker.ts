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
}

/* v8 ignore start -- Web Worker runtime bootstrap */
if (typeof process === 'undefined' || process.env['VITEST'] === undefined) {
  void bootEngineWorker(self, async () => {
    // @ts-expect-error Resolved by Vite alias @mahjong/wasm-web after scripts/build-wasm.mjs runs.
    const mod: unknown = await import('@mahjong/wasm-web');
    return mod as WasmWebExports;
  });
}
/* v8 ignore stop */
