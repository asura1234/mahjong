//! End-to-end integration tests for `mahjong-bindings`.

use std::collections::BTreeSet;

use mahjong_bindings::{
    list_fixtures, list_presets, load_fixture, preset_summary, BindingError, BindingErrorCode,
    BotProfile, ExpireHumanRequest, LoadFixtureRequest, LoadPositionRequest, LoadReplayRequest,
    MahjongSession, NewGameRequest, PresetFamily, RearrangeOperation, RearrangeRequest,
    SessionPhase, StepBotsRequest, SubmitActionRequest, UndoRequest, DEFAULT_PRESET_ID,
};
use mahjong_types::{
    Action, BranchId, EngineError, GameStatus, Kong, LayoutEdit, OwnFact, Recovery, Ruling, SeatId,
    SortPlan, Suit, TileKind, VisibleEvent,
};

#[test]
fn preset_catalog_lists_all_48_presets_with_sichuan_default() {
    let presets = list_presets().expect("catalog must resolve all 48 presets");
    assert_eq!(presets.len(), 48);

    let default_entries: Vec<_> = presets.iter().filter(|p| p.is_default).collect();
    assert_eq!(default_entries.len(), 1);
    assert_eq!(default_entries[0].id, DEFAULT_PRESET_ID);
    assert_eq!(default_entries[0].family, PresetFamily::Sichuan);
    assert_eq!(default_entries[0].seat_count, 4);
    assert!(default_entries[0].rules_summary.capabilities.missing_suit);
    assert!(default_entries[0]
        .rules_summary
        .capabilities
        .exchange_direction
        .is_some());

    let guangdong_count = presets
        .iter()
        .filter(|p| p.family == PresetFamily::GuangdongDazhong)
        .count();
    assert_eq!(guangdong_count, 5);

    let sanma = preset_summary("sanma-nuki").expect("sanma-nuki exists");
    assert_eq!(sanma.seat_count, 3);
    assert_eq!(sanma.family, PresetFamily::Riichi);

    let err = preset_summary("does-not-exist").expect_err("unknown preset must fail");
    assert_eq!(err.to_wire().code, BindingErrorCode::UnknownPreset);
}

#[test]
fn invalid_seat_count_for_preset_is_rejected() {
    let err = MahjongSession::new_game(NewGameRequest {
        preset_id: DEFAULT_PRESET_ID.to_owned(),
        seed: 1,
        seat_count: Some(3),
        human_seat: None,
        dealer: None,
        human_sort_plan: None,
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: None,
        rule_changes: Vec::new(),
        starting_score: None,
    })
    .err()
    .expect("mismatched seat count must fail");
    assert_eq!(err.to_wire().code, BindingErrorCode::InvalidConfig);
}

#[test]
fn all_11_qa_fixtures_load_cleanly_and_expose_expected_states() {
    let catalog = list_fixtures();
    assert_eq!(catalog.len(), 11);
    let ids: BTreeSet<&str> = catalog.iter().map(|f| f.id.as_str()).collect();
    for expected in [
        "manual-sorting",
        "two-row-hand",
        "sichuan-opening-setup",
        "response-window-legal-peng",
        "response-window-no-legal-call",
        "own-turn-violations",
        "sichuan-multi-win-settlement",
        "undo-and-branching",
        "saved-games-resume",
        "multi-ruleset-smoke",
        "god-view-isolation",
    ] {
        assert!(ids.contains(expected), "missing fixture {expected}");
        let session = load_fixture(&LoadFixtureRequest {
            fixture_id: expected.to_owned(),
            seed: None,
            preset_id: None,
        })
        .unwrap_or_else(|e| panic!("fixture {expected} failed to load: {e}"));
        let view = session.seat_view().expect("seat view must succeed");
        assert!(!view.seat_view.hand.is_empty());
    }

    let err = load_fixture(&LoadFixtureRequest {
        fixture_id: "nonexistent".to_owned(),
        seed: None,
        preset_id: None,
    })
    .err()
    .expect("unknown fixture must fail");
    assert_eq!(err.to_wire().code, BindingErrorCode::UnknownFixture);
}

