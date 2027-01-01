//! Trusted game runner, dispatch lifecycle, watchdog enforcement, and bot-game driver.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
    #[error("batch worker {worker_idx} panicked (preset={preset}, matchup={matchup}): {message}")]
    BatchWorkerPanicked {
        preset: String,
        matchup: String,
        worker_idx: usize,
        message: String,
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
    deadline: Option<(Duration, Deadline)>,
}

#[derive(Debug, Clone, Copy)]
enum Deadline {
    Watchdog,
    Response,
}

struct WorkerReply {
    seat: SeatId,
    id: DispatchId,
    finished: Instant,
    action: Option<Result<Action, BotError>>,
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
    window_deadlines: BTreeMap<(HandId, BranchId, WindowId), Duration>,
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
        // Checkpoint events already include replies buffered in the open window.
        let mut decisions_taken = 0u32;
        for event in &snapshot.events {
            if let EventKind::Attempted(_) = event.kind {
                if let Some(cause) = &event.cause {
                    attempted_causes.insert(cause.clone());
                }
            } else if !matches!(event.kind, EventKind::Expired(_)) {
                continue;
            }
            decisions_taken = decisions_taken.saturating_add(1);
        }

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
                        .saturating_add(u32::try_from(arrange_count).unwrap_or(u32::MAX));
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
            window_deadlines: BTreeMap::new(),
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
            } => Request::Policy(build_policy_input(&decision, discard_mode, arrangements)),
            RequestKind::DrawDiscard => Request::DrawDiscard(build_draw_discard_input(&decision)),
            RequestKind::TreeSearch => Request::TreeSearch(build_tree_search_input(&decision)),
        };

        // Invalidate any prior uncommitted dispatch for the same decision key.
        self.active_dispatches.retain(|_, p| p.key != key);

        let response_deadline = is_optional_claim_phase(phase).then(|| {
            *self
                .window_deadlines
                .entry((key.hand, key.branch, key.window))
                .or_insert_with(|| now.saturating_add(self.limits.response_limit))
        });
        let deadline = matches!(controller, Controller::Bot(_)).then(|| {
            let watchdog = now.saturating_add(self.limits.bot_timeout);
            match response_deadline {
                Some(response) if response < watchdog => (response, Deadline::Response),
                _ => (watchdog, Deadline::Watchdog),
            }
        });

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
                    RequestKind::Human
                    | RequestKind::Policy {
                        discard_mode: DiscardMode::OrderedBySeat,
                        ..
                    }
                    | RequestKind::DrawDiscard => None,
                },
                key: key.clone(),
                obligation,
                phase,
                seat: key.seat,
                controller: controller.clone(),
                dispatched_at: now,
                deadline,
            },
        );

        Ok(Dispatch {
            id,
            key,
            controller,
            request,
        })
    }

    fn prune_window_deadlines(&mut self, status: &GameStatus) {
        match status {
            GameStatus::Finished(_) => self.window_deadlines.clear(),
            GameStatus::Waiting(keys) => {
                self.window_deadlines.retain(|&(h, b, w), _| {
                    keys.iter()
                        .any(|k| k.hand == h && k.branch == b && k.window == w)
                });
            }
        }
    }

    /// Submit a reply, enforcing the earlier of the optional response deadline and
    /// the bot watchdog. A watchdog timeout leaves the game untouched.
    pub fn reply(
        &mut self,
        id: DispatchId,
        action: Action,
        now: Duration,
    ) -> Result<Transition, RunError> {
        let pending = self
            .active_dispatches
            .get(&id)
            .ok_or(RunError::StaleDispatch)?;
        if let Some((at, deadline)) = pending.deadline {
            if now >= at {
                return self.handle_deadline(id, deadline, now);
            }
        }
        self.submit_decision(id, Some(action))
    }

    /// Submit a rules-deadline expiration (`Command::Expire`) for an active dispatch.
    ///
    /// On a required discard turn, records `漏打` once per obligation and keeps the discard due.
    /// On an optional claim window, expires as `Pass`.
    pub fn expire(&mut self, id: DispatchId) -> Result<Transition, RunError> {
        self.submit_decision(id, None)
    }

    fn submit_decision(
        &mut self,
        id: DispatchId,
        action: Option<Action>,
    ) -> Result<Transition, RunError> {
        let pending = self
            .active_dispatches
            .remove(&id)
            .ok_or(RunError::StaleDispatch)?;
        if self.decisions_taken >= self.limits.max_decisions_per_game {
            return Err(RunError::NoProgress);
        }

        let command = if let Some(action) = action {
            let attempts = self
                .obligation_attempts
                .entry(pending.obligation)
                .or_default();
            if *attempts >= self.limits.max_attempts_per_obligation {
                return Err(RunError::NoProgress);
            }
            *attempts += 1;
            Command::Attempt {
                key: pending.key,
                action: match pending.meld_projection {
                    Some(projection) => projection.restore(action)?,
                    None => action,
                },
            }
        } else {
            Command::Expire {
                key: pending.key,
                obligation: pending.obligation,
            }
        };
        let access = self
            .access
            .get(pending.seat)
            .ok_or(RunError::InvalidSeats)?;
        let transition = self.game.submit(access, command)?;
        self.decisions_taken += 1;
        self.prune_window_deadlines(&transition.status);
        Ok(transition)
    }

    fn handle_deadline(
        &mut self,
        id: DispatchId,
        deadline: Deadline,
        now: Duration,
    ) -> Result<Transition, RunError> {
        if matches!(deadline, Deadline::Response) {
            return self.expire(id);
        }
        let pending = self
            .active_dispatches
            .remove(&id)
            .ok_or(RunError::StaleDispatch)?;
        let bot_id = match pending.controller {
            Controller::Bot(bot_id) => Some(bot_id),
            Controller::Human => None,
        };
        Err(RunError::BotDecisionTimeout(TimeoutInfo {
            seat: pending.seat,
            phase: pending.phase,
            dispatch_id: id,
            decision_key: pending.key,
            bot_id,
            elapsed: now
                .saturating_sub(pending.dispatched_at)
                .max(self.limits.bot_timeout),
            limit: self.limits.bot_timeout,
        }))
    }

    /// Process due bot deadlines in time order, breaking ties by dispatch ID.
    /// Stop at the first watchdog failure, leaving its game decision pending.
    pub fn check_progress(&mut self, now: Duration) -> Result<(), RunError> {
        while let Some((_, id, deadline)) = self
            .active_dispatches
            .iter()
            .filter_map(|(&id, pending)| {
                let (at, deadline) = pending.deadline?;
                (now >= at).then_some((at, id, deadline))
            })
            .min_by_key(|&(at, id, _)| (at, id))
        {
            self.handle_deadline(id, deadline, now)?;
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

    fn run_bot_game_with(
        &mut self,
        verify_every_step: bool,
        mut drive_next: impl FnMut(&mut Self, Vec<DecisionKey>) -> Result<Transition, RunError>,
        mut on_decision: impl FnMut(u64),
    ) -> Result<GameRunSummary, RunError> {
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

        let mut status = self.game.status();
        loop {
            match status {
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
                    let transition = drive_next(self, keys)?;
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
                    status = transition.status;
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
        self.run_bot_game_with(
            verify_every_step,
            |runner, keys| {
                let key = keys.into_iter().next().ok_or(RunError::NoProgress)?;
                let bot = bots.get(key.seat).ok_or(RunError::InvalidSeats)?;
                let dispatch = runner.dispatch_with_kind(key, bot.request_kind(), clock.now())?;
                let action = bot.choose_request(&dispatch.request).inspect_err(|_| {
                    runner.active_dispatches.remove(&dispatch.id);
                })?;
                runner.reply(dispatch.id, action, clock.now())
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
    /// Each seat owns a worker. Optional claims share a response window and are sent
    /// before waiting for any reply. Dispatch IDs isolate late results from later turns.
    /// A watchdog failure or worker disconnect preserves the pending game decision.
    pub fn run_bot_game_supervised(
        &mut self,
        bots: SeatMap<SeatBot>,
        clock: &dyn Clock,
        verify_every_step: bool,
    ) -> Result<GameRunSummary, RunError> {
        self.validate_bot_only_seats(|s| bots.contains_key(s), bots.len())?;
        let (replies, inbox) = mpsc::channel();
        let workers = bots.map_values(|seat, bot| {
            let kind = bot.request_kind();
            let (tx, rx) = mpsc::channel::<(DispatchId, Request)>();
            let replies = replies.clone();
            std::thread::spawn(move || {
                for (id, request) in rx {
                    // Other workers keep the inbox open, so report this seat's exit.
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "Report a panicking worker's exit while sibling senders keep the inbox open"
                    )]
                    let action = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        bot.choose_request(&request)
                    }));
                    let failed = action.is_err();
                    let reply = WorkerReply {
                        seat,
                        id,
                        finished: Instant::now(),
                        action: action.ok(),
                    };
                    if replies.send(reply).is_err() || failed {
                        break;
                    }
                }
            });
            (kind, tx)
        });
        drop(replies);

        let mut pending = Vec::new();
        let mut disconnected = HashSet::new();
        let result = self.run_bot_game_with(
            verify_every_step,
            |runner, keys| {
                if pending.is_empty() {
                    for key in keys {
                        let (kind, worker) = workers.get(key.seat).ok_or(RunError::InvalidSeats)?;
                        let dispatch = runner.dispatch_with_kind(key, *kind, clock.now())?;
                        let id = dispatch.id;
                        pending.push(id);
                        let decision = &runner.active_dispatches[&id];
                        let (at, _) = decision.deadline.ok_or(RunError::InvalidSeats)?;
                        if disconnected.contains(&decision.seat)
                            || (clock.now() < at && worker.send((id, dispatch.request)).is_err())
                        {
                            disconnected.insert(decision.seat);
                            return runner.handle_deadline(id, Deadline::Watchdog, clock.now());
                        }
                        if !is_optional_claim_phase(decision.phase) {
                            break;
                        }
                    }
                }

                let (id, transition) =
                    runner.wait_for_worker(&pending, &inbox, &mut disconnected, clock)?;
                pending.retain(|&other| other != id);
                Ok(transition)
            },
            |_| {},
        );
        // A failed dispatch aborts this run, including its unanswered siblings.
        for id in pending {
            self.active_dispatches.remove(&id);
        }
        result
    }

    fn wait_for_worker(
        &mut self,
        pending: &[DispatchId],
        inbox: &mpsc::Receiver<WorkerReply>,
        disconnected: &mut HashSet<SeatId>,
        clock: &dyn Clock,
    ) -> Result<(DispatchId, Transition), RunError> {
        let (at, first, deadline) = pending
            .iter()
            .filter_map(|&id| {
                let (at, deadline) = self.active_dispatches[&id].deadline?;
                Some((at, id, deadline))
            })
            .min_by_key(|&(at, id, _)| (at, id))
            .ok_or(RunError::NoProgress)?;

        loop {
            let waiting_since = Instant::now();
            let now = clock.now();
            let reply = match inbox.recv_timeout(at.saturating_sub(now)) {
                Ok(reply) => reply,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Ok((first, self.handle_deadline(first, deadline, clock.now())?));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Ok((
                        first,
                        self.handle_deadline(first, Deadline::Watchdog, clock.now())?,
                    ));
                }
            };
            // A reply may already have been queued while we committed another seat's action.
            let received = if reply.finished < waiting_since {
                now.saturating_sub(waiting_since.duration_since(reply.finished))
            } else {
                clock.now()
            };
            // A late action belongs only to its dispatch, but a panic also strands
            // any newer decision queued for the same worker.
            if reply.action.is_none() {
                disconnected.insert(reply.seat);
            }
            let id = if pending.contains(&reply.id) {
                reply.id
            } else if reply.action.is_none() {
                let Some(&id) = pending
                    .iter()
                    .find(|id| self.active_dispatches[id].seat == reply.seat)
                else {
                    continue;
                };
                id
            } else {
                continue;
            };
            if received >= at {
                return Ok((first, self.handle_deadline(first, deadline, received)?));
            }
            let transition = match reply.action {
                Some(action) => self.reply(id, action?, received)?,
                None => self.handle_deadline(id, Deadline::Watchdog, received)?,
            };
            return Ok((id, transition));
        }
    }
}

