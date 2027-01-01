use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::{hubei_hunan, sichuan};
use mahjong_types::*;

fn sichuan_config(dealer_sort: SortPlan, seed: u64) -> GameConfig {
    let ruleset = sichuan::sichuan_xuezhan().resolve(&[]).unwrap();
    let n = ruleset.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "exchange-pin-probe".into(),
        ruleset,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: seat != SeatId::EAST,
            })
            .collect(),
        sorting: n
            .seats()
            .map(|s| {
                (
                    s,
                    if s == SeatId::EAST {
                        dealer_sort
                    } else {
                        SortPlan::Automatic
                    },
                )
            })
            .collect(),
    }
}

fn replay_exchange_layout(
    before_layout: &HandLayout,
    sent: &[SeatTileId; 3],
    received: &[SeatTileId],
    events: &[Event],
    seat: SeatId,
) -> (HandLayout, u64) {
    let mut layout = before_layout.clone();
    let mut delta_revisions = 0u64;

    for &h in sent {
        for row in &mut layout.rows {
            row.retain(|&v| v != h);
        }
        layout.rows.retain(|r| !r.is_empty());
        delta_revisions += 1;
    }

    for &h in received {
        if let Some(last) = layout.rows.last_mut() {
            last.push(h);
        } else {
            layout.rows.push(vec![h]);
        }
        delta_revisions += 1;
    }

    for ev in events {
        if let EventKind::Arranged {
            seat: ev_seat,
            edit,
            ..
        } = ev.kind
        {
            if ev_seat == seat {
                layout = layout
                    .apply(edit)
                    .expect("recorded EventKind::Arranged must apply cleanly");
                delta_revisions += 1;
            }
        }
    }

    (layout, delta_revisions)
}

fn complete_exchange(
    game: &mut Game,
    access: &SeatMap<mahjong_core::SeatAccess>,
    east_action: Action,
) -> Transition {
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected Opening::Exchange waiting keys");
    };
    let mut last_transition = None;
    for key in keys {
        let seat = key.seat;
        let tok = access.get(seat).unwrap();
        let action = if seat == SeatId::EAST {
            east_action.clone()
        } else {
            game.decision(tok, key.clone()).unwrap().legal_actions()[0].clone()
        };
        let tr = game.submit(tok, Command::Attempt { key, action }).unwrap();
        last_transition = Some(tr);
    }
    last_transition.unwrap()
}

#[test]
fn opening_exchange_pin_records_arranged_event_and_revision_for_automatic_sort() {
    let (mut game, _) = Game::start(sichuan_config(SortPlan::Automatic, 1003)).unwrap();
    let access = game.bind_seats();

    let snap_before = game.snapshot();
    let east_before = &snap_before.seat_states[SeatId::EAST.index()];
    let before_handles: Vec<SeatTileId> = east_before.hand.iter().map(|t| t.1).collect();

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected exchange window");
    };
    let east_key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let east_dec = game
        .decision(access.get(SeatId::EAST).unwrap(), east_key)
        .unwrap();
    let east_action = east_dec.legal_actions()[0].clone();
    let Action::Exchange(sent) = east_action else {
        panic!("expected Action::Exchange");
    };

    let transition = complete_exchange(&mut game, &access, east_action);
    let snap_after = game.snapshot();
    let east_after = &snap_after.seat_states[SeatId::EAST.index()];

    let received: Vec<SeatTileId> = east_after
        .hand
        .iter()
        .map(|t| t.1)
        .filter(|h| !before_handles.contains(h))
        .collect();
    assert_eq!(received.len(), 3);

    let (reconstructed, expected_delta) = replay_exchange_layout(
        &east_before.layout,
        &sent,
        &received,
        &transition.events,
        SeatId::EAST,
    );

    assert_eq!(
        east_after.layout_revision,
        east_before.layout_revision + expected_delta,
        "layout_revision should equal takes + adds + recorded Arranged events"
    );
    assert_eq!(
        reconstructed, east_after.layout,
        "replaying recorded EventKind::Arranged events must reproduce dealer's post-exchange layout"
    );
}

