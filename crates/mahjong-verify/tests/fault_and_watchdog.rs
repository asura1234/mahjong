//! Runner-level tests of rules deadlines, gameplay mistakes and bot watchdogs.

use std::time::Duration;

use mahjong_core::Game;
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::{hubei_hunan::hubei_kawuxing, sichuan_xuezhan};
use mahjong_runner::{
    Clock, Controller, Dispatch, DrawDiscardBot, FakeClock, FaultInjectingBot, FaultMode,
    MonotonicClock, Request, RunError, RunLimits, RunMode, Runner, ScriptedBot, SeatBot,
    TimeoutInfo,
};
use mahjong_types::{
    Account, Action, BotId, DecisionKey, EngineError, Event, EventKind, ExactRatio, GameConfig,
    GameId, GameStatus, NativeScore, ObligationId, PaymentReason, PaymentTiming, Phase, Recovery,
    Resolution, Ruleset, SeatId, SeatMap, ShuffleSeed, Snapshot, SortPlan, StartingSeat,
    Transition,
};

const NOW: Duration = Duration::ZERO;
const BOT_ID: &str = "fault-test";

fn start(preset: Ruleset, seed: u64, limits: RunLimits) -> Runner {
    let ruleset = resolve_ruleset(&preset, &[]).unwrap();
    let count = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("{}-{seed}", ruleset.id)),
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
        sorting: count
            .seats()
            .map(|seat| (seat, SortPlan::Automatic))
            .collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    };
    bind(Game::start(config).unwrap().0, limits)
}

fn bind(game: Game, limits: RunLimits) -> Runner {
    let controllers = game
        .ruleset()
        .seat_count()
        .seats()
        .map(|seat| (seat, Controller::Bot(BotId::new(BOT_ID))))
        .collect();
    Runner::new(game, RunMode::EngineTest, controllers, limits).unwrap()
}

fn waiting(runner: &Runner) -> Vec<DecisionKey> {
    match runner.game().status() {
        GameStatus::Waiting(keys) => keys,
        GameStatus::Finished(_) => panic!("unexpected end of game"),
    }
}

fn dispatch_next(runner: &mut Runner) -> Dispatch {
    runner.dispatch(waiting(runner)[0].clone(), NOW).unwrap()
}

fn legal(d: &Dispatch) -> &[Action] {
    let Request::DrawDiscard(input) = &d.request else {
        panic!("expected bot input")
    };
    &input.legal
}

fn play(runner: &mut Runner, d: &Dispatch, bot: &SeatBot) -> Transition {
    let action = bot.choose_request(&d.request).unwrap();
    runner.reply(d.id, action, NOW).unwrap()
}

fn baseline() -> SeatBot {
    SeatBot::draw_discard(DrawDiscardBot::new())
}

fn fault(mode: FaultMode) -> SeatBot {
    SeatBot::draw_discard(FaultInjectingBot::new(DrawDiscardBot::new(), mode, 0))
}

fn scripted(action: Action) -> SeatBot {
    SeatBot::scripted(ScriptedBot::new([action]))
}

fn advance_to(runner: &mut Runner, phase: Phase) {
    let bot = baseline();
    while runner.game().snapshot().phase != phase {
        for key in waiting(runner) {
            let d = runner.dispatch(key, NOW).unwrap();
            play(runner, &d, &bot);
        }
    }
}

fn first_discard(preset: Ruleset) -> Runner {
    let mut runner = start(preset, 42, RunLimits::default());
    advance_to(&mut runner, Phase::Discard);
    runner
}

fn obligation(snapshot: &Snapshot, key: &DecisionKey) -> ObligationId {
    snapshot
        .pending_window
        .as_ref()
        .unwrap()
        .pending_keys
        .iter()
        .find(|(k, _)| k == key)
        .unwrap()
        .1
}