#[cfg(test)]
mod tests {

    use mahjong_rules_core::resolve_ruleset;
    use mahjong_rules_presets::sichuan_xuezhan;
    use mahjong_types::{BotId, GameConfig, NativeScore, SortPlan, StartingSeat};

    use super::*;
    use crate::controller::{DrawDiscardBot, FaultInjectingBot, FaultMode};
    use crate::watchdog::{FakeClock, MonotonicClock};

    fn test_runner(limits: RunLimits) -> Runner {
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

        let seats: SeatMap<Controller> = seat_count
            .seats()
            .map(|s| (s, Controller::Bot(BotId::new(format!("bot_{}", s.0)))))
            .collect();

        Runner::new(game, RunMode::EngineTest, seats, limits).expect("runner")
    }

    fn first_claim_window(limits: RunLimits) -> (Runner, Vec<DecisionKey>) {
        let mut runner = test_runner(limits);
        let bot = SeatBot::draw_discard(DrawDiscardBot::new());
        loop {
            let GameStatus::Waiting(keys) = runner.game().status() else {
                panic!("expected a claim window");
            };
            if runner.game().snapshot().phase == Phase::DiscardClaims {
                return (runner, keys);
            }
            for key in keys {
                let d = runner.dispatch(key, Duration::ZERO).unwrap();
                let action = bot.choose_request(&d.request).unwrap();
                runner.reply(d.id, action, Duration::ZERO).unwrap();
            }
        }
    }