#[test]
fn manual_sorting_and_two_row_hand_keep_drawn_tile_in_lower_row() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "manual-sorting".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("manual-sorting fixture");

    let initial = session.seat_view().expect("initial seat view");
    assert_eq!(initial.phase, SessionPhase::Discard);
    assert_eq!(initial.seat_view.layout.rows.len(), 1);
    let drawn_info = initial.drawn_slot.expect("dealer has drawn tile");
    assert_eq!(drawn_info.row, 0);
    assert!(drawn_info.is_lower_row);

    // Promote the first tile to the upper row (`rows[0]`), keeping remaining tiles + drawn in lower row (`rows[1]`).
    let first_tile = initial.seat_view.layout.rows[0][0];
    let promoted = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::MoveToUpperRow {
                tile: first_tile,
                gap: None,
            },
            expected_revision: Some(initial.layout_revision),
        })
        .expect("promote to upper row");
    assert_eq!(promoted.view.seat_view.layout.rows.len(), 2);
    assert_eq!(promoted.view.seat_view.layout.rows[0], vec![first_tile]);
    let after_drawn = promoted.view.drawn_slot.expect("drawn tile preserved");
    assert_eq!(after_drawn.row, 1);
    assert!(after_drawn.is_lower_row);

    // Verify `two-row-hand` fixture directly starts in 2 rows with drawn in lower row.
    let mut two_row = load_fixture(&LoadFixtureRequest {
        fixture_id: "two-row-hand".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("two-row-hand fixture");
    let two_view = two_row.seat_view().expect("two row view");
    assert_eq!(two_view.seat_view.layout.rows.len(), 2);
    let two_drawn = two_view.drawn_slot.expect("drawn slot present");
    assert_eq!(two_drawn.row, 1);
    assert!(two_drawn.is_lower_row);

    // Merge back to 1 row cleanly.
    let merged = two_row
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::Edit {
                edit: LayoutEdit::Merge,
            },
            expected_revision: Some(two_view.layout_revision),
        })
        .expect("merge succeeds");
    assert_eq!(merged.view.seat_view.layout.rows.len(), 1);
}

