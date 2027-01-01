import type {
  Action,
  ExpireHumanRequest,
  ExportReplayResponse,
  FixtureSummary,
  GodViewResponse,
  LoadFixtureRequest,
  LoadPositionRequest,
  LoadReplayRequest,
  LoggerPort,
  NewGameRequest,
  PresetCatalogEntry,
  RearrangeRequest,
  Ruling,
  SeatProjectionResponse,
  StepBotsRequest,
  StepResult,
  SubmitActionRequest,
  UndoRequest,
  VisibleDeltaResponse,
} from '@mahjong/ui-contract';

import {
  createWasmEngineBridge,
  EngineBridgeError,
  parseBridgeError,
  type EngineBridge,
  type WasmBindingsModuleLike,
} from './types.js';
import type {
  MessagePortLike,
  WorkerMethodName,
  WorkerPayloadMap,
  WorkerRequest,
  WorkerResponse,
} from './worker-protocol.js';

interface PendingCall {
  readonly resolve: (value: unknown) => void;
  readonly reject: (reason: EngineBridgeError) => void;
}

function isWorkerResponse(value: unknown): value is WorkerResponse {
  return (
    value !== null &&
    typeof value === 'object' &&
    'id' in value &&
    typeof value.id === 'number' &&
    'ok' in value &&
    typeof value.ok === 'boolean'
  );
}

function isWorkerEnvelope(
  value: unknown,
): value is { readonly id: number; readonly method: string; readonly payload: unknown } {
  return (
    value !== null &&
    typeof value === 'object' &&
    'id' in value &&
    typeof value.id === 'number' &&
    'method' in value &&
    typeof value.method === 'string'
  );
}

export function createWebWorkerEngineBridge(
  port: MessagePortLike,
  _logger: LoggerPort,
): EngineBridge {
  let nextRequestId = 0;
  let disposed = false;
  const pending = new Map<number, PendingCall>();

  const rejectAllPending = (err: EngineBridgeError): void => {
    const entries = [...pending.values()];
    pending.clear();
    for (const call of entries) {
      call.reject(err);
    }
  };

  const onMessage = (event: { readonly data: unknown }): void => {
    if (!isWorkerResponse(event.data)) {
      return;
    }
    const call = pending.get(event.data.id);
    if (call === undefined) {
      return;
    }
    pending.delete(event.data.id);
    if (event.data.ok) {
      call.resolve(event.data.result);
    } else {
      call.reject(new EngineBridgeError(event.data.error));
    }
  };

  port.addEventListener('message', onMessage);

  const invoke = <M extends WorkerMethodName, R>(
    method: M,
    payload: WorkerPayloadMap[M],
  ): Promise<R> => {
    if (disposed) {
      return Promise.reject(
        new EngineBridgeError({
          code: 'bridge_disposed',
          message: 'Web worker engine bridge has been disposed',
        }),
      );
    }
    nextRequestId += 1;
    const id = nextRequestId;
    return new Promise<R>((resolve, reject) => {
      pending.set(id, {
        resolve: (value) => { resolve(value as R); },
        reject,
      });
      const request: WorkerRequest<M> = { id, method, payload };
      try {
        port.postMessage(request);
      } catch (error: unknown) {
        pending.delete(id);
        reject(parseBridgeError(error));
      }
    });
  };

  return {
    engineVersion: () => invoke<'engineVersion', string>('engineVersion', undefined),
    listPresets: () => invoke<'listPresets', readonly PresetCatalogEntry[]>('listPresets', undefined),
    presetSummary: (presetId: string) =>
      invoke<'presetSummary', PresetCatalogEntry>('presetSummary', presetId),
    listFixtures: () =>
      invoke<'listFixtures', readonly FixtureSummary[]>('listFixtures', undefined),
    newGame: (req: NewGameRequest) => invoke<'newGame', SeatProjectionResponse>('newGame', req),
    loadReplay: (req: LoadReplayRequest) =>
      invoke<'loadReplay', SeatProjectionResponse>('loadReplay', req),
    loadPosition: (req: LoadPositionRequest) =>
      invoke<'loadPosition', SeatProjectionResponse>('loadPosition', req),
    loadFixture: (req: LoadFixtureRequest) =>
      invoke<'loadFixture', SeatProjectionResponse>('loadFixture', req),
    seatView: () => invoke<'seatView', SeatProjectionResponse>('seatView', undefined),
    godView: () => invoke<'godView', GodViewResponse>('godView', undefined),
    visibleSince: (resetCursor: boolean) =>
      invoke<'visibleSince', VisibleDeltaResponse>('visibleSince', resetCursor),
    classifyAction: (action: Action) => invoke<'classifyAction', Ruling>('classifyAction', action),
    submitAction: (req: SubmitActionRequest) =>
      invoke<'submitAction', StepResult>('submitAction', req),
    rearrange: (req: RearrangeRequest) => invoke<'rearrange', StepResult>('rearrange', req),
    expireHuman: (req: ExpireHumanRequest) =>
      invoke<'expireHuman', StepResult>('expireHuman', req),
    stepBots: (req: StepBotsRequest) => invoke<'stepBots', StepResult>('stepBots', req),
    undo: (req: UndoRequest) => invoke<'undo', StepResult>('undo', req),
    exportReplay: () => invoke<'exportReplay', ExportReplayResponse>('exportReplay', undefined),
    dispose: async () => {
      if (disposed) {
        return;
      }
      const disposeCall = invoke<'dispose', undefined>('dispose', undefined);
      disposed = true;
      try {
        await disposeCall;
      } finally {
        port.removeEventListener?.('message', onMessage);
        port.terminate?.();
        rejectAllPending(
          new EngineBridgeError({
            code: 'bridge_disposed',
            message: 'Web worker engine bridge was disposed',
          }),
        );
      }
    },
  };
}

