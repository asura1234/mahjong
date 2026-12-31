use mahjong_core::{Game, ReplayJsonl};
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_types::*;

fn start_sichuan(id: &str) -> (Game, Transition) {
    let ruleset = sichuan_xuezhan().resolve(&[]).unwrap();
    let seats = SeatCount::Four
        .seats()
        .map(|seat| StartingSeat {
            seat,
            id: seat.to_string(),
            starting_score: NativeScore(25000),
            is_bot_placeholder: true,
        })
        .collect();
    let sorting = SeatCount::Four
        .seats()
        .map(|seat| (seat, SortPlan::Manual))
        .collect();
    let config = GameConfig {
        id: id.into(),
        dealer_streak: 0,
        honba: 0,
        dealer: SeatId::EAST,
        ruleset,
        seed: ShuffleSeed(42),
        seats,
        sorting,
    };
    Game::start(config).unwrap()
}

#[test]
fn restore_and_position_reject_corrupted_inactive_sibling_branch_events() {
    let (mut game, _) = start_sichuan("corrupt-sibling");
    let access = game.bind_seats();

    // Record the opening boundary (A), then complete the simultaneous exchange window (B).
    let point_a = game.snapshot().cursor;
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected waiting status");
    };
    for key in keys {
        let decision = game
            .decision(access.get(key.seat).unwrap(), key.clone())
            .unwrap();
        let action = decision.legal_actions()[0].clone();
        game.submit(
            access.get(key.seat).unwrap(),
            Command::Attempt { key, action },
        )
        .unwrap();
    }
    let record_b = game.full_record();
    assert!(
        record_b.events.len() > point_a.sequence.0 as usize,
        "expected Branch 0 events after point A"
    );

    // Rewind to A and fork Branch 1; Branch 0's suffix (A..B) is now an inactive sibling.
    let rewound = Game::replay(&record_b, point_a).unwrap();
    let (child, _) = rewound.fork(BranchId(1)).unwrap();

    let mut snap = child.snapshot();
    let corrupt_idx = point_a.sequence.0 as usize;
    assert_eq!(snap.events[corrupt_idx].branch, BranchId(0));
    snap.events[corrupt_idx].kind = EventKind::ClaimsResolved(Resolution::Unclaimed);

    // Game::restore must reject a snapshot containing a corrupted inactive sibling event.
    let restored = Game::restore(snap.clone());
    assert_eq!(
        restored.as_ref().map(|_| ()),
        Err(&EngineError::InvalidRecord),
        "Game::restore accepted a snapshot with a corrupted inactive sibling event"
    );

    // ReplayJsonl::write_position must also reject the corrupted SavedPosition.
    let position = SavedPosition {
        source: RecordRef {
            run_id: None,
            game_id: snap.game_id.clone(),
            archive_path: None,
        },
        at: snap.cursor,
        snapshot: snap,
    };
    assert_eq!(
        ReplayJsonl::write_position(&mut Vec::new(), &position),
        Err(HistoryError::InvalidPosition),
        "ReplayJsonl::write_position accepted a SavedPosition with a corrupted inactive sibling event"
    );

    let mut line = serde_json::to_vec(&position).unwrap();
    line.push(b'\n');
    assert_eq!(
        ReplayJsonl::read_position(&mut line.as_slice()),
        Err(HistoryError::InvalidPosition)
    );
    assert!(matches!(
        Game::resume_from(&position, "retry".into()),
        Err(EngineError::InvalidRecord)
    ));
    let mut full = child.full_record();
    full.events = position.snapshot.events;
    for boundary in [point_a, full.meta.resume_point] {
        assert!(matches!(
            Game::replay(&full, boundary),
            Err(EngineError::InvalidRecord)
        ));
    }
}
