//! Ledger transfers, payment reasons, and end-of-hand settlement summaries.

use serde::{Deserialize, Serialize};

use crate::ids::{Account, NativeScore, PatternId, SeatMap, ViolationCode};
use crate::ratio::ExactRatio;
use crate::rule::DeclarationKind;
use crate::tile::MeldKind;

/// Typed reason attached to every ledger [`Transfer`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaymentReason {
    Win(PatternId),
    SelfDrawWin,
    DiscardWin,
    Kong(MeldKind),
    KongTransfer,
    KongRefund,
    Deposit(DeclarationKind),
    DepositRefund(DeclarationKind),
    Violation(ViolationCode),
    ChaHuaZhu,
    ChaJiao,
    FlowerBonus,
    AnimalPairBonus,
    OpeningHandBonus,
    PostWinFlip,
    Other(String),
}

/// Single atomic ledger transfer between two [`Account`]s.
///
/// Preserves both exact native points and exact rational 金豆 without floating-point rounding.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Transfer {
    pub from: Account,
    pub to: Account,
    pub reason: PaymentReason,
    /// Link to the original kong, retained on private receipts and adjustments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kong_event_id: Option<crate::EventId>,
    pub native: ExactRatio,
    pub beans: ExactRatio,
}

/// Why a hand entered settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettlementReason {
    FirstWin,
    TargetWinnersReached,
    WallExhausted,
    ViolationEndHand,
    AbortiveDraw,
}

/// Committed end-of-hand settlement record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Settlement {
    pub reason: SettlementReason,
    pub transfers: Vec<Transfer>,
    pub final_hand_scores: SeatMap<NativeScore>,
}
