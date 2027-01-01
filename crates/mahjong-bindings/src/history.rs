//! Replay import/export (`ReplayJsonl`), undo-point discovery, and multi-step `悔棋` branching.

use std::io::Cursor;

use mahjong_core::{Game, ReplayJsonl};
use mahjong_types::{
    Action, ArchiveCatalog, BranchId, BranchMeta, ClaimSource, Event, EventKind, FullRecord,
    GameId, GameStatus, Phase, RecordRef, ReplayPoint, SavedPosition, SeatId,
};

use crate::error::BindingError;
use crate::wire::{
    ExportReplayResponse, LoadPositionRequest, LoadReplayRequest, SessionPhase, UndoPointSummary,
};

/// Return the committed `ReplayPoint` at the start of any open simultaneous window (before
/// uncommitted partial replies), or the last committed event otherwise.
pub(crate) fn clean_boundary_point(game: &Game) -> Result<ReplayPoint, BindingError> {
    let snapshot = game.snapshot();
    let pending_count = snapshot
        .pending_window
        .as_ref()
        .map_or(0, |window| window.submitted_replies.len());
    let committed_len = snapshot.events.len().saturating_sub(pending_count);
    let last = committed_len
        .checked_sub(1)
        .and_then(|idx| snapshot.events.get(idx))
        .ok_or_else(|| BindingError::InvalidConfig("game has no committed events".to_owned()))?;
    Ok(ReplayPoint {
        hand: last.hand,
        branch: last.branch,
        sequence: last.sequence,
    })
}

/// Compute the next unused [`BranchId`] strictly greater than all existing branches.
pub(crate) fn next_branch_id(branches: &[BranchMeta]) -> Result<BranchId, BindingError> {
    let max_id = branches.iter().map(|b| b.branch.0).max().unwrap_or(0);
    max_id
        .checked_add(1)
        .map(BranchId)
        .ok_or_else(|| BindingError::InvalidConfig("branch id overflow".to_owned()))
}

/// Fork `game` at `target` onto a new branch, preserving the original branch in full history.
pub(crate) fn fork_game_at(game: &Game, target: ReplayPoint) -> Result<Game, BindingError> {
    let record = game.full_record();
    let replayed = Game::replay(&record, target)?;
    let branch = next_branch_id(&record.meta.branches)?;
    let (forked, _transition) = replayed.fork(branch)?;
    Ok(forked)
}

/// Export full local, archive, seat-projected, and saved-position JSONL representations.
pub(crate) fn export_replay_bundle(
    game: &Game,
    human_seat: SeatId,
    practice_god_view_used: bool,
) -> Result<ExportReplayResponse, BindingError> {
    let record = game.full_record();

    let mut events_buf = Vec::new();
    ReplayJsonl::write_events(&mut events_buf, &record.events)?;
    let events_jsonl = String::from_utf8(events_buf)
        .map_err(|err| BindingError::Serialization(err.to_string()))?;

    let mut catalog = ArchiveCatalog::new();
    let _key = catalog.register(record.meta.ruleset.clone());
    let mut archive_buf = Vec::new();
    ReplayJsonl::write_game(&mut archive_buf, &record, &catalog)?;
    let archive_jsonl = String::from_utf8(archive_buf)
        .map_err(|err| BindingError::Serialization(err.to_string()))?;
    let catalog_json = serde_json::to_string(&catalog)
        .map_err(|err| BindingError::Serialization(err.to_string()))?;

    let mut seat_buf = Vec::new();
    ReplayJsonl::write_seat(&mut seat_buf, &record, human_seat)?;
    let seat_export_jsonl =
        String::from_utf8(seat_buf).map_err(|err| BindingError::Serialization(err.to_string()))?;

    let saved_position_jsonl = build_saved_position_jsonl(game, &record)?;

    Ok(ExportReplayResponse {
        meta: record.meta,
        events_jsonl,
        archive_jsonl,
        catalog_json,
        seat_export_jsonl,
        saved_position_jsonl,
        practice_god_view_used,
    })
}

fn build_saved_position_jsonl(
    game: &Game,
    record: &FullRecord,
) -> Result<Option<String>, BindingError> {
    let snapshot = game.snapshot();
    let can_save_position = snapshot
        .pending_window
        .as_ref()
        .is_some_and(|window| window.submitted_replies.is_empty());
    if !can_save_position {
        return Ok(None);
    }
    let position = SavedPosition {
        source: RecordRef {
            run_id: None,
            game_id: record.meta.game_id.clone(),
            archive_path: None,
        },
        at: snapshot.cursor,
        snapshot,
    };
    let mut pos_buf = Vec::new();
    ReplayJsonl::write_position(&mut pos_buf, &position)?;
    let text =
        String::from_utf8(pos_buf).map_err(|err| BindingError::Serialization(err.to_string()))?;
    Ok(Some(text))
}

