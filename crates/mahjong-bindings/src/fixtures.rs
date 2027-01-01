//! Deterministic QA fixtures supporting all 11 `bot:qa` scenarios.
//!
//! Every fixture constructs a genuine, conserved [`mahjong_core::Game`] state via `Game::start`
//! or `Game::start_with_fixed_dice` and genuine engine transitions — never fabricated views.

use mahjong_types::{Action, LayoutEdit, NativeScore, SeatId, SortPlan, Suit};

use crate::catalog::DEFAULT_PRESET_ID;
use crate::error::BindingError;
use crate::fixtures_fixed::{
    fixture_response_window_legal_peng, fixture_response_window_no_legal_call,
    fixture_sichuan_multi_win_settlement,
};
use crate::session::MahjongSession;
use crate::wire::{
    BotProfile, FixtureSummary, LoadFixtureRequest, LoadReplayRequest, NewGameRequest,
    RearrangeOperation, RearrangeRequest, SessionPhase, StepBotsRequest, SubmitActionRequest,
};

/// Return metadata for all 11 deterministic QA fixtures.
pub fn list_fixtures() -> Vec<FixtureSummary> {
    vec![
        FixtureSummary {
            id: "manual-sorting".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "1-row manual-sort Sichuan hand on East's discard turn with separate drawn slot".to_owned(),
        },
        FixtureSummary {
            id: "two-row-hand".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "2-row manual-sort Sichuan hand with upper row (rows[0]) and lower row (rows[1]) containing drawn slot".to_owned(),
        },
        FixtureSummary {
            id: "sichuan-opening-setup".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Freshly dealt Sichuan hand at the 换三张 opening phase before 定缺".to_owned(),
        },
        FixtureSummary {
            id: "response-window-legal-peng".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Discard response window where human East holds a legal 碰 against South's discard".to_owned(),
        },
        FixtureSummary {
            id: "response-window-no-legal-call".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Discard response window where human East has only legal 过 while call buttons remain testable as punishable".to_owned(),
        },
        FixtureSummary {
            id: "own-turn-violations".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Own discard turn with missing-suit tiles present so false 碰/杠/胡 are punishable and non-missing-suit discards are blocked by 定缺".to_owned(),
        },
        FixtureSummary {
            id: "sichuan-multi-win-settlement".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Sichuan 血战到底 hand where human East can 自摸 immediately and remaining bots play to multi-win settlement".to_owned(),
        },
        FixtureSummary {
            id: "undo-and-branching".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Mid-hand Sichuan state with >= 3 human decision boundaries ready for multi-step 悔棋 branch forking".to_owned(),
        },
        FixtureSummary {
            id: "saved-games-resume".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Mid-hand Sichuan game round-tripped through ReplayJsonl ready for resume verification".to_owned(),
        },
        FixtureSummary {
            id: "multi-ruleset-smoke".to_owned(),
            default_preset_id: "mcr-144".to_owned(),
            description: "Non-Sichuan ruleset (default MCR 144 with flowers and 吃; overridable via preset_id)".to_owned(),
        },
        FixtureSummary {
            id: "god-view-isolation".to_owned(),
            default_preset_id: DEFAULT_PRESET_ID.to_owned(),
            description: "Mid-hand Sichuan session with practice_god_view_used=false ready to verify seat/god view isolation".to_owned(),
        },
    ]
}

/// Load one of the 11 deterministic QA fixtures into a live [`MahjongSession`].
pub fn load_fixture(request: &LoadFixtureRequest) -> Result<MahjongSession, BindingError> {
    match request.fixture_id.as_str() {
        "manual-sorting" => fixture_manual_sorting(request.seed.unwrap_or(1001)),
        "two-row-hand" => fixture_two_row_hand(request.seed.unwrap_or(1002)),
        "sichuan-opening-setup" => fixture_sichuan_opening_setup(request.seed.unwrap_or(1003)),
        "response-window-legal-peng" => fixture_response_window_legal_peng(),
        "response-window-no-legal-call" => fixture_response_window_no_legal_call(),
        "own-turn-violations" => fixture_own_turn_violations(request.seed.unwrap_or(1006)),
        "sichuan-multi-win-settlement" => fixture_sichuan_multi_win_settlement(),
        "undo-and-branching" => fixture_undo_and_branching(request.seed.unwrap_or(1008)),
        "saved-games-resume" => fixture_saved_games_resume(request.seed.unwrap_or(1009)),
        "multi-ruleset-smoke" => fixture_multi_ruleset_smoke(
            request.preset_id.as_deref().unwrap_or("mcr-144"),
            request.seed.unwrap_or(1010),
        ),
        "god-view-isolation" => fixture_god_view_isolation(request.seed.unwrap_or(1011)),
        unknown => Err(BindingError::UnknownFixture(unknown.to_owned())),
    }
}

