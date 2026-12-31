use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::asian_variants;
use mahjong_types::*;

fn config(r: &ResolvedRuleset, seed: u64) -> GameConfig {
    let n = r.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("{}-{seed}", r.id)),
        ruleset: r.clone(),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("player-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    }
}

fn fixed_game(
    ruleset: Ruleset,
    placements: &[(usize, TileKind)],
) -> (Game, SeatMap<mahjong_core::SeatAccess>) {
    let r = resolve_ruleset(&ruleset, &[]).unwrap();
    let procedure = &r.setup.wall_procedure;
    let dice = vec![
        DiceRoll::new(vec![1u8; procedure.dice.num_dice as usize]);
        procedure.dice.rolls_per_hand as usize
    ];
    let mut inventory = expand_inventory(&r.setup.tile_inventory);
    let wall = mahjong_core::wall::Wall::build_with_fixed_dice(
        procedure.clone(),
        inventory.clone(),
        SeatId::EAST,
        dice.clone(),
    )
    .unwrap();
    let mut order = vec![None; inventory.len()];
    for &(pos, kind) in placements {
        let idx = inventory
            .iter()
            .position(|t| t.1 == kind)
            .unwrap_or_else(|| panic!("tile {kind:?} not available for pos {pos}"));
        assert!(
            order[pos].replace(inventory.remove(idx)).is_none(),
            "duplicate placement at pos {pos}"
        );
    }
    let mut remaining = inventory.into_iter();
    let mut ring = order
        .into_iter()
        .map(|t| t.unwrap_or_else(|| remaining.next().unwrap()))
        .collect::<Vec<_>>();
    ring.rotate_right(wall.break_index());
    let (mut game, _) = Game::start_with_fixed_dice(config(&r, 0), ring, dice).unwrap();
    let access = game.bind_seats();
    (game, access)
}

fn decision(game: &Game, access: &SeatMap<mahjong_core::SeatAccess>, seat: SeatId) -> Decision {
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("game already finished");
    };
    let key = keys
        .into_iter()
        .find(|k| k.seat == seat)
        .expect("seat has pending decision");
    game.decision(access.get(seat).unwrap(), key).unwrap()
}

#[test]
fn vietnam_dai_hoa_is_not_exposed_as_live_wildcard() {
    let (game, access) = fixed_game(asian_variants::vietnam_160(), &[]);
    let d = decision(&game, &access, SeatId::EAST);
    let wildcards = &d.tree_search_input().scoring_context.wildcards;
    let dai_hoa = TileKind::Joker(JokerSlot::Specific(7));
    assert!(
        !wildcards.contains(&dai_hoa),
        "mandatory non-substituting bonus 大花 (slot 7) must not be reported as a live wildcard: {:?}",
        wildcards
    );
    assert_eq!(
        wildcards.len(),
        7,
        "vietnam-160 has 7 wild jokers (slots 0..=6), got {:?}",
        wildcards
    );
}
