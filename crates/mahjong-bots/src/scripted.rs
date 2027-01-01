//! Deterministic scripted and fault-injecting bots for forced-branch and negative tests.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use mahjong_types::Action;

use crate::{Bot, BotError};

/// Deterministic bot that replays a fixed queue of actions, with an optional fallback.
#[derive(Debug)]
pub struct ScriptedBot {
    queue: Mutex<VecDeque<Action>>,
    fallback: Option<Action>,
}

impl ScriptedBot {
    pub fn new(actions: impl IntoIterator<Item = Action>) -> Self {
        Self {
            queue: Mutex::new(actions.into_iter().collect()),
            fallback: None,
        }
    }

    pub fn with_fallback(actions: impl IntoIterator<Item = Action>, fallback: Action) -> Self {
        Self {
            queue: Mutex::new(actions.into_iter().collect()),
            fallback: Some(fallback),
        }
    }

    pub fn remaining(&self) -> usize {
        #[expect(
            clippy::expect_used,
            reason = "remaining returns a count and preserves its tested panic on a poisoned queue"
        )]
        self.queue
            .lock()
            .expect("scripted bot mutex poisoned")
            .len()
    }
}

impl<Input> Bot<Input> for ScriptedBot {
    fn choose(&self, _input: &Input) -> Result<Action, BotError> {
        let mut guard = self
            .queue
            .lock()
            .map_err(|_error| BotError::Failed("scripted bot mutex poisoned".to_owned()))?;
        if let Some(action) = guard.pop_front() {
            return Ok(action);
        }
        self.fallback.clone().ok_or(BotError::NoLegalAction)
    }
}

/// Fault modes for negative, penalty, timeout, and no-progress engine tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultMode {
    /// Emit `Action::Pong(None)` on the trigger step (e.g. own discard turn).
    WrongPongOnOwnTurn,
    /// Emit `Action::Win` on the trigger step.
    FalseWin,
    /// Emit an arbitrary illegal or forced claim action on the trigger step.
    FalseClaim(Action),
    /// Emit `Action::EndTurn` on the trigger step.
    MissedDiscardEndTurn,
    /// Return a configured [`BotError`] on the trigger step.
    ReturnError(BotError),
    /// Sleep for `Duration` on the trigger step before delegating to the inner bot.
    Sleep(Duration),
    /// Always emit `Action::Pong(None)` on and after the trigger step.
    InfiniteWrongPong,
}

/// Wrapper bot that injects a configured [`FaultMode`] at a specific call index.
#[derive(Debug)]
pub struct FaultInjectingBot<B> {
    inner: B,
    mode: FaultMode,
    trigger_step: usize,
    calls: AtomicUsize,
}

