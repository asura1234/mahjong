//! Focused regression probes for undo-point phase reconstruction in `history.rs`.

use mahjong_bindings::{
    load_fixture, BotProfile, ExpireHumanRequest, LoadFixtureRequest, LoadReplayRequest,
    MahjongSession, SessionPhase, SubmitActionRequest,
};
use mahjong_types::{Action, SeatId};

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
