use std::time::Duration;

use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::{hubei_hunan::hubei_kawuxing, sichuan_xuezhan};
use mahjong_runner::{
    run_batch, Controller, DrawDiscardBot, MatchupConfig, Request, RunLimits, RunMode, Runner,
    SeatBot,
};
use mahjong_types::{
    Action, BotId, EventKind, GameConfig, GameId, GameStatus, NativeScore, Phase, SeatId,
    ShuffleSeed, SortPlan, StartingSeat,
};

#[test]
fn optional_win_after_response_limit_cannot_score() {
    let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    let count = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("late-optional-win"),
        ruleset,
        seats: count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: count.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(5),
    };
    let controllers = count
        .seats()
        .map(|s| (s, Controller::Bot(BotId::new("draw_discard"))))
        .collect();
    let limits = RunLimits {
        response_limit: Duration::from_millis(100),
        bot_timeout: Duration::from_secs(5),
        ..RunLimits::default()
    };
    let mut runner = Runner::new(
        Game::start(config).unwrap().0,
        RunMode::Evaluation,
        controllers,
        limits,
    )
    .unwrap();
    let baseline = SeatBot::draw_discard(DrawDiscardBot::new());
    loop {
        let GameStatus::Waiting(keys) = runner.game().status() else {
            panic!("expected a winning discard on seed 5");
        };
        let mut replies: Vec<_> = keys
            .into_iter()
            .map(|key| runner.dispatch(key, Duration::ZERO).unwrap())
            .collect();
        if let Some(index) = replies.iter().position(|d| {
            matches!(&d.request,
            Request::DrawDiscard(input) if input.legal.contains(&Action::Pass)
                && input.legal.contains(&Action::Win))
        }) {
            assert_eq!(runner.game().snapshot().phase, Phase::DiscardClaims);
            let winner = replies.remove(index);
            for other in replies {
                runner
                    .reply(other.id, Action::Pass, Duration::ZERO)
                    .unwrap();
            }
            // The rules window is closed but the separate bot watchdog is still live.
            let late = runner.reply(winner.id, Action::Win, Duration::from_millis(101));
            if let Ok(t) = late {
                let winners: Vec<_> = t
                    .events
                    .iter()
                    .filter_map(|event| match event.kind {
                        EventKind::Won { seat, .. } => Some(seat),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    winners,
                    Vec::<SeatId>::new(),
                    "expired response awarded a win"
                );
                assert!(t
                    .events
                    .iter()
                    .any(|e| matches!(e.kind, EventKind::Expired(_))));
            }
            break;
        }
        for d in replies {
            let action = baseline.choose_request(&d.request).unwrap();
            runner.reply(d.id, action, Duration::ZERO).unwrap();
        }
    }
}

#[test]
fn three_seat_matchup_label_counts_only_seated_opponents() {
    let ruleset = resolve_ruleset(&hubei_kawuxing(), &[]).unwrap();
    let stats = run_batch(
        &ruleset,
        MatchupConfig::OneTreeSearchVsThreeDrawDiscard,
        1,
        1011,
        true,
    )
    .unwrap();
    assert_eq!(stats.seat_wins.len(), 3);
    assert_eq!(stats.config.to_string(), "1x TreeSearch vs 2x DrawDiscard");
}

#[test]
fn unrepresentable_batch_size_returns_error() {
    let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    let result = run_batch(
        &ruleset,
        MatchupConfig::FourDrawDiscard,
        usize::MAX,
        1,
        true,
    );
    assert!(result.is_err(), "an unrepresentable batch must be rejected");
}
