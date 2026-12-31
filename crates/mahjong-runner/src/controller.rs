//! Seat controller routing and bot wrappers.
//!
//! `SeatBot` wraps algorithmic, scripted, or fault-injecting bots behind their exact
//! engine-built input payload (`DrawDiscardInput` or `TreeSearchInput`) so the runner
//! never leaks `Game` or `SeatAccess` across the bot boundary.

pub use mahjong_bots::{
    Bot, BotError, DrawDiscardBot, FaultInjectingBot, FaultMode, ScriptedBot, TreeSearchBot,
    TreeSearchConfig,
};
use mahjong_types::{Action, BotId, DrawDiscardInput, TreeSearchInput};
use serde::{Deserialize, Serialize};

use crate::runner::{Request, RequestKind};

/// Controller assigned to a seat at the table.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Controller {
    Human,
    Bot(BotId),
}

/// Type-erased bot bound to its engine-built input payload.
pub enum SeatBot {
    DrawDiscard(Box<dyn Bot<DrawDiscardInput> + Send>),
    TreeSearch(Box<dyn Bot<TreeSearchInput> + Send>),
}

impl SeatBot {
    /// Wrap any `Bot<DrawDiscardInput>` (including `DrawDiscardBot`, `ScriptedBot`, or `FaultInjectingBot`).
    pub fn draw_discard<B>(bot: B) -> Self
    where
        B: Bot<DrawDiscardInput> + Send + 'static,
    {
        Self::DrawDiscard(Box::new(bot))
    }

    /// Wrap any `Bot<TreeSearchInput>` (including `TreeSearchBot`, `ScriptedBot`, or `FaultInjectingBot`).
    pub fn tree_search<B>(bot: B) -> Self
    where
        B: Bot<TreeSearchInput> + Send + 'static,
    {
        Self::TreeSearch(Box::new(bot))
    }

    /// Wrap a [`ScriptedBot`] using the minimal `DrawDiscardInput` channel.
    pub fn scripted(bot: ScriptedBot) -> Self {
        Self::DrawDiscard(Box::new(bot))
    }

    /// Return the [`RequestKind`] expected by this bot.
    pub fn request_kind(&self) -> RequestKind {
        match self {
            Self::DrawDiscard(_) => RequestKind::DrawDiscard,
            Self::TreeSearch(_) => RequestKind::TreeSearch,
        }
    }

    /// Choose an action for a runner-built [`Request`].
    pub fn choose_request(&self, request: &Request) -> Result<Action, BotError> {
        match (self, request) {
            (Self::DrawDiscard(bot), Request::DrawDiscard(input)) => bot.choose(input),
            (Self::TreeSearch(bot), Request::TreeSearch(input)) => bot.choose(input),
            _ => Err(BotError::InvalidInput(
                "mismatched request payload for seat bot".to_string(),
            )),
        }
    }
}
