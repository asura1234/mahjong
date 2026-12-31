//! Batched headless bot-vs-bot simulation and matchup statistics.

use std::fmt;
use std::time::Instant;

use mahjong_core::Game;
use mahjong_types::{
    BotId, ExactRatio, GameConfig, GameId, NativeScore, ResolvedRuleset, SeatId, SeatMap,
    ShuffleSeed, SortPlan, StartingSeat,
};
use serde::{Deserialize, Serialize};

use crate::controller::{Controller, DrawDiscardBot, SeatBot, TreeSearchBot};
use crate::runner::{RunError, RunMode, Runner};
use crate::watchdog::{MonotonicClock, RunLimits};

/// Standard headless bot matchup configurations.
///
/// Seat assignment convention:
/// - `FourDrawDiscard`: all seats run [`DrawDiscardBot::new()`] (pure 摸啥打啥).
/// - `FourTreeSearch`: all seats run [`TreeSearchBot::new(ruleset)`].
/// - `OneTreeSearchVsThreeDrawDiscard`: **Seat 0** runs [`TreeSearchBot::new(ruleset)`],
///   and **Seats 1..N** run [`DrawDiscardBot::new()`].
///
/// Dealer rotates across games as `SeatId((game_idx % seat_count) as u8)` so Seat 0
/// has zero dealer-seat bias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatchupConfig {
    FourDrawDiscard,
    FourTreeSearch,
    OneTreeSearchVsThreeDrawDiscard,
}

impl fmt::Display for MatchupConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FourDrawDiscard => f.write_str("4x DrawDiscard"),
            Self::FourTreeSearch => f.write_str("4x TreeSearch"),
            Self::OneTreeSearchVsThreeDrawDiscard => f.write_str("1x TreeSearch vs 3x DrawDiscard"),
        }
    }
}

/// Aggregated statistics for a completed batch of headless bot games.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchStats {
    pub config: MatchupConfig,
    pub games_completed: usize,
    pub total_decisions: u64,
    pub elapsed_secs: f64,
    pub games_per_sec: f64,
    pub decisions_per_sec: f64,
    pub seat_wins: SeatMap<u64>,
    pub seat_net_beans: SeatMap<ExactRatio>,
    pub tile_conservation_failures: usize,
    pub ledger_conservation_failures: usize,
}

/// Run `num_games` deterministic bot-vs-bot games for `ruleset` and `config` in parallel
/// across available CPU cores, aggregating results in deterministic `0..num_games` order.
pub fn run_batch(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    base_seed: u64,
    verify_every_step: bool,
) -> Result<BatchStats, RunError> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(num_games.max(1));

    if num_games == 0 || workers <= 1 {
        return run_batch_sequential(ruleset, config, num_games, base_seed, verify_every_step);
    }

    let start = Instant::now();
    let chunk_size = num_games.div_ceil(workers);

    let chunk_results: Vec<Result<Vec<crate::runner::GameRunSummary>, RunError>> =
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(workers);
            for worker_idx in 0..workers {
                let start_idx = worker_idx * chunk_size;
                if start_idx >= num_games {
                    break;
                }
                let end_idx = (start_idx + chunk_size).min(num_games);
                handles.push(s.spawn(move || {
                    let clock = MonotonicClock::new();
                    let (controllers, bots) = build_matchup_seats(ruleset, config);
                    let mut summaries = Vec::with_capacity(end_idx - start_idx);
                    for game_idx in start_idx..end_idx {
                        let summary = run_single_game(
                            ruleset,
                            game_idx,
                            base_seed,
                            verify_every_step,
                            &controllers,
                            &bots,
                            &clock,
                        )?;
                        summaries.push(summary);
                    }
                    Ok(summaries)
                }));
            }

            handles
                .into_iter()
                .map(|h| h.join().expect("batch worker thread panicked"))
                .collect()
        });

    let mut ordered_summaries = Vec::with_capacity(num_games);
    for chunk in chunk_results {
        ordered_summaries.extend(chunk?);
    }

    Ok(aggregate_batch_stats(
        ruleset,
        config,
        num_games,
        &ordered_summaries,
        start.elapsed().as_secs_f64(),
    ))
}