    #[test]
    fn retry_keeps_the_original_window_deadline_on_poll_and_reply() {
        for poll in [true, false] {
            let (mut runner, keys) = first_claim_window(RunLimits {
                bot_timeout: Duration::from_millis(60),
                response_limit: Duration::from_millis(100),
                ..RunLimits::default()
            });
            let key = keys[0].clone();
            let first = runner.dispatch(key.clone(), Duration::ZERO).unwrap();
            let late = Duration::from_millis(200);
            let before = runner.game().snapshot();
            assert!(matches!(
                runner.reply(first.id, Action::Pass, late),
                Err(RunError::BotDecisionTimeout(_))
            ));
            assert_eq!(runner.game().snapshot(), before);

            // The watchdog starts over on retry. The shared window has already closed.
            let retry = runner.retry(key.clone(), late).unwrap();
            let after_both = late + Duration::from_millis(70);
            if poll {
                runner.check_progress(after_both).unwrap();
            } else {
                runner.reply(retry.id, Action::Pass, after_both).unwrap();
            }
            assert_eq!(
                runner.game().status(),
                GameStatus::Waiting(keys[1..].to_vec())
            );
            assert!(
                runner
                    .game()
                    .snapshot()
                    .events
                    .iter()
                    .any(|e| e.cause.as_ref() == Some(&key)
                        && matches!(e.kind, EventKind::Expired(_)))
            );
            assert_eq!(
                runner.reply(retry.id, Action::Pass, after_both),
                Err(RunError::StaleDispatch)
            );
        }
    }

