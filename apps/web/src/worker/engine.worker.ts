import {
  attachWorkerEngineHost,
  type MessagePortLike,
  type WasmBindingsModuleLike,
} from '@mahjong/engine-bridge';
import { createStructuredLogger, type LogRecord } from '@mahjong/ui-contract';

interface WorkerScopeLike {
  postMessage(message: unknown): void;
  addEventListener(type: 'message', listener: (event: { readonly data: unknown }) => void): void;
  removeEventListener(type: 'message', listener: (event: { readonly data: unknown }) => void): void;
}

interface WasmWebExports extends WasmBindingsModuleLike {
  readonly default: () => Promise<unknown>;
}

const workerScope = self as unknown as WorkerScopeLike;
const queuedMessages: Array<{ readonly data: unknown }> = [];
let attachedListener: ((event: { readonly data: unknown }) => void) | null = null;

workerScope.addEventListener('message', (event: { readonly data: unknown }) => {
  if (attachedListener !== null) {
    attachedListener(event);
  } else {
    queuedMessages.push(event);
  }
});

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

async function boot(): Promise<void> {
  // @ts-expect-error Resolved by Vite alias @mahjong/wasm-web after scripts/build-wasm.mjs runs.
  const wasmModule = (await import('@mahjong/wasm-web')) as unknown as WasmWebExports;
  await wasmModule.default();
  attachWorkerEngineHost(wasmModule, proxyPort, logger);
  const backlog = queuedMessages.splice(0, queuedMessages.length);
  for (const event of backlog) {
    attachedListener?.(event);
  }
}

void boot();
