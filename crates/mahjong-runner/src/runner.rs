//! Trusted game runner, dispatch lifecycle, watchdog enforcement, and bot-game driver.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mahjong_core::input::{build_draw_discard_input, build_policy_input, build_tree_search_input};
use mahjong_core::{Game, SeatAccess};
use mahjong_types::{
    Action, ArrangementMode, BranchId, Command, DecisionKey, DiscardMode, DispatchId,
    DrawDiscardInput, EngineError, EventKind, GameId, GameResult, GameStatus, HandId, ObligationId,
    OfferedTile, Phase, PolicyInput, SeatId, SeatMap, SeatView, ShuffleSeed, Transition,
    TreeSearchInput, WindowId,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::controller::{BotError, Controller, SeatBot};
use crate::watchdog::{Clock, RunLimits, TimeoutInfo};

/// Process-wide monotonic dispatch counter so restored runners never reuse a prior session's IDs.
static NEXT_DISPATCH_ID: AtomicU64 = AtomicU64::new(1);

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

/// Kind of invariant conservation failure recorded during a bot run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConservationFailureKind {
    Tile,
    Ledger,
}

impl fmt::Display for ConservationFailureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tile => f.write_str("tile"),
            Self::Ledger => f.write_str("ledger"),
        }
    }
}

/// Reproducible diagnostic for the first conservation failure observed during a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationFailure {
    pub game_id: GameId,
    pub seed: Option<ShuffleSeed>,
    pub dealer: SeatId,
    pub decision: u64,
    pub kind: ConservationFailureKind,
    pub detail: String,
}

impl fmt::Display for ConservationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.seed {
            Some(seed) => write!(
                f,
                "kind={} game_id={} seed={} dealer={} decision={} detail={}",
                self.kind, self.game_id, seed.0, self.dealer, self.decision, self.detail
            ),
            None => write!(
                f,
                "kind={} game_id={} seed=unknown dealer={} decision={} detail={}",
                self.kind, self.game_id, self.dealer, self.decision, self.detail
            ),
        }
    }
}

/// Errors returned by [`Runner`] and batch simulation operations.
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
    #[error("invalid batch size {requested} (maximum supported: {max})")]
    InvalidBatchSize { requested: usize, max: usize },
    #[error(
        "batch game failed (preset={preset}, matchup={matchup}, game_idx={game_idx}, game_id={game_id}, seed={}, dealer={dealer}): {source}",
        seed.0
    )]
    BatchGameFailed {
        preset: String,
        matchup: String,
        game_idx: usize,
        game_id: GameId,
        seed: ShuffleSeed,
        dealer: SeatId,
        #[source]
        source: Box<RunError>,
    },
    #[error(
        "batch worker {worker_idx} stalled (preset={preset}, matchup={matchup}, game_idx={game_idx}, seed={}, dealer={dealer}, elapsed={elapsed:?}, limit={limit:?})",
        seed.0
    )]
    BatchWorkerStalled {
        preset: String,
        matchup: String,
        worker_idx: usize,
        game_idx: usize,
        seed: ShuffleSeed,
        dealer: SeatId,
        elapsed: Duration,
        limit: Duration,
    },
    #[error("batch worker {worker_idx} panicked (preset={preset}, matchup={matchup})")]
    BatchWorkerPanicked {
        preset: String,
        matchup: String,
        worker_idx: usize,
    },
    #[error("bot failed: {0}")]
    BotFailed(#[from] BotError),
    #[error("engine error: {0}")]
    Engine(#[from] EngineError),
}

/// Summary of a completed bot game driven by [`Runner::run_bot_game`] or [`Runner::run_bot_game_supervised`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRunSummary {
    pub result: GameResult,
    pub decisions: u64,
    pub seat_wins: SeatMap<u64>,
    pub tile_conservation_failures: usize,
    pub ledger_conservation_failures: usize,
    pub first_conservation_failure: Option<ConservationFailure>,
}

#[derive(Debug, Clone)]
struct PendingDispatch {
    meld_projection: Option<mahjong_types::MeldProjection>,
    key: DecisionKey,
    obligation: ObligationId,
    phase: Phase,
    seat: SeatId,
    controller: Controller,
    dispatched_at: Duration,
}

#[inline]
fn is_optional_claim_phase(phase: Phase) -> bool {
    matches!(phase, Phase::DiscardClaims | Phase::RobKong)
}

struct ConservationTracker {
    game_id: GameId,
    seed: Option<ShuffleSeed>,
    dealer: SeatId,
    tile_failures: usize,
    ledger_failures: usize,
    first_failure: Option<ConservationFailure>,
}

impl ConservationTracker {
    fn new(game_id: GameId, seed: Option<ShuffleSeed>, dealer: SeatId) -> Self {
        Self {
            game_id,
            seed,
            dealer,
            tile_failures: 0,
            ledger_failures: 0,
            first_failure: None,
        }
    }

