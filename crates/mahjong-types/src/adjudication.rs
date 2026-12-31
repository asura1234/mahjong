//! Action adjudication: rulings, block reasons, violation plans, penalties, and recovery.

use serde::{Deserialize, Serialize};

use crate::ids::{NativeAmount, RuleId, SeatId, ViolationCode};
use crate::ratio::ExactRatio;

/// Classification of an attempted action at a decision boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ruling {
    Impossible(BlockReason),
    Legal,
    Punishable(ViolationPlan),
}

/// Reason an action is impossible and excluded from `attempts`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockReason {
    UnsupportedAction,
    WrongPhase,
    RestrictedBy(RuleId),
}

/// Complete specification of a punishable gameplay violation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ViolationPlan {
    pub rule: RuleId,
    pub code: ViolationCode,
    pub penalty: Penalty,
    pub recovery: Recovery,
}

/// Financial penalty attached to a violation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Penalty {
    pub payer: Payer,
    pub recipients: Recipients,
    pub amount: AmountFormula,
    pub timing: PaymentTiming,
}

/// Who pays a penalty or transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Payer {
    Actor,
    Seat(SeatId),
    DepositPool,
}

/// Who receives a penalty transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Recipients {
    /// All other starting seats at the table, including retired winners.
    OtherStartingSeats,
    /// Only other currently active seats.
    OtherActiveSeats,
    /// Winners of the current resolution.
    Winners,
    Seat(SeatId),
    DepositPool,
}

/// Exact penalty amount formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmountFormula {
    /// Each recipient receives this exact 金豆 amount.
    EachBeans(ExactRatio),
    /// Total 金豆 split equally across recipients (exact rational division).
    TotalBeans(ExactRatio),
    /// Each recipient receives this native point amount.
    EachNative(NativeAmount),
    /// Total native points split across recipients.
    TotalNative(NativeAmount),
}

/// When a penalty payment is committed to the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaymentTiming {
    Now,
    AtResolution,
    AtSettlement,
}

/// How play resumes after a punishable violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Recovery {
    /// Keep the original obligation and deadline; issue a fresh decision key.
    RetrySameObligation,
    /// Consume the seat's claim response as forfeited.
    ForfeitClaim,
    /// Immediately end the hand and enter settlement.
    EndHand,
}
