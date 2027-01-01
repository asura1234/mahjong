use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;

use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_runner::{
    Bot, BotError, Controller, Dispatch, DrawDiscardBot, FakeClock, Request, RunError, RunLimits,
    RunMode, Runner, ScriptedBot, SeatBot,
};
use mahjong_types::{
    Action, BotId, DecisionKey, EventKind, GameConfig, GameId, GameStatus, NativeScore, Phase,
    SeatId, SeatMap, ShuffleSeed, SortPlan, StartingSeat, TreeSearchInput,
};

const NOW: Duration = Duration::ZERO;

fn game() -> Game {
    let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    let count = ruleset.seat_count();
    Game::start(GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("supervision"),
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
    })
    .unwrap()
    .0
}

fn bind(game: Game, limits: RunLimits) -> Runner {
    let seats = game
        .ruleset()
        .seat_count()
        .seats()
        .map(|s| (s, Controller::Bot(BotId::new("baseline"))))
        .collect();
    Runner::new(game, RunMode::Play, seats, limits).unwrap()
}

fn keys(runner: &Runner) -> Vec<DecisionKey> {
    let GameStatus::Waiting(keys) = runner.game().status() else {
        panic!("no pending key")
    };
    keys
}

fn play(runner: &mut Runner, dispatch: Dispatch) {
    let action = SeatBot::draw_discard(DrawDiscardBot::new())
        .choose_request(&dispatch.request)
        .unwrap();
    runner.reply(dispatch.id, action, NOW).unwrap();
}

// Seed 5 has a legal South win on a discard. Leave the winning responder until last.
fn optional_win() -> (Runner, Dispatch) {
    let mut r = bind(game(), RunLimits::default());
    loop {
        let mut winner = None;
        for key in keys(&r) {
            let d = r.dispatch(key, NOW).unwrap();
            let Request::DrawDiscard(input) = &d.request else {
                unreachable!()
            };
            if input.legal.contains(&Action::Pass) && input.legal.contains(&Action::Win) {
                assert!(winner.replace(d).is_none());
            } else {
                play(&mut r, d);
            }
        }
        if let Some(d) = winner {
            assert_eq!(r.game().snapshot().phase, Phase::DiscardClaims);
            assert_eq!(keys(&r), std::slice::from_ref(&d.key));
            return (r, d);
        }
    }
}

#[test]
fn winning_reply_after_claim_deadline_cannot_win() {
    let (mut r, d) = optional_win();
    let late = r.limits().response_limit + Duration::from_millis(1);
    assert!(late < r.limits().bot_timeout);
    let _reply = r.reply(d.id, Action::Win, late);
    let snapshot = r.game().snapshot();
    assert!(
        !snapshot
            .events
            .iter()
            .any(|e| matches!(e.kind, EventKind::Won {seat, ..} if seat == d.key.seat)),
        "late optional win paid to {:?} after {late:?}",
        d.key.seat
    );
    assert!(snapshot
        .events
        .iter()
        .any(|e| e.cause.as_ref() == Some(&d.key) && matches!(e.kind, EventKind::Expired(_))));
}

#[test]
fn restored_summary_counts_retired_winner() {
    let (mut r, d) = optional_win();
    let win = r.reply(d.id, Action::Win, NOW).unwrap();
    assert!(win
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Won { seat, .. } if seat == d.key.seat)));
    assert!(matches!(win.status, GameStatus::Waiting(_)));
    let mut resumed = bind(
        Game::restore(r.game().snapshot()).unwrap(),
        RunLimits::default(),
    );
    let bots = resumed
        .game()
        .ruleset()
        .seat_count()
        .seats()
        .map(|s| (s, SeatBot::draw_discard(DrawDiscardBot::new())))
        .collect();
    let summary = resumed
        .run_bot_game(&bots, &FakeClock::default(), true)
        .unwrap();
    assert_eq!(summary.seat_wins.get(d.key.seat), Some(&1));
}

#[test]
fn restored_obligation_retains_committed_attempt_budget() {
    let limits = RunLimits {
        max_attempts_per_obligation: 1,
        ..RunLimits::default()
    };
    let mut r = bind(game(), limits.clone());
    while r.game().snapshot().phase != Phase::Discard {
        let dispatch = r.dispatch(keys(&r)[0].clone(), NOW).unwrap();
        play(&mut r, dispatch);
    }
    let d = r.dispatch(keys(&r)[0].clone(), NOW).unwrap();
    let fine = r.reply(d.id, Action::Pong(None), NOW).unwrap();
    assert!(fine
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Violation(_))));
    let before = r.game().snapshot();
    let mut resumed = bind(Game::restore(before.clone()).unwrap(), limits);
    for runner in [&mut r, &mut resumed] {
        let retry = runner.dispatch(keys(runner)[0].clone(), NOW).unwrap();
        let result = runner.reply(retry.id, Action::Pong(None), NOW);
        assert_eq!(result.map(|_| ()), Err(RunError::NoProgress));
        assert_eq!(runner.game().snapshot(), before);
    }
}