#[test]
fn sichuan_opening_setup_progresses_exchange_missing_suit_discard_and_offturn_rearrange() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-opening-setup".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("opening setup");

    let ex_view = session.seat_view().expect("exchange view");
    assert_eq!(ex_view.phase, SessionPhase::Exchange);
    assert!(!ex_view.dice_rolls.is_empty());

    // Off-turn / setup rearrange uses Command::Rearrange!
    let tile_to_move = ex_view.seat_view.layout.rows[0][0];
    let arranged = session
        .rearrange(RearrangeRequest {
            operation: RearrangeOperation::Edit {
                edit: LayoutEdit::Move {
                    tile: tile_to_move,
                    row: 0,
                    gap: 3,
                },
            },
            expected_revision: Some(ex_view.layout_revision),
        })
        .expect("setup Command::Rearrange succeeds");
    assert_eq!(arranged.view.seat_view.layout.rows[0][3], tile_to_move);

    // Submit 换三张 + step bots -> lands in 定缺.
    let ex_action = arranged
        .view
        .human_decision
        .expect("human exchange decision")
        .legal_actions[0]
        .clone();
    let after_ex = session
        .submit_action(SubmitActionRequest {
            action: ex_action,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("exchange succeeds");
    assert_eq!(after_ex.view.phase, SessionPhase::MissingSuit);

    // Submit 定缺 + step bots -> lands on East's Discard turn.
    let ms_action = after_ex
        .view
        .human_decision
        .expect("human missing suit decision")
        .legal_actions[0]
        .clone();
    let after_ms = session
        .submit_action(SubmitActionRequest {
            action: ms_action,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("missing suit succeeds");
    assert_eq!(after_ms.view.phase, SessionPhase::Discard);
}

#[test]
fn response_window_legal_peng_and_no_legal_call_and_own_turn_violations() {
    // 1. Legal 碰 response window.
    let mut peng_session = load_fixture(&LoadFixtureRequest {
        fixture_id: "response-window-legal-peng".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("legal peng fixture");
    let peng_view = peng_session.seat_view().expect("peng view");
    assert_eq!(peng_view.phase, SessionPhase::Response);
    let decision = peng_view.human_decision.expect("human response decision");
    let offered = decision.offered.expect("offered discard");
    assert_eq!(offered.from, SeatId::SOUTH);
    assert_eq!(offered.kind, Some(TileKind::suited(Suit::Wan, 5)));

    let legal_peng = decision
        .legal_actions
        .iter()
        .find(|a| matches!(a, Action::Pong(Some(_))))
        .cloned()
        .expect("legal Pong must be present");
    assert_eq!(
        peng_session.classify_action(&legal_peng).expect("classify"),
        Ruling::Legal
    );

    let after_peng = peng_session
        .submit_action(SubmitActionRequest {
            action: legal_peng,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(8),
        })
        .expect("submit legal peng");
    assert_eq!(after_peng.view.phase, SessionPhase::Discard);
    assert_eq!(after_peng.view.seat_view.turn, Some(SeatId::EAST));

    // 2. Response window with no legal call (only Pass is legal; Pong(None) is Punishable).
    let mut no_call = load_fixture(&LoadFixtureRequest {
        fixture_id: "response-window-no-legal-call".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("no legal call fixture");
    let no_call_view = no_call.seat_view().expect("no call view");
    assert_eq!(no_call_view.phase, SessionPhase::Response);
    let no_call_decision = no_call_view.human_decision.expect("decision");
    assert_eq!(no_call_decision.legal_actions, vec![Action::Pass]);
    let ruling = no_call
        .classify_action(&Action::Pong(None))
        .expect("classify false pong");
    assert!(matches!(
        ruling,
        Ruling::Punishable(plan) if plan.recovery == Recovery::ForfeitClaim
    ));

    // Expire response window -> treated as Pass cleanly.
    let expired_claim = no_call
        .expire_human(ExpireHumanRequest {
            key: None,
            obligation: None,
            step_bots_after: true,
            max_bot_steps: Some(8),
        })
        .expect("expire response as pass");
    assert!(expired_claim
        .visible_delta
        .events
        .iter()
        .any(|ev| matches!(ev, VisibleEvent::Private(OwnFact::Expired(_)))));

    // 3. Own turn violations + 漏打 once.
    let mut viol_session = load_fixture(&LoadFixtureRequest {
        fixture_id: "own-turn-violations".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("own turn violations fixture");
    let own_ruling = viol_session
        .classify_action(&Action::Pong(None))
        .expect("classify own-turn false pong");
    assert!(matches!(
        own_ruling,
        Ruling::Punishable(plan) if plan.recovery == Recovery::RetrySameObligation
    ));
    let after_false_pong = viol_session
        .submit_action(SubmitActionRequest {
            action: Action::Pong(None),
            key: None,
            step_bots_after: false,
            max_bot_steps: None,
        })
        .expect("false pong penalized and retried");
    assert_eq!(after_false_pong.view.phase, SessionPhase::Discard);
    assert!(after_false_pong
        .visible_delta
        .events
        .iter()
        .any(|ev| matches!(ev, VisibleEvent::Private(OwnFact::Violation(_)))));

    // False kong also punishable.
    assert!(matches!(
        viol_session
            .classify_action(&Action::Kong(Kong::Unspecified))
            .expect("classify false kong"),
        Ruling::Punishable(_)
    ));

    // First discard timer expiry -> 漏打 fine once, discard remains due.
    let first_exp = viol_session
        .expire_human(ExpireHumanRequest {
            key: None,
            obligation: None,
            step_bots_after: false,
            max_bot_steps: None,
        })
        .expect("first 漏打 expiry succeeds");
    assert_eq!(first_exp.view.phase, SessionPhase::Discard);
    assert!(first_exp
        .visible_delta
        .events
        .iter()
        .any(|ev| matches!(ev, VisibleEvent::Private(OwnFact::Expired(_)))));

    // Second expiry on same discard obligation -> DuplicateReply.
    let second_exp = viol_session
        .expire_human(ExpireHumanRequest {
            key: None,
            obligation: None,
            step_bots_after: false,
            max_bot_steps: None,
        })
        .expect_err("second 漏打 on same obligation must fail");
    assert_eq!(
        second_exp,
        BindingError::Engine(EngineError::DuplicateReply)
    );
}

#[test]
fn sichuan_multi_win_settlement_retires_human_and_settles_with_bots() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-multi-win-settlement".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("multi-win fixture");

    let view = session.seat_view().expect("view");
    assert_eq!(view.phase, SessionPhase::Discard);
    let decision = view.human_decision.expect("human decision");
    assert!(
        decision.legal_actions.contains(&Action::Win),
        "human East must have legal 自摸 Action::Win"
    );

    let after_win = session
        .submit_action(SubmitActionRequest {
            action: Action::Win,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(512),
        })
        .expect("human win and bot continuation to settlement");

    assert!(
        !after_win.view.seat_view.table[SeatId::EAST.index()].active,
        "East must retire after winning in 血战到底"
    );
    // Step any remaining bot turns to full settlement.
    let mut cur_status = after_win.view.status;
    for _ in 0..8 {
        if matches!(cur_status, GameStatus::Finished(_)) {
            break;
        }
        let stepped = session
            .step_bots(StepBotsRequest {
                max_steps: Some(512),
                auto_draw_human: false,
            })
            .expect("bots finish hand");
        cur_status = stepped.view.status;
    }
    assert!(
        matches!(cur_status, GameStatus::Finished(_)),
        "blood-battle hand must reach full settlement after human retires"
    );
}

#[test]
fn undo_branching_and_replay_jsonl_and_saved_position_round_trip() {
    let mut session = load_fixture(&LoadFixtureRequest {
        fixture_id: "undo-and-branching".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("undo fixture");

    let before = session.seat_view().expect("before undo");
    assert_eq!(before.branch, BranchId(0));
    assert!(
        before.undo_points.len() >= 3,
        "expected >= 3 undo points, got {}",
        before.undo_points.len()
    );

    // Undo 1 step -> forks BranchId(1) while preserving BranchId(0).
    let undo1 = session
        .undo(UndoRequest {
            steps: Some(1),
            point: None,
        })
        .expect("undo 1 step");
    assert_eq!(undo1.view.branch, BranchId(1));
    assert!(undo1.view.branches.iter().any(|b| b.branch == BranchId(0)));
    assert!(undo1.view.branches.iter().any(|b| b.branch == BranchId(1)));

    // Multi-step undo (2 steps back) -> forks BranchId(2) preserving BranchId(0) and BranchId(1).
    let undo2 = session
        .undo(UndoRequest {
            steps: Some(2),
            point: None,
        })
        .expect("undo 2 steps");
    assert_eq!(undo2.view.branch, BranchId(2));
    assert_eq!(undo2.view.branches.len(), 3);

    // Export ReplayJsonl (local + archive + seat + SavedPosition) and round-trip all 3!
    let exported = session.export_replay().expect("export replay");
    assert!(exported.events_jsonl.contains("BranchStarted"));
    assert!(!exported.seat_export_jsonl.is_empty());

    let local_loaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta.clone()),
        events_jsonl: Some(exported.events_jsonl.clone()),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: exported.practice_god_view_used,
    })
    .expect("local ReplayJsonl load");
    assert_eq!(
        local_loaded.seat_view().expect("local view").branch,
        BranchId(2)
    );

    let archive_loaded = MahjongSession::load_replay(LoadReplayRequest {
        meta: None,
        events_jsonl: None,
        archive_jsonl: Some(exported.archive_jsonl.clone()),
        catalog_json: Some(exported.catalog_json.clone()),
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: exported.practice_god_view_used,
    })
    .expect("archive ReplayJsonl load");
    assert_eq!(
        archive_loaded
            .seat_view()
            .expect("archive view")
            .seat_view
            .hand,
        undo2.view.seat_view.hand
    );

    let pos_jsonl = exported
        .saved_position_jsonl
        .expect("clean boundary must produce SavedPosition");
    let resumed = MahjongSession::load_position(LoadPositionRequest {
        position_jsonl: pos_jsonl,
        new_game_id: Some("resumed-from-position".to_owned()),
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
    .expect("SavedPosition resume");
    let resumed_view = resumed.seat_view().expect("resumed view");
    assert_eq!(resumed_view.game_id.0, "resumed-from-position");
    assert_eq!(resumed_view.seat_view.hand, undo2.view.seat_view.hand);
}

#[test]
fn god_view_isolation_marks_practice_flag_without_leaking_or_altering_play() {
    let mut session_a = load_fixture(&LoadFixtureRequest {
        fixture_id: "god-view-isolation".to_owned(),
        seed: Some(2025),
        preset_id: None,
    })
    .expect("god-view-isolation A");
    let mut session_b = load_fixture(&LoadFixtureRequest {
        fixture_id: "god-view-isolation".to_owned(),
        seed: Some(2025),
        preset_id: None,
    })
    .expect("god-view-isolation B");

    let view_before = session_a.seat_view().expect("seat view before");
    assert!(!view_before.practice_god_view_used);
    let view_json = serde_json::to_string(&view_before).expect("serialize seat view");
    assert!(!view_json.contains("wall_remaining"));
    assert!(!view_json.contains("wall_order"));
    assert!(!view_json.contains("deal_seed"));

    // Open God View on session A only.
    let god = session_a.god_view().expect("god view");
    assert!(god.practice_god_view_used);
    assert_eq!(god.seats.len(), 4);
    assert!(god.seats.iter().all(|s| !s.hand.is_empty()));
    assert!(god.remaining_wall_count > 0);
    let god_json = serde_json::to_string(&god).expect("serialize god view");
    assert!(!god_json.contains("wall_remaining"));
    assert!(!god_json.contains("wall_order"));

    // Seat view hides private hands again while preserving practice_god_view_used.
    let view_after = session_a.seat_view().expect("seat view after god view");
    assert!(view_after.practice_god_view_used);
    assert_eq!(view_after.seat_view, view_before.seat_view);

    // Practice flag survives undo!
    let after_undo = session_a
        .undo(UndoRequest {
            steps: Some(1),
            point: None,
        })
        .expect("undo preserves practice flag");
    assert!(after_undo.view.practice_god_view_used);

    // Now test that toggling God View does NOT alter subsequent bot choices:
    // re-sync session_b via same undo and compare discard + bot stepping.
    let _b_undo = session_b
        .undo(UndoRequest {
            steps: Some(1),
            point: None,
        })
        .expect("undo B");
    let action_a = session_a
        .seat_view()
        .expect("view a")
        .human_decision
        .expect("dec a")
        .legal_actions[0]
        .clone();
    let action_b = session_b
        .seat_view()
        .expect("view b")
        .human_decision
        .expect("dec b")
        .legal_actions[0]
        .clone();
    assert_eq!(action_a, action_b);

    let step_a = session_a
        .submit_action(SubmitActionRequest {
            action: action_a,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("step a");
    let step_b = session_b
        .submit_action(SubmitActionRequest {
            action: action_b,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(16),
        })
        .expect("step b");
    assert_eq!(step_a.bot_steps, step_b.bot_steps);
    assert_eq!(step_a.view.seat_view, step_b.view.seat_view);
}

#[test]
fn visible_since_cursor_concatenation_matches_seat_history() {
    let mut session = MahjongSession::new_game(NewGameRequest {
        preset_id: DEFAULT_PRESET_ID.to_owned(),
        seed: 77,
        seat_count: Some(4),
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(SortPlan::Automatic),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some("cursor-test".to_owned()),
        rule_changes: Vec::new(),
        starting_score: None,
    })
    .expect("new game");

    let mut accumulated = Vec::new();
    let d1 = session.visible_since(false).expect("first delta");
    assert!(!d1.events.is_empty());
    accumulated.extend(d1.events);

    // Repeating at frozen boundary returns empty delta.
    let d_empty = session.visible_since(false).expect("empty delta");
    assert!(d_empty.events.is_empty());

    // Submit 换三张 + step bots, collect delta from StepResult.
    let ex_action = session
        .seat_view()
        .expect("view")
        .human_decision
        .expect("dec")
        .legal_actions[0]
        .clone();
    let step = session
        .submit_action(SubmitActionRequest {
            action: ex_action,
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(8),
        })
        .expect("exchange");
    accumulated.extend(step.visible_delta.events);
    assert_eq!(accumulated, step.view.seat_view.history);
}

#[test]
fn multi_ruleset_smoke_supports_mcr_and_three_seat_sanma() {
    let mcr = load_fixture(&LoadFixtureRequest {
        fixture_id: "multi-ruleset-smoke".to_owned(),
        seed: None,
        preset_id: None,
    })
    .expect("mcr-144 smoke");
    let mcr_view = mcr.seat_view().expect("mcr view");
    assert_eq!(mcr_view.preset_id.as_str(), "mcr-144");
    assert_eq!(mcr_view.seat_count, 4);

    let sanma = load_fixture(&LoadFixtureRequest {
        fixture_id: "multi-ruleset-smoke".to_owned(),
        seed: Some(99),
        preset_id: Some("sanma-nuki".to_owned()),
    })
    .expect("sanma-nuki smoke");
    let sanma_view = sanma.seat_view().expect("sanma view");
    assert_eq!(sanma_view.preset_id.as_str(), "sanma-nuki");
    assert_eq!(sanma_view.seat_count, 3);
}

#[test]
fn drawn_tile_sits_at_far_right_lower_row_after_exchange_and_unsorted_exchange_succeeds() {
    let manual = load_fixture(&LoadFixtureRequest {
        fixture_id: "manual-sorting".to_owned(),
        seed: Some(1001),
        preset_id: None,
    })
    .expect("manual-sorting");
    let m_view = manual.seat_view().expect("m view");
    let m_drawn = m_view.drawn_slot.expect("drawn slot present");
    assert!(m_drawn.is_lower_row);
    assert_eq!(m_drawn.slot, 13);

    let two_row = load_fixture(&LoadFixtureRequest {
        fixture_id: "two-row-hand".to_owned(),
        seed: Some(1002),
        preset_id: None,
    })
    .expect("two-row-hand");
    let t_view = two_row.seat_view().expect("t view");
    let t_drawn = t_view.drawn_slot.expect("two-row drawn slot present");
    assert!(t_drawn.is_lower_row);
    assert_eq!(t_drawn.row_count, 2);
    assert_eq!(t_drawn.slot, 7);

    // Unsorted exchange handles must normalize cleanly into MissingSuit.
    let mut opening = load_fixture(&LoadFixtureRequest {
        fixture_id: "sichuan-opening-setup".to_owned(),
        seed: Some(1003),
        preset_id: None,
    })
    .expect("sichuan-opening-setup");
    let open_view = opening.seat_view().expect("open view");
    let Action::Exchange([h0, h1, h2]) = open_view
        .human_decision
        .expect("opening decision")
        .legal_actions[0]
        .clone()
    else {
        panic!("expected Action::Exchange");
    };
    let step = opening
        .submit_action(SubmitActionRequest {
            action: Action::Exchange([h2, h0, h1]),
            key: None,
            step_bots_after: true,
            max_bot_steps: Some(8),
        })
        .expect("unsorted exchange must succeed");
    assert_eq!(step.view.phase, SessionPhase::MissingSuit);

    // Preset catalog contains zero forbidden Botzone display strings.
    let presets = list_presets().expect("presets");
    assert!(presets
        .iter()
        .all(|p| !p.name.to_ascii_lowercase().contains("botzone")));
}
