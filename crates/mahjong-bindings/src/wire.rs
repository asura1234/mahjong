//! Wire request and response DTOs for the JSON/WASM session interface.

use mahjong_runner::Controller;
use mahjong_types::{
    Action, BranchId, BranchMeta, DecisionKey, DiceRoll, ExchangeDirection, GameId, GameMeta,
    GameResult, GameStatus, HandId, HandLayout, LayoutEdit, Meld, NativeScore, ObligationId,
    OfferedTile, Phase, ReplayPoint, RevealedTile, RuleChange, RulesetId, SeatId, SeatMap,
    SeatRestrictions, SeatTileId, SeatView, Settlement, SortPlan, TileRef, ViolationPlan,
    VisibleDiscard, VisibleEvent,
};
use serde::{Deserialize, Serialize};

/// Bot difficulty / algorithmic controller choice for AI opponents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotProfile {
    /// Hand-only shallow tree search (`TreeSearchBot`, 初学者).
    #[default]
    BeginnerTreeSearch,
    /// Stage-1 draw-discard baseline (`DrawDiscardBot`, 摸啥打啥).
    DrawDiscard,
}

/// Request to start a new game session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewGameRequest {
    #[serde(default = "default_preset_id")]
    pub preset_id: String,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub seat_count: Option<u8>,
    #[serde(default)]
    pub human_seat: Option<SeatId>,
    #[serde(default)]
    pub dealer: Option<SeatId>,
    #[serde(default)]
    pub human_sort_plan: Option<SortPlan>,
    #[serde(default)]
    pub bot_profile: BotProfile,
    #[serde(default)]
    pub game_id: Option<String>,
    #[serde(default)]
    pub rule_changes: Vec<RuleChange>,
    #[serde(default)]
    pub starting_score: Option<NativeScore>,
}

fn default_preset_id() -> String {
    crate::catalog::DEFAULT_PRESET_ID.to_owned()
}

/// Request to load a saved game via `ReplayJsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadReplayRequest {
    /// Local format (`game.json` + `events.jsonl`) read through `ReplayJsonl::read_local`.
    #[serde(default)]
    pub meta: Option<GameMeta>,
    #[serde(default)]
    pub events_jsonl: Option<String>,
    /// Archive format (single-line JSONL + catalog JSON) read through `ReplayJsonl::read_game`.
    #[serde(default)]
    pub archive_jsonl: Option<String>,
    #[serde(default)]
    pub catalog_json: Option<String>,
    /// Optional target replay boundary (defaults to `meta.resume_point`).
    #[serde(default)]
    pub at: Option<ReplayPoint>,
    #[serde(default)]
    pub human_seat: Option<SeatId>,
    #[serde(default)]
    pub bot_profile: BotProfile,
    #[serde(default)]
    pub practice_god_view_used: bool,
}

/// Request to resume a game from a serialized `SavedPosition` JSONL line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadPositionRequest {
    pub position_jsonl: String,
    #[serde(default)]
    pub new_game_id: Option<String>,
    #[serde(default)]
    pub human_seat: Option<SeatId>,
    #[serde(default)]
    pub bot_profile: BotProfile,
    #[serde(default)]
    pub practice_god_view_used: bool,
}

/// Request to load one of the 11 deterministic QA fixtures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadFixtureRequest {
    pub fixture_id: String,
    #[serde(default)]
    pub seed: Option<u64>,
    #[serde(default)]
    pub preset_id: Option<String>,
}

/// Metadata describing one built-in deterministic QA fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureSummary {
    pub id: String,
    pub default_preset_id: String,
    pub description: String,
}

/// Fine-grained phase exposed to the UI, distinguishing `换三张` and `定缺` inside `Phase::Setup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    OpeningBonus,
    Exchange,
    MissingSuit,
    Draw,
    Discard,
    Response,
    RobKong,
    Settlement,
    Finished,
}

/// Location of the separate `drawn` tile inside `HandLayout.rows`.
///
/// In `mahjong-core::arrangement`, a 1-row hand stores tiles in `rows[0]` (rendered as the
/// lower/main row), and a 2-row hand stores the upper row in `rows[0]` and the lower row in
/// `rows[1]`. New draws are always appended to `rows.last_mut()`, so `drawn` sits in the lower row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DrawnSlotInfo {
    pub handle: SeatTileId,
    pub row: u8,
    pub slot: u8,
    pub row_count: u8,
    pub is_lower_row: bool,
}

/// A punishable attempt paired with its adjudicated [`ViolationPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunishableAttempt {
    pub action: Action,
    pub plan: ViolationPlan,
}

/// Pending decision surfaced strictly for the authorized human seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanDecisionSummary {
    pub key: DecisionKey,
    pub obligation: ObligationId,
    pub offered: Option<OfferedTile>,
    pub legal_actions: Vec<Action>,
    pub attempts: Vec<Action>,
    pub punishable_attempts: Vec<PunishableAttempt>,
}

/// One rewindable human decision boundary on the active branch lineage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoPointSummary {
    pub point: ReplayPoint,
    pub phase: SessionPhase,
    pub step_index: u32,
}

