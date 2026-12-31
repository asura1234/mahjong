use mahjong_core::Game;
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_types::*;

#[test]
fn ordered_layout_only_keeps_wests_rows_without_disclosing_the_split() {
    let (east, south, west) = (SeatId::EAST, SeatId::SOUTH, SeatId::WEST);
    let mut ruleset = sichuan_xuezhan().resolve(&[]).unwrap();
    ruleset.setup.exchange = None;
    ruleset.setup.require_missing_suit = false;
    let count = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "arrangement".into(),
        ruleset,
        dealer: east,
        seed: ShuffleSeed(71),
        sorting: count.seats().map(|s| (s, SortPlan::Manual)).collect(),
        seats: count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(0),
                is_bot_placeholder: true,
            })
            .collect(),
    };
    let (mut game, _) = Game::start(config).unwrap();
    let bindings = game.bind_seats();
    let access = |s| bindings.get(s).unwrap();
    let keys = |g: &Game| match g.status() {
        GameStatus::Waiting(keys) => keys,
        _ => panic!("expected an open window"),
    };
    let key = keys(&game).remove(0);
    let action = Action::Discard(game.view(access(east)).unwrap().hand[0].handle);
    game.submit(access(east), Command::Attempt { key, action })
        .unwrap();
    let before = game.snapshot();
    assert_eq!(before.phase, Phase::DiscardClaims);
    let after = game.view(access(west)).unwrap().layout.rows[0][0];
    game.submit(
        access(west),
        Command::Rearrange {
            hand: before.hand,
            branch: before.branch,
            revision: before.seat_states[west.index()].layout_revision,
            edit: LayoutEdit::Split { after },
        },
    )
    .unwrap();
    for key in keys(&game) {
        game.submit(
            access(key.seat),
            Command::Attempt {
                key,
                action: Action::Pass,
            },
        )
        .unwrap();
    }
    let next = game.decision(access(south), keys(&game).remove(0)).unwrap();
    let movements = |input: &PolicyInput| {
        let DiscardView::OrderedBySeat {
            history: Some(events),
            ..
        } = &input.discards
        else {
            panic!("ordered discard history required")
        };
        events
            .iter()
            .filter_map(|ev| match ev {
                VisibleEvent::Arranged(mv) if mv.seat == west => Some(mv.kind),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let ordered = |mode| next.policy_input(DiscardMode::OrderedBySeat, mode);
    assert_eq!(
        movements(&ordered(ArrangementMode::WithMoves)),
        [MovementKind::Split]
    );
    let layout = ordered(ArrangementMode::LayoutOnly);
    assert!(
        matches!(layout.others.get(west), Some(ArrangementView::LayoutOnly(rows)) if rows.rows.len() == 2)
    );
    assert_eq!(movements(&layout), Vec::<MovementKind>::new());
}
