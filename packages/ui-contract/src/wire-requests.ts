import type {
  Action,
  DecisionKey,
  DiceRoll,
  DrawnSlotInfo,
  ExactRatio,
  HandLayout,
  LayoutEdit,
  Meld,
  OfferedTile,
  PublicSeat,
  RawPhase,
  RevealedTile,
  SeatRestrictions,
  SessionPhase,
  SortPlan,
  TileKind,
  TileRef,
  VisibleDiscard,
  VisibleEvent,
  ViolationPlan,
} from './wire.js';

export type BotProfile = 'beginner_tree_search' | 'draw_discard';

export interface ReplayPoint {
  readonly hand: number;
  readonly branch: number;
  readonly sequence: number;
}

export interface BranchMeta {
  readonly branch: number;
  readonly parent: number | null;
  readonly fork_point: ReplayPoint | null;
}

export interface UndoPointSummary {
  readonly point: ReplayPoint;
  readonly phase: SessionPhase;
  readonly step_index: number;
}

export interface Transfer {
  readonly from: { readonly Seat: number } | 'DepositPool';
  readonly to: { readonly Seat: number } | 'DepositPool';
  readonly reason: string | Readonly<Record<string, unknown>>;
  readonly native: ExactRatio;
  readonly beans: ExactRatio;
}

export interface Settlement {
  readonly reason: string;
  readonly transfers: readonly Transfer[];
  readonly final_hand_scores: ReadonlyArray<readonly [number, number]>;
}

export interface PunishableAttempt {
  readonly action: Action;
  readonly plan: ViolationPlan;
}

export interface HumanDecisionSummary {
  readonly key: DecisionKey;
  readonly obligation: number;
  readonly offered: OfferedTile | null;
  readonly legal_actions: readonly Action[];
  readonly attempts: readonly Action[];
  readonly punishable_attempts: readonly PunishableAttempt[];
}

export interface SeatView {
  readonly seat: number;
  readonly phase: RawPhase;
  readonly dealer: number;
  readonly turn: number | null;
  readonly hand: readonly TileRef[];
  readonly drawn: number | null;
  readonly own: SeatRestrictions;
  readonly layout: HandLayout;
  readonly others: ReadonlyArray<readonly [number, unknown]>;
  readonly table: readonly PublicSeat[];
  readonly remaining: number;
  readonly public_indicator_faces: readonly TileKind[];
  readonly history: readonly VisibleEvent[];
}

export interface GameResult {
  readonly final_scores: ReadonlyArray<readonly [number, number]>;
  readonly net_beans: ReadonlyArray<readonly [number, ExactRatio]>;
  readonly hands_played: number;
  readonly abandoned: boolean;
}

export type GameStatus =
  | { readonly Waiting: readonly DecisionKey[] }
  | { readonly Finished: GameResult };

export type Controller = 'Human' | { readonly Bot: string };

export interface SeatProjectionResponse {
  readonly game_id: string;
  readonly preset_id: string;
  readonly preset_name: string;
  readonly branch: number;
  readonly branches: readonly BranchMeta[];
  readonly hand: number;
  readonly seat_count: number;
  readonly human_seat: number;
  readonly layout_revision: number;
  readonly phase: SessionPhase;
  readonly raw_phase: RawPhase;
  readonly exchange_direction: string | null;
  readonly dice_rolls: readonly DiceRoll[];
  readonly practice_god_view_used: boolean;
  readonly undo_points: readonly UndoPointSummary[];
  readonly seat_view: SeatView;
  readonly drawn_slot: DrawnSlotInfo | null;
  readonly human_decision: HumanDecisionSummary | null;
  readonly pending_bot_seats: readonly number[];
  readonly status: GameStatus;
  readonly result: GameResult | null;
  readonly seat_controllers: ReadonlyArray<readonly [number, Controller]>;
}

export interface GodSeatState {
  readonly seat: number;
  readonly active: boolean;
  readonly score: number;
  readonly hand: readonly TileRef[];
  readonly drawn: number | null;
  readonly layout: HandLayout;
  readonly melds: readonly Meld[];
  readonly discards: readonly VisibleDiscard[];
  readonly revealed: readonly RevealedTile[];
  readonly restrictions: SeatRestrictions;
}

export interface GodViewResponse {
  readonly game_id: string;
  readonly branch: number;
  readonly phase: SessionPhase;
  readonly practice_god_view_used: boolean;
  readonly remaining: number;
  readonly dice_rolls: readonly DiceRoll[];
  readonly wall_remaining: readonly TileKind[];
  readonly seats: readonly GodSeatState[];
  readonly pending_offer: OfferedTile | null;
}