#[test]
fn opening_exchange_pin_records_arranged_event_and_revision_for_manual_sort() {
    let (mut game, _) = Game::start(sichuan_config(SortPlan::Manual, 1003)).unwrap();
    let access = game.bind_seats();

    let snap_before = game.snapshot();
    let east_before = &snap_before.seat_states[SeatId::EAST.index()];
    let before_handles: Vec<SeatTileId> = east_before.hand.iter().map(|t| t.1).collect();
    let initial_drawn = east_before.drawn.expect("dealer has drawn tile");

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected exchange window");
    };
    let east_key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let east_dec = game
        .decision(access.get(SeatId::EAST).unwrap(), east_key)
        .unwrap();
    let east_action = east_dec
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Exchange(hs) if !hs.contains(&initial_drawn)))
        .expect("dealer has a valid exchange not containing drawn")
        .clone();
    let Action::Exchange(sent) = east_action else {
        panic!("expected Action::Exchange");
    };

    let transition = complete_exchange(&mut game, &access, east_action);
    let snap_after = game.snapshot();
    let east_after = &snap_after.seat_states[SeatId::EAST.index()];

    let received: Vec<SeatTileId> = east_after
        .hand
        .iter()
        .map(|t| t.1)
        .filter(|h| !before_handles.contains(h))
        .collect();
    assert_eq!(received.len(), 3);

    assert_eq!(
        east_after.layout.rows.last().and_then(|r| r.last()),
        Some(&initial_drawn)
    );

    let (reconstructed, expected_delta) = replay_exchange_layout(
        &east_before.layout,
        &sent,
        &received,
        &transition.events,
        SeatId::EAST,
    );

    assert_eq!(
        east_after.layout_revision,
        east_before.layout_revision + expected_delta,
        "layout_revision should match takes + adds + recorded Arranged events"
    );
    assert_eq!(
        reconstructed, east_after.layout,
        "replaying takes + adds + recorded Arranged events must match dealer's post-exchange layout"
    );
}

#[test]
fn opening_exchange_pin_records_row_collapse_for_two_row_manual_layout() {
    let (mut game, _) = Game::start(sichuan_config(SortPlan::Manual, 1003)).unwrap();
    let access = game.bind_seats();
    let east_tok = access.get(SeatId::EAST).unwrap();

    let snap0 = game.snapshot();
    let east0 = &snap0.seat_states[SeatId::EAST.index()];
    let drawn = east0.drawn.expect("dealer has drawn tile");
    game.submit(
        east_tok,
        Command::Rearrange {
            hand: snap0.hand,
            branch: snap0.branch,
            revision: east0.layout_revision,
            edit: LayoutEdit::Move {
                tile: drawn,
                row: 0,
                gap: 0,
            },
        },
    )
    .unwrap();
    let snap1 = game.snapshot();
    let east1 = &snap1.seat_states[SeatId::EAST.index()];
    game.submit(
        east_tok,
        Command::Rearrange {
            hand: snap1.hand,
            branch: snap1.branch,
            revision: east1.layout_revision,
            edit: LayoutEdit::Split { after: drawn },
        },
    )
    .unwrap();

    let snap_before = game.snapshot();
    let east_before = &snap_before.seat_states[SeatId::EAST.index()];
    assert_eq!(east_before.layout.rows.len(), 2);
    assert_eq!(east_before.layout.rows[0], vec![drawn]);
    let before_handles: Vec<SeatTileId> = east_before.hand.iter().map(|t| t.1).collect();

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected exchange window");
    };
    let east_key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let east_dec = game.decision(east_tok, east_key).unwrap();
    let east_action = east_dec
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Exchange(hs) if !hs.contains(&drawn)))
        .expect("dealer has exchange not containing drawn")
        .clone();
    let Action::Exchange(sent) = east_action else {
        panic!("expected Action::Exchange");
    };

    let transition = complete_exchange(&mut game, &access, east_action);
    let snap_after = game.snapshot();
    let east_after = &snap_after.seat_states[SeatId::EAST.index()];
    let received: Vec<SeatTileId> = east_after
        .hand
        .iter()
        .map(|t| t.1)
        .filter(|h| !before_handles.contains(h))
        .collect();

    let (reconstructed, _) = replay_exchange_layout(
        &east_before.layout,
        &sent,
        &received,
        &transition.events,
        SeatId::EAST,
    );

    assert_eq!(
        reconstructed.rows.len(),
        east_after.layout.rows.len(),
        "row collapse from pin_drawn_trailing must be recorded as an EventKind::Arranged edit"
    );
}