/// Decode and replay a saved game from local (`meta` + `events_jsonl`) or archive JSONL.
pub(crate) fn load_game_from_replay(request: &LoadReplayRequest) -> Result<Game, BindingError> {
    let record = if let (Some(meta), Some(events_jsonl)) = (&request.meta, &request.events_jsonl) {
        let mut reader = Cursor::new(events_jsonl.as_bytes());
        ReplayJsonl::read_local(meta, &mut reader)?
    } else if let (Some(archive_jsonl), Some(catalog_json)) =
        (&request.archive_jsonl, &request.catalog_json)
    {
        let catalog: ArchiveCatalog = serde_json::from_str(catalog_json)
            .map_err(|err| BindingError::InvalidJson(err.to_string()))?;
        let mut reader = Cursor::new(archive_jsonl.as_bytes());
        ReplayJsonl::read_game(&mut reader, &catalog)?.ok_or_else(|| {
            BindingError::InvalidConfig("archive JSONL stream contained no game record".to_owned())
        })?
    } else {
        return Err(BindingError::InvalidConfig(
            "expected either (meta + events_jsonl) or (archive_jsonl + catalog_json)".to_owned(),
        ));
    };

    let target = request.at.unwrap_or(record.meta.resume_point);
    Ok(Game::replay(&record, target)?)
}

/// Decode a `SavedPosition` JSONL line and start a fresh resumable `Game`.
pub(crate) fn load_game_from_position(request: &LoadPositionRequest) -> Result<Game, BindingError> {
    let mut reader = Cursor::new(request.position_jsonl.as_bytes());
    let position = ReplayJsonl::read_position(&mut reader)?.ok_or_else(|| {
        BindingError::InvalidConfig("position JSONL stream contained no saved position".to_owned())
    })?;
    let new_id = match &request.new_game_id {
        Some(id) => GameId::new(id.clone()),
        None => GameId::new(format!("{}-resumed", position.snapshot.game_id.0)),
    };
    Ok(Game::resume_from(&position, new_id)?)
}

/// Reconstruct rewindable human decision boundaries along the active branch's ancestry.
pub(crate) fn reconstruct_undo_points(
    game: &Game,
    human_seat: SeatId,
) -> Result<Vec<UndoPointSummary>, BindingError> {
    let record = game.full_record();
    let active_events = active_lineage_events(&record)?;
    let mut points = Vec::new();
    let mut seen_windows = std::collections::BTreeSet::new();
    let mut step_index: u32 = 0;

    for (idx, event) in active_events.iter().enumerate() {
        let is_human_decision =
            matches!(event.kind, EventKind::Attempted(_) | EventKind::Expired(_))
                && event
                    .cause
                    .as_ref()
                    .is_some_and(|key| key.seat == human_seat);
        if !is_human_decision {
            continue;
        }
        let Some(cause) = &event.cause else {
            continue;
        };
        if !seen_windows.insert((cause.hand, cause.branch, cause.window)) {
            continue;
        }
        // Walk backwards to the last event before this window began.
        let mut boundary_idx = idx;
        while boundary_idx > 0 {
            let prev = active_events[boundary_idx - 1];
            let same_window = prev.cause.as_ref().is_some_and(|prev_key| {
                prev_key.hand == cause.hand
                    && prev_key.branch == cause.branch
                    && prev_key.window == cause.window
            });
            if same_window {
                boundary_idx -= 1;
            } else {
                break;
            }
        }
        let Some(boundary_event) = boundary_idx
            .checked_sub(1)
            .and_then(|i| active_events.get(i))
        else {
            continue;
        };
        let point = ReplayPoint {
            hand: boundary_event.hand,
            branch: boundary_event.branch,
            sequence: boundary_event.sequence,
        };
        if points
            .last()
            .is_some_and(|p: &UndoPointSummary| p.point == point)
        {
            continue;
        }
        let trigger = preceding_trigger_event(&active_events, boundary_idx);
        let phase = if let EventKind::Attempted(action) = &event.kind {
            infer_decision_phase(trigger, Some(action))
        } else if matches!(event.kind, EventKind::Expired(_)) {
            infer_decision_phase(trigger, None)
        } else {
            continue;
        };
        points.push(UndoPointSummary {
            point,
            phase,
            step_index,
        });
        step_index = step_index.saturating_add(1);
    }

    Ok(points)
}