    fn check(&mut self, game: &Game, decisions: u64) {
        if let Err(err) = game.verify_tile_conservation() {
            self.tile_failures += 1;
            if self.first_failure.is_none() {
                self.first_failure = Some(ConservationFailure {
                    game_id: self.game_id.clone(),
                    seed: self.seed,
                    dealer: self.dealer,
                    decision: decisions,
                    kind: ConservationFailureKind::Tile,
                    detail: err.to_string(),
                });
            }
        }
        if let Err(err) = game.verify_ledger_conservation() {
            self.ledger_failures += 1;
            if self.first_failure.is_none() {
                self.first_failure = Some(ConservationFailure {
                    game_id: self.game_id.clone(),
                    seed: self.seed,
                    dealer: self.dealer,
                    decision: decisions,
                    kind: ConservationFailureKind::Ledger,
                    detail: err.to_string(),
                });
            }
        }
    }
}

/// Trusted runner owning `Game` and private `SeatAccess` bindings.
pub struct Runner {
    game: Game,
    mode: RunMode,
    seats: SeatMap<Controller>,
    access: SeatMap<SeatAccess>,
    limits: RunLimits,
    active_dispatches: BTreeMap<DispatchId, PendingDispatch>,
    window_opened_at: BTreeMap<(HandId, BranchId, WindowId), Duration>,
    obligation_attempts: HashMap<ObligationId, u32>,
    decisions_taken: u32,
}

impl Runner {
    /// Construct a new trusted runner and privately bind all seats.
    ///
    /// Restored games retain their committed decision count and per-obligation attempt counts
    /// (including buffered replies in an open simultaneous window) so safety limits cannot be
    /// bypassed by restoring mid-hand.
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

        let snapshot = game.snapshot();
        let mut attempted_causes: HashSet<DecisionKey> = HashSet::new();
        let mut committed_attempts: usize = 0;
        for event in &snapshot.events {
            if matches!(event.kind, EventKind::Attempted(_)) {
                committed_attempts += 1;
                if let Some(cause) = &event.cause {
                    attempted_causes.insert(cause.clone());
                }
            }
        }
        let buffered_replies = snapshot
            .pending_window
            .as_ref()
            .map_or(0, |w| w.submitted_replies.len());
        let decisions_taken = committed_attempts
            .saturating_add(buffered_replies)
            .min(u32::MAX as usize) as u32;

        let mut obligation_attempts: HashMap<ObligationId, u32> = HashMap::new();
        for event in &snapshot.events {
            if let EventKind::Violation(v) = &event.kind {
                if event
                    .cause
                    .as_ref()
                    .is_some_and(|c| attempted_causes.contains(c))
                {
                    *obligation_attempts.entry(v.obligation).or_insert(0) += 1;
                }
            }
        }
        if let Some(window) = &snapshot.pending_window {
            for (pending_key, pending_ob) in &window.pending_keys {
                let arrange_count = snapshot
                    .events
                    .iter()
                    .filter(|e| {
                        matches!(e.kind, EventKind::Attempted(Action::Arrange(_)))
                            && e.cause.as_ref().is_some_and(|c| {
                                c.hand == pending_key.hand
                                    && c.branch == pending_key.branch
                                    && c.window == pending_key.window
                                    && c.seat == pending_key.seat
                            })
                    })
                    .count();
                if arrange_count > 0 {
                    *obligation_attempts.entry(*pending_ob).or_insert(0) = obligation_attempts
                        .get(pending_ob)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(arrange_count.min(u32::MAX as usize) as u32);
                }
            }
        }