#[test]
fn changsha_kong_candidates_optional_win_window_expires_as_pass() {
    let mut ruleset = hubei_hunan::changsha().resolve(&[]).unwrap();
    ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let n = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "changsha-expire-probe".into(),
        ruleset: ruleset.clone(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(7),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
    };

    let m = |rank| TileKind::suited(Suit::Wan, rank);
    let d = |rank| TileKind::suited(Suit::Tong, rank);
    let s = |rank| TileKind::suited(Suit::Tiao, rank);

    let east_hand = vec![
        m(9),
        m(9),
        m(9),
        m(9),
        m(3),
        m(4),
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        s(2),
        s(2),
    ];
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    let mut place = |idx: usize, k: TileKind| {
        let i = stock.iter().position(|t| t.1 == k).unwrap();
        ring[idx] = Some(stock.remove(i));
    };
    for (i, &k) in east_hand.iter().enumerate() {
        let idx = match i {
            0..=11 => (i / 4) * 16 + i % 4,
            12 => 48,
            13 => 52,
            _ => unreachable!(),
        };
        place(idx, k);
    }
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(99), 0);
    rng.shuffle(&mut stock);
    let tiles: Vec<_> = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let dice_spec = &ruleset.setup.wall_procedure.dice;
    let dice = vec![
        DiceRoll::new(vec![3; usize::from(dice_spec.num_dice)]);
        usize::from(dice_spec.rolls_per_hand)
    ];

    let (mut game, _) = Game::start_with_fixed_dice(config, tiles, dice).unwrap();
    let access = game.bind_seats();

    if game.snapshot().phase == Phase::Setup {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("expected setup keys");
        };
        for key in keys {
            let tok = access.get(key.seat).unwrap();
            game.submit(
                tok,
                Command::Attempt {
                    key,
                    action: Action::Pass,
                },
            )
            .unwrap();
        }
    }

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected discard turn");
    };
    let east_tok = access.get(SeatId::EAST).unwrap();
    let dec = game.decision(east_tok, keys[0].clone()).unwrap();
    let kong_action = dec
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .expect("East has concealed kong")
        .clone();
    game.submit(
        east_tok,
        Command::Attempt {
            key: dec.key,
            action: kong_action,
        },
    )
    .unwrap();

    if game.snapshot().phase == Phase::RobKong {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("expected rob-kong keys");
        };
        for key in keys {
            let tok = access.get(key.seat).unwrap();
            game.submit(
                tok,
                Command::Attempt {
                    key,
                    action: Action::Pass,
                },
            )
            .unwrap();
        }
    }

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected ChooseKongReplacement");
    };
    let dec = game.decision(east_tok, keys[0].clone()).unwrap();
    assert!(dec.legal_actions().contains(&Action::ChooseKongReplacement(
        KongReplacementChoice::ExposeTwo
    )));
    game.submit(
        east_tok,
        Command::Attempt {
            key: dec.key,
            action: Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
        },
    )
    .unwrap();

    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected Replacement::Candidates window");
    };
    let cand_dec = game.decision(east_tok, keys[0].clone()).unwrap();
    assert!(cand_dec.legal_actions().contains(&Action::Pass));
    assert_eq!(cand_dec.view().phase, Phase::Draw);

    let expired = game.submit(
        east_tok,
        Command::Expire {
            key: cand_dec.key,
            obligation: cand_dec.obligation,
        },
    );
    assert!(
        expired.is_ok(),
        "expiring optional Replacement::Candidates window in Phase::Draw failed: {expired:?}"
    );
}