fn start_sichuan_session(
    seed: u64,
    sort_plan: SortPlan,
    tag: &str,
) -> Result<MahjongSession, BindingError> {
    MahjongSession::new_game(NewGameRequest {
        preset_id: DEFAULT_PRESET_ID.to_owned(),
        seed,
        seat_count: Some(4),
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(sort_plan),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some(format!("fixture-{tag}-{seed}")),
        rule_changes: Vec::new(),
        starting_score: Some(NativeScore::ZERO),
    })
}

fn advance_past_opening_setup(session: &mut MahjongSession) -> Result<(), BindingError> {
    for _ in 0..8 {
        let view = session.seat_view()?;
        if view.phase == SessionPhase::Discard && view.human_decision.is_some() {
            return Ok(());
        }
        if let Some(decision) = view.human_decision {
            let action = decision
                .legal_actions
                .first()
                .cloned()
                .ok_or(BindingError::NoPendingDecision)?;
            let _step = session.submit_action(SubmitActionRequest {
                action,
                key: Some(decision.key),
                step_bots_after: true,
                max_bot_steps: Some(16),
            })?;
        } else {
            let _step = session.step_bots(StepBotsRequest {
                max_steps: Some(16),
                auto_draw_human: true,
            })?;
        }
    }
    Ok(())
}

fn fixture_manual_sorting(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Manual, "manual-sorting")?;
    advance_past_opening_setup(&mut session)?;
    Ok(session)
}

fn fixture_two_row_hand(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Manual, "two-row-hand")?;
    advance_past_opening_setup(&mut session)?;
    let view = session.seat_view()?;
    let split_tile = view
        .seat_view
        .layout
        .rows
        .first()
        .and_then(|row| row.get(5))
        .copied()
        .ok_or_else(|| BindingError::InvalidConfig("hand too short to split".to_owned()))?;
    let _step = session.rearrange(RearrangeRequest {
        operation: RearrangeOperation::Edit {
            edit: LayoutEdit::Split { after: split_tile },
        },
        expected_revision: Some(view.layout_revision),
    })?;
    Ok(session)
}

fn fixture_sichuan_opening_setup(seed: u64) -> Result<MahjongSession, BindingError> {
    start_sichuan_session(seed, SortPlan::Manual, "sichuan-opening-setup")
}

fn fixture_own_turn_violations(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Automatic, "own-turn-violations")?;
    let ex_view = session.seat_view()?;
    if let Some(decision) = ex_view.human_decision {
        let action = decision
            .legal_actions
            .first()
            .cloned()
            .ok_or(BindingError::NoPendingDecision)?;
        let _step = session.submit_action(SubmitActionRequest {
            action,
            key: Some(decision.key),
            step_bots_after: true,
            max_bot_steps: Some(8),
        })?;
    }
    let ms_view = session.seat_view()?;
    if let Some(decision) = ms_view.human_decision {
        let held_suit = ms_view
            .seat_view
            .hand
            .iter()
            .filter_map(|t| t.kind.suit())
            .next()
            .unwrap_or(Suit::Tiao);
        let _step = session.submit_action(SubmitActionRequest {
            action: Action::ChooseMissingSuit(held_suit),
            key: Some(decision.key),
            step_bots_after: true,
            max_bot_steps: Some(8),
        })?;
    }
    Ok(session)
}