        let access = game.bind_seats();
        Ok(Self {
            game,
            mode,
            seats,
            access,
            limits,
            active_dispatches: BTreeMap::new(),
            window_opened_at: BTreeMap::new(),
            obligation_attempts,
            decisions_taken,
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

        if is_optional_claim_phase(phase) {
            self.window_opened_at
                .entry((key.hand, key.branch, key.window))
                .or_insert(now);
        }

        let id = DispatchId(NEXT_DISPATCH_ID.fetch_add(1, Ordering::Relaxed));

        self.active_dispatches.insert(
            id,
            PendingDispatch {
                meld_projection: match kind {
                    RequestKind::TreeSearch
                    | RequestKind::Policy {
                        discard_mode: DiscardMode::Pooled,
                        ..
                    } => Some(decision.meld_projection()),
                    _ => None,
                },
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

    fn window_opened_at_for(&self, pending: &PendingDispatch) -> Duration {
        self.window_opened_at
            .get(&(pending.key.hand, pending.key.branch, pending.key.window))
            .copied()
            .unwrap_or(pending.dispatched_at)
    }

    fn prune_window_deadlines(&mut self, status: &GameStatus) {
        match status {
            GameStatus::Finished(_) => self.window_opened_at.clear(),
            GameStatus::Waiting(keys) => {
                self.window_opened_at.retain(|&(h, b, w), _| {
                    keys.iter()
                        .any(|k| k.hand == h && k.branch == b && k.window == w)
                });
            }
        }
    }

    /// Submit a reply for an active dispatch.
    ///
    /// - Rejects stale/unknown dispatch IDs with [`RunError::StaleDispatch`].
    /// - Enforces [`RunLimits::bot_timeout`] without mutating [`Game`].
    /// - Enforces [`RunLimits::response_limit`] on optional claim windows by submitting explicit
    ///   `Command::Expire` (mapping to `Pass`) once the rules deadline has closed.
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

            if is_optional_claim_phase(pending.phase) {
                let window_elapsed = now.saturating_sub(self.window_opened_at_for(&pending));
                if window_elapsed > self.limits.response_limit {
                    if self.decisions_taken >= self.limits.max_decisions_per_game {
                        return Err(RunError::NoProgress);
                    }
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
                    self.decisions_taken += 1;
                    self.prune_window_deadlines(&transition.status);
                    return Ok(transition);
                }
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
                action: match pending.meld_projection {
                    Some(projection) => projection.restore(action)?,
                    None => action,
                },
            },
        )?;
        self.decisions_taken += 1;
        self.prune_window_deadlines(&transition.status);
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
        self.prune_window_deadlines(&transition.status);
        Ok(transition)
    }

    /// Check all active bot dispatches against [`RunLimits::bot_timeout`] and
    /// [`RunLimits::response_limit`].
    ///
    /// - If any bot dispatch has exceeded `bot_timeout`, deterministically invalidates the earliest
    ///   timed-out dispatch and returns [`RunError::BotDecisionTimeout`] without mutating [`Game`].
    /// - Otherwise, if any bot optional-claim dispatch (`Phase::DiscardClaims` / `Phase::RobKong`)
    ///   has exceeded `response_limit`, expires those dispatches in deterministic order via
    ///   `Command::Expire` (mapping to `Pass`) and returns `Ok(())`.
    pub fn check_progress(&mut self, now: Duration) -> Result<(), RunError> {
        let watchdog_expired = self
            .active_dispatches
            .iter()
            .filter(|(_, pending)| {
                matches!(pending.controller, Controller::Bot(_))
                    && now.saturating_sub(pending.dispatched_at) > self.limits.bot_timeout
            })
            .min_by_key(|(&id, pending)| (pending.dispatched_at, id))
            .map(|(&id, _)| id);

        if let Some(id) = watchdog_expired {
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

        let response_expired: Vec<DispatchId> = self
            .active_dispatches
            .iter()
            .filter(|(_, pending)| {
                matches!(pending.controller, Controller::Bot(_))
                    && is_optional_claim_phase(pending.phase)
                    && now.saturating_sub(self.window_opened_at_for(pending))
                        > self.limits.response_limit
            })
            .map(|(&id, _)| id)
            .collect();

        for id in response_expired {
            if let Some(pending) = self.active_dispatches.remove(&id) {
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
                self.prune_window_deadlines(&transition.status);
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

    fn validate_bot_only_seats(
        &self,
        bot_seat_check: impl Fn(SeatId) -> bool,
        len: usize,
    ) -> Result<(), RunError> {
        let seat_count = self.game.ruleset().seat_count();
        if len != seat_count.as_usize()
            || !seat_count
                .seats()
                .all(|s| bot_seat_check(s) && matches!(self.seats.get(s), Some(Controller::Bot(_))))
        {
            return Err(RunError::InvalidSeats);
        }
        Ok(())
    }

    fn run_bot_game_with<S, FKind, FChoose, FBeat>(
        &mut self,
        state: &mut S,
        clock: &dyn Clock,
        verify_every_step: bool,
        mut request_kind_for: FKind,
        mut choose_action: FChoose,
        mut on_decision: FBeat,
    ) -> Result<GameRunSummary, RunError>
    where
        FKind: FnMut(&S, SeatId) -> Result<RequestKind, RunError>,
        FChoose: FnMut(&mut S, &mut Self, &Dispatch, &dyn Clock) -> Result<Action, RunError>,
        FBeat: FnMut(u64),
    {
        let seat_count = self.game.ruleset().seat_count();
        let initial_snapshot = self.game.snapshot();
        let seed = self.game.full_record().deal_seed().map(|r| r.seed);
        let mut conservation = ConservationTracker::new(
            initial_snapshot.game_id.clone(),
            seed,
            initial_snapshot.dealer,
        );

        let mut seat_wins: SeatMap<u64> = seat_count.seats().map(|s| (s, 0)).collect();
        for event in &initial_snapshot.events {
            if let EventKind::Won { seat, .. } = event.kind {
                if let Some(count) = seat_wins.get_mut(seat) {
                    *count += 1;
                }
            }
        }

        let mut decisions: u64 = 0;

        loop {
            match self.game.status() {
                GameStatus::Finished(result) => {
                    if !verify_every_step {
                        conservation.check(&self.game, decisions);
                    }
                    return Ok(GameRunSummary {
                        result,
                        decisions,
                        seat_wins,
                        tile_conservation_failures: conservation.tile_failures,
                        ledger_conservation_failures: conservation.ledger_failures,
                        first_conservation_failure: conservation.first_failure,
                    });
                }
                GameStatus::Waiting(keys) => {
                    if keys.is_empty() {
                        return Err(RunError::NoProgress);
                    }
                    for key in keys {
                        let kind = request_kind_for(state, key.seat)?;
                        let start = clock.now();
                        let dispatch = self.dispatch_with_kind(key, kind, start)?;
                        let action = match choose_action(state, self, &dispatch, clock) {
                            Ok(action) => action,
                            Err(err) => {
                                // Ensure no orphaned dispatch remains active if bot invocation fails.
                                self.active_dispatches.remove(&dispatch.id);
                                return Err(err);
                            }
                        };
                        let end = clock.now();
                        let transition = self.reply(dispatch.id, action, end)?;
                        decisions += 1;
                        on_decision(decisions);

                        for event in &transition.events {
                            if let EventKind::Won { seat, .. } = event.kind {
                                if let Some(count) = seat_wins.get_mut(seat) {
                                    *count += 1;
                                }
                            }
                        }

                        if verify_every_step {
                            conservation.check(&self.game, decisions);
                        }

                        if matches!(transition.status, GameStatus::Finished(_)) {
                            break;
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn run_bot_game_with_heartbeat<FBeat>(
        &mut self,
        bots: &SeatMap<SeatBot>,
        clock: &dyn Clock,
        verify_every_step: bool,
        on_decision: FBeat,
    ) -> Result<GameRunSummary, RunError>
    where
        FBeat: FnMut(u64),
    {
        self.validate_bot_only_seats(|s| bots.contains_key(s), bots.len())?;
        let mut bots_ref = bots;
        self.run_bot_game_with(
            &mut bots_ref,
            clock,
            verify_every_step,
            |bots, seat| {
                bots.get(seat)
                    .map(SeatBot::request_kind)
                    .ok_or(RunError::InvalidSeats)
            },
            |bots, _runner, dispatch, _clock| {
                let bot = bots.get(dispatch.key.seat).ok_or(RunError::InvalidSeats)?;
                bot.choose_request(&dispatch.request)
                    .map_err(RunError::BotFailed)
            },
            on_decision,
        )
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
        self.run_bot_game_with_heartbeat(bots, clock, verify_every_step, |_| {})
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
        self.validate_bot_only_seats(|s| bots.contains_key(s), bots.len())?;
        self.run_bot_game_with(
            &mut bots,
            clock,
            verify_every_step,
            |bots, seat| {
                bots.get(seat)
                    .map(SeatBot::request_kind)
                    .ok_or(RunError::InvalidSeats)
            },
            |bots, runner, dispatch, clock| {
                let seat = dispatch.key.seat;
                let seat_bot = bots.remove(seat).ok_or(RunError::InvalidSeats)?;
                let request = dispatch.request.clone();

                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let result = seat_bot.choose_request(&request);
                    let _ = tx.send((seat_bot, result));
                });

                match rx.recv_timeout(runner.limits.bot_timeout) {
                    Ok((seat_bot, result)) => {
                        bots.insert(seat, seat_bot);
                        result.map_err(RunError::BotFailed)
                    }
                    Err(
                        std::sync::mpsc::RecvTimeoutError::Timeout
                        | std::sync::mpsc::RecvTimeoutError::Disconnected,
                    ) => {
                        drop(rx);
                        let end = clock.now();
                        let pending = runner
                            .active_dispatches
                            .remove(&dispatch.id)
                            .ok_or(RunError::StaleDispatch)?;
                        let bot_id = match pending.controller {
                            Controller::Bot(b) => Some(b),
                            Controller::Human => None,
                        };
                        let elapsed = end
                            .saturating_sub(pending.dispatched_at)
                            .max(runner.limits.bot_timeout);
                        Err(RunError::BotDecisionTimeout(TimeoutInfo {
                            seat: pending.seat,
                            phase: pending.phase,
                            dispatch_id: dispatch.id,
                            decision_key: pending.key,
                            bot_id,
                            elapsed,
                            limit: runner.limits.bot_timeout,
                        }))
                    }
                }
            },
            |_| {},
        )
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
            dealer_streak: 0,
            honba: 0,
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
