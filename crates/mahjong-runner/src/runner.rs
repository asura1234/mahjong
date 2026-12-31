//! Trusted game runner, dispatch lifecycle, watchdog enforcement, and bot-game driver.

use std::collections::HashMap;
use std::time::Duration;

use mahjong_core::input::{build_draw_discard_input, build_policy_input, build_tree_search_input};
use mahjong_core::{Game, SeatAccess};
use mahjong_types::{
    Action, ArrangementMode, Command, DecisionKey, DiscardMode, DispatchId, DrawDiscardInput,
    EngineError, EventKind, GameResult, GameStatus, ObligationId, OfferedTile, Phase, PolicyInput,
    SeatId, SeatMap, SeatView, Transition, TreeSearchInput,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::controller::{BotError, Controller, SeatBot};
use crate::watchdog::{Clock, RunLimits, TimeoutInfo};

/// Execution mode for a [`Runner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RunMode {
    Play,
    EngineTest,
    SelfPlay,
    Evaluation,
}

/// Request payload delivered to a human seat controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRequest {
    pub view: SeatView,
    pub offered: Option<OfferedTile>,
    pub attempts: Vec<Action>,
}

/// Engine-built request payload routed to a seat controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Human(SeatRequest),
    Policy(PolicyInput),
    DrawDiscard(DrawDiscardInput),
    TreeSearch(TreeSearchInput),
}

/// Explicit selector for the [`Request`] payload built by [`Runner::dispatch_with_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    Human,
    Policy {
        discard_mode: DiscardMode,
        arrangements: ArrangementMode,
        hide_ambiguous_restrictions: bool,
    },
    DrawDiscard,
    TreeSearch,
}

/// One active dispatch issued by [`Runner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispatch {
    pub id: DispatchId,
    pub key: DecisionKey,
    pub controller: Controller,
    pub request: Request,
}

/// Errors returned by [`Runner`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunError {
    #[error("invalid seat controller mapping")]
    InvalidSeats,
    #[error("stale or unknown dispatch id")]
    StaleDispatch,
    #[error("bot decision timed out: {0:?}")]
    BotDecisionTimeout(TimeoutInfo),
    #[error("no progress within configured safety limits")]
    NoProgress,
    #[error("bot failed: {0}")]
    BotFailed(#[from] BotError),
    #[error("engine error: {0}")]
    Engine(#[from] EngineError),
}

/// Summary of a completed bot game driven by [`Runner::run_bot_game`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRunSummary {
    pub result: GameResult,
    pub decisions: u64,
    pub seat_wins: SeatMap<u64>,
    pub tile_conservation_failures: usize,
    pub ledger_conservation_failures: usize,
}

#[derive(Debug, Clone)]
struct PendingDispatch {
    key: DecisionKey,
    obligation: ObligationId,
    phase: Phase,
    seat: SeatId,
    controller: Controller,
    dispatched_at: Duration,
}

/// Trusted runner owning `Game` and private `SeatAccess` bindings.
pub struct Runner {
    game: Game,
    mode: RunMode,
    seats: SeatMap<Controller>,
    access: SeatMap<SeatAccess>,
    limits: RunLimits,
    next_dispatch_id: u64,
    active_dispatches: HashMap<DispatchId, PendingDispatch>,
    obligation_attempts: HashMap<ObligationId, u32>,
    decisions_taken: u32,
}

