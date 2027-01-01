//! `mahjong-bench` — Headless bot-vs-bot benchmark & conservation verifier CLI.

use std::env;
use std::process::ExitCode;

use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::{resolve_all_presets, sichuan_xuezhan};
use mahjong_runner::{run_batch, BatchStats, MatchupConfig};
use mahjong_types::{ExactRatio, SeatId};

struct Args {
    games: usize,
    seed: u64,
    verify_every_step: bool,
    all_presets: bool,
}

#[expect(
    clippy::print_stdout,
    clippy::exit,
    reason = "CLI benchmark binary prints usage and exits on --help"
)]
fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        games: 1000,
        seed: 1,
        verify_every_step: false,
        all_presets: false,
    };

    let mut iter = env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--games" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--games requires a value".to_owned())?;
                args.games = val
                    .parse::<usize>()
                    .map_err(|_parse_error| format!("invalid --games value: {val}"))?;
            }
            "--seed" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--seed requires a value".to_owned())?;
                args.seed = val
                    .parse::<u64>()
                    .map_err(|_parse_error| format!("invalid --seed value: {val}"))?;
            }
            "--verify-every-step" => {
                args.verify_every_step = true;
            }
            "--all-presets" => {
                args.all_presets = true;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: mahjong-bench [--games N] [--seed S] [--verify-every-step] [--all-presets]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(args)
}

fn format_wins(stats: &BatchStats) -> String {
    stats
        .seat_wins
        .iter()
        .map(|(s, w)| format!("S{}:{w}", s.0))
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_beans(stats: &BatchStats) -> String {
    stats
        .seat_net_beans
        .iter()
        .map(|(s, b)| {
            let val = b.num() as f64 / b.den() as f64;
            format!("S{}:{:+.1}", s.0, val)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "CLI benchmark binary writes results to stdout and diagnostics to stderr"
)]
fn presets_failed(args: &Args) -> bool {
    let mut failed = false;
    match resolve_all_presets() {
        Ok(presets) => {
            println!(
                "\nRunning 1-game smoke across all {} presets...",
                presets.len()
            );
            let mut ok_count = 0usize;
            for (idx, preset) in presets.iter().enumerate() {
                let seed = args.seed.wrapping_add(idx as u64);
                match run_batch(
                    preset,
                    MatchupConfig::FourDrawDiscard,
                    1,
                    seed,
                    args.verify_every_step,
                ) {
                    Ok(s)
                        if s.tile_conservation_failures == 0
                            && s.ledger_conservation_failures == 0 =>
                    {
                        ok_count += 1;
                    }
                    Ok(s) => {
                        match &s.first_conservation_failure {
                            Some(diag) => eprintln!(
                                "FAIL: preset {} (matchup={}, seed={seed}) conservation failures (tile={}, ledger={}, first: {diag})",
                                preset.id.0,
                                s.config,
                                s.tile_conservation_failures,
                                s.ledger_conservation_failures,
                            ),
                            None => eprintln!(
                                "FAIL: preset {} (matchup={}, seed={seed}) conservation failures (tile={}, ledger={})",
                                preset.id.0,
                                s.config,
                                s.tile_conservation_failures,
                                s.ledger_conservation_failures,
                            ),
                        }
                        failed = true;
                    }
                    Err(e) => {
                        eprintln!("FAIL: preset {} (seed={seed}) errored: {e}", preset.id.0);
                        failed = true;
                    }
                }
            }
            println!("All-presets smoke: {ok_count}/{} passed.", presets.len());
        }
        Err(e) => {
            eprintln!("FAIL: resolve_all_presets errored: {e}");
            failed = true;
        }
    }

    failed
}

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "CLI benchmark binary writes results to stdout and diagnostics to stderr"
)]
fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let ruleset = match resolve_ruleset(&sichuan_xuezhan(), &[]) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("failed to resolve sichuan-xuezhan preset: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!(
        "mahjong-bench | preset={} | games={} | seed={} | verify_every_step={}",
        ruleset.id.0, args.games, args.seed, args.verify_every_step
    );
    println!(
        "{:<34} {:>6} {:>10} {:>8} {:>9} {:>11} {:>6} {:>6}  {:<26}  Net Beans",
        "Matchup", "Games", "Decisions", "Secs", "Games/s", "Decis/s", "TileF", "LedgF", "Wins"
    );
    println!("{}", "-".repeat(140));

    let mut failed = false;

    for config in [
        MatchupConfig::FourDrawDiscard,
        MatchupConfig::FourTreeSearch,
        MatchupConfig::OneTreeSearchVsThreeDrawDiscard,
    ] {
        match run_batch(
            &ruleset,
            config,
            args.games,
            args.seed,
            args.verify_every_step,
        ) {
            Ok(stats) => {
                println!(
                    "{:<34} {:>6} {:>10} {:>8.3} {:>9.1} {:>11.1} {:>6} {:>6}  {:<26}  {}",
                    stats.config,
                    stats.games_completed,
                    stats.total_decisions,
                    stats.elapsed_secs,
                    stats.games_per_sec,
                    stats.decisions_per_sec,
                    stats.tile_conservation_failures,
                    stats.ledger_conservation_failures,
                    format_wins(&stats),
                    format_beans(&stats),
                );

                if stats.tile_conservation_failures > 0 || stats.ledger_conservation_failures > 0 {
                    match &stats.first_conservation_failure {
                        Some(diag) => eprintln!(
                            "FAIL: conservation failure detected in {} (first: {diag})",
                            stats.config
                        ),
                        None => {
                            eprintln!("FAIL: conservation failure detected in {}", stats.config)
                        }
                    }
                    failed = true;
                }

                if config == MatchupConfig::OneTreeSearchVsThreeDrawDiscard && args.games >= 100 {
                    let ts_wins = stats.seat_wins.get(SeatId::EAST).copied().unwrap_or(0);
                    let opp_wins: u64 = stats
                        .seat_wins
                        .iter()
                        .filter(|(s, _)| *s != SeatId::EAST)
                        .map(|(_, &w)| w)
                        .sum();
                    let opp_count = stats.seat_wins.len().saturating_sub(1).max(1) as u64;
                    let ts_beans = stats
                        .seat_net_beans
                        .get(SeatId::EAST)
                        .copied()
                        .unwrap_or(ExactRatio::ZERO);

                    if ts_wins * opp_count <= opp_wins || ts_beans <= ExactRatio::ZERO {
                        eprintln!(
                            "FAIL: TreeSearchBot (Seat 0) did not outperform DrawDiscardBot (wins={ts_wins}, opp_total={opp_wins}, net_beans={ts_beans:?})"
                        );
                        failed = true;
                    }
                }
            }
            Err(e) => {
                eprintln!("FAIL: matchup {config} errored: {e}");
                failed = true;
            }
        }
    }

    if args.all_presets {
        failed |= presets_failed(&args);
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
