//! Algorithmic Mahjong bots (`DrawDiscardBot`, `TreeSearchBot`, `ScriptedBot`, `FaultInjectingBot`).
//!
//! Concealed-hand isolation relies on both compile-time isolation from `mahjong-core`
//! (bots depend only on [`mahjong_types`] and [`mahjong_rules_core`], so they cannot
//! inspect `Game`, `Wall`, or `SeatAccess`) and the runner's seat-specific input
//! projection (`DrawDiscardInput` / `TreeSearchInput`), which never passes replay
//! snapshots or opponents' concealed hands across the bot boundary.

mod draw_discard;
mod scripted;
mod tree_search;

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