export interface VisibleDeltaResponse {
  readonly branch: number;
  readonly hand: number;
  readonly seat: number;
  readonly cursor_offset: number;
  readonly events: readonly VisibleEvent[];
}

export interface BotStepRecord {
  readonly seat: number;
  readonly phase: SessionPhase;
  readonly action_kind: string;
}

export interface StepResult {
  readonly bot_steps: readonly BotStepRecord[];
  readonly visible_delta: VisibleDeltaResponse;
  readonly view: SeatProjectionResponse;
}

export interface ExportReplayResponse {
  readonly meta: Readonly<Record<string, unknown>>;
  readonly events_jsonl: string;
  readonly archive_jsonl: string;
  readonly catalog_json: string;
  readonly seat_export_jsonl: string;
  readonly saved_position_jsonl: string | null;
  readonly practice_god_view_used: boolean;
}

export type PresetFamily =
  | 'sichuan'
  | 'mcr-hk-tw'
  | 'riichi'
  | 'guangdong-dazhong'
  | 'hubei-hunan'
  | 'regional-china'
  | 'asian-variants';

export interface PresetCatalogEntry {
  readonly id: string;
  readonly version: string;
  readonly name: string;
  readonly family: PresetFamily;
  readonly seat_count: number;
  readonly is_default: boolean;
  readonly edition_status: 'Provisional' | 'Finalized';
  readonly edition_note: string;
  readonly rules_summary: {
    readonly seat_count: number;
    readonly starting_hand_size: number;
    readonly total_tiles: number;
    readonly capabilities: {
      readonly exchange_direction: string | null;
      readonly missing_suit: boolean;
      readonly wildcards: boolean;
      readonly flowers: boolean;
      readonly supported_calls: readonly string[];
    };
    readonly continuation: unknown;
    readonly min_score_points: number;
    readonly max_fan: number | null;
    readonly base_points: number;
  };
}

export type FixtureId =
  | 'manual-sorting'
  | 'two-row-hand'
  | 'sichuan-opening-setup'
  | 'response-window-legal-peng'
  | 'response-window-no-legal-call'
  | 'own-turn-violations'
  | 'sichuan-multi-win-settlement'
  | 'undo-and-branching'
  | 'saved-games-resume'
  | 'multi-ruleset-smoke'
  | 'god-view-isolation';

export interface FixtureSummary {
  readonly id: FixtureId;
  readonly default_preset_id: string;
  readonly description: string;
}

export interface NewGameRequest {
  readonly preset_id: string;
  readonly seed: number;
  readonly seat_count?: number;
  readonly human_seat?: number;
  readonly dealer?: number;
  readonly human_sort_plan?: SortPlan;
  readonly bot_profile?: BotProfile;
  readonly game_id?: string;
  readonly starting_score?: number;
}

export interface LoadReplayRequest {
  readonly meta?: Readonly<Record<string, unknown>>;
  readonly events_jsonl?: string;
  readonly archive_jsonl?: string;
  readonly catalog_json?: string;
  readonly at?: ReplayPoint;
  readonly human_seat?: number;
  readonly bot_profile?: BotProfile;
  readonly practice_god_view_used?: boolean;
}

export interface LoadPositionRequest {
  readonly position_jsonl: string;
  readonly new_game_id?: string;
  readonly human_seat?: number;
  readonly bot_profile?: BotProfile;
  readonly practice_god_view_used?: boolean;
}

export interface LoadFixtureRequest {
  readonly fixture_id: FixtureId | string;
  readonly seed?: number;
  readonly preset_id?: string;
}

export type RearrangeOperation =
  | { readonly kind: 'edit'; readonly edit: LayoutEdit }
  | { readonly kind: 'sequence'; readonly edits: readonly LayoutEdit[] }
  | { readonly kind: 'move_to_upper_row'; readonly tile: number; readonly gap?: number };

export interface RearrangeRequest {
  readonly operation: RearrangeOperation;
  readonly expected_revision?: number;
}

export interface SubmitActionRequest {
  readonly action: Action;
  readonly key?: DecisionKey;
  readonly step_bots_after?: boolean;
  readonly max_bot_steps?: number;
}

export interface ExpireHumanRequest {
  readonly key?: DecisionKey;
  readonly obligation?: number;
  readonly step_bots_after?: boolean;
  readonly max_bot_steps?: number;
}

export interface StepBotsRequest {
  readonly max_steps?: number;
  readonly auto_draw_human?: boolean;
}

export interface UndoRequest {
  readonly steps?: number;
  readonly point?: ReplayPoint;
}

export interface WireError {
  readonly code: string;
  readonly message: string;
  readonly block_reason?: unknown;
}