    #[test]
    fn explicit_expiry_and_polling_share_the_last_decision() {
        let (mut runner, keys) = first_claim_window(RunLimits::default());
        runner.limits.max_decisions_per_game = runner.decisions_taken + 1;
        let first = runner.dispatch(keys[0].clone(), Duration::ZERO).unwrap();
        let second = runner.dispatch(keys[1].clone(), Duration::ZERO).unwrap();
        runner.expire(first.id).unwrap();
        let after_first = runner.game().snapshot();
        assert_eq!(
            runner.check_progress(Duration::from_secs(1)),
            Err(RunError::NoProgress)
        );
        let retry = runner.retry(second.key, Duration::from_secs(1)).unwrap();
        assert_eq!(runner.expire(retry.id), Err(RunError::NoProgress));
        assert_eq!(runner.game().snapshot(), after_first);
    }

    #[test]
    fn supervised_expiry_discards_the_late_action_and_reuses_the_seat() {
        let (mut runner, keys) = first_claim_window(RunLimits {
            response_limit: Duration::from_millis(10),
            ..RunLimits::default()
        });
        let first = &keys[0];
        assert_eq!(first.seat, SeatId::SOUTH);
        runner.limits.max_decisions_per_game = runner.decisions_taken + keys.len() as u32 + 1;
        let bots = runner
            .game()
            .ruleset()
            .seat_count()
            .seats()
            .map(|seat| {
                let bot = if seat == first.seat {
                    SeatBot::draw_discard(FaultInjectingBot::new(
                        DrawDiscardBot::new(),
                        FaultMode::Sleep(Duration::from_millis(60)),
                        0,
                    ))
                } else {
                    SeatBot::draw_discard(DrawDiscardBot::new())
                };
                (seat, bot)
            })
            .collect();
        let result = runner.run_bot_game_supervised(bots, &MonotonicClock::new(), false);
        assert_eq!(result, Err(RunError::NoProgress));
        let snapshot = runner.game().snapshot();
        assert!(snapshot
            .events
            .iter()
            .any(|e| e.cause.as_ref() == Some(first) && matches!(e.kind, EventKind::Expired(_))));
        assert!(snapshot.events.iter().any(|e| e
            .cause
            .as_ref()
            .is_some_and(|key| key.seat == first.seat)
            && matches!(e.kind, EventKind::Attempted(Action::Draw))));
    }