#[test]
fn failed_bot_leaves_no_outstanding_watchdog() {
    let mut polls = Vec::new();
    for supervised in [false, true] {
        let mut r = bind(game(), RunLimits::default());
        let bots = r
            .game()
            .ruleset()
            .seat_count()
            .seats()
            .map(|s| (s, SeatBot::scripted(ScriptedBot::new([]))))
            .collect();
        let clock = FakeClock::default();
        let result = if supervised {
            r.run_bot_game_supervised(bots, &clock, false)
        } else {
            r.run_bot_game(&bots, &clock, false)
        };
        assert_eq!(result, Err(RunError::BotFailed(BotError::NoLegalAction)));
        polls.push(r.check_progress(r.limits().bot_timeout + Duration::from_secs(1)));
    }
    assert_eq!(polls, [Ok(()), Ok(())]);
}

struct HandObserver(Arc<AtomicUsize>);

impl Bot<TreeSearchInput> for HandObserver {
    fn choose(&self, input: &TreeSearchInput) -> Result<Action, BotError> {
        self.0.store(input.hand.len(), Ordering::SeqCst);
        Err(BotError::NoLegalAction)
    }
}

#[test]
fn bot_only_driver_rejects_human_seat_before_delivering_hand() {
    let game = game();
    let GameStatus::Waiting(keys) = game.status() else {
        unreachable!()
    };
    let first = keys[0].seat;
    let count = game.ruleset().seat_count();
    let controllers = count
        .seats()
        .map(|s| {
            (
                s,
                if s == first {
                    Controller::Human
                } else {
                    Controller::Bot(BotId::new("baseline"))
                },
            )
        })
        .collect();
    let mut r = Runner::new(game, RunMode::Play, controllers, RunLimits::default()).unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let bots: SeatMap<_> = count
        .seats()
        .map(|s| {
            (
                s,
                if s == first {
                    SeatBot::tree_search(HandObserver(Arc::clone(&seen)))
                } else {
                    SeatBot::draw_discard(DrawDiscardBot::new())
                },
            )
        })
        .collect();
    let result = r.run_bot_game_supervised(bots, &FakeClock::default(), true);
    assert_eq!(seen.load(Ordering::SeqCst), 0, "human hand reached the bot");
    assert_eq!(result, Err(RunError::InvalidSeats));
}

#[test]
fn duplicate_pass_cannot_answer_another_seat_after_restore() {
    let mut r = bind(game(), RunLimits::default());
    while r.game().snapshot().phase != Phase::DiscardClaims {
        let d = r.dispatch(keys(&r)[0].clone(), NOW).unwrap();
        play(&mut r, d);
    }
    let mut first = bind(
        Game::restore(r.game().snapshot()).unwrap(),
        RunLimits::default(),
    );
    let old = first.dispatch(keys(&first)[0].clone(), NOW).unwrap();
    first.reply(old.id, Action::Pass, NOW).unwrap();
    let checkpoint = first.game().snapshot();
    let mut resumed = bind(
        Game::restore(checkpoint.clone()).unwrap(),
        RunLimits::default(),
    );
    let current = resumed.dispatch(keys(&resumed)[0].clone(), NOW).unwrap();
    assert_ne!(old.key.seat, current.key.seat);
    let duplicate = resumed.reply(old.id, Action::Pass, NOW);
    assert_eq!(
        duplicate.map(|_| ()),
        Err(RunError::StaleDispatch),
        "pass from {:?} replayed for {:?}",
        old.key.seat,
        current.key.seat
    );
    assert_eq!(resumed.game().snapshot(), checkpoint);
    resumed.reply(current.id, Action::Pass, NOW).unwrap();
}

