//! Player actions, claim offers, resolutions, commands, phases, game status, config, and errors.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::adjudication::BlockReason;
use crate::arrangement::{LayoutEdit, SortPlan};
use crate::ids::{
    BranchId, DecisionId, GameId, HandId, NativeScore, ObligationId, SeatId, SeatMap, ShuffleSeed,
    StartingSeat, WindowId,
};
use crate::ratio::ExactRatio;
use crate::rule::{Declaration, DeclarationKind};
use crate::ruleset::ResolvedRuleset;
use crate::tile::{Kong, MeldKind, SeatTileId, Suit, TileKind};

/// Routing key uniquely identifying one pending decision for one seat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DecisionKey {
    pub game: GameId,
    pub hand: HandId,
    pub branch: BranchId,
    pub window: WindowId,
    pub seat: SeatId,
    pub decision: DecisionId,
}

/// Choice made before any kong replacement tile is consumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KongReplacementChoice {
    Single,
    ExposeTwo,
}

/// Position in the public pair, distinguishing even two identical faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KongCandidate {
    First,
    Second,
}

/// Player or bot action submitted to the engine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    Exchange([SeatTileId; 3]),
    ChooseMissingSuit(Suit),
    Draw,
    ExposeFlower(SeatTileId),
    ExtractBonus(SeatTileId),
    Discard(SeatTileId),
    Chi(Option<[SeatTileId; 2]>),
    Pong(Option<[SeatTileId; 2]>),
    Kong(Kong),
    ChooseKongReplacement(KongReplacementChoice),
    WinKongCandidate(KongCandidate),
    Win,
    FlowerWin,
    OpeningWin,
    Pass,
    Riichi(SeatTileId),
    Declare(Declaration),
    Arrange(LayoutEdit),
    EndTurn,
}

/// Source of an offered tile in a claim window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClaimSource {
    Discard,
    AddedKong,
    ConcealedKong,
    Declaration(DeclarationKind),
}

/// Projected description of the tile offered in a claim window.
///
/// `kind` is `None` when the rules hide the face (e.g., certain concealed-kong contexts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OfferedTile {
    pub source: ClaimSource,
    pub from: SeatId,
    pub kind: Option<TileKind>,
}

/// Outcome of resolving a claim window.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Resolution {
    Unclaimed,
    Meld(SeatId, MeldKind),
    Wins(Vec<SeatId>),
}

/// Trusted command submitted to `Game::submit`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Command {
    Attempt {
        key: DecisionKey,
        action: Action,
    },
    Rearrange {
        hand: HandId,
        branch: BranchId,
        revision: u64,
        edit: LayoutEdit,
    },
    Expire {
        key: DecisionKey,
        obligation: ObligationId,
    },
}

/// High-level phase of the current hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Phase {
    Setup,
    Draw,
    Discard,
    DiscardClaims,
    RobKong,
    Settlement,
}

/// Final result of a finished game.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameResult {
    pub final_scores: SeatMap<NativeScore>,
    pub net_beans: SeatMap<ExactRatio>,
    pub hands_played: u32,
    pub abandoned: bool,
}

/// Current status of a `Game` instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameStatus {
    Waiting(Vec<DecisionKey>),
    Finished(GameResult),
}

/// Configuration passed to `Game::start`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameConfig {
    pub id: GameId,
    pub ruleset: ResolvedRuleset,
    pub seats: Vec<StartingSeat>,
    pub sorting: SeatMap<SortPlan>,
    pub dealer: SeatId,
    #[serde(default)]
    pub dealer_streak: u8,
    #[serde(default)]
    pub honba: u16,
    pub seed: ShuffleSeed,
}

/// Errors returned by `Game` transitions, lookups, and replay operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineError {
    #[error("incompatible engine version {recorded}, expected {expected}")]
    IncompatibleEngine { recorded: String, expected: String },
    #[error("invalid game configuration")]
    InvalidConfig,
    #[error("unknown seat")]
    UnknownSeat,
    #[error("seat access denied")]
    AccessDenied,
    #[error("stale decision key")]
    StaleDecision,
    #[error("duplicate reply for decision")]
    DuplicateReply,
    #[error("impossible action: {0:?}")]
    Impossible(BlockReason),
    #[error("invalid action or command argument")]
    InvalidArgument,
    #[error("invalid or mismatched seat cursor")]
    InvalidCursor,
    #[error("engine made no progress within safety limit")]
    NoProgress,
    #[error("invalid or corrupt replay record")]
    InvalidRecord,
}