    #[test]
    fn panic_after_expiry_preserves_the_seats_queued_claim_or_draw() {
        for (seat, phase) in [
            (SeatId::WEST, Phase::DiscardClaims),
            (SeatId::SOUTH, Phase::Draw),
        ] {
            let (mut runner, keys) = first_claim_window(RunLimits::default());
            let mut expired = None;
            for key in keys {
                let d = runner.dispatch(key, Duration::ZERO).unwrap();
                if d.key.seat == seat {
                    runner.expire(d.id).unwrap();
                    expired = Some(d.id);
                } else {
                    runner.reply(d.id, Action::Pass, Duration::ZERO).unwrap();
                }
            }
            let clock = FakeClock::new(runner.limits.response_limit);
            let bot = SeatBot::draw_discard(DrawDiscardBot::new());
            let queued = loop {
                let GameStatus::Waiting(keys) = runner.game().status() else {
                    panic!("expected another decision for {seat:?}");
                };
                if let Some(key) = keys.iter().find(|key| key.seat == seat) {
                    break runner.dispatch(key.clone(), clock.now()).unwrap();
                }
                let d = runner.dispatch(keys[0].clone(), clock.now()).unwrap();
                let action = bot.choose_request(&d.request).unwrap();
                runner.reply(d.id, action, clock.now()).unwrap();
            };
            let before = runner.game().snapshot();
            assert_eq!(before.phase, phase);

            // Deliver the panic only after the next request has been queued.
            let (tx, inbox) = mpsc::channel();
            tx.send(WorkerReply {
                seat,
                id: expired.unwrap(),
                finished: Instant::now(),
                action: None,
            })
            .unwrap();
            let mut disconnected = HashSet::new();
            let result = runner.wait_for_worker(&[queued.id], &inbox, &mut disconnected, &clock);
            let Err(RunError::BotDecisionTimeout(info)) = result else {
                panic!("expected worker failure, got {result:?}");
            };
            assert_eq!(info.dispatch_id, queued.id);
            assert_eq!(info.decision_key, queued.key);
            assert!(disconnected.contains(&seat));
            assert_eq!(runner.game().snapshot(), before);
        }
    }