fn assert_fine(
    before: &Snapshot,
    key: &DecisionKey,
    events: &[Event],
    code: &str,
    recovery: Recovery,
) {
    let violations: Vec<_> = events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Violation(v) => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(violations.len(), 1);
    let v = violations[0];
    assert_eq!(v.offender, key.seat);
    assert_eq!(v.obligation, obligation(before, key));
    assert_eq!(v.plan.code.as_str(), code);
    assert_eq!(v.plan.recovery, recovery);
    assert_eq!(
        v.plan.penalty.timing,
        if recovery == Recovery::ForfeitClaim {
            PaymentTiming::AtResolution
        } else {
            PaymentTiming::Now
        }
    );

    // Discard wins can be paid in the same transition as the fine.
    let fines: Vec<_> = events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Paid(t) if matches!(t.reason, PaymentReason::Violation(_)) => Some(t),
            _ => None,
        })
        .collect();
    let each = match before.ruleset.id.as_str() {
        "sichuan-xuezhan" => 200,
        "hubei-kawuxing" => 300,
        other => panic!("unexpected preset {other}"),
    };
    assert_eq!(fines.len(), before.starting_seats.len() - 1);
    assert_eq!(
        fines.iter().map(|t| t.beans).sum::<ExactRatio>(),
        ExactRatio::from_int(600)
    );
    for seat in before
        .ruleset
        .seat_count()
        .seats()
        .filter(|s| *s != key.seat)
    {
        let t = fines.iter().find(|t| t.to == Account::Seat(seat)).unwrap();
        assert_eq!(t.from, Account::Seat(key.seat));
        assert_eq!(t.reason, PaymentReason::Violation(code.into()));
        assert_eq!(t.beans, ExactRatio::from_int(each));
    }
}

fn check_retry(
    runner: &mut Runner,
    before: &Snapshot,
    old: &Dispatch,
    t: &Transition,
    code: &str,
) -> Dispatch {
    assert_fine(
        before,
        &old.key,
        &t.events,
        code,
        Recovery::RetrySameObligation,
    );
    assert!(!t
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Drawn(_) | EventKind::Discarded(_))));
    let after = runner.game().snapshot();
    assert_eq!(after.wall, before.wall);
    assert_eq!(after.phase, Phase::Discard);
    assert_eq!(after.turn, Some(old.key.seat));
    let seat = old.key.seat.index();
    assert_eq!(after.seat_states[seat].hand, before.seat_states[seat].hand);
    assert_eq!(
        after.seat_states[seat].discards,
        before.seat_states[seat].discards
    );
    let [key]: [DecisionKey; 1] = waiting(runner).try_into().unwrap();
    assert_eq!(t.status, GameStatus::Waiting(vec![key.clone()]));
    assert_eq!(key.seat, old.key.seat);
    assert_ne!(key.decision, old.key.decision);
    assert_eq!(obligation(&after, &key), obligation(before, &old.key));
    assert!(matches!(
        runner.dispatch(old.key.clone(), NOW),
        Err(RunError::Engine(
            EngineError::StaleDecision | EngineError::DuplicateReply
        ))
    ));
    assert_eq!(runner.game().snapshot(), after);
    runner.game().verify_tile_conservation().unwrap();
    runner.game().verify_ledger_conservation().unwrap();
    let retry = runner.dispatch(key, NOW).unwrap();
    assert_eq!(retry.request, old.request);
    retry
}

fn complete_discard(runner: &mut Runner, d: &Dispatch) {
    let t = play(runner, d, &baseline());
    assert!(t
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Discarded(disc) if disc.seat == d.key.seat)));
    assert!(!t
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Paid(_) | EventKind::Violation(_))));
}

#[test]
fn wrong_pong_and_false_win_leave_the_same_discard_due() {
    for preset in [sichuan_xuezhan(), hubei_kawuxing()] {
        for (mode, action, code) in [
            (
                FaultMode::WrongPongOnOwnTurn,
                Action::Pong(None),
                "wrong_pong",
            ),
            (FaultMode::FalseWin, Action::Win, "false_win"),
        ] {
            let mut runner = first_discard(preset.clone());
            let before = runner.game().snapshot();
            let d = dispatch_next(&mut runner);
            assert!(!legal(&d).contains(&action));
            let t = play(&mut runner, &d, &fault(mode));
            assert!(t
                .events
                .iter()
                .any(|e| e.kind == EventKind::Attempted(action.clone())));
            let retry = check_retry(&mut runner, &before, &d, &t, code);
            complete_discard(&mut runner, &retry);
        }
    }
}

