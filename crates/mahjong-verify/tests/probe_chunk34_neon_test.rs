//! Behavioral probe tests for `mahjong-runner` (`runner.rs`).

use std::time::Duration;

use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_runner::{
    Clock, Controller, FakeClock, RequestKind, RunError, RunLimits, RunMode, Runner,
};
use mahjong_types::{
    BotId, GameConfig, GameId, GameStatus, NativeScore, ResolvedRuleset, SeatId, SeatMap,
    ShuffleSeed, SortPlan, StartingSeat,
};

fn resolved_sichuan() -> ResolvedRuleset {
    resolve_ruleset(&sichuan_xuezhan(), &[]).expect("sichuan_xuezhan must resolve")
}

fn start_game(ruleset: &ResolvedRuleset, seed: u64) -> Game {
    let seats = ruleset
        .seat_count()
        .seats()
        .map(|seat| StartingSeat {
            seat,
            id: format!("seat-{}", seat.0),
            starting_score: NativeScore::ZERO,
            is_bot_placeholder: false,
        })
        .collect();
    let sorting = ruleset
        .seat_count()
        .seats()
        .map(|seat| (seat, SortPlan::Automatic))
        .collect();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("probe-game-{seed}")),
        ruleset: ruleset.clone(),
        seats,
        sorting,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    };
    let (game, _) = Game::start(config).expect("game must start");
    game
}

fn all_bot_controllers(ruleset: &ResolvedRuleset) -> SeatMap<Controller> {
    ruleset
        .seat_count()
        .seats()
        .map(|s| (s, Controller::Bot(BotId::new(format!("bot-{}", s.0)))))
        .collect()
}

#[test]
fn check_progress_reports_simultaneous_timeouts_deterministically() {
    let ruleset = resolved_sichuan();
    let mut observed_seats = Vec::new();

    for _ in 0..24 {
        let game = start_game(&ruleset, 42);
        let clock = FakeClock::new(Duration::ZERO);
        let limits = RunLimits {
            bot_timeout: Duration::from_millis(50),
            ..RunLimits::default()
        };
        let mut runner = Runner::new(
            game,
            RunMode::EngineTest,
            all_bot_controllers(&ruleset),
            limits,
        )
        .expect("runner");

        let keys = match runner.game().status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => panic!("expected simultaneous Setup window"),
        };
        assert!(
            keys.len() >= 2,
            "expected multi-seat window, got {} keys",
            keys.len()
        );

        let mut dispatches = Vec::new();
        for key in keys {
            dispatches.push(
                runner
                    .dispatch_with_kind(key, RequestKind::DrawDiscard, clock.now())
                    .expect("dispatch"),
            );
        }

        clock.advance(Duration::from_millis(60));
        let err = runner
            .check_progress(clock.now())
            .expect_err("simultaneous dispatches must time out");
        let info = match err {
            RunError::BotDecisionTimeout(info) => info,
            other => panic!("expected BotDecisionTimeout, got {other:?}"),
        };
        assert_eq!(
            info.dispatch_id, dispatches[0].id,
            "check_progress must deterministically report the earliest dispatch"
        );
        assert_eq!(info.seat, dispatches[0].key.seat);
        observed_seats.push(info.seat);
    }

    let first = observed_seats[0];
    assert!(
        observed_seats.iter().all(|&seat| seat == first),
        "check_progress returned non-deterministic seats across identical runs: {observed_seats:?}"
    );
}