    #[test]
    fn late_worker_panic_expires_only_the_due_claim_before_the_next_turn() {
        struct LatePanic(FakeClock);

        impl crate::controller::Bot<DrawDiscardInput> for LatePanic {
            fn choose(&self, _: &DrawDiscardInput) -> Result<Action, BotError> {
                self.0.advance(Duration::from_secs(1));
                panic!("claim worker exited");
            }
        }

        let (mut runner, keys) = first_claim_window(RunLimits::default());
        let clock = FakeClock::default();
        // Leave South as the only respondent, so its failure arrives after the
        // response deadline but before the runner has dispatched South's draw.
        for key in keys.into_iter().filter(|key| key.seat != SeatId::SOUTH) {
            let d = runner.dispatch(key, clock.now()).unwrap();
            runner.reply(d.id, Action::Pass, clock.now()).unwrap();
        }
        let bots = runner.seats.clone().map_values(|seat, _| {
            if seat == SeatId::SOUTH {
                SeatBot::draw_discard(LatePanic(clock.clone()))
            } else {
                SeatBot::draw_discard(DrawDiscardBot::new())
            }
        });
        let result = runner.run_bot_game_supervised(bots, &clock, false);
        let Err(RunError::BotDecisionTimeout(info)) = result else {
            panic!("expected worker failure, got {result:?}");
        };
        assert_eq!(info.seat, SeatId::SOUTH);
        assert_eq!(info.phase, Phase::Draw);
        assert_eq!(
            runner.game().status(),
            GameStatus::Waiting(vec![info.decision_key])
        );
        assert_eq!(
            runner
                .game()
                .snapshot()
                .events
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Expired(_)))
                .count(),
            1
        );
    }

    #[test]
    fn failed_claim_worker_cancels_sibling_watchdogs_without_expiring_claims() {
        let (mut runner, keys) = first_claim_window(RunLimits {
            bot_timeout: Duration::from_millis(300),
            response_limit: Duration::from_secs(1),
            ..RunLimits::default()
        });
        let before = runner.game().snapshot();
        let bots = runner
            .game()
            .ruleset()
            .seat_count()
            .seats()
            .map(|seat| {
                let bot = if seat == keys[1].seat {
                    SeatBot::scripted(crate::controller::ScriptedBot::new([]))
                } else {
                    SeatBot::draw_discard(FaultInjectingBot::new(
                        DrawDiscardBot::new(),
                        FaultMode::Sleep(Duration::from_millis(500)),
                        0,
                    ))
                };
                (seat, bot)
            })
            .collect();

        assert_eq!(
            runner.run_bot_game_supervised(bots, &MonotonicClock::new(), false),
            Err(RunError::BotFailed(BotError::NoLegalAction))
        );
        runner.check_progress(Duration::from_secs(2)).unwrap();
        assert_eq!(runner.game().snapshot(), before);
    }

    #[test]
    fn supervised_watchdog_preempts_blocking_bot_without_mutating_game() {
        let mut runner = test_runner(RunLimits {
            bot_timeout: Duration::from_millis(20),
            ..RunLimits::default()
        });
        let seat_count = runner.game().ruleset().seat_count();
        let status_before = runner.game().status();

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
