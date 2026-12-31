use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_types::*;

const EAST: SeatId = SeatId::EAST;
const SOUTH: SeatId = SeatId::SOUTH;

fn retain_across_split(rank: u8, expected_gap: Option<usize>) {
    let mut ruleset = sichuan_xuezhan().resolve(&[]).unwrap();
    ruleset.setup.exchange = None;
    ruleset.setup.require_missing_suit = false;
    let dice = &mut ruleset.setup.wall_procedure.dice;
    dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let rolls = vec![DiceRoll::new(vec![3; dice.num_dice as usize]); dice.rolls_per_hand as usize];
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    // South's three packets, final single, then South's first live draw.
    for (slot, value) in [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49, 53]
        .into_iter()
        .zip([1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 8, rank])
    {
        let pos = stock
            .iter()
            .position(|t| t.1 == TileKind::suited(Suit::Wan, value))
            .unwrap();
        ring[slot] = Some(stock.remove(pos));
    }
    let wall = ring
        .into_iter()
        .map(|v| v.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let seats = ruleset.seat_count();
    let config = GameConfig {
        id: "split-suit".into(),
        ruleset,
        dealer_streak: 0,
        honba: 0,
        dealer: EAST,
        seed: ShuffleSeed(71),
        sorting: seats.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        seats: seats
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(0),
                is_bot_placeholder: true,
            })
            .collect(),
    };
    let (mut game, _) = Game::start_with_fixed_dice(config, wall, rolls).unwrap();
    let bindings = game.bind_seats();
    let south = bindings.get(SOUTH).unwrap();
    let opening = game.view(south).unwrap();
    let snapshot = game.snapshot();
    game.submit(
        south,
        Command::Rearrange {
            hand: snapshot.hand,
            branch: snapshot.branch,
            revision: snapshot.seat_states[SOUTH.index()].layout_revision,
            edit: LayoutEdit::Split {
                after: opening.layout.rows[0][7],
            },
        },
    )
    .unwrap();
    let attempt = |g: &mut Game, seat, action| {
        let GameStatus::Waiting(keys) = g.status() else {
            panic!()
        };
        let key = keys.into_iter().find(|k| k.seat == seat).unwrap();
        let access = bindings.get(seat).unwrap();
        assert!(g
            .decision(access, key.clone())
            .unwrap()
            .legal_actions()
            .contains(&action));
        g.submit(access, Command::Attempt { key, action }).unwrap()
    };
    let east_draw = game
        .view(bindings.get(EAST).unwrap())
        .unwrap()
        .drawn
        .unwrap();
    attempt(&mut game, EAST, Action::Discard(east_draw));
    if let GameStatus::Waiting(keys) = game.status() {
        for key in keys {
            if game
                .decision(bindings.get(key.seat).unwrap(), key.clone())
                .unwrap()
                .legal_actions()
                .contains(&Action::Pass)
            {
                attempt(&mut game, key.seat, Action::Pass);
            }
        }
    }
    attempt(&mut game, SOUTH, Action::Draw);
    let view = game.view(south).unwrap();
    let draw = view.drawn.unwrap();
    assert_eq!(
        view.hand.iter().find(|t| t.handle == draw).unwrap().kind,
        TileKind::suited(Suit::Wan, rank)
    );
    let mut expected = view.layout;
    let discard = expected.rows[0].remove(0);
    if let Some(gap) = expected_gap {
        assert_eq!(expected.rows[1].pop(), Some(draw));
        expected.rows[1].insert(gap, draw);
    }
    let tr = attempt(&mut game, SOUTH, Action::Discard(discard));
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
    let after = game.snapshot();
    assert_eq!(Game::restore(after.clone()).unwrap().snapshot(), after);
    let record = game.full_record();
    let replay = Game::replay(&record, record.meta.resume_point).unwrap();
    assert_eq!(replay.snapshot(), after);
    assert_eq!(game.view(south).unwrap().layout, expected);
    assert_eq!(
        tr.events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::Arranged { seat: SOUTH, .. }))
            .count(),
        usize::from(expected_gap.is_some())
    );
}

#[test]
fn split_suit_preserves_an_already_sorted_equal_draw() {
    retain_across_split(8, None);
}

#[test]
fn split_suit_inserts_after_the_equal_copy_in_the_second_row() {
    // The second row should become 5,5,6,6,7,8.
    retain_across_split(6, Some(3));
}
