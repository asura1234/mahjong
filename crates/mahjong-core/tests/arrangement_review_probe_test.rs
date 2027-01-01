use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::{riichi, sichuan};
use mahjong_types::{
    Action, ArrangementView, Command, DecisionKey, EventKind, GameConfig, GameStatus, HandLayout,
    LayoutEdit, MovementKind, NativeScore, Ruleset, SeatId, SeatMap, SeatTileId, ShuffleSeed,
    SortPlan, StartingSeat, Transition,
};

fn build_config(preset: Ruleset, seed: u64, east_sort: SortPlan) -> GameConfig {
    let ruleset = preset.resolve(&[]).expect("resolve preset");
    let seat_count = ruleset.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "arrangement-probe".into(),
        ruleset,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
        seats: seat_count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25_000),
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: seat_count
            .seats()
            .map(|seat| {
                let plan = if seat == SeatId::EAST {
                    east_sort
                } else {
                    SortPlan::Manual
                };
                (seat, plan)
            })
            .collect(),
    }
}

fn pending_key(game: &Game, seat: SeatId) -> DecisionKey {
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected waiting game");
    };
    keys.into_iter()
        .find(|key| key.seat == seat)
        .expect("pending decision for seat")
}

fn submit_action(
    game: &mut Game,
    access: &SeatMap<SeatAccess>,
    seat: SeatId,
    action: Action,
) -> Transition {
    let key = pending_key(game, seat);
    game.submit(
        access.get(seat).expect("seat binding"),
        Command::Attempt { key, action },
    )
    .expect("submit action")
}

#[test]
fn visible_movement_reports_post_collapse_row_when_moving_sole_upper_row_tile_down() {
    let (mut game, _) = Game::start(build_config(
        riichi::riichi_wrc_2025(),
        42,
        SortPlan::Manual,
    ))
    .expect("start game");
    let access = game.bind_seats();

    let initial_view = game
        .view(access.get(SeatId::EAST).expect("east binding"))
        .expect("east view");
    assert_eq!(initial_view.layout.rows.len(), 1);
    let upper_tile = initial_view.layout.rows[0][0];

    // Split after the first tile so row 0 has only `upper_tile` (same shape as MoveToUpperRow).
    submit_action(
        &mut game,
        &access,
        SeatId::EAST,
        Action::Arrange(LayoutEdit::Split { after: upper_tile }),
    );
    let two_row_view = game
        .view(access.get(SeatId::EAST).expect("east binding"))
        .expect("east two-row view");
    assert_eq!(two_row_view.layout.rows.len(), 2);
    assert_eq!(two_row_view.layout.rows[0], vec![upper_tile]);

    // Move the sole tile in row 0 into row 1 at gap 3; row 0 becomes empty and collapses.
    submit_action(
        &mut game,
        &access,
        SeatId::EAST,
        Action::Arrange(LayoutEdit::Move {
            tile: upper_tile,
            row: 1,
            gap: 3,
        }),
    );

    let east_after = game
        .view(access.get(SeatId::EAST).expect("east binding"))
        .expect("east view after move");
    assert_eq!(east_after.layout.rows.len(), 1);
    assert_eq!(east_after.layout.find_tile(upper_tile), Some((0, 3)));

    // Opponent observation with ArrangementMode::WithMoves must agree with the collapsed 1-row layout.
    let south_view = game
        .view(access.get(SeatId::SOUTH).expect("south binding"))
        .expect("south view");
    let ArrangementView::WithMoves { layout, moves } = south_view
        .others
        .get(SeatId::EAST)
        .expect("east arrangement view")
    else {
        panic!("expected ArrangementView::WithMoves");
    };
    assert_eq!(layout.rows.len(), 1);
    let last_move = moves.last().expect("recorded move");
    assert_eq!(last_move.kind, MovementKind::Move);
    assert_eq!(last_move.from_row, Some(0));
    assert_eq!(last_move.from_slot, Some(0));
    assert_eq!(
        last_move.to_row,
        Some(0),
        "post-collapse layout has only row 0, so to_row must be 0 instead of out-of-bounds row 1"
    );
    assert_eq!(last_move.to_slot, Some(3));
}

