import type {
  Action,
  EngineHostPort,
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
  WireError,
} from '@mahjong/ui-contract';

export type EngineBridge = EngineHostPort;

export interface WasmSessionLike {
  free(): void;
  seat_view_json(): string;
  god_view_json(): string;
  visible_since_json(resetCursor: boolean): string;
  classify_action_json(actionJson: string): string;
  submit_action_json(requestJson: string): string;
  rearrange_json(requestJson: string): string;
  expire_human_json(requestJson: string): string;
  step_bots_json(requestJson: string): string;
  undo_json(requestJson: string): string;
  export_replay_json(): string;
}

export interface WasmSessionConstructorLike {
  new (requestJson: string): WasmSessionLike;
  load_replay(requestJson: string): WasmSessionLike;
  load_position(requestJson: string): WasmSessionLike;
  load_fixture(requestJson: string): WasmSessionLike;
}

export interface WasmBindingsModuleLike {
  readonly engine_version: () => string;
  readonly list_presets_json: () => string;
  readonly preset_summary_json: (presetId: string) => string;
  readonly list_fixtures_json: () => string;
  readonly WasmSession: WasmSessionConstructorLike;
}

export class EngineBridgeError extends Error {
  public readonly code: string;
  public readonly blockReason: unknown;

  public constructor(wire: WireError, options?: ErrorOptions) {
    super(wire.message, options);
    this.name = 'EngineBridgeError';
    this.code = wire.code;
    this.blockReason = wire.block_reason;
  }
}

export function parseBridgeError(error: unknown): EngineBridgeError {
  if (error instanceof EngineBridgeError) {
    return error;
  }
  const errorOptions: ErrorOptions = { cause: error };
  let raw: string;
  if (typeof error === 'string') {
    raw = error;
  } else if (error instanceof Error) {
    raw = error.message;
  } else {
    raw = String(error);
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (
      parsed !== null &&
      typeof parsed === 'object' &&
      'code' in parsed &&
      'message' in parsed &&
      typeof parsed.code === 'string' &&
      typeof parsed.message === 'string'
    ) {
      const wire: WireError = {
        code: parsed.code,
        message: parsed.message,
        block_reason: 'block_reason' in parsed ? parsed.block_reason : undefined,
      };
      return new EngineBridgeError(wire, errorOptions);
    }
  } catch {
    return new EngineBridgeError({ code: 'engine_error', message: raw }, errorOptions);
  }
  return new EngineBridgeError({ code: 'engine_error', message: raw }, errorOptions);
}

function parseRawJson(raw: string): unknown {
  return JSON.parse(raw) as unknown;
}

export function createWasmEngineBridge(
  wasm: WasmBindingsModuleLike,
  logger: LoggerPort,
): EngineBridge {
  let activeSession: WasmSessionLike | null = null;

  const replaceSession = (next: WasmSessionLike): void => {
    if (activeSession !== null) {
      activeSession.free();
    }
    activeSession = next;
  };

  const requireSession = (): WasmSessionLike => {
    if (activeSession === null) {
      throw new EngineBridgeError({
        code: 'no_active_session',
        message: 'No active game session has been initialized',
      });
    }
    return activeSession;
  };

  const run = <T>(op: string, fn: () => T): Promise<T> => {
    try {
      const result = fn();
      return Promise.resolve(result);
    } catch (error: unknown) {
      const bridgeError = parseBridgeError(error);
      logger.warn('engine-bridge', `operation failed: ${op}`, {
        code: bridgeError.code,
        message: bridgeError.message,
      });
      return Promise.reject(bridgeError);
    }
  };

  return {
    engineVersion: () => run('engineVersion', () => wasm.engine_version()),
    listPresets: () =>
      run('listPresets', () => parseRawJson(wasm.list_presets_json()) as readonly PresetCatalogEntry[]),
    presetSummary: (presetId: string) =>
      run('presetSummary', () => parseRawJson(wasm.preset_summary_json(presetId)) as PresetCatalogEntry),
    listFixtures: () =>
      run('listFixtures', () => parseRawJson(wasm.list_fixtures_json()) as readonly FixtureSummary[]),
    newGame: (request: NewGameRequest) =>
      run('newGame', () => {
        const session = new wasm.WasmSession(JSON.stringify(request));
        replaceSession(session);
        const view = parseRawJson(session.seat_view_json()) as SeatProjectionResponse;
        logger.info('engine-bridge', 'started new game', {
          game_id: view.game_id,
          preset_id: view.preset_id,
        });
        return view;
      }),
    loadReplay: (request: LoadReplayRequest) =>
      run('loadReplay', () => {
        const session = wasm.WasmSession.load_replay(JSON.stringify(request));
        replaceSession(session);
        return parseRawJson(session.seat_view_json()) as SeatProjectionResponse;
      }),
    loadPosition: (request: LoadPositionRequest) =>
      run('loadPosition', () => {
        const session = wasm.WasmSession.load_position(JSON.stringify(request));
        replaceSession(session);
        return parseRawJson(session.seat_view_json()) as SeatProjectionResponse;
      }),
    loadFixture: (request: LoadFixtureRequest) =>
      run('loadFixture', () => {
        const session = wasm.WasmSession.load_fixture(JSON.stringify(request));
        replaceSession(session);
        const view = parseRawJson(session.seat_view_json()) as SeatProjectionResponse;
        logger.info('engine-bridge', 'loaded fixture', {
          fixture_id: request.fixture_id,
          game_id: view.game_id,
        });
        return view;
      }),
    seatView: () =>
      run('seatView', () => parseRawJson(requireSession().seat_view_json()) as SeatProjectionResponse),
    godView: () =>
      run('godView', () => parseRawJson(requireSession().god_view_json()) as GodViewResponse),
    visibleSince: (resetCursor: boolean) =>
      run(
        'visibleSince',
        () => parseRawJson(requireSession().visible_since_json(resetCursor)) as VisibleDeltaResponse,
      ),
    classifyAction: (action: Action) =>
      run(
        'classifyAction',
        () => parseRawJson(requireSession().classify_action_json(JSON.stringify(action))) as Ruling,
      ),
    submitAction: (request: SubmitActionRequest) =>
      run(
        'submitAction',
        () => parseRawJson(requireSession().submit_action_json(JSON.stringify(request))) as StepResult,
      ),
    rearrange: (request: RearrangeRequest) =>
      run(
        'rearrange',
        () => parseRawJson(requireSession().rearrange_json(JSON.stringify(request))) as StepResult,
      ),
    expireHuman: (request: ExpireHumanRequest) =>
      run(
        'expireHuman',
        () => parseRawJson(requireSession().expire_human_json(JSON.stringify(request))) as StepResult,
      ),
    stepBots: (request: StepBotsRequest) =>
      run(
        'stepBots',
        () => parseRawJson(requireSession().step_bots_json(JSON.stringify(request))) as StepResult,
      ),
    undo: (request: UndoRequest) =>
      run('undo', () => parseRawJson(requireSession().undo_json(JSON.stringify(request))) as StepResult),
    exportReplay: () =>
      run(
        'exportReplay',
        () => parseRawJson(requireSession().export_replay_json()) as ExportReplayResponse,
      ),
    dispose: () =>
      run('dispose', () => {
        if (activeSession !== null) {
          activeSession.free();
          activeSession = null;
        }
      }),
  };
}