fn fixture_undo_and_branching(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Automatic, "undo-and-branching")?;
    advance_past_opening_setup(&mut session)?;
    let mut discards_done = 0u8;
    for _ in 0..40 {
        let view = session.seat_view()?;
        if view.phase == SessionPhase::Discard && view.human_decision.is_some() {
            if discards_done >= 2 {
                return Ok(session);
            }
            if let Some(decision) = view.human_decision {
                let discard = decision
                    .legal_actions
                    .iter()
                    .find(|a| matches!(a, Action::Discard(_)))
                    .or_else(|| decision.legal_actions.first())
                    .cloned()
                    .ok_or(BindingError::NoPendingDecision)?;
                let _step = session.submit_action(SubmitActionRequest {
                    action: discard,
                    key: Some(decision.key),
                    step_bots_after: true,
                    max_bot_steps: Some(32),
                })?;
                discards_done += 1;
            }
        } else if let Some(decision) = view.human_decision {
            let pass_or_first = decision
                .legal_actions
                .iter()
                .find(|a| matches!(a, Action::Pass | Action::Draw))
                .or_else(|| decision.legal_actions.first())
                .cloned()
                .ok_or(BindingError::NoPendingDecision)?;
            let _step = session.submit_action(SubmitActionRequest {
                action: pass_or_first,
                key: Some(decision.key),
                step_bots_after: true,
                max_bot_steps: Some(32),
            })?;
        } else {
            let _step = session.step_bots(StepBotsRequest {
                max_steps: Some(32),
                auto_draw_human: true,
            })?;
        }
    }
    Ok(session)
}

fn fixture_saved_games_resume(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Automatic, "saved-games-resume")?;
    advance_past_opening_setup(&mut session)?;
    let view = session.seat_view()?;
    if let Some(decision) = view.human_decision {
        let discard = decision
            .legal_actions
            .iter()
            .find(|a| matches!(a, Action::Discard(_)))
            .cloned()
            .ok_or(BindingError::NoPendingDecision)?;
        let _step = session.submit_action(SubmitActionRequest {
            action: discard,
            key: Some(decision.key),
            step_bots_after: true,
            max_bot_steps: Some(32),
        })?;
    }
    for _ in 0..16 {
        let cur = session.seat_view()?;
        if cur.phase == SessionPhase::Discard && cur.human_decision.is_some() {
            break;
        }
        if let Some(decision) = cur.human_decision {
            let action = decision
                .legal_actions
                .iter()
                .find(|a| matches!(a, Action::Pass | Action::Draw))
                .or_else(|| decision.legal_actions.first())
                .cloned()
                .ok_or(BindingError::NoPendingDecision)?;
            let _step = session.submit_action(SubmitActionRequest {
                action,
                key: Some(decision.key),
                step_bots_after: true,
                max_bot_steps: Some(32),
            })?;
        } else {
            let _step = session.step_bots(StepBotsRequest {
                max_steps: Some(32),
                auto_draw_human: true,
            })?;
        }
    }
    let exported = session.export_replay()?;
    MahjongSession::load_replay(LoadReplayRequest {
        meta: Some(exported.meta),
        events_jsonl: Some(exported.events_jsonl),
        archive_jsonl: None,
        catalog_json: None,
        at: None,
        human_seat: Some(SeatId::EAST),
        bot_profile: BotProfile::BeginnerTreeSearch,
        practice_god_view_used: false,
    })
}

fn fixture_multi_ruleset_smoke(preset_id: &str, seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = MahjongSession::new_game(NewGameRequest {
        preset_id: preset_id.to_owned(),
        seed,
        seat_count: None,
        human_seat: Some(SeatId::EAST),
        dealer: Some(SeatId::EAST),
        human_sort_plan: Some(SortPlan::Automatic),
        bot_profile: BotProfile::BeginnerTreeSearch,
        game_id: Some(format!("fixture-multi-ruleset-{preset_id}-{seed}")),
        rule_changes: Vec::new(),
        starting_score: Some(NativeScore::ZERO),
    })?;
    advance_past_opening_setup(&mut session)?;
    Ok(session)
}

fn fixture_god_view_isolation(seed: u64) -> Result<MahjongSession, BindingError> {
    let mut session = start_sichuan_session(seed, SortPlan::Automatic, "god-view-isolation")?;
    advance_past_opening_setup(&mut session)?;
    Ok(session)
}
