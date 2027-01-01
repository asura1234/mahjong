//! Projection, arrangement-planning, and controller helpers for [`crate::MahjongSession`].

use mahjong_core::Game;
use mahjong_runner::Controller;
use mahjong_types::{
    Action, BotId, EngineError, HandLayout, LayoutEdit, OfferedTile, ResolvedRuleset, SeatId,
    SeatMap, SeatTileId, Snapshot, TileRef,
};

use crate::error::BindingError;
use crate::wire::{
    BotProfile, DrawnSlotInfo, GodSeatState, GodViewResponse, RearrangeOperation, SessionPhase,
};

pub(crate) fn build_controllers(
    ruleset: &ResolvedRuleset,
    human_seat: SeatId,
    bot_profile: BotProfile,
) -> SeatMap<Controller> {
    let prefix = match bot_profile {
        BotProfile::BeginnerTreeSearch => "tree_search_beginner",
        BotProfile::DrawDiscard => "draw_discard",
    };
    ruleset
        .seat_count()
        .seats()
        .map(|seat| {
            let controller = if seat == human_seat {
                Controller::Human
            } else {
                Controller::Bot(BotId::new(format!("{prefix}_{}", seat.0)))
            };
            (seat, controller)
        })
        .collect()
}

pub(crate) fn infer_human_seat(game: &Game) -> SeatId {
    let record = game.full_record();
    record
        .meta
        .seats
        .iter()
        .find(|seat| !seat.is_bot_placeholder)
        .map_or(SeatId::EAST, |seat| seat.seat)
}

pub(crate) fn lookup_preset_name(preset_id: &str) -> String {
    mahjong_rules_presets::preset_by_id(preset_id)
        .map_or_else(|| preset_id.to_owned(), |preset| preset.name)
}

pub(crate) fn compute_drawn_slot(
    layout: &HandLayout,
    drawn: Option<SeatTileId>,
) -> Option<DrawnSlotInfo> {
    let handle = drawn?;
    let (row, slot) = layout.find_tile(handle)?;
    let row_count = u8::try_from(layout.rows.len()).ok()?;
    let row_u8 = u8::try_from(row).ok()?;
    let slot_u8 = u8::try_from(slot).ok()?;
    Some(DrawnSlotInfo {
        handle,
        row: row_u8,
        slot: slot_u8,
        row_count,
        is_lower_row: row + 1 == layout.rows.len(),
    })
}

pub(crate) fn build_god_view_response(
    snapshot: Snapshot,
    phase: SessionPhase,
    practice_god_view_used: bool,
) -> GodViewResponse {
    let seats = snapshot
        .seat_states
        .iter()
        .map(|seat| GodSeatState {
            seat: seat.seat,
            active: seat.active,
            score: seat.score,
            hand: seat
                .hand
                .iter()
                .map(|&(_phys, handle, kind)| TileRef { handle, kind })
                .collect(),
            drawn: seat.drawn,
            layout: seat.layout.clone(),
            melds: seat.melds.clone(),
            discards: seat.discards.clone(),
            revealed: seat.revealed.clone(),
            restrictions: seat.restrictions.clone(),
        })
        .collect();
    let pending_offer = snapshot.pending_window.and_then(|window| {
        window.offer.map(|offer| OfferedTile {
            source: offer.source,
            from: offer.from,
            kind: Some(offer.kind),
        })
    });

    GodViewResponse {
        game_id: snapshot.game_id,
        branch: snapshot.branch,
        phase,
        practice_god_view_used,
        remaining_wall_count: snapshot.wall.cursor.live_remaining,
        dice_rolls: snapshot.wall.dice_rolls,
        seats,
        pending_offer,
    }
}

pub(crate) fn plan_rearrange_edits(
    layout: &HandLayout,
    operation: &RearrangeOperation,
) -> Result<Vec<LayoutEdit>, BindingError> {
    match operation {
        RearrangeOperation::Edit { edit } => Ok(vec![*edit]),
        RearrangeOperation::Sequence { edits } => Ok(edits.clone()),
        RearrangeOperation::MoveToUpperRow { tile, gap } => {
            let rows = &layout.rows;
            if rows.len() == 1 {
                let row0 = rows
                    .first()
                    .ok_or(BindingError::Engine(EngineError::InvalidArgument))?;
                if row0.len() < 2 {
                    return Err(BindingError::Engine(EngineError::InvalidArgument));
                }
                let pos = row0
                    .iter()
                    .position(|h| h == tile)
                    .ok_or(BindingError::Engine(EngineError::InvalidArgument))?;
                let mut edits = Vec::new();
                if pos != 0 {
                    edits.push(LayoutEdit::Move {
                        tile: *tile,
                        row: 0,
                        gap: 0,
                    });
                }
                edits.push(LayoutEdit::Split { after: *tile });
                Ok(edits)
            } else if rows.len() == 2 {
                let row0_len = rows.first().map_or(0, Vec::len);
                let in_row0 = rows.first().is_some_and(|r| r.contains(tile));
                let default_len = if in_row0 {
                    row0_len.saturating_sub(1)
                } else {
                    row0_len
                };
                let default_gap = u8::try_from(default_len)
                    .map_err(|_err| BindingError::Engine(EngineError::InvalidArgument))?;
                let target_gap = gap.unwrap_or(default_gap);
                Ok(vec![LayoutEdit::Move {
                    tile: *tile,
                    row: 0,
                    gap: target_gap,
                }])
            } else {
                Err(BindingError::Engine(EngineError::InvalidArgument))
            }
        }
    }
}

pub(crate) fn normalize_action(action: &Action) -> Action {
    if let Action::Exchange(mut handles) = *action {
        handles.sort();
        Action::Exchange(handles)
    } else {
        action.clone()
    }
}

pub(crate) fn simulate_rearrange_edits(
    layout: &HandLayout,
    edits: &[LayoutEdit],
) -> Result<(), BindingError> {
    let mut simulated = layout.clone();
    for &edit in edits {
        simulated = simulated
            .apply(edit)
            .ok_or(BindingError::Engine(EngineError::InvalidArgument))?;
    }
    Ok(())
}

pub(crate) fn action_kind_label(action: &Action) -> &'static str {
    match action {
        Action::Exchange(_) => "exchange",
        Action::ChooseMissingSuit(_) => "choose_missing_suit",
        Action::Draw => "draw",
        Action::ExposeFlower(_) => "expose_flower",
        Action::ExtractBonus(_) => "extract_bonus",
        Action::Discard(_) => "discard",
        Action::Chi(_) => "chi",
        Action::Pong(_) => "pong",
        Action::Kong(_) => "kong",
        Action::ChooseKongReplacement(_) => "choose_kong_replacement",
        Action::WinKongCandidate(_) => "win_kong_candidate",
        Action::Win => "win",
        Action::FlowerWin => "flower_win",
        Action::OpeningWin => "opening_win",
        Action::Pass => "pass",
        Action::Riichi(_) => "riichi",
        Action::Declare(_) => "declare",
        Action::Arrange(_) => "arrange",
        Action::EndTurn => "end_turn",
    }
}