#[test]
fn restored_game_limit_counts_buffered_setup_replies() {
    let limits = RunLimits {
        max_decisions_per_game: 1,
        ..RunLimits::default()
    };
    let mut r = bind(game(), limits.clone());
    let d = r.dispatch(keys(&r)[0].clone(), NOW).unwrap();
    play(&mut r, d);
    let before = r.game().snapshot();
    assert_eq!(
        before
            .pending_window
            .as_ref()
            .unwrap()
            .submitted_replies
            .len(),
        1
    );
    let mut resumed = bind(Game::restore(before.clone()).unwrap(), limits);
    for runner in [&mut r, &mut resumed] {
        let d = runner.dispatch(keys(runner)[0].clone(), NOW).unwrap();
        let action = SeatBot::draw_discard(DrawDiscardBot::new())
            .choose_request(&d.request)
            .unwrap();
        assert_eq!(
            runner.reply(d.id, action, NOW).map(|_| ()),
            Err(RunError::NoProgress)
        );
        assert_eq!(runner.game().snapshot(), before);
    }
}

#[test]
fn restoring_one_buffered_reply_leaves_the_second_decision_available() {
    let limits = RunLimits {
        max_decisions_per_game: 2,
        ..RunLimits::default()
    };
    let mut live = bind(game(), limits.clone());
    let first = live.dispatch(keys(&live)[0].clone(), NOW).unwrap();
    play(&mut live, first);
    let mut resumed = bind(Game::restore(live.game().snapshot()).unwrap(), limits);
    let second = live.dispatch(keys(&live)[0].clone(), NOW).unwrap();
    let replayed = resumed.dispatch(second.key.clone(), NOW).unwrap();
    let action = SeatBot::draw_discard(DrawDiscardBot::new())
        .choose_request(&second.request)
        .unwrap();
    live.reply(second.id, action.clone(), NOW).unwrap();
    assert_eq!(resumed.reply(replayed.id, action, NOW).map(|_| ()), Ok(()));
    assert_eq!(resumed.game().snapshot(), live.game().snapshot());
}

fn first_claim_window(limits: RunLimits) -> (Runner, u32) {
    let mut runner = bind(game(), limits);
    let mut decisions = 0;
    while runner.game().snapshot().phase != Phase::DiscardClaims {
        let d = runner.dispatch(keys(&runner)[0].clone(), NOW).unwrap();
        play(&mut runner, d);
        decisions += 1;
    }
    (runner, decisions)
}

#[test]
fn claim_expirations_preserve_the_same_game_budget_on_poll_reply_and_restore() {
    let (start, used) = first_claim_window(RunLimits::default());
    let limits = RunLimits {
        max_decisions_per_game: used + keys(&start).len() as u32,
        ..RunLimits::default()
    };
    let late = limits.response_limit + Duration::from_millis(1);
    let mut live = bind(
        Game::restore(start.game().snapshot()).unwrap(),
        limits.clone(),
    );
    let mut polled = bind(
        Game::restore(start.game().snapshot()).unwrap(),
        limits.clone(),
    );
    for key in keys(&start) {
        let d = live.dispatch(key.clone(), NOW).unwrap();
        polled.dispatch(key, NOW).unwrap();
        live.reply(d.id, Action::Pass, late).unwrap();
    }
    polled.check_progress(late).unwrap();
    let closed = live.game().snapshot();
    assert_eq!(polled.game().snapshot(), closed);
    let mut resumed = bind(Game::restore(closed).unwrap(), limits);
    let results = [&mut live, &mut polled, &mut resumed].map(|r| {
        let d = r.dispatch(keys(r)[0].clone(), late).unwrap();
        let action = SeatBot::draw_discard(DrawDiscardBot::new())
            .choose_request(&d.request)
            .unwrap();
        r.reply(d.id, action, late).map(|_| ())
    });
    assert_eq!(
        results,
        [
            Err(RunError::NoProgress),
            Err(RunError::NoProgress),
            Err(RunError::NoProgress)
        ]
    );
}

#[test]
fn supervised_silent_claim_expires_before_the_later_watchdog() {
    use mahjong_runner::{FaultInjectingBot, FaultMode, MonotonicClock};

    let (mut runner, _) = first_claim_window(RunLimits {
        response_limit: Duration::from_millis(10),
        bot_timeout: Duration::from_millis(100),
        ..RunLimits::default()
    });
    let first = keys(&runner)[0].clone();
    let bots = runner
        .game()
        .ruleset()
        .seat_count()
        .seats()
        .map(|seat| {
            let bot = FaultInjectingBot::new(
                DrawDiscardBot::new(),
                FaultMode::Sleep(Duration::from_millis(400)),
                0,
            );
            (seat, SeatBot::draw_discard(bot))
        })
        .collect();
    let result = runner.run_bot_game_supervised(bots, &MonotonicClock::new(), false);
    assert!(
        runner.game().snapshot().events.iter().any(|e| {
            e.cause.as_ref() == Some(&first) && matches!(e.kind, EventKind::Expired(_))
        }),
        "silent claim still pending after the response deadline: {result:?}"
    );
}