impl Runner {
    /// Construct a new trusted runner and privately bind all seats.
    pub fn new(
        mut game: Game,
        mode: RunMode,
        seats: SeatMap<Controller>,
        limits: RunLimits,
    ) -> Result<Self, RunError> {
        let seat_count = game.ruleset().seat_count();
        if seats.len() != seat_count.as_usize()
            || !seat_count.seats().all(|s| seats.contains_key(s))
        {
            return Err(RunError::InvalidSeats);
        }
        let access = game.bind_seats();
        Ok(Self {
            game,
            mode,
            seats,
            access,
            limits,
            next_dispatch_id: 1,
            active_dispatches: HashMap::new(),
            obligation_attempts: HashMap::new(),
            decisions_taken: 0,
        })
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn mode(&self) -> RunMode {
        self.mode
    }

    pub fn limits(&self) -> &RunLimits {
        &self.limits
    }

    /// Dispatch a pending decision using the default [`RequestKind`] inferred from the seat's [`Controller`].
    pub fn dispatch(&mut self, key: DecisionKey, now: Duration) -> Result<Dispatch, RunError> {
        let controller = self
            .seats
            .get(key.seat)
            .ok_or(RunError::InvalidSeats)?
            .clone();
        let kind = match &controller {
            Controller::Human => RequestKind::Human,
            Controller::Bot(id) if id.as_str().contains("tree_search") => RequestKind::TreeSearch,
            Controller::Bot(_) => RequestKind::DrawDiscard,
        };
        self.dispatch_with_kind(key, kind, now)
    }

    /// Dispatch a pending decision with an explicit [`RequestKind`].
    pub fn dispatch_with_kind(
        &mut self,
        key: DecisionKey,
        kind: RequestKind,
        now: Duration,
    ) -> Result<Dispatch, RunError> {
        let controller = self
            .seats
            .get(key.seat)
            .ok_or(RunError::InvalidSeats)?
            .clone();
        let access = self.access.get(key.seat).ok_or(RunError::InvalidSeats)?;

        let decision = self.game.decision(access, key.clone())?;
        let phase = decision.view().phase;
        let obligation = decision.obligation;

        let request = match kind {
            RequestKind::Human => Request::Human(SeatRequest {
                view: decision.view().clone(),
                offered: decision.offered,
                attempts: decision.attempts.clone(),
            }),
            RequestKind::Policy {
                discard_mode,
                arrangements,
                hide_ambiguous_restrictions,
            } => Request::Policy(build_policy_input(
                &decision,
                discard_mode,
                arrangements,
                hide_ambiguous_restrictions,
            )),
            RequestKind::DrawDiscard => Request::DrawDiscard(build_draw_discard_input(&decision)),
            RequestKind::TreeSearch => Request::TreeSearch(build_tree_search_input(&decision)),
        };

        // Invalidate any prior uncommitted dispatch for the same decision key.
        self.active_dispatches.retain(|_, p| p.key != key);

        let id = DispatchId(self.next_dispatch_id);
        self.next_dispatch_id += 1;

        self.active_dispatches.insert(
            id,
            PendingDispatch {
                key: key.clone(),
                obligation,
                phase,
                seat: key.seat,
                controller: controller.clone(),
                dispatched_at: now,
            },
        );

        Ok(Dispatch {
            id,
            key,
            controller,
            request,
        })
    }

    /// Submit a reply for an active dispatch.
    ///
    /// - Rejects stale/unknown dispatch IDs with [`RunError::StaleDispatch`].
    /// - Enforces [`RunLimits::bot_timeout`] without mutating [`Game`].
    /// - Enforces [`RunLimits::max_attempts_per_obligation`] and [`RunLimits::max_decisions_per_game`].
    pub fn reply(
        &mut self,
        id: DispatchId,
        action: Action,
        now: Duration,
    ) -> Result<Transition, RunError> {
        let pending = self
            .active_dispatches
            .remove(&id)
            .ok_or(RunError::StaleDispatch)?;

        let elapsed = now.saturating_sub(pending.dispatched_at);
        if let Controller::Bot(bot_id) = &pending.controller {
            if elapsed > self.limits.bot_timeout {
                return Err(RunError::BotDecisionTimeout(TimeoutInfo {
                    seat: pending.seat,
                    phase: pending.phase,
                    dispatch_id: id,
                    decision_key: pending.key,
                    bot_id: Some(bot_id.clone()),
                    elapsed,
                    limit: self.limits.bot_timeout,
                }));
            }
        }

        if self.decisions_taken >= self.limits.max_decisions_per_game {
            return Err(RunError::NoProgress);
        }

        let attempts = self
            .obligation_attempts
            .entry(pending.obligation)
            .or_insert(0);
        *attempts += 1;
        if *attempts > self.limits.max_attempts_per_obligation {
            return Err(RunError::NoProgress);
        }

        let access = self
            .access
            .get(pending.seat)
            .ok_or(RunError::InvalidSeats)?;
        let transition = self.game.submit(
            access,
            Command::Attempt {
                key: pending.key,
                action,
            },
        )?;
        self.decisions_taken += 1;
        Ok(transition)
    }

    /// Submit a rules-deadline expiration (`Command::Expire`) for an active dispatch.
    ///
    /// On a required discard turn, records `漏打` once per obligation and keeps the discard due.
    /// On an optional claim window, expires as `Pass`.
    pub fn expire(&mut self, id: DispatchId) -> Result<Transition, RunError> {
        let pending = self
            .active_dispatches
            .remove(&id)
            .ok_or(RunError::StaleDispatch)?;
        let access = self
            .access
            .get(pending.seat)
            .ok_or(RunError::InvalidSeats)?;
        let transition = self.game.submit(
            access,
            Command::Expire {
                key: pending.key,
                obligation: pending.obligation,
            },
        )?;
        Ok(transition)
    }

    /// Check all active bot dispatches against [`RunLimits::bot_timeout`].
    ///
    /// If any bot dispatch has timed out, invalidates that dispatch and returns
    /// [`RunError::BotDecisionTimeout`] without mutating [`Game`].
    pub fn check_progress(&mut self, now: Duration) -> Result<(), RunError> {
        let expired_id = self.active_dispatches.iter().find_map(|(&id, pending)| {
            if matches!(pending.controller, Controller::Bot(_))
                && now.saturating_sub(pending.dispatched_at) > self.limits.bot_timeout
            {
                Some(id)
            } else {
                None
            }
        });

        if let Some(id) = expired_id {
            if let Some(pending) = self.active_dispatches.remove(&id) {
                let bot_id = match pending.controller {
                    Controller::Bot(b) => Some(b),
                    Controller::Human => None,
                };
                return Err(RunError::BotDecisionTimeout(TimeoutInfo {
                    seat: pending.seat,
                    phase: pending.phase,
                    dispatch_id: id,
                    decision_key: pending.key,
                    bot_id,
                    elapsed: now.saturating_sub(pending.dispatched_at),
                    limit: self.limits.bot_timeout,
                }));
            }
        }
        Ok(())
    }

    /// Re-dispatch an uncommitted decision with a fresh [`DispatchId`], preserving all committed state and penalties.
    pub fn retry(&mut self, key: DecisionKey, now: Duration) -> Result<Dispatch, RunError> {
        self.dispatch(key, now)
    }

    /// Re-dispatch an uncommitted decision with an explicit [`RequestKind`] and fresh [`DispatchId`].
    pub fn retry_with_kind(
        &mut self,
        key: DecisionKey,
        kind: RequestKind,
        now: Duration,
    ) -> Result<Dispatch, RunError> {
        self.dispatch_with_kind(key, kind, now)
    }

    /// Drive a full bot-only game to completion, enforcing watchdog timeouts, no-progress limits,
    /// and optional per-transition tile and ledger conservation checks.
    ///
    /// This is the fast synchronous driver intended for deterministic [`crate::watchdog::FakeClock`]
    /// tests and trusted non-blocking batch bots: `bot.choose_request` runs on the caller's thread
    /// and `bot_timeout` is checked when it returns. Callers that need preemption of blocking or
    /// never-returning bots should use [`Runner::run_bot_game_supervised`].
    pub fn run_bot_game(
        &mut self,
        bots: &SeatMap<SeatBot>,
        clock: &dyn Clock,
        verify_every_step: bool,
    ) -> Result<GameRunSummary, RunError> {
        let seat_count = self.game.ruleset().seat_count();
        if bots.len() != seat_count.as_usize() || !seat_count.seats().all(|s| bots.contains_key(s))
        {
            return Err(RunError::InvalidSeats);
        }

        let mut seat_wins: SeatMap<u64> = seat_count.seats().map(|s| (s, 0)).collect();
        let mut decisions: u64 = 0;
        let mut tile_conservation_failures: usize = 0;
        let mut ledger_conservation_failures: usize = 0;

        loop {
            match self.game.status() {
                GameStatus::Finished(result) => {
                    if !verify_every_step {
                        if self.game.verify_tile_conservation().is_err() {
                            tile_conservation_failures += 1;
                        }
                        if self.game.verify_ledger_conservation().is_err() {
                            ledger_conservation_failures += 1;
                        }
                    }
                    return Ok(GameRunSummary {
                        result,
                        decisions,
                        seat_wins,
                        tile_conservation_failures,
                        ledger_conservation_failures,
                    });
                }
                GameStatus::Waiting(keys) => {
                    if keys.is_empty() {
                        return Err(RunError::NoProgress);
                    }
                    for key in keys {
                        let bot = bots.get(key.seat).ok_or(RunError::InvalidSeats)?;
                        let kind = bot.request_kind();
                        let start = clock.now();
                        let dispatch = self.dispatch_with_kind(key, kind, start)?;
                        let action = bot.choose_request(&dispatch.request)?;
                        let end = clock.now();
                        let transition = self.reply(dispatch.id, action, end)?;
                        decisions += 1;

                        for event in &transition.events {
                            if let EventKind::Won { seat, .. } = event.kind {
                                if let Some(count) = seat_wins.get_mut(seat) {
                                    *count += 1;
                                }
                            }
                        }

                        if verify_every_step {
                            if self.game.verify_tile_conservation().is_err() {
                                tile_conservation_failures += 1;
                            }
                            if self.game.verify_ledger_conservation().is_err() {
                                ledger_conservation_failures += 1;
                            }
                        }

                        if matches!(transition.status, GameStatus::Finished(_)) {
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Drive a full bot-only game to completion with preemptive per-decision timeout supervision.
    ///
    /// Unlike [`Runner::run_bot_game`], which invokes bots synchronously on the caller's thread,
    /// this driver moves each seat's [`SeatBot`] onto a worker thread for each decision and waits
    /// with `recv_timeout(self.limits.bot_timeout)`. If a bot blocks beyond `bot_timeout` (or
    /// panics/disconnects), the pending dispatch is invalidated without mutating [`Game`], the
    /// channel is dropped so any late completion is silently ignored, and
    /// [`RunError::BotDecisionTimeout`] is returned promptly.
    pub fn run_bot_game_supervised(
        &mut self,
        mut bots: SeatMap<SeatBot>,
        clock: &dyn Clock,
        verify_every_step: bool,
    ) -> Result<GameRunSummary, RunError> {
        let seat_count = self.game.ruleset().seat_count();
        if bots.len() != seat_count.as_usize() || !seat_count.seats().all(|s| bots.contains_key(s))
        {
            return Err(RunError::InvalidSeats);
        }

        let mut seat_wins: SeatMap<u64> = seat_count.seats().map(|s| (s, 0)).collect();
        let mut decisions: u64 = 0;
        let mut tile_conservation_failures: usize = 0;
        let mut ledger_conservation_failures: usize = 0;

        loop {
            match self.game.status() {
                GameStatus::Finished(result) => {
                    if !verify_every_step {
                        if self.game.verify_tile_conservation().is_err() {
                            tile_conservation_failures += 1;
                        }
                        if self.game.verify_ledger_conservation().is_err() {
                            ledger_conservation_failures += 1;
                        }
                    }
                    return Ok(GameRunSummary {
                        result,
                        decisions,
                        seat_wins,
                        tile_conservation_failures,
                        ledger_conservation_failures,
                    });
                }
                GameStatus::Waiting(keys) => {
                    if keys.is_empty() {
                        return Err(RunError::NoProgress);
                    }
                    for key in keys {
                        let seat = key.seat;
                        let seat_bot = bots.remove(seat).ok_or(RunError::InvalidSeats)?;
                        let kind = seat_bot.request_kind();
                        let start = clock.now();
                        let dispatch = self.dispatch_with_kind(key, kind, start)?;
                        let request = dispatch.request.clone();

                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let result = seat_bot.choose_request(&request);
                            let _ = tx.send((seat_bot, result));
                        });

                        let action = match rx.recv_timeout(self.limits.bot_timeout) {
                            Ok((seat_bot, result)) => {
                                bots.insert(seat, seat_bot);
                                result?
                            }
                            Err(
                                std::sync::mpsc::RecvTimeoutError::Timeout
                                | std::sync::mpsc::RecvTimeoutError::Disconnected,
                            ) => {
                                drop(rx);
                                let end = clock.now();
                                let pending = self
                                    .active_dispatches
                                    .remove(&dispatch.id)
                                    .ok_or(RunError::StaleDispatch)?;
                                let bot_id = match pending.controller {
                                    Controller::Bot(b) => Some(b),
                                    Controller::Human => None,
                                };
                                let elapsed = end
                                    .saturating_sub(pending.dispatched_at)
                                    .max(self.limits.bot_timeout);
                                return Err(RunError::BotDecisionTimeout(TimeoutInfo {
                                    seat: pending.seat,
                                    phase: pending.phase,
                                    dispatch_id: dispatch.id,
                                    decision_key: pending.key,
                                    bot_id,
                                    elapsed,
                                    limit: self.limits.bot_timeout,
                                }));
                            }
                        };

                        let end = clock.now();
                        let transition = self.reply(dispatch.id, action, end)?;
                        decisions += 1;

                        for event in &transition.events {
                            if let EventKind::Won { seat, .. } = event.kind {
                                if let Some(count) = seat_wins.get_mut(seat) {
                                    *count += 1;
                                }
                            }
                        }

                        if verify_every_step {
                            if self.game.verify_tile_conservation().is_err() {
                                tile_conservation_failures += 1;
                            }
                            if self.game.verify_ledger_conservation().is_err() {
                                ledger_conservation_failures += 1;
                            }
                        }

                        if matches!(transition.status, GameStatus::Finished(_)) {
                            break;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use mahjong_core::Game;
    use mahjong_rules_core::resolve_ruleset;
    use mahjong_rules_presets::sichuan_xuezhan;
    use mahjong_types::{
        BotId, GameConfig, GameId, NativeScore, SeatId, SeatMap, ShuffleSeed, SortPlan,
        StartingSeat,
    };

    use super::*;
    use crate::controller::{DrawDiscardBot, FaultInjectingBot, FaultMode, SeatBot};
    use crate::watchdog::{MonotonicClock, RunLimits};

    #[test]
    fn supervised_watchdog_preempts_blocking_bot_without_mutating_game() {
        let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).expect("valid sichuan ruleset");
        let seat_count = ruleset.seat_count();

        let starting_seats = seat_count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect();
        let sorting = seat_count
            .seats()
            .map(|seat| (seat, SortPlan::Automatic))
            .collect();

        let game_config = GameConfig {
            id: GameId::new("supervised-watchdog-test"),
            ruleset,
            seats: starting_seats,
            sorting,
            dealer: SeatId(0),
            seed: ShuffleSeed(42),
        };

        let (game, _initial_transition) = Game::start(game_config).expect("valid game");
        let status_before = game.status();

        let seats: SeatMap<Controller> = seat_count
            .seats()
            .map(|s| (s, Controller::Bot(BotId::new(format!("bot_{}", s.0)))))
            .collect();

        let limits = RunLimits {
            bot_timeout: Duration::from_millis(20),
            ..RunLimits::default()
        };
        let mut runner = Runner::new(game, RunMode::EngineTest, seats, limits).expect("runner");

        let bots: SeatMap<SeatBot> = seat_count
            .seats()
            .map(|s| {
                let bot = if s == SeatId(0) {
                    SeatBot::draw_discard(FaultInjectingBot::new(
                        DrawDiscardBot::new(),
                        FaultMode::Sleep(Duration::from_millis(400)),
                        0,
                    ))
                } else {
                    SeatBot::draw_discard(DrawDiscardBot::new())
                };
                (s, bot)
            })
            .collect();

        let clock = MonotonicClock::new();
        let started = Instant::now();
        let err = runner
            .run_bot_game_supervised(bots, &clock, true)
            .expect_err("blocking bot must time out");
        let wall_elapsed = started.elapsed();

        println!("supervised_watchdog_preempts_blocking_bot wall_elapsed={wall_elapsed:?}");

        assert!(
            matches!(err, RunError::BotDecisionTimeout(_)),
            "expected BotDecisionTimeout, got {err:?}"
        );
        assert!(
            wall_elapsed < Duration::from_millis(150),
            "watchdog took {wall_elapsed:?}, expected < 150ms"
        );
        assert_eq!(
            runner.game().status(),
            status_before,
            "game status must remain completely unmutated on timeout"
        );
    }
}
