//! Batched headless bot-vs-bot simulation and matchup statistics.

use std::fmt;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use mahjong_core::Game;
use mahjong_types::{
    BotId, ExactRatio, GameConfig, GameId, NativeScore, ResolvedRuleset, SeatCount, SeatId,
    SeatMap, ShuffleSeed, SortPlan, StartingSeat,
};
use serde::{Deserialize, Serialize};

use crate::controller::{Controller, DrawDiscardBot, SeatBot, TreeSearchBot};
use crate::runner::{ConservationFailure, GameRunSummary, RunError, RunMode, Runner};
use crate::watchdog::{MonotonicClock, RunLimits};

/// Maximum number of games accepted by a single batch invocation.
pub const MAX_BATCH_GAMES: usize = 1_000_000;

/// Standard headless bot matchup configurations.
///
/// Seat assignment convention:
/// - `FourDrawDiscard`: all seats run [`DrawDiscardBot::new()`] (pure 摸啥打啥).
/// - `FourTreeSearch`: all seats run [`TreeSearchBot::new(ruleset)`].
/// - `OneTreeSearchVsThreeDrawDiscard`: **Seat 0** runs [`TreeSearchBot::new(ruleset)`],
///   and **Seats 1..N** run [`DrawDiscardBot::new()`].
///
/// Dealer rotates across games as `SeatId((game_idx % seat_count) as u8)`, giving equal
/// dealer-seat assignments over complete table cycles (`num_games % seat_count == 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatchupConfig {
    FourDrawDiscard,
    FourTreeSearch,
    OneTreeSearchVsThreeDrawDiscard,
}

impl MatchupConfig {
    /// Format this matchup for a concrete table [`SeatCount`].
    fn label(self, seat_count: SeatCount) -> String {
        let seats = seat_count.as_u8();
        match self {
            Self::FourDrawDiscard => format!("{seats}x DrawDiscard"),
            Self::FourTreeSearch => format!("{seats}x TreeSearch"),
            Self::OneTreeSearchVsThreeDrawDiscard => {
                format!("1x TreeSearch vs {}x DrawDiscard", seats.saturating_sub(1))
            }
        }
    }
}

impl fmt::Display for MatchupConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label(SeatCount::Four))
    }
}

/// Seat-count-aware matchup descriptor carried by [`BatchStats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BatchMatchup {
    pub config: MatchupConfig,
    pub seat_count: SeatCount,
}

impl BatchMatchup {
    const fn new(config: MatchupConfig, seat_count: SeatCount) -> Self {
        Self { config, seat_count }
    }
}

impl PartialEq<MatchupConfig> for BatchMatchup {
    fn eq(&self, other: &MatchupConfig) -> bool {
        self.config == *other
    }
}

impl fmt::Display for BatchMatchup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.config.label(self.seat_count))
    }
}

/// Aggregated statistics for a completed batch of headless bot games.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchStats {
    pub config: BatchMatchup,
    pub games_completed: usize,
    pub total_decisions: u64,
    pub elapsed_secs: f64,
    pub games_per_sec: f64,
    pub decisions_per_sec: f64,
    pub seat_wins: SeatMap<u64>,
    pub seat_net_beans: SeatMap<ExactRatio>,
    pub tile_conservation_failures: usize,
    pub ledger_conservation_failures: usize,
    pub first_conservation_failure: Option<ConservationFailure>,
}

struct WorkerAccum {
    games_completed: usize,
    total_decisions: u64,
    seat_wins: SeatMap<u64>,
    seat_net_beans: SeatMap<ExactRatio>,
    tile_conservation_failures: usize,
    ledger_conservation_failures: usize,
    first_conservation_failure: Option<ConservationFailure>,
}

impl WorkerAccum {
    fn new(seat_count: SeatCount) -> Self {
        Self {
            games_completed: 0,
            total_decisions: 0,
            seat_wins: seat_count.seats().map(|s| (s, 0)).collect(),
            seat_net_beans: seat_count.seats().map(|s| (s, ExactRatio::ZERO)).collect(),
            tile_conservation_failures: 0,
            ledger_conservation_failures: 0,
            first_conservation_failure: None,
        }
    }