#[test]
fn exchange_drawn_pin_records_arranged_event_matching_final_layout_under_auto_sort() {
    let (mut game, _) = Game::start(build_config(
        sichuan::sichuan_xuezhan(),
        1001,
        SortPlan::Automatic,
    ))
    .expect("start sichuan game");
    let access = game.bind_seats();

    let before_snap = game.snapshot();
    let east_before = &before_snap.seat_states[SeatId::EAST.index()];
    let before_layout = east_before.layout.clone();
    let before_rev = east_before.layout_revision;

    let mut exchange_actions: Vec<(SeatId, [SeatTileId; 3])> = Vec::new();
    for seat in [SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH] {
        let key = pending_key(&game, seat);
        let decision = game
            .decision(access.get(seat).expect("binding"), key)
            .expect("decision");
        let Action::Exchange(tiles) = decision.legal_actions()[0] else {
            panic!("expected Action::Exchange");
        };
        exchange_actions.push((seat, tiles));
    }

    let east_sent = exchange_actions[0].1;
    let mut final_transition = None;
    for (seat, tiles) in exchange_actions {
        final_transition = Some(submit_action(
            &mut game,
            &access,
            seat,
            Action::Exchange(tiles),
        ));
    }
    let transition = final_transition.expect("exchange transition");

    let after_snap = game.snapshot();
    let east_after = &after_snap.seat_states[SeatId::EAST.index()];

    let mut reconstructed: HandLayout = before_layout;
    for sent in east_sent {
        for row in &mut reconstructed.rows {
            row.retain(|&h| h != sent);
        }
        reconstructed.rows.retain(|r| !r.is_empty());
    }
    let received_handles: Vec<SeatTileId> = east_after
        .hand
        .iter()
        .rev()
        .take(3)
        .map(|t| t.1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    for handle in received_handles {
        if let Some(last) = reconstructed.rows.last_mut() {
            last.push(handle);
        } else {
            reconstructed.rows.push(vec![handle]);
        }
    }

    let mut east_arranged_count = 0_u64;
    for event in &transition.events {
        if let EventKind::Arranged {
            seat: SeatId::EAST,
            edit,
            ..
        } = event.kind
        {
            east_arranged_count += 1;
            reconstructed = reconstructed
                .apply(edit)
                .expect("recorded Arranged event must apply cleanly");
        }
    }

    assert_eq!(
        east_after.layout_revision,
        before_rev + 6 + east_arranged_count,
        "layout_revision must account for 3 takes, 3 adds, and all recorded Arranged edits"
    );
    assert_eq!(
        reconstructed, east_after.layout,
        "replaying recorded Arranged events must match East's committed post-exchange layout"
    );
}

#[test]
fn exchange_drawn_pin_under_manual_sort_advances_layout_revision_and_emits_arranged() {
    let (mut game, _) = Game::start(build_config(
        sichuan::sichuan_xuezhan(),
        1001,
        SortPlan::Manual,
    ))
    .expect("start sichuan game");
    let access = game.bind_seats();

    let before_snap = game.snapshot();
    let east_before = &before_snap.seat_states[SeatId::EAST.index()];
    let before_rev = east_before.layout_revision;
    let original_drawn = east_before.drawn.expect("dealer drawn tile");

    let east_key = pending_key(&game, SeatId::EAST);
    let east_decision = game
        .decision(access.get(SeatId::EAST).expect("east binding"), east_key)
        .expect("east decision");
    let east_exchange = east_decision
        .legal_actions()
        .iter()
        .find_map(|action| match *action {
            Action::Exchange(tiles) if !tiles.contains(&original_drawn) => Some(tiles),
            _ => None,
        })
        .expect("exchange keeping dealer drawn tile");

    let mut actions = vec![(SeatId::EAST, east_exchange)];
    for seat in [SeatId::SOUTH, SeatId::WEST, SeatId::NORTH] {
        let key = pending_key(&game, seat);
        let decision = game
            .decision(access.get(seat).expect("binding"), key)
            .expect("decision");
        let Action::Exchange(tiles) = decision.legal_actions()[0] else {
            panic!("expected Action::Exchange");
        };
        actions.push((seat, tiles));
    }

    let mut final_transition = None;
    for (seat, tiles) in actions {
        final_transition = Some(submit_action(
            &mut game,
            &access,
            seat,
            Action::Exchange(tiles),
        ));
    }
    let transition = final_transition.expect("exchange transition");
    let after_snap = game.snapshot();
    let east_after = &after_snap.seat_states[SeatId::EAST.index()];

    assert_eq!(east_after.drawn, Some(original_drawn));
    assert_eq!(east_after.layout.rows[0].last(), Some(&original_drawn));

    let east_arranged_events = transition
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                EventKind::Arranged {
                    seat: SeatId::EAST,
                    ..
                }
            )
        })
        .count();

    assert!(
        east_arranged_events > 0,
        "moving drawn tile from slot 10 to trailing slot 13 must emit EventKind::Arranged"
    );
    assert!(
        east_after.layout_revision > before_rev + 6,
        "moving drawn tile from slot 10 to trailing slot 13 must advance layout_revision beyond 3 takes + 3 adds (got {}, expected > {})",
        east_after.layout_revision,
        before_rev + 6
    );
}