#[test]
fn missed_discard_expires_only_once_even_after_restore() {
    for preset in [sichuan_xuezhan(), hubei_kawuxing()] {
        let mut runner = first_discard(preset);
        let before = runner.game().snapshot();
        let d = dispatch_next(&mut runner);
        let t = runner.expire(d.id).unwrap();
        assert!(t
            .events
            .iter()
            .any(|e| e.kind == EventKind::Expired(obligation(&before, &d.key))));
        let retry = check_retry(&mut runner, &before, &d, &t, "missed_discard");
        let expired = runner.game().snapshot();
        assert_eq!(
            runner.expire(retry.id),
            Err(RunError::Engine(EngineError::DuplicateReply))
        );
        assert_eq!(runner.game().snapshot(), expired);

        let mut restored = bind(
            Game::restore(expired.clone()).unwrap(),
            RunLimits::default(),
        );
        let d = restored.dispatch(retry.key.clone(), NOW).unwrap();
        assert_eq!(
            restored.expire(d.id),
            Err(RunError::Engine(EngineError::DuplicateReply))
        );
        assert_eq!(restored.game().snapshot(), expired);
        let d = restored.dispatch(retry.key.clone(), NOW).unwrap();
        complete_discard(&mut restored, &d);

        // A different obligation gets a new deadline.
        advance_to(&mut restored, Phase::Discard);
        let next = restored.game().snapshot();
        let d = dispatch_next(&mut restored);
        assert_ne!(obligation(&next, &d.key), obligation(&expired, &retry.key));
        let t = restored.expire(d.id).unwrap();
        check_retry(&mut restored, &next, &d, &t, "missed_discard");
    }
}

// Stop before *any* response to the first discard with a legal win.
fn winning_window(preset: Ruleset, seed: u64) -> (Runner, SeatMap<Dispatch>) {
    let mut runner = start(preset, seed, RunLimits::default());
    let bot = baseline();
    loop {
        let replies: SeatMap<_> = waiting(&runner)
            .into_iter()
            .map(|key| (key.seat, runner.dispatch(key, NOW).unwrap()))
            .collect();
        if replies
            .values()
            .any(|d| legal(d).contains(&Action::Pass) && legal(d).contains(&Action::Win))
        {
            assert_eq!(runner.game().snapshot().phase, Phase::DiscardClaims);
            return (runner, replies);
        }
        for d in replies.values() {
            play(&mut runner, d, &bot);
        }
    }
}

#[test]
fn false_claim_forfeits_only_the_offenders_response() {
    // DrawDiscard exposes a winning 7筒 from North and a winning 5条 from West.
    for (preset, seed, winner, offender) in [
        (sichuan_xuezhan(), 5, SeatId::SOUTH, SeatId::EAST),
        (hubei_kawuxing(), 1011, SeatId::EAST, SeatId::SOUTH),
    ] {
        let (mut runner, mut replies) = winning_window(preset, seed);
        let before = runner.game().snapshot();
        let win = replies.remove(winner).unwrap();
        let bad = replies.remove(offender).unwrap();
        assert!(legal(&win).contains(&Action::Win));
        assert!(!legal(&bad).contains(&Action::Win));
        let t = play(&mut runner, &bad, &fault(FaultMode::FalseWin));
        assert!(t.events.is_empty());
        assert!(!waiting(&runner).contains(&bad.key));
        assert!(waiting(&runner).contains(&win.key));
        assert_eq!(runner.game().snapshot().wall, before.wall);
        for d in replies.values() {
            assert!(play(&mut runner, d, &scripted(Action::Pass))
                .events
                .is_empty());
        }
        let t = play(&mut runner, &win, &scripted(Action::Win));
        assert_fine(
            &before,
            &bad.key,
            &t.events,
            "false_win",
            Recovery::ForfeitClaim,
        );
        assert!(t
            .events
            .iter()
            .any(|e| e.kind == EventKind::ClaimsResolved(Resolution::Wins(vec![winner]))));
        let wins: Vec<_> = t
            .events
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Won { seat, .. } => Some(seat),
                _ => None,
            })
            .collect();
        assert_eq!(wins, [winner]);
        runner.game().verify_tile_conservation().unwrap();
        runner.game().verify_ledger_conservation().unwrap();
    }
}