    fn record(&mut self, summary: GameRunSummary) {
        self.games_completed += 1;
        self.total_decisions += summary.decisions;
        self.tile_conservation_failures += summary.tile_conservation_failures;
        self.ledger_conservation_failures += summary.ledger_conservation_failures;
        if self.first_conservation_failure.is_none() {
            self.first_conservation_failure = summary.first_conservation_failure;
        }

        self.add_scores(&summary.seat_wins, &summary.result.net_beans);
    }

    fn merge(&mut self, other: WorkerAccum) {
        self.games_completed += other.games_completed;
        self.total_decisions += other.total_decisions;
        self.tile_conservation_failures += other.tile_conservation_failures;
        self.ledger_conservation_failures += other.ledger_conservation_failures;
        if self.first_conservation_failure.is_none() {
            self.first_conservation_failure = other.first_conservation_failure;
        }

        self.add_scores(&other.seat_wins, &other.seat_net_beans);
    }

    fn add_scores(&mut self, wins: &SeatMap<u64>, beans: &SeatMap<ExactRatio>) {
        for (seat, total) in self.seat_wins.iter_mut() {
            if let Some(&count) = wins.get(seat) {
                *total += count;
            }
        }
        for (seat, total) in self.seat_net_beans.iter_mut() {
            if let Some(&amount) = beans.get(seat) {
                *total += amount;
            }
        }
    }

    fn into_stats(self, matchup: BatchMatchup, elapsed_secs: f64) -> BatchStats {
        let games_per_sec = if elapsed_secs > 0.0 {
            self.games_completed as f64 / elapsed_secs
        } else {
            0.0
        };
        let decisions_per_sec = if elapsed_secs > 0.0 {
            self.total_decisions as f64 / elapsed_secs
        } else {
            0.0
        };

        BatchStats {
            config: matchup,
            games_completed: self.games_completed,
            total_decisions: self.total_decisions,
            elapsed_secs,
            games_per_sec,
            decisions_per_sec,
            seat_wins: self.seat_wins,
            seat_net_beans: self.seat_net_beans,
            tile_conservation_failures: self.tile_conservation_failures,
            ledger_conservation_failures: self.ledger_conservation_failures,
            first_conservation_failure: self.first_conservation_failure,
        }
    }
}

struct WorkerHeartbeat {
    last_beat_nanos: AtomicU64,
    current_game_idx: AtomicUsize,
    finished: AtomicBool,
}

impl WorkerHeartbeat {
    fn new(start_idx: usize) -> Self {
        Self {
            last_beat_nanos: AtomicU64::new(0),
            current_game_idx: AtomicUsize::new(start_idx),
            finished: AtomicBool::new(false),
        }
    }

    #[inline]
    fn beat(&self, origin: Instant, game_idx: usize) {
        let nanos = u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.current_game_idx.store(game_idx, Ordering::Relaxed);
        self.last_beat_nanos.store(nanos, Ordering::Relaxed);
    }

    #[inline]
    fn idle_duration(&self, origin: Instant) -> Duration {
        let now_nanos = u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let last_nanos = self.last_beat_nanos.load(Ordering::Relaxed);
        Duration::from_nanos(now_nanos.saturating_sub(last_nanos))
    }
}

fn validate_batch_size(num_games: usize) -> Result<(), RunError> {
    if num_games > MAX_BATCH_GAMES {
        return Err(RunError::InvalidBatchSize {
            requested: num_games,
            max: MAX_BATCH_GAMES,
        });
    }
    Ok(())
}

/// Run `num_games` deterministic bot-vs-bot games for `ruleset` and `config` in parallel
/// across available CPU cores, aggregating results in deterministic `0..num_games` order
/// and enforcing [`RunLimits::default()`] watchdog supervision over stalled workers.
pub fn run_batch(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    base_seed: u64,
    verify_every_step: bool,
) -> Result<BatchStats, RunError> {
    run_batch_with_limits(
        ruleset,
        config,
        num_games,
        base_seed,
        verify_every_step,
        RunLimits::default(),
    )
}