fn active_lineage_events(record: &FullRecord) -> Result<Vec<&Event>, BindingError> {
    let at = record.meta.resume_point;
    let end = usize::try_from(at.sequence.0)
        .map_err(|_err| BindingError::InvalidConfig("sequence overflow".to_owned()))?;
    let events = record
        .events
        .get(..end)
        .ok_or_else(|| BindingError::InvalidConfig("resume_point out of bounds".to_owned()))?;

    let mut segments: Vec<(usize, usize)> = Vec::new();
    let mut limit = end;
    let mut branch = at.branch;
    while branch != BranchId(0) {
        let Some(start_idx) = events[..limit].iter().rposition(|event| {
            event.branch == branch && matches!(event.kind, EventKind::BranchStarted(_))
        }) else {
            return Err(BindingError::InvalidConfig(
                "missing BranchStarted event in lineage".to_owned(),
            ));
        };
        let EventKind::BranchStarted(parent) = events[start_idx].kind else {
            return Err(BindingError::InvalidConfig(
                "corrupt BranchStarted event".to_owned(),
            ));
        };
        let parent_end = usize::try_from(parent.sequence.0)
            .map_err(|_err| BindingError::InvalidConfig("parent sequence overflow".to_owned()))?;
        segments.push((start_idx, limit));
        branch = parent.branch;
        limit = parent_end;
    }
    segments.push((0, limit));
    segments.reverse();

    let mut lineage = Vec::new();
    for (seg_start, seg_end) in segments {
        if let Some(slice) = events.get(seg_start..seg_end) {
            lineage.extend(slice.iter());
        }
    }
    Ok(lineage)
}

fn preceding_trigger_event<'a>(
    active_events: &[&'a Event],
    boundary_idx: usize,
) -> Option<&'a EventKind> {
    let mut cursor = boundary_idx;
    while cursor > 0 {
        cursor -= 1;
        let kind = &active_events[cursor].kind;
        if !matches!(
            kind,
            EventKind::Arranged { .. } | EventKind::BranchStarted(_)
        ) {
            return Some(kind);
        }
    }
    None
}

fn infer_decision_phase(trigger: Option<&EventKind>, attempted: Option<&Action>) -> SessionPhase {
    if let Some(EventKind::ClaimOpened(offer)) = trigger {
        return match offer.source {
            ClaimSource::AddedKong | ClaimSource::ConcealedKong => SessionPhase::RobKong,
            ClaimSource::Discard | ClaimSource::Declaration(_) => SessionPhase::Response,
        };
    }
    match attempted {
        Some(Action::Exchange(_)) => SessionPhase::Exchange,
        Some(Action::ChooseMissingSuit(_)) => SessionPhase::MissingSuit,
        Some(Action::OpeningWin) => SessionPhase::OpeningBonus,
        Some(Action::Pass | Action::ExposeFlower(_))
            if matches!(
                trigger,
                Some(EventKind::HandStarted(_) | EventKind::FlowerExposed(_))
            ) =>
        {
            SessionPhase::OpeningBonus
        }
        Some(Action::Draw) => SessionPhase::Draw,
        Some(
            Action::ExposeFlower(_)
            | Action::ExtractBonus(_)
            | Action::Discard(_)
            | Action::Chi(_)
            | Action::Pong(_)
            | Action::Kong(_)
            | Action::ChooseKongReplacement(_)
            | Action::WinKongCandidate(_)
            | Action::Win
            | Action::FlowerWin
            | Action::Pass
            | Action::Riichi(_)
            | Action::Declare(_)
            | Action::Arrange(_)
            | Action::EndTurn,
        )
        | None => SessionPhase::Discard,
    }
}

/// Derive the UI-facing [`SessionPhase`] from the authoritative engine phase and pending actions.
pub(crate) fn derive_session_phase(
    raw_phase: Phase,
    status: &GameStatus,
    sample_legal: Option<&[mahjong_types::Action]>,
) -> SessionPhase {
    if matches!(status, GameStatus::Finished(_)) {
        return SessionPhase::Finished;
    }
    match raw_phase {
        Phase::Setup => {
            if let Some(actions) = sample_legal {
                if actions
                    .iter()
                    .any(|a| matches!(a, mahjong_types::Action::Exchange(_)))
                {
                    return SessionPhase::Exchange;
                }
                if actions
                    .iter()
                    .any(|a| matches!(a, mahjong_types::Action::ChooseMissingSuit(_)))
                {
                    return SessionPhase::MissingSuit;
                }
            }
            SessionPhase::OpeningBonus
        }
        Phase::Draw => SessionPhase::Draw,
        Phase::Discard => SessionPhase::Discard,
        Phase::DiscardClaims => SessionPhase::Response,
        Phase::RobKong => SessionPhase::RobKong,
        Phase::Settlement => SessionPhase::Settlement,
    }
}