#[test]
fn silent_first_responder_cannot_expire_another_seats_immediate_claim() {
    use mahjong_runner::{FaultInjectingBot, FaultMode, MonotonicClock};

    let (mut source, _) = first_claim_window(RunLimits::default());
    let (slow, claimant, claim) = 'windows: loop {
        let pending = keys(&source);
        if source.game().snapshot().phase == Phase::DiscardClaims {
            for key in pending.iter().skip(1) {
                let d = source.dispatch(key.clone(), NOW).unwrap();
                let Request::DrawDiscard(input) = d.request else {
                    unreachable!()
                };
                if let Some(action) = input.legal.into_iter().find(|action| {
                    matches!(
                        action,
                        Action::Pong(Some(_)) | Action::Kong(_) | Action::Win
                    )
                }) {
                    break 'windows (pending[0].clone(), key.clone(), action);
                }
            }
        }
        for key in pending {
            let d = source.dispatch(key, NOW).unwrap();
            play(&mut source, d);
        }
    };

    for delayed in [false, true] {
        let mut runner = bind(
            Game::restore(source.game().snapshot()).unwrap(),
            RunLimits {
                response_limit: Duration::from_millis(100),
                bot_timeout: Duration::from_millis(300),
                ..RunLimits::default()
            },
        );
        let bots = runner
            .game()
            .ruleset()
            .seat_count()
            .seats()
            .map(|seat| {
                let bot = if seat == claimant.seat {
                    SeatBot::scripted(ScriptedBot::new([claim.clone()]))
                } else if delayed && seat == slow.seat {
                    SeatBot::draw_discard(FaultInjectingBot::new(
                        ScriptedBot::new([Action::Pass]),
                        FaultMode::Sleep(Duration::from_millis(500)),
                        0,
                    ))
                } else {
                    SeatBot::scripted(ScriptedBot::new([Action::Pass]))
                };
                (seat, bot)
            })
            .collect();
        // Stop at the next turn once the single-window scripts are exhausted.
        let result = runner.run_bot_game_supervised(bots, &MonotonicClock::new(), false);
        let snapshot = runner.game().snapshot();
        let recorded = snapshot
            .events
            .iter()
            .find(|event| event.cause.as_ref() == Some(&claimant))
            .map(|event| &event.kind);
        assert_eq!(
            recorded,
            Some(&EventKind::Attempted(claim.clone())),
            "first seat {:?} delayed={delayed}, claimant {:?}, result={result:?}",
            slow.seat,
            claimant.seat
        );
    }
}

#[test]
fn disconnected_worker_preserves_the_next_queued_claim() {
    use mahjong_runner::MonotonicClock;
    use mahjong_types::DrawDiscardInput;

    struct SlowCrash;
    impl Bot<DrawDiscardInput> for SlowCrash {
        fn choose(&self, _: &DrawDiscardInput) -> Result<Action, BotError> {
            // West misses East's discard, then exits while South's discard is pending.
            std::thread::sleep(Duration::from_millis(300));
            panic!("worker failed during the previous claim");
        }
    }

    let (mut runner, _) = first_claim_window(RunLimits {
        response_limit: Duration::from_millis(200),
        bot_timeout: Duration::from_secs(2),
        ..RunLimits::default()
    });
    let first = keys(&runner)
        .into_iter()
        .find(|key| key.seat == SeatId::WEST)
        .unwrap();
    let bots = runner
        .game()
        .ruleset()
        .seat_count()
        .seats()
        .map(|seat| {
            let bot = if seat == SeatId::WEST {
                SeatBot::draw_discard(SlowCrash)
            } else {
                SeatBot::draw_discard(DrawDiscardBot::new())
            };
            (seat, bot)
        })
        .collect();

    let result = runner.run_bot_game_supervised(bots, &MonotonicClock::new(), false);
    let snapshot = runner.game().snapshot();
    let expired: Vec<_> = snapshot
        .events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::Expired(_)))
        .filter_map(|event| event.cause.as_ref())
        .filter(|key| key.seat == SeatId::WEST)
        .collect();
    assert_eq!(
        expired,
        [&first],
        "disconnect consumed another claim: {result:?}"
    );
    assert_eq!(snapshot.phase, Phase::DiscardClaims);
    assert!(keys(&runner)
        .iter()
        .any(|key| key.seat == SeatId::WEST && key.window != first.window));
    assert!(result.is_err());
}