const WORKER_DISPATCH: Readonly<
  Record<WorkerMethodName, (bridge: EngineBridge, payload: unknown) => Promise<unknown>>
> = {
  engineVersion: (b) => b.engineVersion(),
  listPresets: (b) => b.listPresets(),
  presetSummary: (b, p) => b.presetSummary(p as string),
  listFixtures: (b) => b.listFixtures(),
  newGame: (b, p) => b.newGame(p as NewGameRequest),
  loadReplay: (b, p) => b.loadReplay(p as LoadReplayRequest),
  loadPosition: (b, p) => b.loadPosition(p as LoadPositionRequest),
  loadFixture: (b, p) => b.loadFixture(p as LoadFixtureRequest),
  seatView: (b) => b.seatView(),
  godView: (b) => b.godView(),
  visibleSince: (b, p) => b.visibleSince(p as boolean),
  classifyAction: (b, p) => b.classifyAction(p as Action),
  submitAction: (b, p) => b.submitAction(p as SubmitActionRequest),
  rearrange: (b, p) => b.rearrange(p as RearrangeRequest),
  expireHuman: (b, p) => b.expireHuman(p as ExpireHumanRequest),
  stepBots: (b, p) => b.stepBots(p as StepBotsRequest),
  undo: (b, p) => b.undo(p as UndoRequest),
  exportReplay: (b) => b.exportReplay(),
  dispose: (b) => b.dispose(),
};

function dispatchToBridge(bridge: EngineBridge, req: WorkerRequest): Promise<unknown> {
  return Promise.resolve().then(() => WORKER_DISPATCH[req.method](bridge, req.payload));
}

export function attachWorkerEngineHost(
  wasm: WasmBindingsModuleLike,
  port: MessagePortLike,
  logger: LoggerPort,
): () => void {
  const bridge = createWasmEngineBridge(wasm, logger);

  const onMessage = (event: { readonly data: unknown }): void => {
    if (!isWorkerEnvelope(event.data)) {
      return;
    }
    if (!Object.hasOwn(WORKER_DISPATCH, event.data.method)) {
      const response: WorkerResponse = {
        id: event.data.id,
        ok: false,
        error: {
          code: 'unknown_method',
          message: `Unknown engine RPC method: ${event.data.method}`,
        },
      };
      port.postMessage(response);
      return;
    }
    const req = event.data as WorkerRequest;
    void dispatchToBridge(bridge, req).then(
      (result) => {
        const response: WorkerResponse = { id: req.id, ok: true, result };
        port.postMessage(response);
      },
      (error: unknown) => {
        const bridgeError = parseBridgeError(error);
        const response: WorkerResponse = {
          id: req.id,
          ok: false,
          error: {
            code: bridgeError.code,
            message: bridgeError.message,
            block_reason: bridgeError.blockReason,
          },
        };
        port.postMessage(response);
      },
    );
  };

  port.addEventListener('message', onMessage);
  return () => {
    port.removeEventListener?.('message', onMessage);
    void bridge.dispose();
  };
}
