//! Algorithmic Mahjong bots (`DrawDiscardBot`, `TreeSearchBot`, `ScriptedBot`, `FaultInjectingBot`).
//!
//! Compile-time isolated from `mahjong-core`: bots depend only on [`mahjong_types`] and
//! [`mahjong_rules_core`], guaranteeing they cannot inspect `Game`, `Wall`, `SeatAccess`,
//! or opponents' concealed hands.

pub use mahjong_rules_core;
pub use mahjong_types;

pub mod draw_discard;
pub mod scripted;
pub mod tree_search;

use mahjong_types::Action;
use thiserror::Error;

pub use draw_discard::DrawDiscardBot;
pub use scripted::{FaultInjectingBot, FaultMode, ScriptedBot};
pub use tree_search::{SearchEval, TreeSearchBot, TreeSearchConfig};

/// Error returned when a bot cannot produce an action.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BotError {
    #[error("no legal action available")]
    NoLegalAction,
    #[error("invalid bot input: {0}")]
    InvalidInput(String),
    #[error("bot failed: {0}")]
    Failed(String),
    #[error("bot timed out")]
    Timeout,
}

/// Decision-making interface for algorithmic and scripted Mahjong bots.
pub trait Bot<Input> {
    fn choose(&self, input: &Input) -> Result<Action, BotError>;
}
