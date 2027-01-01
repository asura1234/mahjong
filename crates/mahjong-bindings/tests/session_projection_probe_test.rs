//! Focused behavioral probes for `MahjongSession` lifecycle and projection contracts.

use mahjong_bindings::{
    load_fixture, BotProfile, LoadFixtureRequest, LoadReplayRequest, MahjongSession,
    NewGameRequest, RearrangeOperation, RearrangeRequest, SessionPhase, StepBotsRequest,
    SubmitActionRequest, UndoRequest, DEFAULT_PRESET_ID,
};
use mahjong_types::{
    Action, BranchId, GameStatus, LayoutEdit, Ruling, SeatId, SeatTileId, SortPlan,
};

#[test]
fn seat_view_omits_abandoned_branch_settlement_after_undo_from_finished_hand() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-multi-win-settlement".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("load multi-win fixture");

    let after_win = session
        .submit_action(SubmitActionRequest {
            action: Action::Win,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(512),
        })
        .expect("human self-draw win");

    let mut cur_view = after_win.view;
    for _ in 0..8 {
        if matches!(cur_view.status, GameStatus::Finished(_)) {
            break;
        }
        cur_view = session
            .step_bots(StepBotsRequest {
                max_steps: Some(512),
                auto_draw_human: false,
            })
            .expect("bots settle hand")
            .view;
    }
    assert!(matches!(cur_view.status, GameStatus::Finished(_)));
    assert!(
        cur_view.settlement.is_some(),
        "finished hand must include settlement"
    );

    let undone = session
        .undo(UndoRequest {
            steps: Some(1),
            point: None,
        })
        .expect("undo from finished hand onto new branch");

    assert_eq!(undone.view.branch, BranchId(1));
    assert!(matches!(undone.view.status, GameStatus::Waiting(_)));
    assert!(undone.view.result.is_none());
    assert!(
        undone.view.settlement.is_none(),
        "unfinished forked branch must not inherit settlement from abandoned branch 0"
    );
}

#[test]
fn rearrange_sequence_failure_does_not_partially_mutate_layout_or_revision() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "manual-sorting".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("load manual-sorting fixture");

    let before = session.seat_view().expect("seat view before");
    let first_tile = before.seat_view.layout.rows[0][0];

    let err = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::Sequence {
                edits: vec![
                    LayoutEdit::Move {
                        tile: first_tile,
                        row: 0,
                        gap: 2,
                    },
                    LayoutEdit::Move {
                        tile: SeatTileId(999_999),
                        row: 0,
                        gap: 0,
                    },
                ],
            },
            expected_revision: Some(before.layout_revision),
        })
        .expect_err("sequence with invalid second edit must fail");
    let _ = err;

    let after = session
        .seat_view()
        .expect("seat view after failed sequence");
    assert_eq!(
        after.layout_revision, before.layout_revision,
        "failed rearrange sequence must not advance layout_revision"
    );
    assert_eq!(
        after.seat_view.layout, before.seat_view.layout,
        "failed rearrange sequence must leave hand layout unchanged"
    );
}

#[test]
fn move_to_upper_row_on_policy_with_fallback_does_not_partially_mutate_when_edit_limit_exceeded() {
    let mut session = MahjongSession::new_game(NewGameRequest {
        preset_id: DEFAULT_PRESET_ID.to_owned(),
        seed: 2026,
        seat_count: Some(4),
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(SortPlan::PolicyWithFallback),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some("policy-fallback-atomic-rearrange".to_owned()),
        rule_changes: Vec::new(),
        starting_score: None,
    })
    .expect("new PolicyWithFallback game");

    for _ in 0..8 {
        let view = session.seat_view().expect("view");
        if view.phase == SessionPhase::Discard && view.human_decision.is_some() {
            break;
        }
        let action = view.human_decision.expect("setup decision").legal_actions[0].clone();
        session
            .submit_action(SubmitActionRequest {
                action,
                key: None,
                step_bots_after: true,
                max_bot_steps: Some(16),
            })
            .expect("advance setup");
    }

    let before = session.seat_view().expect("discard turn view");
    assert_eq!(before.phase, SessionPhase::Discard);
    assert_eq!(before.seat_view.own.arrange_edits_remaining, Some(1));
    assert_eq!(before.seat_view.layout.rows.len(), 1);

    let second_tile = before.seat_view.layout.rows[0][1];
    let _err = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::MoveToUpperRow {
                tile: second_tile,
                gap: None,
            },
            expected_revision: Some(before.layout_revision),
        })
        .expect_err("2-step MoveToUpperRow must fail when arrange_edits_remaining == 1");

    let after = session.seat_view().expect("view after failed promote");
    assert_eq!(
        after.layout_revision, before.layout_revision,
        "failed MoveToUpperRow must not advance layout_revision"
    );
    assert_eq!(
        after.seat_view.layout, before.seat_view.layout,
        "failed MoveToUpperRow must not partially move the tile"
    );
    assert_eq!(
        after.seat_view.own.arrange_edits_remaining,
        Some(1),
        "failed MoveToUpperRow must not consume the single arrange edit allowance"
    );
}

