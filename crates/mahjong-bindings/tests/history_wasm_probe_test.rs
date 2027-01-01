//! Focused regression probes for undo-point phase reconstruction in `history.rs`.

use mahjong_bindings::{
    load_fixture, BotProfile, ExpireHumanRequest, LoadFixtureRequest, LoadReplayRequest,
    MahjongSession, NewGameRequest, SessionPhase, SubmitActionRequest,
};
use mahjong_types::{Action, NativeScore, SeatId, SortPlan};

#[test]
fn reconstruct_undo_points_preserves_discard_phase_after_own_turn_false_pong() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "own-turn-violations".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("own-turn-violations fixture");

    let before_view = session.seat_view().expect("before view");
    assert_eq!(before_view.phase, SessionPhase::Discard);

    let after_false_pong = session
        .submit_action(SubmitActionRequest {
            action: Action::Pong(None),
            key: None,
            step_bots_after: false,
            max_bot_steps: None,
        })
        .expect("false pong retries same discard obligation");
    assert_eq!(after_false_pong.view.phase, SessionPhase::Discard);

    let legal_discard = after_false_pong
        .view
        .human_decision
        .expect("human discard decision")
        .legal_actions
        .into_iter()
        .find(|a| matches!(a, Action::Discard(_)))
        .expect("legal discard action");
    let _after_discard = session
        .submit_action(SubmitActionRequest {
            action: legal_discard,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(32),
        })
        .expect("legal discard");

    let exported = session.export_replay().expect("export replay");
    let reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
    .expect("reload replay");

    let reloaded_view = reloaded.seat_view().expect("reloaded view");
    assert!(
        reloaded_view.undo_points.len() >= 3,
        "expected >= 3 undo points, got {:?}",
        reloaded_view.undo_points
    );
    assert_eq!(
        reloaded_view.undo_points[2].phase,
        SessionPhase::Discard,
        "undo point for own discard turn with false Pong should reconstruct as Discard, got {:?}",
        reloaded_view.undo_points
    );
}

#[test]
fn reconstruct_undo_points_preserves_response_phase_after_expired_claim_window() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "response-window-no-legal-call".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("response-window-no-legal-call fixture");

    let before_view = session.seat_view().expect("before view");
    assert_eq!(before_view.phase, SessionPhase::Response);
    let response_point = before_view
        .undo_points
        .last()
        .expect("current response undo point")
        .point;

    let _after_expire = session
        .expire_human(ExpireHumanRequest {
            key: None,
            obligation: None,
            step_bots_after: true,
            max_bot_steps: Some(32),
        })
        .expect("expire response window");

    let exported = session.export_replay().expect("export replay");
    let reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
    .expect("reload replay");

    let reloaded_view = reloaded.seat_view().expect("reloaded view");
    let reconstructed = reloaded_view
        .undo_points
        .iter()
        .find(|entry| entry.point == response_point)
        .unwrap_or_else(|| {
            panic!(
                "missing reconstructed response undo point {:?} in {:?}",
                response_point, reloaded_view.undo_points
            )
        });
    assert_eq!(
        reconstructed.phase,
        SessionPhase::Response,
        "expired response window undo point should reconstruct as Response, got {:?}",
        reconstructed
    );
}

#[test]
fn reconstruct_undo_points_preserves_opening_bonus_phase_after_flower_replacement_pass() {
    let mut session = MahjongSession::new_game(NewGameRequest {
        preset_id: "malaysia-3p".to_owned(),
        seed: 1001,
        seat_count: None,
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(SortPlan::Automatic),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some("opening-bonus-flower-pass".to_owned()),
        rule_changes: Vec::new(),
        starting_score: Some(NativeScore::ZERO),
    })
    .expect("start malaysia-3p game");

    let before_view = session.seat_view().expect("before view");
    assert_eq!(before_view.phase, SessionPhase::OpeningBonus);
    let opening_point = before_view
        .undo_points
        .first()
        .expect("opening bonus undo point")
        .point;
    assert_eq!(before_view.undo_points[0].phase, SessionPhase::OpeningBonus);

    let _after_pass = session
        .submit_action(SubmitActionRequest {
            action: Action::Pass,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("pass opening bonus");

    let exported = session.export_replay().expect("export replay");
    let reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
    .expect("reload replay");

    let reloaded_view = reloaded.seat_view().expect("reloaded view");
    let reconstructed = reloaded_view
        .undo_points
        .iter()
        .find(|entry| entry.point == opening_point)
        .unwrap_or_else(|| {
            panic!(
                "missing reconstructed opening bonus undo point {:?} in {:?}",
                opening_point, reloaded_view.undo_points
            )
        });
    assert_eq!(
        reconstructed.phase,
        SessionPhase::OpeningBonus,
        "opening bonus undo point after opening flower replacement should reconstruct as OpeningBonus, got {:?}",
        reconstructed
    );
}

#[test]
fn reconstruct_undo_points_preserves_opening_bonus_phase_after_expired_setup_window() {
    let mut session = MahjongSession::new_game(NewGameRequest {
        preset_id: "changsha".to_owned(),
        seed: 1001,
        seat_count: Some(4),
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(SortPlan::Automatic),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some("opening-bonus-expired".to_owned()),
        rule_changes: Vec::new(),
        starting_score: Some(NativeScore::ZERO),
    })
    .expect("start changsha game");

    let before_view = session.seat_view().expect("before view");
    assert_eq!(before_view.phase, SessionPhase::OpeningBonus);
    let opening_point = before_view
        .undo_points
        .first()
        .expect("opening bonus undo point")
        .point;
    assert_eq!(before_view.undo_points[0].phase, SessionPhase::OpeningBonus);

    let _after_expire = session
        .expire_human(ExpireHumanRequest {
            key: None,
            obligation: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("expire opening bonus");

    let exported = session.export_replay().expect("export replay");
    let reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
    .expect("reload replay");

    let reloaded_view = reloaded.seat_view().expect("reloaded view");
    let reconstructed = reloaded_view
        .undo_points
        .iter()
        .find(|entry| entry.point == opening_point)
        .unwrap_or_else(|| {
            panic!(
                "missing reconstructed opening bonus undo point {:?} in {:?}",
                opening_point, reloaded_view.undo_points
            )
        });
    assert_eq!(
        reconstructed.phase,
        SessionPhase::OpeningBonus,
        "expired opening bonus undo point should reconstruct as OpeningBonus, got {:?}",
        reconstructed
    );
}