/// Run `num_games` deterministic bot-vs-bot games sequentially.
pub fn run_batch_sequential(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    base_seed: u64,
    verify_every_step: bool,
) -> Result<BatchStats, RunError> {
    let clock = MonotonicClock::new();
    let (controllers, bots) = build_matchup_seats(ruleset, config);
    let start = Instant::now();

    let mut summaries = Vec::with_capacity(num_games);
    for game_idx in 0..num_games {
        let summary = run_single_game(
            ruleset,
            game_idx,
            base_seed,
            verify_every_step,
            &controllers,
            &bots,
            &clock,
        )?;
        summaries.push(summary);
    }

    Ok(aggregate_batch_stats(
        ruleset,
        config,
        num_games,
        &summaries,
        start.elapsed().as_secs_f64(),
    ))
}

fn run_single_game(
    ruleset: &ResolvedRuleset,
    game_idx: usize,
    base_seed: u64,
    verify_every_step: bool,
    controllers: &SeatMap<Controller>,
    bots: &SeatMap<SeatBot>,
    clock: &MonotonicClock,
) -> Result<crate::runner::GameRunSummary, RunError> {
    let seat_count = ruleset.seat_count();
    let dealer = SeatId((game_idx % seat_count.as_usize()) as u8);
    let seed = ShuffleSeed(base_seed.wrapping_add(game_idx as u64));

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
        id: GameId::new(format!("batch-{}-{}-{}", ruleset.id.0, base_seed, game_idx)),
        ruleset: ruleset.clone(),
        seats,
        sorting,
        dealer,
        seed,
    };

    let (game, _initial_transition) = Game::start(game_config)?;
    let mut runner = Runner::new(
        game,
        RunMode::Evaluation,
        controllers.clone(),
        RunLimits::default(),
    )?;
    runner.run_bot_game(bots, clock, verify_every_step)
}

fn aggregate_batch_stats(
    ruleset: &ResolvedRuleset,
    config: MatchupConfig,
    num_games: usize,
    summaries: &[crate::runner::GameRunSummary],
    elapsed_secs: f64,
) -> BatchStats {
    let seat_count = ruleset.seat_count();
    let mut seat_wins: SeatMap<u64> = seat_count.seats().map(|s| (s, 0)).collect();
    let mut seat_net_beans: SeatMap<ExactRatio> =
        seat_count.seats().map(|s| (s, ExactRatio::ZERO)).collect();
    let mut total_decisions: u64 = 0;
    let mut tile_conservation_failures: usize = 0;
    let mut ledger_conservation_failures: usize = 0;

    for summary in summaries {
        total_decisions += summary.decisions;
        tile_conservation_failures += summary.tile_conservation_failures;
        ledger_conservation_failures += summary.ledger_conservation_failures;

        for seat in seat_count.seats() {
            if let Some(&wins) = summary.seat_wins.get(seat) {
                *seat_wins.get_mut(seat).unwrap() += wins;
            }
            if let Some(&beans) = summary.result.net_beans.get(seat) {
                let acc = seat_net_beans.get_mut(seat).unwrap();
                *acc += beans;
            }
        }
    }

    let games_per_sec = if elapsed_secs > 0.0 {
        num_games as f64 / elapsed_secs
    } else {
        0.0
    };
    let decisions_per_sec = if elapsed_secs > 0.0 {
        total_decisions as f64 / elapsed_secs
    } else {
        0.0
    };

    BatchStats {
        config,
        games_completed: num_games,
        total_decisions,
        elapsed_secs,
        games_per_sec,
        decisions_per_sec,
        seat_wins,
        seat_net_beans,
        tile_conservation_failures,
        ledger_conservation_failures,
    }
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
        }
    }
}