impl<B> FaultInjectingBot<B> {
    pub fn new(inner: B, mode: FaultMode, trigger_step: usize) -> Self {
        Self {
            inner,
            mode,
            trigger_step,
            calls: AtomicUsize::new(0),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn inner(&self) -> &B {
        &self.inner
    }
}

impl<Input, B: Bot<Input>> Bot<Input> for FaultInjectingBot<B> {
    fn choose(&self, input: &Input) -> Result<Action, BotError> {
        let step = self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.mode {
            FaultMode::InfiniteWrongPong if step >= self.trigger_step => Ok(Action::Pong(None)),
            FaultMode::WrongPongOnOwnTurn if step == self.trigger_step => Ok(Action::Pong(None)),
            FaultMode::FalseWin if step == self.trigger_step => Ok(Action::Win),
            FaultMode::FalseClaim(action) if step == self.trigger_step => Ok(action.clone()),
            FaultMode::MissedDiscardEndTurn if step == self.trigger_step => Ok(Action::EndTurn),
            FaultMode::ReturnError(err) if step == self.trigger_step => Err(err.clone()),
            FaultMode::Sleep(dur) if step == self.trigger_step => {
                std::thread::sleep(*dur);
                self.inner.choose(input)
            }
            FaultMode::WrongPongOnOwnTurn
            | FaultMode::FalseWin
            | FaultMode::FalseClaim(_)
            | FaultMode::MissedDiscardEndTurn
            | FaultMode::ReturnError(_)
            | FaultMode::Sleep(_)
            | FaultMode::InfiniteWrongPong => self.inner.choose(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use mahjong_types::{DrawDiscardInput, SeatTileId};

    use super::*;
    use crate::DrawDiscardBot;

    fn sample_input() -> DrawDiscardInput {
        DrawDiscardInput {
            drawn: Some(SeatTileId(1)),
            legal: vec![Action::Discard(SeatTileId(1))],
        }
    }

    #[test]
    fn scripted_bot_emits_queue_then_fallback() {
        let bot = ScriptedBot::with_fallback(
            [Action::Draw, Action::Discard(SeatTileId(2))],
            Action::Pass,
        );
        let input = sample_input();
        assert_eq!(bot.choose(&input), Ok(Action::Draw));
        assert_eq!(bot.choose(&input), Ok(Action::Discard(SeatTileId(2))));
        assert_eq!(bot.choose(&input), Ok(Action::Pass));
        assert_eq!(bot.remaining(), 0);
    }

    #[test]
    fn scripted_bot_without_fallback_errors_when_empty() {
        let bot = ScriptedBot::new([Action::Pass]);
        let input = sample_input();
        assert_eq!(bot.choose(&input), Ok(Action::Pass));
        assert_eq!(bot.choose(&input), Err(BotError::NoLegalAction));
    }

    #[test]
    #[should_panic(expected = "scripted bot mutex poisoned")]
    fn scripted_bot_remaining_panics_on_poisoned_mutex() {
        let bot = ScriptedBot::new([Action::Pass]);
        #[expect(
            clippy::disallowed_methods,
            reason = "Deliberately poison the queue mutex to verify that remaining propagates the poison."
        )]
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = bot.queue.lock().unwrap();
            panic!("poison queue mutex");
        }));
        let _ = bot.remaining();
    }

    #[test]
    fn fault_injecting_bot_supports_all_modes() {
        let input = sample_input();

        let b = FaultInjectingBot::new(DrawDiscardBot::new(), FaultMode::WrongPongOnOwnTurn, 1);
        assert_eq!(b.choose(&input), Ok(Action::Discard(SeatTileId(1))));
        assert_eq!(b.choose(&input), Ok(Action::Pong(None)));
        assert_eq!(b.choose(&input), Ok(Action::Discard(SeatTileId(1))));

        let b = FaultInjectingBot::new(DrawDiscardBot::new(), FaultMode::FalseWin, 0);
        assert_eq!(b.choose(&input), Ok(Action::Win));

        let b = FaultInjectingBot::new(
            DrawDiscardBot::new(),
            FaultMode::FalseClaim(Action::Chi(None)),
            0,
        );
        assert_eq!(b.choose(&input), Ok(Action::Chi(None)));

        let b = FaultInjectingBot::new(DrawDiscardBot::new(), FaultMode::MissedDiscardEndTurn, 0);
        assert_eq!(b.choose(&input), Ok(Action::EndTurn));

        let b = FaultInjectingBot::new(
            DrawDiscardBot::new(),
            FaultMode::ReturnError(BotError::Timeout),
            0,
        );
        assert_eq!(b.choose(&input), Err(BotError::Timeout));

        let b = FaultInjectingBot::new(
            DrawDiscardBot::new(),
            FaultMode::Sleep(Duration::from_millis(1)),
            0,
        );
        assert_eq!(b.choose(&input), Ok(Action::Discard(SeatTileId(1))));

        let b = FaultInjectingBot::new(DrawDiscardBot::new(), FaultMode::InfiniteWrongPong, 1);
        assert_eq!(b.choose(&input), Ok(Action::Discard(SeatTileId(1))));
        assert_eq!(b.choose(&input), Ok(Action::Pong(None)));
        assert_eq!(b.choose(&input), Ok(Action::Pong(None)));
    }
}
