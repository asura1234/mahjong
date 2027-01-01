import type {
  Action,
  ActiveAnimationState,
  AppScreen,
  ClockPort,
  DifficultyId,
  EngineHostPort,
  GestureDiagnosticsSnapshot,
  GodViewResponse,
  IdGeneratorPort,
  LoggerPort,
  PresetCatalogEntry,
  RearrangeRequest,
  SavedGameSummary,
  SeatProjectionResponse,
  StorageHostPort,
  Suit,
  TableNotice,
  UserPreferences,
} from '@mahjong/ui-contract';

import type { OpponentSeat } from './constants.js';

export const DEFAULT_DISCARD_TIMER_SECONDS = 60;
export const DEFAULT_RESPONSE_TIMER_SECONDS = 3;
export const MIN_RESPONSE_TIMER_SECONDS = 3;
export const MAX_RESPONSE_TIMER_SECONDS = 60;

export const DEFAULT_PREFERENCES: UserPreferences = {
  locale: 'zh-Hans',
  feltColor: '#14634b',
  tileBackColor: '#1d806d',
  tileFaceStyle: 'traditional',
  discardTimerSeconds: DEFAULT_DISCARD_TIMER_SECONDS,
  responseTimerSeconds: DEFAULT_RESPONSE_TIMER_SECONDS,
  promptsEnabled: false,
  sortPlan: 'Manual',
  diceAnimation: true,
  drawAnimation: false,
  winAnimation: true,
};

export interface SetupDraft {
  readonly presetId: string;
  readonly searchQuery: string;
  readonly expandedPresetId: string | null;
  /** Per-opponent difficulty keyed by seat (1=下家, 2=对家, 3=上家). Seat 2 persists across 4->3->4. */
  readonly seatDifficulties: Readonly<Record<OpponentSeat, DifficultyId>>;
}

export interface ActiveTimers {
  readonly keyId: string | null;
  readonly discardRemainingMs: number | null;
  readonly responseRemainingMs: number | null;
  readonly discardExpiredFired: boolean;
}

export type ActiveModal =
  | null
  | { readonly kind: 'settings'; readonly scope: 'game' | 'table' }
  | { readonly kind: 'rules' }
  | { readonly kind: 'replay' }
  | { readonly kind: 'settlement' }
  | { readonly kind: 'chooseChi'; readonly options: readonly Action[] }
  | { readonly kind: 'chooseKong'; readonly options: readonly Action[] };

export interface GameStoreState {
  readonly screen: AppScreen;
  readonly loading: boolean;
  readonly offline: boolean;
  readonly backgroundPaused: boolean;
  readonly presets: readonly PresetCatalogEntry[];
  readonly savedGames: readonly SavedGameSummary[];
  readonly setupDraft: SetupDraft;
  readonly projection: SeatProjectionResponse | null;
  readonly godView: GodViewResponse | null;
  readonly modal: ActiveModal;
  readonly preferences: UserPreferences;
  readonly timers: ActiveTimers;
  readonly exchangeSelected: readonly number[];
  readonly animation: ActiveAnimationState | null;
  readonly notice: TableNotice | null;
  readonly toastMessage: string | null;
  readonly lastError: string | null;
  readonly gestureDiagnostics: GestureDiagnosticsSnapshot;
}

export interface CreateGameStoreOptions {
  readonly engine: EngineHostPort;
  readonly storage: StorageHostPort;
  readonly clock: ClockPort;
  readonly idGen: IdGeneratorPort;
  readonly logger: LoggerPort;
  readonly initialPreferences?: Partial<UserPreferences>;
}

export type CallButtonKind = 'chi' | 'pong' | 'kong' | 'win' | 'pass';

export interface GameStore {
  readonly subscribe: (listener: () => void) => () => void;
  readonly getSnapshot: () => GameStoreState;
  readonly initialize: () => Promise<void>;
  readonly openSetup: () => void;
  readonly updateSetupDraft: (patch: Partial<SetupDraft>) => void;
  readonly setSeatDifficulty: (seat: OpponentSeat, difficulty: DifficultyId) => void;
  readonly cancelSetup: () => void;
  readonly startMatch: (seedOverride?: number) => Promise<void>;
  readonly loadFixture: (fixtureId: string, seed?: number, presetId?: string) => Promise<void>;
  readonly loadPosition: (positionJsonl: string) => Promise<void>;
  readonly openReplayHistory: () => Promise<void>;
  readonly resumeSavedGame: (gameId: string) => Promise<void>;
  readonly submitAction: (action: Action, stepBotsAfter?: boolean, fromGesture?: boolean) => Promise<void>;
  readonly triggerCallButton: (kind: CallButtonKind) => Promise<void>;
  readonly toggleExchangeTile: (handle: number) => void;
  readonly confirmExchange: () => Promise<void>;
  readonly chooseMissingSuit: (suit: Suit) => Promise<void>;
  readonly rearrange: (request: RearrangeRequest) => Promise<void>;
  readonly undo: (steps?: number) => Promise<void>;
  readonly toggleGodView: () => Promise<void>;
  readonly closeGodView: () => void;
  readonly advanceClock: (deltaMs: number) => Promise<void>;
  readonly skipAnimation: () => void;
  readonly updatePreferences: (patch: Partial<UserPreferences>) => void;
  readonly openModal: (modal: ActiveModal) => void;
  readonly closeModal: () => void;
  readonly setOffline: (offline: boolean) => void;
  readonly setBackgroundPaused: (paused: boolean) => void;
  readonly recordGestureDiagnostics: (diagnostics: GestureDiagnosticsSnapshot) => void;
  readonly returnHome: () => void;
}
