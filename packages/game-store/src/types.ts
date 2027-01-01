import type {
  Action,
  ActiveAnimationState,
  AppScreen,
  ClockPort,
  DifficultyId,
  EngineHostPort,
  FixtureId,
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
  UserPreferences,
} from '@mahjong/ui-contract';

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
  readonly seatDifficulties: Readonly<Record<1 | 2 | 3, DifficultyId>>;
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
  subscribe(listener: () => void): () => void;
  getSnapshot(): GameStoreState;
  initialize(): Promise<void>;
  openSetup(): void;
  updateSetupDraft(patch: Partial<SetupDraft>): void;
  setSeatDifficulty(seat: 1 | 2 | 3, difficulty: DifficultyId): void;
  cancelSetup(): void;
  startMatch(seedOverride?: number): Promise<void>;
  loadFixture(fixtureId: FixtureId | string, seed?: number, presetId?: string): Promise<void>;
  loadPosition(positionJsonl: string): Promise<void>;
  openReplayHistory(): Promise<void>;
  resumeSavedGame(gameId: string): Promise<void>;
  submitAction(action: Action, stepBotsAfter?: boolean): Promise<void>;
  triggerCallButton(kind: CallButtonKind): Promise<void>;
  toggleExchangeTile(handle: number): void;
  confirmExchange(): Promise<void>;
  chooseMissingSuit(suit: Suit): Promise<void>;
  rearrange(request: RearrangeRequest): Promise<void>;
  undo(steps?: number): Promise<void>;
  toggleGodView(): Promise<void>;
  closeGodView(): void;
  advanceClock(deltaMs: number): Promise<void>;
  skipAnimation(): void;
  updatePreferences(patch: Partial<UserPreferences>): void;
  openModal(modal: ActiveModal): void;
  closeModal(): void;
  setOffline(offline: boolean): void;
  setBackgroundPaused(paused: boolean): void;
  recordGestureDiagnostics(diagnostics: GestureDiagnosticsSnapshot): void;
  returnHome(): void;
}
