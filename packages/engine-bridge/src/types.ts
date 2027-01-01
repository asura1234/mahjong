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

  public constructor(wire: WireError) {
    super(wire.message);
    this.name = 'EngineBridgeError';
    this.code = wire.code;
    this.blockReason = wire.block_reason;
  }
}

export function parseBridgeError(error: unknown): EngineBridgeError {
  if (error instanceof EngineBridgeError) {
    return error;
  }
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
      return new EngineBridgeError(wire);
    }
  } catch {
    return new EngineBridgeError({ code: 'engine_error', message: raw });
  }
  return new EngineBridgeError({ code: 'engine_error', message: raw });
}

function parseJson<T>(raw: string): T {
  return JSON.parse(raw) as T;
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
      run('listPresets', () => parseJson<readonly PresetCatalogEntry[]>(wasm.list_presets_json())),
    presetSummary: (presetId: string) =>
      run('presetSummary', () =>
        parseJson<PresetCatalogEntry>(wasm.preset_summary_json(presetId)),
      ),
    listFixtures: () =>
      run('listFixtures', () => parseJson<readonly FixtureSummary[]>(wasm.list_fixtures_json())),
    newGame: (request: NewGameRequest) =>
      run('newGame', () => {
        const session = new wasm.WasmSession(JSON.stringify(request));
        replaceSession(session);
        const view = parseJson<SeatProjectionResponse>(session.seat_view_json());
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
        return parseJson<SeatProjectionResponse>(session.seat_view_json());
      }),
    loadPosition: (request: LoadPositionRequest) =>
      run('loadPosition', () => {
        const session = wasm.WasmSession.load_position(JSON.stringify(request));
        replaceSession(session);
        return parseJson<SeatProjectionResponse>(session.seat_view_json());
      }),
    loadFixture: (request: LoadFixtureRequest) =>
      run('loadFixture', () => {
        const session = wasm.WasmSession.load_fixture(JSON.stringify(request));
        replaceSession(session);
        const view = parseJson<SeatProjectionResponse>(session.seat_view_json());
        logger.info('engine-bridge', 'loaded fixture', {
          fixture_id: request.fixture_id,
          game_id: view.game_id,
        });
        return view;
      }),
    seatView: () =>
      run('seatView', () => parseJson<SeatProjectionResponse>(requireSession().seat_view_json())),
    godView: () =>
      run('godView', () => parseJson<GodViewResponse>(requireSession().god_view_json())),
    visibleSince: (resetCursor: boolean) =>
      run('visibleSince', () =>
        parseJson<VisibleDeltaResponse>(requireSession().visible_since_json(resetCursor)),
      ),
    classifyAction: (action: Action) =>
      run('classifyAction', () =>
        parseJson<Ruling>(requireSession().classify_action_json(JSON.stringify(action))),
      ),
    submitAction: (request: SubmitActionRequest) =>
      run('submitAction', () =>
        parseJson<StepResult>(requireSession().submit_action_json(JSON.stringify(request))),
      ),
    rearrange: (request: RearrangeRequest) =>
      run('rearrange', () =>
        parseJson<StepResult>(requireSession().rearrange_json(JSON.stringify(request))),
      ),
    expireHuman: (request: ExpireHumanRequest) =>
      run('expireHuman', () =>
        parseJson<StepResult>(requireSession().expire_human_json(JSON.stringify(request))),
      ),
    stepBots: (request: StepBotsRequest) =>
      run('stepBots', () =>
        parseJson<StepResult>(requireSession().step_bots_json(JSON.stringify(request))),
      ),
    undo: (request: UndoRequest) =>
      run('undo', () => parseJson<StepResult>(requireSession().undo_json(JSON.stringify(request)))),
    exportReplay: () =>
      run('exportReplay', () =>
        parseJson<ExportReplayResponse>(requireSession().export_replay_json()),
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