/// Strict `SeatAccess`-enforced table projection for the human seat.
///
/// Never contains wall order, shuffle seeds, `PhysicalTileId`, or opponents' concealed hands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatProjectionResponse {
    pub game_id: GameId,
    pub preset_id: RulesetId,
    pub preset_name: String,
    pub branch: BranchId,
    pub branches: Vec<BranchMeta>,
    pub hand: HandId,
    pub seat_count: u8,
    pub human_seat: SeatId,
    pub layout_revision: u64,
    pub phase: SessionPhase,
    pub raw_phase: Phase,
    pub exchange_direction: Option<ExchangeDirection>,
    pub dice_rolls: Vec<DiceRoll>,
    pub practice_god_view_used: bool,
    pub undo_points: Vec<UndoPointSummary>,
    pub seat_view: SeatView,
    pub drawn_slot: Option<DrawnSlotInfo>,
    pub human_decision: Option<HumanDecisionSummary>,
    pub pending_bot_seats: Vec<SeatId>,
    pub status: GameStatus,
    pub result: Option<GameResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement: Option<Settlement>,
    pub seat_controllers: SeatMap<Controller>,
}

/// Full per-seat state exposed ONLY through the explicit developer `god_view` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GodSeatState {
    pub seat: SeatId,
    pub active: bool,
    pub score: NativeScore,
    pub hand: Vec<TileRef>,
    pub drawn: Option<SeatTileId>,
    pub layout: HandLayout,
    pub melds: Vec<Meld>,
    pub discards: Vec<VisibleDiscard>,
    pub revealed: Vec<RevealedTile>,
    pub restrictions: SeatRestrictions,
}

/// Explicit developer-only view exposing all starting seats' hands while keeping the wall hidden.
///
/// Requesting this on a live game marks `practice_god_view_used = true` permanently across saves
/// and `悔棋` forks while leaving RNG, legal actions, and bot choices untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GodViewResponse {
    pub game_id: GameId,
    pub branch: BranchId,
    pub phase: SessionPhase,
    pub practice_god_view_used: bool,
    pub remaining_wall_count: u16,
    pub dice_rolls: Vec<DiceRoll>,
    pub seats: Vec<GodSeatState>,
    pub pending_offer: Option<OfferedTile>,
}

/// Incremental visible event stream batch produced by `Game::visible_since`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleDeltaResponse {
    pub branch: BranchId,
    pub hand: HandId,
    pub seat: SeatId,
    pub cursor_offset: usize,
    pub events: Vec<VisibleEvent>,
}

/// Request to submit a human gameplay action (discard, call, win, pass, exchange, missing suit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitActionRequest {
    pub action: Action,
    #[serde(default)]
    pub key: Option<DecisionKey>,
    #[serde(default)]
    pub step_bots_after: bool,
    #[serde(default)]
    pub max_bot_steps: Option<u32>,
}

/// Arrangement operation supporting direct [`LayoutEdit`] or atomic multi-step upper-row promotion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RearrangeOperation {
    /// Apply one exact engine [`LayoutEdit`].
    Edit { edit: LayoutEdit },
    /// Apply a sequence of valid [`LayoutEdit`]s in order.
    Sequence { edits: Vec<LayoutEdit> },
    /// Promote `tile` from a 1-row hand into a new upper row (`rows[0]`), keeping the remaining
    /// tiles (and `drawn` slot) in the lower row (`rows[1]`). If already 2 rows, moves `tile`
    /// into `rows[0]` at `gap`.
    MoveToUpperRow {
        tile: SeatTileId,
        #[serde(default)]
        gap: Option<u8>,
    },
}

/// Request to rearrange the human seat's concealed hand (1–2 rows + separate `drawn` slot).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RearrangeRequest {
    pub operation: RearrangeOperation,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Request to expire the human seat's pending obligation (`漏打` on discard / `过` on response).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpireHumanRequest {
    #[serde(default)]
    pub key: Option<DecisionKey>,
    #[serde(default)]
    pub obligation: Option<ObligationId>,
    #[serde(default)]
    pub step_bots_after: bool,
    #[serde(default)]
    pub max_bot_steps: Option<u32>,
}

/// Request to advance one or more pending bot decisions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepBotsRequest {
    /// Maximum number of bot decisions to execute (both `None` and `Some(n)` are capped at `512`).
    #[serde(default)]
    pub max_steps: Option<u32>,
    /// If true, also auto-submits the forced `Action::Draw` when the human's `Phase::Draw` arrives.
    #[serde(default)]
    pub auto_draw_human: bool,
}

/// Request to perform multi-step `悔棋` by step count or explicit [`ReplayPoint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoRequest {
    #[serde(default)]
    pub steps: Option<usize>,
    #[serde(default)]
    pub point: Option<ReplayPoint>,
}

/// Safe public record of one bot decision executed during stepping (never leaks private hand data).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotStepRecord {
    pub seat: SeatId,
    pub phase: SessionPhase,
    pub action_kind: String,
}

/// Result returned by state-mutating session operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepResult {
    pub bot_steps: Vec<BotStepRecord>,
    pub visible_delta: VisibleDeltaResponse,
    pub view: SeatProjectionResponse,
}

/// Full replay export bundle generated strictly through `mahjong_core::ReplayJsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportReplayResponse {
    pub meta: GameMeta,
    pub events_jsonl: String,
    pub archive_jsonl: String,
    pub catalog_json: String,
    pub seat_export_jsonl: String,
    pub saved_position_jsonl: Option<String>,
    pub practice_god_view_used: bool,
}