/// Run `num_games` deterministic bot-vs-bot games with explicit [`RunLimits`], including
/// preemptive watchdog detection for stalled batch workers.
pub fn run_batch_with_limits(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    base_seed: u64,
    verify_every_step: bool,
    limits: RunLimits,
) -> Result<BatchStats, RunError> {
    run_batch_supervised_with_factory(
        ruleset,
        config,
        num_games,
        BatchOptions {
            base_seed,
            verify_every_step,
            limits,
        },
        BatchMode::Parallel,
        Arc::new(move |r| build_matchup_seats(r, config)),
    )
}

/// Run `num_games` deterministic bot-vs-bot games on one supervised worker.
pub fn run_batch_sequential(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    base_seed: u64,
    verify_every_step: bool,
) -> Result<BatchStats, RunError> {
    run_batch_supervised_with_factory(
        ruleset,
        config,
        num_games,
        BatchOptions {
            base_seed,
            verify_every_step,
            limits: RunLimits::default(),
        },
        BatchMode::Sequential,
        Arc::new(move |r| build_matchup_seats(r, config)),
    )
}

enum BatchMode {
    Sequential,
    Parallel,
}

type SeatFactory =
    Arc<dyn Fn(&ResolvedRuleset) -> (SeatMap<Controller>, SeatMap<SeatBot>) + Send + Sync>;

#[derive(Clone)]
struct BatchOptions {
    base_seed: u64,
    verify_every_step: bool,
    limits: RunLimits,
}