#[test]
fn move_to_upper_row_with_default_gap_on_tile_already_in_upper_row_moves_to_row_end() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "two-row-hand".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("load two-row-hand fixture");

    let before = session.seat_view().expect("two-row view");
    assert_eq!(before.seat_view.layout.rows.len(), 2);
    assert!(before.seat_view.layout.rows[0].len() >= 2);
    let first_upper = before.seat_view.layout.rows[0][0];

    let moved = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::MoveToUpperRow {
                tile: first_upper,
                gap: None,
            },
            expected_revision: Some(before.layout_revision),
        })
        .expect(
            "MoveToUpperRow with gap: None on an upper-row tile should move it to end of row 0",
        );

    assert_eq!(
        moved.view.seat_view.layout.rows[0].last(),
        Some(&first_upper),
        "tile should land at the trailing gap of row 0"
    );
}

#[test]
fn classify_action_matches_submit_action_for_unsorted_exchange_handles() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-opening-setup".to_owned(),
        seed: Some(1003),
        preset_id: None,
    })
    .expect("load sichuan-opening-setup");

    let view = session.seat_view().expect("opening view");
    let Action::Exchange([h0, h1, h2]) = view
        .human_decision
        .expect("exchange decision")
        .legal_actions[0]
        .clone()
    else {
        panic!("expected Action::Exchange");
    };
    let unsorted = Action::Exchange([h2, h0, h1]);

    let ruling = session
        .classify_action(&unsorted)
        .expect("classify unsorted exchange");
    assert_eq!(
        ruling,
        Ruling::Legal,
        "classify_action must agree with submit_action for unsorted Action::Exchange handles"
    );

    let step = session
        .submit_action(SubmitActionRequest {
            action: unsorted,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(8),
        })
        .expect("submit unsorted exchange");
    assert_eq!(step.view.phase, SessionPhase::MissingSuit);
}

#[test]
fn rearrange_before_submit_does_not_create_duplicate_undo_points_or_diverge_on_reload() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-opening-setup".to_owned(),
        seed: Some(1003),
        preset_id: None,
    })
    .expect("load sichuan-opening-setup");

    let initial = session.seat_view().expect("initial view");
    assert_eq!(initial.phase, SessionPhase::Exchange);
    assert_eq!(initial.undo_points.len(), 1);

    let tile_to_move = initial.seat_view.layout.rows[0][0];
    let after_rearrange = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::Edit {
                edit: LayoutEdit::Move {
                    tile: tile_to_move,
                    row: 0,
                    gap: 3,
                },
            },
            expected_revision: Some(initial.layout_revision),
        })
        .expect("rearrange during exchange");

    let ex_action = after_rearrange
        .view
        .human_decision
        .expect("exchange decision")
        .legal_actions[0]
        .clone();
    let after_ex = session
        .submit_action(SubmitActionRequest {
            action: ex_action,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("submit exchange");
    assert_eq!(after_ex.view.phase, SessionPhase::MissingSuit);

    let exported = session.export_replay().expect("export replay");
    let reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: exported.practice_god_view_used,
    })
    .expect("reload replay");
    let reloaded_view = reloaded.seat_view().expect("reloaded view");

    assert_eq!(
        after_ex.view.undo_points.len(),
        2,
        "after 1 human decision (Exchange -> MissingSuit), live undo_points must have 2 entries (got {:?})",
        after_ex.view.undo_points
    );
    assert_eq!(
        after_ex.view.undo_points.len(),
        reloaded_view.undo_points.len(),
        "live and reloaded undo_points must match"
    );
}

#[test]
fn reload_after_discard_turn_rearrange_does_not_duplicate_undo_point() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-opening-setup".to_owned(),
        seed: Some(1003),
        preset_id: None,
    })
    .expect("load sichuan-opening-setup");

    for _ in 0..8 {
        let view = session.seat_view().expect("view");
        if view.phase == SessionPhase::Discard && view.human_decision.is_some() {
            break;
        }
        let action = view
            .human_decision
            .expect("setup decision")
            .legal_actions[0]
            .clone();
        session
            .submit_action(SubmitActionRequest {
                action,
                key: None,
                step_bots_after: true,
                max_bot_steps: Some(16),
            })
            .expect("advance setup to discard");
    }

    let before_rearrange = session.seat_view().expect("discard view");
    assert_eq!(before_rearrange.phase, SessionPhase::Discard);
    let live_count = before_rearrange.undo_points.len();
    assert_eq!(live_count, 3, "expected Exchange, MissingSuit, Discard");

    let tile_to_move = before_rearrange.seat_view.layout.rows[0][0];
    let after_rearrange = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::Edit {
                edit: LayoutEdit::Move {
                    tile: tile_to_move,
                    row: 0,
                    gap: 3,
                },
            },
            expected_revision: Some(before_rearrange.layout_revision),
        })
        .expect("rearrange on own discard turn");
    assert_eq!(
        after_rearrange.view.undo_points.len(),
        live_count,
        "live undo_points must remain unchanged after discard-turn rearrange"
    );

    let exported = session.export_replay().expect("export replay");
    let mut reloaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: exported.practice_god_view_used,
    })
    .expect("reload replay after discard-turn rearrange");
    let reloaded_view = reloaded.seat_view().expect("reloaded view");

    assert_eq!(
        reloaded_view.undo_points.len(),
        live_count,
        "reloading after an in-turn discard rearrange must not duplicate the active Discard undo point (got {:?})",
        reloaded_view.undo_points
    );

    let undone = reloaded
        .undo(UndoRequest {
            steps: Some(1),
            point: None,
        })
        .expect("undo 1 step from discard turn");
    assert_eq!(
        undone.view.phase,
        SessionPhase::MissingSuit,
        "1-step undo from Discard turn after reload must rewind to MissingSuit, not stay on Discard"
    );
}
