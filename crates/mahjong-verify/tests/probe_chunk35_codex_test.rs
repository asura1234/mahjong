use std::time::Duration;

use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_runner::{
    Clock, Controller, DrawDiscardBot, FaultInjectingBot, FaultMode, MonotonicClock, RunError,
    RunLimits, RunMode, Runner, SeatBot,
};
use mahjong_types::{
    Action, BotId, EventKind, GameConfig, GameId, GameStatus, NativeScore, Phase, SeatId,
    ShuffleSeed, SortPlan, StartingSeat,
};

#[test]
fn supervised_timeout_preserves_prior_fine_and_rejects_late_reply() {
    let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    let count = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("supervised-retry"),
        ruleset,
        seats: count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("s{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: count.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(42),
    };
    let controllers = count
        .seats()
        .map(|s| (s, Controller::Bot(BotId::new("baseline"))))
        .collect();
    let limit = Duration::from_millis(20);
    let mut runner = Runner::new(
        Game::start(config).unwrap().0,
        RunMode::EngineTest,
        controllers,
        RunLimits {
            bot_timeout: limit,
            ..RunLimits::default()
        },
    )
    .unwrap();
    let first = |runner: &Runner| match runner.game().status() {
        GameStatus::Waiting(keys) => keys[0].clone(),
        _ => panic!("expected pending decision"),
    };
    let baseline = SeatBot::draw_discard(DrawDiscardBot::new());
    while runner.game().snapshot().phase != Phase::Discard {
        let d = runner.dispatch(first(&runner), Duration::ZERO).unwrap();
        let a = baseline.choose_request(&d.request).unwrap();
        runner.reply(d.id, a, Duration::ZERO).unwrap();
    }
    let d = runner.dispatch(first(&runner), Duration::ZERO).unwrap();
    let fine = runner
        .reply(d.id, Action::Pong(None), Duration::ZERO)
        .unwrap();
    assert!(fine
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Paid(_))));
    let before = runner.game().snapshot();
    let due = first(&runner);
    let bots = count
        .seats()
        .map(|s| {
            (
                s,
                SeatBot::draw_discard(FaultInjectingBot::new(
                    DrawDiscardBot::new(),
                    FaultMode::Sleep(Duration::from_millis(100)),
                    0,
                )),
            )
        })
        .collect();
    let clock = MonotonicClock::new();
    let Err(RunError::BotDecisionTimeout(info)) =
        runner.run_bot_game_supervised(bots, &clock, true)
    else {
        panic!("expected a supervised timeout")
    };
    assert_eq!(info.decision_key, due);
    assert_eq!(info.limit, limit);
    assert!(clock.now() >= limit);
    assert_eq!(runner.game().snapshot(), before);
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(runner.game().snapshot(), before);
    let retry = runner.retry(due, clock.now()).unwrap();
    let action = baseline.choose_request(&retry.request).unwrap();
    assert_eq!(
        runner.reply(info.dispatch_id, action.clone(), clock.now()),
        Err(RunError::StaleDispatch)
    );
    assert_eq!(runner.game().snapshot(), before);
    let transition = runner.reply(retry.id, action, clock.now()).unwrap();
    assert!(transition
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Discarded(_))));
    assert!(!transition
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Paid(_) | EventKind::Expired(_))));
    runner.game().verify_tile_conservation().unwrap();
    runner.game().verify_ledger_conservation().unwrap();
}