fn run_batch_supervised_with_factory(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    options: BatchOptions,
    mode: BatchMode,
    seat_factory: SeatFactory,
) -> Result<BatchStats, RunError> {
    let limits = &options.limits;
    validate_batch_size(num_games)?;
    let seat_count = ruleset.seat_count();
    let matchup = BatchMatchup::new(config, seat_count);
    let matchup_label = matchup.to_string();
    let preset_id = ruleset.id.0.clone();

    if num_games == 0 {
        return Ok(WorkerAccum::new(seat_count).into_stats(matchup, 0.0));
    }

    let workers = match mode {
        BatchMode::Sequential => 1,
        BatchMode::Parallel => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(num_games),
    };

    let start = Instant::now();
    let chunk_size = num_games.div_ceil(workers);
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<(usize, Result<WorkerAccum, RunError>)>();

    let mut heartbeats: Vec<Arc<WorkerHeartbeat>> = Vec::with_capacity(workers);
    let mut spawned_workers = 0usize;

    for worker_idx in 0..workers {
        let Some(start_idx) = worker_idx.checked_mul(chunk_size) else {
            break;
        };
        if start_idx >= num_games {
            break;
        }
        let end_idx = start_idx.saturating_add(chunk_size).min(num_games);

        let hb = Arc::new(WorkerHeartbeat::new(start_idx));
        heartbeats.push(Arc::clone(&hb));
        spawned_workers += 1;

        let worker_ruleset = ruleset.clone();
        let worker_options = options.clone();
        let worker_cancel = Arc::clone(&cancel);
        let worker_tx = tx.clone();
        let worker_factory = Arc::clone(&seat_factory);
        let worker_matchup = matchup_label.clone();

        std::thread::spawn(move || {
            let mut active_game = None;
            #[expect(
                clippy::disallowed_methods,
                reason = "Isolate batch worker panics and report the active game to the supervisor"
            )]
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                let clock = MonotonicClock::new();
                let (controllers, bots) = worker_factory(&worker_ruleset);
                let mut accum = WorkerAccum::new(worker_ruleset.seat_count());

                for game_idx in start_idx..end_idx {
                    if worker_cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    hb.beat(start, game_idx);
                    let game = active_game.insert(BatchGame::new(
                        &worker_ruleset,
                        worker_options.base_seed,
                        game_idx,
                    ));
                    let summary = run_single_game(
                        &worker_ruleset,
                        game,
                        &worker_options,
                        &controllers,
                        &bots,
                        &clock,
                        |_| hb.beat(start, game_idx),
                    )?;
                    accum.record(summary);
                    active_game = None;
                }

                Ok(accum)
            }));

            hb.finished.store(true, Ordering::Relaxed);
            let result = outcome
                .unwrap_or_else(|payload| {
                    Err(RunError::BatchWorkerPanicked {
                        preset: worker_ruleset.id.0.clone(),
                        matchup: worker_matchup.clone(),
                        worker_idx,
                        message: panic_message(payload.as_ref()),
                    })
                })
                .map_err(|err| match active_game {
                    Some(game) => RunError::BatchGameFailed {
                        preset: worker_ruleset.id.0,
                        matchup: worker_matchup,
                        game_idx: game.index,
                        game_id: game.id,
                        seed: game.seed,
                        dealer: game.dealer,
                        source: Box::new(err),
                    },
                    None => err,
                });
            // A supervisor that has already returned no longer needs the result.
            let _delivery = worker_tx.send((worker_idx, result));
        });
    }
    drop(tx);

    let poll_interval = (limits.bot_timeout / 4)
        .max(Duration::from_millis(5))
        .min(Duration::from_millis(50));
    let mut worker_results: Vec<Option<Result<WorkerAccum, RunError>>> =
        (0..spawned_workers).map(|_| None).collect();
    let mut completed = 0usize;

    while completed < spawned_workers {
        match rx.recv_timeout(poll_interval) {
            Ok((worker_idx, res)) => {
                let is_err = res.is_err();
                worker_results[worker_idx] = Some(res);
                completed += 1;
                if is_err {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                for (worker_idx, hb) in heartbeats.iter().enumerate() {
                    if !hb.finished.load(Ordering::Relaxed) {
                        let idle = hb.idle_duration(start);
                        if idle > limits.bot_timeout {
                            cancel.store(true, Ordering::Relaxed);
                            let game_idx = hb.current_game_idx.load(Ordering::Relaxed);
                            let game = BatchGame::new(ruleset, options.base_seed, game_idx);
                            return Err(RunError::BatchWorkerStalled {
                                preset: preset_id,
                                matchup: matchup_label,
                                worker_idx,
                                game_idx,
                                seed: game.seed,
                                dealer: game.dealer,
                                elapsed: idle,
                                limit: limits.bot_timeout,
                            });
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }

    let total = merge_worker_results(worker_results, seat_count, preset_id, matchup_label)?;
    Ok(total.into_stats(matchup, start.elapsed().as_secs_f64()))
}

fn merge_worker_results(
    worker_results: Vec<Option<Result<WorkerAccum, RunError>>>,
    seat_count: SeatCount,
    preset_id: String,
    matchup_label: String,
) -> Result<WorkerAccum, RunError> {
    let mut total = WorkerAccum::new(seat_count);
    for (worker_idx, slot) in worker_results.into_iter().enumerate() {
        match slot {
            Some(Ok(accum)) => total.merge(accum),
            Some(Err(err)) => return Err(err),
            None => {
                return Err(RunError::BatchWorkerPanicked {
                    preset: preset_id,
                    matchup: matchup_label,
                    worker_idx,
                    message: "unknown panic".into(),
                });
            }
        }
    }

    Ok(total)
}

fn panic_message(payload: &dyn std::any::Any) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".into()
    }
}

struct BatchGame {
    index: usize,
    id: GameId,
    seed: ShuffleSeed,
    dealer: SeatId,
}

impl BatchGame {
    fn new(ruleset: &ResolvedRuleset, base_seed: u64, index: usize) -> Self {
        Self {
            index,
            id: GameId::new(format!("batch-{}-{base_seed}-{index}", ruleset.id.0)),
            seed: ShuffleSeed(base_seed.wrapping_add(index as u64)),
            dealer: ruleset
                .seat_count()
                .seats()
                .nth(index % ruleset.seat_count().as_usize())
                .unwrap_or(SeatId::EAST),
        }
    }
}

fn run_single_game<FBeat>(
    ruleset: &ResolvedRuleset,
    deal: &BatchGame,
    options: &BatchOptions,
    controllers: &SeatMap<Controller>,
    bots: &SeatMap<SeatBot>,
    clock: &MonotonicClock,
    on_decision: FBeat,
) -> Result<GameRunSummary, RunError>
where
    FBeat: FnMut(u64),
{
    let seat_count = ruleset.seat_count();
    let seats = seat_count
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
        id: deal.id.clone(),
        ruleset: ruleset.clone(),
        seats,
        sorting,
        dealer: deal.dealer,
        seed: deal.seed,
    };

    let (game, _initial_transition) = Game::start(game_config)?;
    let mut runner = Runner::new(
        game,
        RunMode::Evaluation,
        controllers.clone(),
        options.limits.clone(),
    )?;
    runner.run_bot_game_with_heartbeat(bots, clock, options.verify_every_step, on_decision)
}

fn build_matchup_seats(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
) -> (SeatMap<Controller>, SeatMap<SeatBot>) {
    let mut controllers = SeatMap::new();
    let mut bots = SeatMap::new();

    for seat in ruleset.seat_count().seats() {
        let use_tree_search = match config {
            MatchupConfig::FourDrawDiscard => false,
            MatchupConfig::FourTreeSearch => true,
            MatchupConfig::OneTreeSearchVsThreeDrawDiscard => seat == SeatId::EAST,
        };

        if use_tree_search {
            controllers.insert(seat, Controller::Bot(BotId::new("tree_search")));
            bots.insert(
                seat,
                SeatBot::tree_search(TreeSearchBot::new(ruleset.clone())),
            );
        } else {
            controllers.insert(seat, Controller::Bot(BotId::new("draw_discard")));
            bots.insert(seat, SeatBot::draw_discard(DrawDiscardBot::new()));
        }
    }

    (controllers, bots)
}

#[cfg(test)]
mod tests {
    use mahjong_rules_presets::sichuan_xuezhan;

    use super::*;
    use crate::controller::{Bot, BotError, FaultInjectingBot, FaultMode};
    use mahjong_types::{Action, DrawDiscardInput};

    #[test]
    fn parallel_batch_matches_sequential_identically() {
        let ruleset = mahjong_rules_core::resolve_ruleset(&sichuan_xuezhan(), &[])
            .expect("resolve sichuan_xuezhan");
        for config in [
            MatchupConfig::FourDrawDiscard,
            MatchupConfig::OneTreeSearchVsThreeDrawDiscard,
            MatchupConfig::FourTreeSearch,
        ] {
            let seq = run_batch_sequential(&ruleset, config, 8, 42, true)
                .expect("sequential batch succeeds");
            let par = run_batch(&ruleset, config, 8, 42, true).expect("parallel batch succeeds");

            assert_eq!(par.config, seq.config);
            assert_eq!(par.games_completed, seq.games_completed);
            assert_eq!(par.total_decisions, seq.total_decisions);
            assert_eq!(par.seat_wins, seq.seat_wins);
            assert_eq!(par.seat_net_beans, seq.seat_net_beans);
            assert_eq!(
                par.tile_conservation_failures,
                seq.tile_conservation_failures
            );
            assert_eq!(
                par.ledger_conservation_failures,
                seq.ledger_conservation_failures
            );
            assert_eq!(
                par.first_conservation_failure,
                seq.first_conservation_failure
            );
        }
    }

    #[test]
    fn stalled_batch_worker_respects_watchdog_budget() {
        let ruleset = mahjong_rules_core::resolve_ruleset(&sichuan_xuezhan(), &[])
            .expect("resolve sichuan_xuezhan");
        let limits = RunLimits {
            bot_timeout: Duration::from_millis(40),
            ..RunLimits::default()
        };
        let factory: SeatFactory = Arc::new(|r| {
            let mut controllers = SeatMap::new();
            let mut bots = SeatMap::new();
            for seat in r.seat_count().seats() {
                controllers.insert(seat, Controller::Bot(BotId::new("stalling_bot")));
                let bot = if seat == SeatId::EAST {
                    SeatBot::draw_discard(FaultInjectingBot::new(
                        DrawDiscardBot::new(),
                        FaultMode::Sleep(Duration::from_millis(600)),
                        0,
                    ))
                } else {
                    SeatBot::draw_discard(DrawDiscardBot::new())
                };
                bots.insert(seat, bot);
            }
            (controllers, bots)
        });

        for mode in [BatchMode::Sequential, BatchMode::Parallel] {
            let started = Instant::now();
            let err = run_batch_supervised_with_factory(
                &ruleset,
                MatchupConfig::FourDrawDiscard,
                2,
                BatchOptions {
                    base_seed: 100,
                    verify_every_step: false,
                    limits: limits.clone(),
                },
                mode,
                Arc::clone(&factory),
            )
            .expect_err("stalled worker must trigger BatchWorkerStalled");
            let elapsed = started.elapsed();

            assert!(
                matches!(err, RunError::BatchWorkerStalled { .. }),
                "expected BatchWorkerStalled, got {err:?}"
            );
            assert!(
                elapsed < Duration::from_millis(250),
                "watchdog took {elapsed:?}, expected prompt preemption < 250ms"
            );
        }
    }

    #[test]
    fn game_panic_reports_the_active_deal_and_payload() {
        struct PanicOnSecondGame(AtomicBool);

        impl Bot<DrawDiscardInput> for PanicOnSecondGame {
            fn choose(&self, input: &DrawDiscardInput) -> Result<Action, BotError> {
                let action = DrawDiscardBot::new().choose(input)?;
                if matches!(action, Action::ChooseMissingSuit(_))
                    && self.0.swap(true, Ordering::Relaxed)
                {
                    std::panic::panic_any(String::from("second setup decision"));
                }
                Ok(action)
            }
        }

        let ruleset = mahjong_rules_core::resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
        let err = run_batch_supervised_with_factory(
            &ruleset,
            MatchupConfig::FourDrawDiscard,
            3,
            BatchOptions {
                base_seed: 777,
                verify_every_step: false,
                limits: RunLimits::default(),
            },
            BatchMode::Sequential,
            Arc::new(|r| {
                let (controllers, mut bots) =
                    build_matchup_seats(r, MatchupConfig::FourDrawDiscard);
                bots.insert(
                    SeatId::EAST,
                    SeatBot::draw_discard(PanicOnSecondGame(AtomicBool::new(false))),
                );
                (controllers, bots)
            }),
        )
        .unwrap_err();
        assert!(err.to_string().contains("second setup decision"));
        let RunError::BatchGameFailed {
            game_idx,
            game_id,
            seed,
            dealer,
            source,
            ..
        } = err
        else {
            panic!("missing game context: {err}");
        };
        assert_eq!(game_idx, 1);
        assert_eq!(game_id, GameId::new("batch-sichuan-xuezhan-777-1"));
        assert_eq!(seed, ShuffleSeed(778));
        assert_eq!(dealer, SeatId::SOUTH);
        assert!(matches!(
            *source,
            RunError::BatchWorkerPanicked { worker_idx: 0, .. }
        ));
    }

    #[test]
    fn setup_panics_do_not_implicate_a_game() {
        let ruleset = mahjong_rules_core::resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
        for (text, expected) in [(true, "seat setup"), (false, "unknown panic")] {
            let err = run_batch_supervised_with_factory(
                &ruleset,
                MatchupConfig::FourDrawDiscard,
                1,
                BatchOptions {
                    base_seed: 777,
                    verify_every_step: false,
                    limits: RunLimits::default(),
                },
                BatchMode::Sequential,
                Arc::new(move |_| {
                    if text {
                        panic!("seat setup");
                    }
                    std::panic::panic_any(42_u8)
                }),
            )
            .unwrap_err();
            assert_eq!(
                err,
                RunError::BatchWorkerPanicked {
                    preset: ruleset.id.0.clone(),
                    matchup: "4x DrawDiscard".into(),
                    worker_idx: 0,
                    message: expected.into(),
                }
            );
        }
    }

    #[test]
    fn batch_game_error_preserves_seed_dealer_and_matchup() {
        let ruleset = mahjong_rules_core::resolve_ruleset(&sichuan_xuezhan(), &[])
            .expect("resolve sichuan_xuezhan");
        let limits = RunLimits {
            max_decisions_per_game: 2,
            ..RunLimits::default()
        };
        let err = run_batch_with_limits(
            &ruleset,
            MatchupConfig::FourDrawDiscard,
            1,
            777,
            false,
            limits,
        )
        .expect_err("low decision limit must fail");

        match err {
            RunError::BatchGameFailed {
                preset,
                matchup,
                game_idx,
                seed,
                dealer,
                source,
                ..
            } => {
                assert_eq!(preset, ruleset.id.0);
                assert_eq!(matchup, "4x DrawDiscard");
                assert_eq!(game_idx, 0);
                assert_eq!(seed, ShuffleSeed(777));
                assert_eq!(dealer, SeatId::EAST);
                assert_eq!(*source, RunError::NoProgress);
            }
            other => panic!("expected BatchGameFailed, got {other:?}"),
        }
    }
}
