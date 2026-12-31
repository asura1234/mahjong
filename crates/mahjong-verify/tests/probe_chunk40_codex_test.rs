use mahjong_core::{wall::Wall, Game};
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_runner::{Bot, DrawDiscardBot};
use mahjong_types::*;

#[test]
fn four_dealt_fly_settle_before_a_default_bot_can_discard() {
    let ruleset = resolve_ruleset(&preset_by_id("malaysia-3p").unwrap(), &[]).unwrap();
    let east = SeatId::EAST;
    let fly = TileKind::Joker(JokerSlot::General);
    let mut ring = expand_inventory(&ruleset.setup.tile_inventory);
    // Same first packet, remaining inventory order and break as the matrix fixture.
    ring.sort_by_key(|t| t.1 != fly);
    let dice = vec![DiceRoll::new(vec![1, 1])];
    let wall = Wall::build_with_fixed_dice(
        ruleset.setup.wall_procedure.clone(),
        ring.clone(),
        east,
        dice.clone(),
    )
    .unwrap();
    ring.rotate_right(wall.break_index());
    let n = ruleset.seat_count();
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("malaysia-3p-0"),
        ruleset,
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("player-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|seat| (seat, SortPlan::Automatic)).collect(),
        dealer: east,
        seed: ShuffleSeed(0),
    };
    let (mut game, _) = Game::start_with_fixed_dice(config, ring, dice).unwrap();
    let EventKind::HandStarted(deal) = &game.snapshot().events[0].kind else {
        panic!("missing deal");
    };
    assert_eq!(
        deal.hands
            .get(east)
            .unwrap()
            .iter()
            .filter(|t| t.1 == fly)
            .count(),
        4
    );
    let access = game.bind_seats();
    let bot = DrawDiscardBot::new();
    if let GameStatus::Waiting(keys) = game.status() {
        for key in keys {
            let seat = access.get(key.seat).unwrap();
            let decision = game.decision(seat, key).unwrap();
            assert_eq!(decision.view().phase, Phase::Setup);
            let action = bot.choose(&decision.draw_discard_input()).unwrap();
            eprintln!(
                "{:?} legal {:?}, chose {action:?}",
                decision.key.seat,
                decision.legal_actions()
            );
            game.submit(
                seat,
                Command::Attempt {
                    key: decision.key,
                    action,
                },
            )
            .unwrap();
        }
    }
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
    let GameStatus::Finished(result) = game.status() else {
        let view = game.view(access.get(east).unwrap()).unwrap();
        panic!(
            "four dealt Fly should settle at opening, reached {:?} with turn {:?}",
            view.phase, view.turn
        );
    };
    assert_eq!(result.final_scores.get(east), Some(&NativeScore(800)));
}
