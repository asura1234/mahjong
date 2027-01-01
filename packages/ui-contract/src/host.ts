import type { HitLayoutSnapshot, TileFaceStyle } from './geometry.js';
import type { LogAdapter, LogPlatform, LogRecord, LoggerPort } from './logging.js';
import type {
  ExpireHumanRequest,
  ExportReplayResponse,
  FixtureId,
  FixtureSummary,
  GodViewResponse,
  LoadFixtureRequest,
  LoadPositionRequest,
  LoadReplayRequest,
  NewGameRequest,
  PresetCatalogEntry,
  RearrangeRequest,
  SeatProjectionResponse,
  StepBotsRequest,
  StepResult,
  SubmitActionRequest,
  UndoRequest,
  VisibleDeltaResponse,
} from './wire-requests.js';
import type { Action, Ruling, SessionPhase, SortPlan } from './wire.js';

export type LocaleCode = 'zh-Hans' | 'zh-Hant' | 'en' | 'ja' | 'ko';

export type DifficultyId = 'beginner' | 'zhuji' | 'xinzhuan' | 'shangceng' | 'guishen';

export type AppScreen = 'home' | 'setup' | 'table';

export interface ClockPort {
  readonly nowMs: () => number;
  readonly nowIso: () => string;
}

export interface IdGeneratorPort {
  readonly nextId: (prefix: string) => string;
}

export interface UserPreferences {
  readonly locale: LocaleCode;
  readonly feltColor: string;
  readonly tileBackColor: string;
  readonly tileFaceStyle: TileFaceStyle;
  readonly discardTimerSeconds: number;
  readonly responseTimerSeconds: number;
  readonly promptsEnabled: boolean;
  readonly sortPlan: SortPlan;
  readonly diceAnimation: boolean;
  readonly drawAnimation: boolean;
  readonly winAnimation: boolean;
}

export interface EngineHostPort {
  engineVersion(): Promise<string>;
  listPresets(): Promise<readonly PresetCatalogEntry[]>;
  presetSummary(presetId: string): Promise<PresetCatalogEntry>;
  listFixtures(): Promise<readonly FixtureSummary[]>;
  newGame(request: NewGameRequest): Promise<SeatProjectionResponse>;
  loadReplay(request: LoadReplayRequest): Promise<SeatProjectionResponse>;
  loadPosition(request: LoadPositionRequest): Promise<SeatProjectionResponse>;
  loadFixture(request: LoadFixtureRequest): Promise<SeatProjectionResponse>;
  seatView(): Promise<SeatProjectionResponse>;
  godView(): Promise<GodViewResponse>;
  visibleSince(resetCursor: boolean): Promise<VisibleDeltaResponse>;
  classifyAction(action: Action): Promise<Ruling>;
  submitAction(request: SubmitActionRequest): Promise<StepResult>;
  rearrange(request: RearrangeRequest): Promise<StepResult>;
  expireHuman(request: ExpireHumanRequest): Promise<StepResult>;
  stepBots(request: StepBotsRequest): Promise<StepResult>;
  undo(request: UndoRequest): Promise<StepResult>;
  exportReplay(): Promise<ExportReplayResponse>;
  dispose(): Promise<void>;
}

export interface SavedGameSummary {
  readonly game_id: string;
  readonly preset_id: string;
  readonly preset_name: string;
  readonly status: 'in_progress' | 'finished';
  readonly updated_at: string;
  readonly branch_count: number;
  readonly active_branch: number;
  readonly practice_god_view_used: boolean;
}

export interface StoredGamePayload {
  readonly summary: SavedGameSummary;
  readonly meta: Readonly<Record<string, unknown>>;
  readonly events_jsonl: string;
}

export interface StorageHostPort {
  listGames(): Promise<readonly SavedGameSummary[]>;
  loadGame(gameId: string): Promise<StoredGamePayload | null>;
  saveGame(payload: StoredGamePayload): Promise<void>;
  deleteGame(gameId: string): Promise<void>;
  rebuildIndex(): Promise<readonly SavedGameSummary[]>;
}

export interface MahjongHostBindings {
  readonly platform: LogPlatform;
  readonly sessionId: string;
  readonly engine: EngineHostPort;
  readonly storage: StorageHostPort;
  readonly clock: ClockPort;
  readonly idGen: IdGeneratorPort;
  readonly logger: LoggerPort;
  readonly logAdapter: LogAdapter;
  readonly initialFixtureId?: FixtureId;
  readonly initialSeed?: number;
}

export type TableNotice =
  | { readonly kind: 'violation'; readonly code: string; readonly recovery?: string }
  | { readonly kind: 'error'; readonly code: string; readonly ruleId?: string };

export interface GestureDiagnosticsSnapshot {
  readonly committed_commands_count: number;
  readonly rejected_commands_count?: number;
  readonly cancelled_gestures_count: number;
  readonly active_pointer_owners: readonly number[];
}

export interface QaInspectOptions {
  readonly includeText?: boolean;
}

export interface QaInspectSnapshot {
  readonly screen: AppScreen;
  readonly phase: SessionPhase | null;
  readonly game_id: string | null;
  readonly preset_id: string | null;
  readonly branch: number | null;
  readonly offline: boolean;
  readonly modal_kind: string | null;
  readonly locale: LocaleCode;
  readonly last_notice: string | null;
  readonly presets_count: number;
  readonly saved_games_count: number;
  readonly practice_god_view_used: boolean;
  readonly god_view_open: boolean;
  readonly canvas_frame_seq: number;
  readonly layout: HitLayoutSnapshot | null;
  readonly timers: {
    readonly discard_remaining_ms: number | null;
    readonly response_remaining_ms: number | null;
    readonly paused: boolean;
  };
  readonly gesture_diagnostics: GestureDiagnosticsSnapshot;
  readonly seat_view: SeatProjectionResponse | null;
  readonly god_view: GodViewResponse | null;
  readonly visible_text?: readonly string[];
}

export interface ElectronLaunchInfo {
  readonly sessionId: string;
  readonly fixtureId: string | null;
  readonly seed: number | null;
}

export interface ElectronPreloadApi {
  readonly invokeEngine: (method: string, payload?: unknown) => Promise<unknown>;
  readonly invokeStorage: (method: string, payload?: unknown) => Promise<unknown>;
  readonly getLaunchInfo: () => Promise<ElectronLaunchInfo>;
  readonly emitLog: (record: LogRecord) => void;
}

export interface QaBridge {
  inspect(options?: QaInspectOptions): QaInspectSnapshot;
  loadFixture(fixtureId: string, seed?: number, presetId?: string): Promise<QaInspectSnapshot>;
  loadPosition(positionJsonl: string): Promise<QaInspectSnapshot>;
  advanceClock(deltaMs: number): Promise<QaInspectSnapshot>;
  setOffline(offline: boolean): void;
  getLogs(): readonly LogRecord[];
}
