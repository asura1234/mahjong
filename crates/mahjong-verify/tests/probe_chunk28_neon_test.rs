use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

#[test]
fn hong_kong_nondealer_reaching_seven_flowers_in_opening_replacement_gets_flower_win() {
    let mut ruleset = preset_by_id("hong-kong-qingzhang")
        .unwrap()
        .resolve(&[])
        .unwrap();
    ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let dice = &ruleset.setup.wall_procedure.dice;
    let rolls = vec![DiceRoll::new(vec![3; dice.num_dice as usize]); dice.rolls_per_hand as usize];

    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    let mut put = |slot: usize, kind: TileKind| {
        let pos = stock.iter().position(|t| t.1 == kind).unwrap();
        assert!(slots[slot].replace(stock.remove(pos)).is_none());
    };

    // Deal South 6 opening flowers, and place the 7th flower at the tail replacement slot (143).
    // Place the 8th flower safely in the middle of the wall so it is not drawn during opening.
    for (i, &flower) in Flower::STANDARD_EIGHT[..6].iter().enumerate() {
        let slot = i / 4 * 16 + 4 * SeatId::SOUTH.index() + i % 4;
        put(slot, TileKind::Flower(flower));
    }
    put(143, TileKind::Flower(Flower::STANDARD_EIGHT[6]));
    put(80, TileKind::Flower(Flower::STANDARD_EIGHT[7]));

    stock.sort_by_key(|t| t.1.is_flower());
    let mut rest = stock.into_iter();
    let wall: Vec<_> = slots
        .into_iter()
        .map(|t| t.unwrap_or_else(|| rest.next().unwrap()))
        .collect();

    let seats = ruleset
        .seat_count()
        .seats()
        .map(|seat| StartingSeat {
            seat,
            id: seat.to_string(),
            starting_score: NativeScore(25000),
            is_bot_placeholder: false,
        })
        .collect();
    let config = GameConfig {
        id: "hk-opening-rep-7".into(),
        dealer: SeatId::EAST,
        seats,
        seed: ShuffleSeed(42),
        dealer_streak: 0,
        honba: 0,
        sorting: SeatMap::new(),
        ruleset,
    };

    let (mut game, _) = Game::start_with_fixed_dice(config, wall, rolls).unwrap();
    let access = game.bind_seats();
    let snap = game.snapshot();
    assert_eq!(snap.seat_states[SeatId::SOUTH.index()].revealed.len(), 7);

    // If not already offered a flower-win window during opening, advance to South's first draw.
    let south_waiting_in_setup = match game.status() {
        GameStatus::Waiting(keys) => keys.iter().find(|k| k.seat == SeatId::SOUTH).cloned(),
        GameStatus::Finished(_) => panic!("hand ended unexpectedly"),
    };
    if let Some(key) = south_waiting_in_setup {
        let d = game
            .decision(access.get(SeatId::SOUTH).unwrap(), key)
            .unwrap();
        assert!(
            d.legal_actions().contains(&Action::FlowerWin),
            "expected FlowerWin during opening window, got {:?}",
            d.legal_actions()
        );
        return;
    }

    // East discards first tile; South, West, North pass.
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected East discard")
    };
    let east_key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let east_dec = game
        .decision(access.get(SeatId::EAST).unwrap(), east_key.clone())
        .unwrap();
    let discard = Action::Discard(east_dec.view().hand[0].handle);
    game.submit(
        access.get(SeatId::EAST).unwrap(),
        Command::Attempt {
            key: east_key,
            action: discard,
        },
    )
    .unwrap();

    for seat in [SeatId::SOUTH, SeatId::WEST, SeatId::NORTH] {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("expected claim window")
        };
        let key = keys.into_iter().find(|k| k.seat == seat).unwrap();
        game.submit(
            access.get(seat).unwrap(),
            Command::Attempt {
                key,
                action: Action::Pass,
            },
        )
        .unwrap();
    }

    // Before South's first draw, South has 7 exposed opening flowers and must be allowed FlowerWin.
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("expected South draw window")
    };
    let south_key = keys.into_iter().find(|k| k.seat == SeatId::SOUTH).unwrap();
    let south_dec = game
        .decision(access.get(SeatId::SOUTH).unwrap(), south_key)
        .unwrap();
    assert!(
        south_dec.legal_actions().contains(&Action::FlowerWin),
        "South reached 7 flowers during opening replacement but got no FlowerWin window: {:?}",
        south_dec.legal_actions()
    );
}
