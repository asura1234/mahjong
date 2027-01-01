//! Win sources, draw causes, scoring contexts, completed hands, and win score outputs.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{EventId, NativeAmount, PatternId, SeatCount, SeatId};
use crate::ratio::ExactRatio;
use crate::rule::DeclarationKind;
use crate::tile::{Animal, Meld, Suit, TileKind, Wind};

/// Immediate causal origin of a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawCause {
    Ordinary,
    KongReplacement(EventId),
    FlowerReplacement(EventId),
    OtherReplacement(EventId),
}

/// Non-standard winning origins (e.g. Hong Kong 花糊, 长沙 起手胡).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WinOrigin {
    FlowerWin,
    OpeningWin,
    Custom(String),
}

/// Engine-derived source of a winning tile.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WinSource {
    SelfDraw { draw: EventId, cause: DrawCause },
    Discard { discard: EventId, from: SeatId },
    RobKong { offer: EventId, from: SeatId },
    Other(WinOrigin),
}

/// A completed hand passed to `ResolvedRuleset::score_win`.
///
/// The winning tile is supplied once in `winning_tile` and NOT duplicated in `concealed`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompletedHand {
    pub concealed: Vec<TileKind>,
    pub winning_tile: TileKind,
    pub melds: Vec<Meld>,
    pub flowers: Vec<TileKind>,
    pub animals: Vec<Animal>,
}

/// Event-chain and table context required to score a completed hand.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent per-hand and event-chain scoring flags must serialize as separate JSON fields."
)]
pub struct ScoringContext {
    pub winner: SeatId,
    pub dealer: SeatId,
    pub active_seats: Vec<SeatId>,
    pub starting_seat_count: SeatCount,
    pub seat_wind: Wind,
    pub round_wind: Wind,
    pub missing_suit: Option<Suit>,
    pub declared: Vec<DeclarationKind>,
    pub is_last_wall_tile: bool,
    pub is_last_discard: bool,
    pub first_discard_after_kong: bool,
    pub chained_kong: bool,
    pub linked_kong_event: Option<EventId>,
    #[serde(default)]
    pub ippatsu_eligible: bool,
    #[serde(default)]
    pub dealer_opening_hand: bool,
    #[serde(default)]
    pub first_uninterrupted_draw: bool,
    /// Supplier of the linked direct kong on its immediate replacement draw.
    #[serde(default)]
    pub direct_kong_supplier: Option<SeatId>,
    /// Public copies already visible before the winning tile itself.
    #[serde(default)]
    pub visible_copies_of_winning_tile: u8,
    /// Distinct winning faces before the win. Zero means no wait calculation was supplied.
    #[serde(default)]
    pub wait_count: u8,
    #[serde(default)]
    pub nine_gates_true_wait: bool,
    /// Remaining live tiles at the win, excluding any protected reserve.
    #[serde(default)]
    pub drawable_tiles_remaining: Option<u16>,
    /// Number of consecutive dealer repeats before this hand.
    #[serde(default)]
    pub dealer_streak: u8,
    /// Starting Japanese repeat counter, independent of the dealer streak.
    #[serde(default)]
    pub honba: u16,
    pub dora_indicators: Vec<TileKind>,
    pub ura_dora_indicators: Vec<TileKind>,
    pub wildcards: Vec<TileKind>,
    pub post_win_flips: Vec<TileKind>,
}

/// Complete input to `ResolvedRuleset::score_win`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WinInput {
    pub hand: CompletedHand,
    pub source: WinSource,
    pub context: ScoringContext,
}

/// One awarded scoring pattern inside a [`WinScore`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PatternAward {
    pub pattern: PatternId,
    pub fan: u32,
    pub points: i128,
    pub qualifying: bool,
}

/// Quoted score of a single winning hand across all payers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WinScore {
    pub patterns: Vec<PatternAward>,
    pub native_gain: NativeAmount,
    pub gold_beans: ExactRatio,
}

/// Error returned when a proposed hand cannot be scored as a legal win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ScoreError {
    #[error("hand does not match any accepted winning structure")]
    InvalidHand,
    #[error("hand is not eligible to win under the resolved ruleset")]
    IneligibleWin,
    #[error("scoring context is invalid or inconsistent")]
    InvalidContext,
}
