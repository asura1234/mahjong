//! Trusted game runner, controller routing, watchdog, and batched headless simulation.

pub use mahjong_bots;
pub use mahjong_core;
pub use mahjong_rules_core;
pub use mahjong_rules_presets;
pub use mahjong_types;

pub mod batch;
pub mod controller;
pub mod runner;
pub mod watchdog;

pub use batch::{
    run_batch, run_batch_with_limits, BatchMatchup, BatchStats, MatchupConfig, MAX_BATCH_GAMES,
};
pub use controller::{
    Bot, BotError, Controller, DrawDiscardBot, FaultInjectingBot, FaultMode, ScriptedBot, SeatBot,
    TreeSearchBot, TreeSearchConfig,
};
pub use runner::{
    ConservationFailure, ConservationFailureKind, Dispatch, GameRunSummary, Request, RequestKind,
    RunError, RunMode, Runner, SeatRequest,
};
pub use watchdog::{Clock, FakeClock, MonotonicClock, RunLimits, TimeoutInfo};

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mahjong_core::Game;
    use mahjong_rules_core::resolve_ruleset;
    use mahjong_rules_presets::sichuan_xuezhan;
    use mahjong_types::{
        BotId, EventKind, GameConfig, GameId, GameStatus, NativeScore, Phase, ResolvedRuleset,
        SeatId, SeatMap, ShuffleSeed, SortPlan, StartingSeat,
    };

    use super::*;

    fn resolved_sichuan() -> ResolvedRuleset {
        resolve_ruleset(&sichuan_xuezhan(), &[]).expect("sichuan_xuezhan must resolve")
    }

    fn start_test_game(ruleset: &ResolvedRuleset, seed: u64) -> Game {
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
            id: GameId::new(format!("test-game-{seed}")),
            ruleset: ruleset.clone(),
            seats,
            sorting,
            dealer: SeatId::EAST,
            seed: ShuffleSeed(seed),
        };
        let (game, _) = Game::start(config).expect("game must start");
        game
    }

    fn bot_controllers(ruleset: &ResolvedRuleset) -> SeatMap<Controller> {
        ruleset
            .seat_count()
            .seats()
            .map(|s| (s, Controller::Bot(BotId::new(format!("bot-{}", s.0)))))
            .collect()
    }

    fn advance_to_first_discard(
        runner: &mut Runner,
        clock: &FakeClock,
    ) -> mahjong_types::DecisionKey {
        let bot = DrawDiscardBot::new();
        loop {
            match runner.game().status() {
                GameStatus::Waiting(keys) => {
                    for key in keys {
                        let view_phase = {
                            let h = runner
                                .dispatch_with_kind(key.clone(), RequestKind::Human, clock.now())
                                .expect("human dispatch");
                            match h.request {
                                Request::Human(sr) => sr.view.phase,
                                _ => unreachable!(),
                            }
                        };
                        if view_phase == Phase::Discard {
                            return key;
                        }
                        let d = runner
                            .dispatch_with_kind(key, RequestKind::DrawDiscard, clock.now())
                            .expect("re-dispatch");
                        let action = match &d.request {
                            Request::DrawDiscard(inp) => bot.choose(inp).expect("choose"),
                            _ => unreachable!(),
                        };
                        let _ = runner.reply(d.id, action, clock.now()).expect("reply");
                    }
                }
                GameStatus::Finished(_) => panic!("game finished before reaching Discard phase"),
            }
        }
    }

    #[test]
    fn watchdog_timeout_stale_reply_and_clean_retry() {
        let ruleset = resolved_sichuan();
        let game = start_test_game(&ruleset, 42);
        let clock = FakeClock::new(Duration::ZERO);
        let limits = RunLimits {
            bot_timeout: Duration::from_millis(50),
            ..RunLimits::default()
        };
        let mut runner = Runner::new(game, RunMode::EngineTest, bot_controllers(&ruleset), limits)
            .expect("runner");

        let keys = match runner.game().status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => panic!("expected waiting"),
        };
        let key = keys[0].clone();

        let dispatch = runner
            .dispatch_with_kind(key.clone(), RequestKind::DrawDiscard, clock.now())
            .expect("dispatch");
        let chosen_action = match &dispatch.request {
            Request::DrawDiscard(inp) => DrawDiscardBot::new().choose(inp).expect("choose"),
            _ => unreachable!(),
        };

        // Advance past bot_timeout and verify check_progress reports BotDecisionTimeout.
        clock.advance(Duration::from_millis(60));
        let err = runner
            .check_progress(clock.now())
            .expect_err("must time out");
        match err {
            RunError::BotDecisionTimeout(info) => {
                assert_eq!(info.seat, key.seat);
                assert_eq!(info.dispatch_id, dispatch.id);
                assert_eq!(info.decision_key, key);
                assert_eq!(info.limit, Duration::from_millis(50));
                assert!(info.elapsed >= Duration::from_millis(60));
            }
            other => panic!("expected BotDecisionTimeout, got {other:?}"),
        }

        // Late reply for the timed-out dispatch must be rejected as StaleDispatch.
        let late_err = runner
            .reply(dispatch.id, chosen_action.clone(), clock.now())
            .expect_err("late reply must fail");
        assert_eq!(late_err, RunError::StaleDispatch);

        // Clean retry issues a new DispatchId and succeeds without corrupting state.
        let retry_dispatch = runner
            .retry_with_kind(key.clone(), RequestKind::DrawDiscard, clock.now())
            .expect("retry");
        assert_ne!(retry_dispatch.id, dispatch.id);
        let transition = runner
            .reply(retry_dispatch.id, chosen_action, clock.now())
            .expect("retry reply must succeed");
        match transition.status {
            GameStatus::Waiting(remaining) => {
                assert!(
                    !remaining.contains(&key),
                    "completed decision key must no longer be pending"
                );
            }
            GameStatus::Finished(_) => {}
        }
    }

    #[test]
    fn infinite_wrong_pong_triggers_no_progress() {
        let ruleset = resolved_sichuan();
        let game = start_test_game(&ruleset, 7);
        let clock = FakeClock::new(Duration::ZERO);
        let limits = RunLimits {
            max_attempts_per_obligation: 4,
            ..RunLimits::default()
        };
        let mut runner = Runner::new(game, RunMode::EngineTest, bot_controllers(&ruleset), limits)
            .expect("runner");

        // Advance to Discard phase where Action::Pong(None) is a punishable 错碰.
        let _discard_key = advance_to_first_discard(&mut runner, &clock);

        let bots: SeatMap<SeatBot> = ruleset
            .seat_count()
            .seats()
            .map(|seat| {
                let bot =
                    FaultInjectingBot::new(DrawDiscardBot::new(), FaultMode::InfiniteWrongPong, 0);
                (seat, SeatBot::draw_discard(bot))
            })
            .collect();

        let err = runner
            .run_bot_game(&bots, &clock, false)
            .expect_err("infinite wrong pong must hit NoProgress");
        assert_eq!(err, RunError::NoProgress);
    }

    #[test]
    fn rules_expire_records_missed_discard_once_and_expires_claim_as_pass() {
        let ruleset = resolved_sichuan();
        let game = start_test_game(&ruleset, 11);
        let clock = FakeClock::new(Duration::ZERO);
        let mut runner = Runner::new(
            game,
            RunMode::EngineTest,
            bot_controllers(&ruleset),
            RunLimits::default(),
        )
        .expect("runner");

        // 1. Reach a Discard obligation and expire it: should record Expired (漏打) and keep discard due.
        let discard_key = advance_to_first_discard(&mut runner, &clock);
        let d1 = runner
            .dispatch_with_kind(discard_key.clone(), RequestKind::DrawDiscard, clock.now())
            .expect("dispatch discard");
        let t1 = runner.expire(d1.id).expect("first expire must succeed");
        assert!(
            t1.events
                .iter()
                .any(|e| matches!(e.kind, EventKind::Expired(_))),
            "expected EventKind::Expired on discard timeout"
        );

        // A second expire on the same discard obligation must be rejected by the engine (DuplicateReply).
        let next_key = match t1.status {
            GameStatus::Waiting(ref keys) => keys[0].clone(),
            GameStatus::Finished(_) => panic!("discard should still be pending after 漏打"),
        };
        assert_eq!(next_key.seat, discard_key.seat);
        let d2 = runner
            .dispatch_with_kind(next_key.clone(), RequestKind::DrawDiscard, clock.now())
            .expect("dispatch retry discard");
        let second_expire = runner.expire(d2.id);
        assert!(
            second_expire.is_err(),
            "second expire on same discard obligation must fail"
        );

        // 2. Now actually discard so a DiscardClaims window opens, then expire all claim responders as Pass.
        let d3 = runner
            .dispatch_with_kind(next_key, RequestKind::DrawDiscard, clock.now())
            .expect("dispatch discard after expire");
        let discard_action = match &d3.request {
            Request::DrawDiscard(inp) => DrawDiscardBot::new().choose(inp).expect("choose discard"),
            _ => unreachable!(),
        };
        let t_discard = runner
            .reply(d3.id, discard_action, clock.now())
            .expect("discard must succeed");

        if let GameStatus::Waiting(claim_keys) = t_discard.status {
            let mut expired_any = false;
            for ck in claim_keys {
                let cd = runner
                    .dispatch_with_kind(ck, RequestKind::DrawDiscard, clock.now())
                    .expect("dispatch claim");
                let ct = runner.expire(cd.id).expect("claim expire must succeed");
                if ct
                    .events
                    .iter()
                    .any(|e| matches!(e.kind, EventKind::Expired(_)))
                {
                    expired_any = true;
                }
            }
            assert!(expired_any, "expected claim expiration to record Expired");
        }
    }

    #[test]
    fn ten_game_smoke_all_matchups_with_per_step_conservation() {
        let ruleset = resolved_sichuan();
        for config in [
            MatchupConfig::FourDrawDiscard,
            MatchupConfig::FourTreeSearch,
            MatchupConfig::OneTreeSearchVsThreeDrawDiscard,
        ] {
            let stats = run_batch(&ruleset, config, 10, 100, true)
                .unwrap_or_else(|e| panic!("batch {config} failed: {e}"));
            assert_eq!(stats.games_completed, 10);
            assert_eq!(
                stats.tile_conservation_failures, 0,
                "tile conservation failure in {config}"
            );
            assert_eq!(
                stats.ledger_conservation_failures, 0,
                "ledger conservation failure in {config}"
            );
            assert!(stats.total_decisions > 0);
        }
    }
}