#[test]
fn optional_win_expiry_has_the_same_effect_as_passing() {
    for (preset, seed) in [(sichuan_xuezhan(), 5), (hubei_kawuxing(), 1011)] {
        let (mut runner, replies) = winning_window(preset, seed);
        let before = runner.game().snapshot();
        let mut control = bind(Game::restore(before.clone()).unwrap(), RunLimits::default());
        let mut events = Vec::new();
        for d in replies.values() {
            assert!(legal(d).contains(&Action::Pass));
            events.extend(runner.expire(d.id).unwrap().events);
            let pass = control.dispatch(d.key.clone(), NOW).unwrap();
            play(&mut control, &pass, &scripted(Action::Pass));
        }
        for d in replies.values() {
            assert!(events.iter().any(|e| e.cause.as_ref() == Some(&d.key)
                && e.kind == EventKind::Expired(obligation(&before, &d.key))));
        }
        assert!(events
            .iter()
            .any(|e| e.kind == EventKind::ClaimsResolved(Resolution::Unclaimed)));
        assert!(!events.iter().any(|e| matches!(
            e.kind,
            EventKind::Paid(_) | EventKind::Violation(_) | EventKind::Won { .. }
        )));
        let after = runner.game().snapshot();
        let passed = control.game().snapshot();
        assert_eq!(after.wall, passed.wall);
        assert_eq!(after.seat_states, passed.seat_states);
        assert_eq!(after.pending_window, passed.pending_window);
        assert_eq!(after.phase, passed.phase);
        assert_eq!(after.turn, passed.turn);
    }
}

#[test]
fn sichuan_excluded_chi_is_atomic() {
    let mut runner = first_discard(sichuan_xuezhan());
    advance_to(&mut runner, Phase::DiscardClaims);
    let before = runner.game().snapshot();
    let key = waiting(&runner)[0].clone();
    let d = runner.dispatch(key.clone(), NOW).unwrap();
    let action = scripted(Action::Chi(None))
        .choose_request(&d.request)
        .unwrap();
    assert!(matches!(
        runner.reply(d.id, action, NOW),
        Err(RunError::Engine(EngineError::Impossible(_)))
    ));
    assert_eq!(runner.game().snapshot(), before);
    let d = runner.dispatch(key, NOW).unwrap();
    play(&mut runner, &d, &scripted(Action::Pass));
}

#[test]
fn watchdog_preserves_committed_fine_and_retries_without_gameplay_expiry() {
    for preset in [sichuan_xuezhan(), hubei_kawuxing()] {
        for phase in [Phase::Discard, Phase::DiscardClaims] {
            let limit = Duration::from_millis(40);
            let limits = RunLimits {
                bot_timeout: limit,
                ..RunLimits::default()
            };
            let mut runner = start(preset.clone(), 42, limits);
            advance_to(&mut runner, Phase::Discard);
            let d = dispatch_next(&mut runner);
            let fine = play(&mut runner, &d, &fault(FaultMode::WrongPongOnOwnTurn));
            assert!(fine
                .events
                .iter()
                .any(|e| matches!(e.kind, EventKind::Paid(_))));
            advance_to(&mut runner, phase);

            let before = runner.game().snapshot();
            let key = waiting(&runner)[0].clone();
            let clock = FakeClock::new(Duration::from_secs(3));
            let elapsed = limit + Duration::from_millis(1);
            let mut d = runner.dispatch(key.clone(), clock.now()).unwrap();
            let action = baseline().choose_request(&d.request).unwrap();
            // Exercise both timeout paths on the very same uncommitted decision.
            for poll in [true, false] {
                clock.advance(elapsed);
                let err = if poll {
                    runner.check_progress(clock.now()).unwrap_err()
                } else {
                    runner.reply(d.id, action.clone(), clock.now()).unwrap_err()
                };
                assert_eq!(
                    err,
                    RunError::BotDecisionTimeout(TimeoutInfo {
                        seat: key.seat,
                        phase,
                        dispatch_id: d.id,
                        decision_key: key.clone(),
                        bot_id: Some(BotId::new(BOT_ID)),
                        elapsed,
                        limit,
                    })
                );
                assert_eq!(runner.game().snapshot(), before);
                let retry = runner.retry(key.clone(), clock.now()).unwrap();
                assert_ne!(retry.id, d.id);
                assert_eq!(retry.key, key);
                assert_eq!(retry.request, d.request);
                assert_eq!(
                    runner.reply(d.id, action.clone(), clock.now()),
                    Err(RunError::StaleDispatch)
                );
                assert_eq!(runner.game().snapshot(), before);
                d = retry;
            }
            let t = runner.reply(d.id, action, clock.now()).unwrap();
            assert!(!waiting(&runner).contains(&key));
            assert!(!t.events.iter().any(|e| matches!(
                e.kind,
                EventKind::Expired(_) | EventKind::Violation(_) | EventKind::Paid(_)
            )));
        }
    }
}

