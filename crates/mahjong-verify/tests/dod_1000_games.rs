//! Release acceptance run. Match the seed and dealer rotation of mahjong-bench.

use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_runner::{run_batch, MatchupConfig};
use mahjong_types::{ExactRatio, SeatId};

#[test]
fn seeded_sichuan_matchups_conserve_tiles_and_beans_after_every_action() {
    const GAMES: usize = 1_000;
    const BASE_SEED: u64 = 1;
    let rules = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    // Each batch already uses all available cores. Run the matchups in sequence.
    for config in [
        MatchupConfig::FourDrawDiscard,
        MatchupConfig::FourTreeSearch,
        MatchupConfig::OneTreeSearchVsThreeDrawDiscard,
    ] {
        let stats = run_batch(&rules, config, GAMES, BASE_SEED, true)
            .unwrap_or_else(|err| panic!("{config} failed: {err}"));
        println!(
            "{config}: {} games, {} decisions, {:.3} s, {:.1} games/s, {:.1} decisions/s, \
             tile failures {}, ledger failures {}, wins {:?}, net beans {:?}",
            stats.games_completed,
            stats.total_decisions,
            stats.elapsed_secs,
            stats.games_per_sec,
            stats.decisions_per_sec,
            stats.tile_conservation_failures,
            stats.ledger_conservation_failures,
            stats.seat_wins,
            stats.seat_net_beans,
        );
        assert_eq!(stats.games_completed, GAMES, "{config}");
        assert!(
            stats.total_decisions > 0,
            "{config}: zero decisions recorded"
        );
        assert_eq!(
            stats.tile_conservation_failures, 0,
            "{config}: first conservation failure = {:?}",
            stats.first_conservation_failure
        );
        assert_eq!(
            stats.ledger_conservation_failures, 0,
            "{config}: first conservation failure = {:?}",
            stats.first_conservation_failure
        );
        assert!(
            stats.first_conservation_failure.is_none(),
            "{config}: unexpected conservation failure {:?}",
            stats.first_conservation_failure
        );
        assert_eq!(stats.seat_net_beans.len(), 4, "{config}");
        assert_eq!(
            stats.seat_net_beans.values().copied().sum::<ExactRatio>(),
            ExactRatio::ZERO,
            "{config}"
        );

        if config == MatchupConfig::OneTreeSearchVsThreeDrawDiscard {
            let wins = |seat| *stats.seat_wins.get(seat).unwrap();
            let beans = |seat| *stats.seat_net_beans.get(seat).unwrap();
            let tree = SeatId::EAST;
            assert!(beans(tree) > ExactRatio::ZERO);
            for rival in [SeatId::SOUTH, SeatId::WEST, SeatId::NORTH] {
                assert!(
                    wins(tree) > wins(rival),
                    "wins vs {rival:?}: {:?}",
                    stats.seat_wins
                );
                assert!(
                    beans(tree) > beans(rival),
                    "beans vs {rival:?}: {:?}",
                    stats.seat_net_beans
                );
            }
        }
    }
}