#[test]
fn supervised_watchdog_times_out_a_blocked_bot_without_advancing_the_game() {
    let limits = RunLimits {
        bot_timeout: Duration::from_millis(20),
        ..RunLimits::default()
    };
    let mut runner = start(sichuan_xuezhan(), 42, limits);
    advance_to(&mut runner, Phase::Discard);
    let before = runner.game().status();
    let bots = runner
        .game()
        .ruleset()
        .seat_count()
        .seats()
        .map(|seat| (seat, fault(FaultMode::Sleep(Duration::from_millis(400)))))
        .collect();
    let clock = MonotonicClock::new();
    let started = clock.now();
    let result = runner.run_bot_game_supervised(bots, &clock, true);
    let elapsed = clock.now() - started;
    assert!(matches!(result, Err(RunError::BotDecisionTimeout(_))));
    assert!(
        elapsed < Duration::from_millis(150),
        "watchdog took {elapsed:?}"
    );
    assert_eq!(runner.game().status(), before);
}

#[test]
fn infinite_wrong_pong_is_bounded_across_fresh_keys() {
    const ATTEMPTS: u32 = 3;
    let limits = RunLimits {
        max_attempts_per_obligation: ATTEMPTS,
        ..RunLimits::default()
    };
    let mut runner = start(sichuan_xuezhan(), 7, limits);
    advance_to(&mut runner, Phase::Discard);
    let before = runner.game().snapshot();
    let due = obligation(&before, &waiting(&runner)[0]);
    let bots: SeatMap<_> = before
        .ruleset
        .seat_count()
        .seats()
        .map(|seat| (seat, fault(FaultMode::InfiniteWrongPong)))
        .collect();
    assert_eq!(
        runner.run_bot_game(&bots, &FakeClock::default(), true),
        Err(RunError::NoProgress)
    );
    let after = runner.game().snapshot();
    assert_eq!(after.wall, before.wall);
    assert_eq!(obligation(&after, &waiting(&runner)[0]), due);
    let violations = after.events[before.events.len()..].iter()
        .filter(|e| matches!(&e.kind, EventKind::Violation(v) if v.obligation == due && v.plan.code.as_str() == "wrong_pong"))
        .count();
    assert_eq!(violations, ATTEMPTS as usize);
    runner.game().verify_ledger_conservation().unwrap();
}

#[test]
fn game_decision_limit_stops_even_a_bot_making_legal_progress() {
    const DECISIONS: u32 = 12;
    let limits = RunLimits {
        max_decisions_per_game: DECISIONS,
        ..RunLimits::default()
    };
    let mut runner = start(sichuan_xuezhan(), 7, limits);
    let bots: SeatMap<_> = runner
        .game()
        .ruleset()
        .seat_count()
        .seats()
        .map(|seat| (seat, baseline()))
        .collect();
    assert_eq!(
        runner.run_bot_game(&bots, &FakeClock::default(), true),
        Err(RunError::NoProgress)
    );

    // Count individual replies, including those buffered in simultaneous windows.
    let mut control = start(sichuan_xuezhan(), 7, RunLimits::default());
    for _ in 0..DECISIONS {
        let d = dispatch_next(&mut control);
        play(&mut control, &d, &baseline());
    }
    assert_eq!(runner.game().snapshot(), control.game().snapshot());
}
