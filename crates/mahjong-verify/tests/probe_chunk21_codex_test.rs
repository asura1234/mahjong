use mahjong_core::{
    input::{build_policy_input, check_decision_pooled_ambiguity, check_pooled_ambiguity},
    Game, SeatAccess,
};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn deal(waiting: SeatId, east: u8, west: u8) -> (Game, SeatMap<SeatAccess>) {
    let mut ruleset = preset_by_id("guangdong-jipinghu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let spec = &mut ruleset.setup.wall_procedure.dice;
    spec.break_policy = WallBreakPolicy::SequentialFromIndex;
    let dice = vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut wall = vec![None; stock.len()];
    let mut reserve = |slot: usize, suit, rank| {
        let kind = TileKind::suited(suit, rank);
        let index = stock.iter().position(|t| t.1 == kind).unwrap();
        wall[slot] = Some(stock.remove(index));
    };
    // 12345678922p 34m waits on 2m and 5m.
    let start = 4 * waiting.index();
    for (slot, rank) in [0, 1, 2, 3, 16, 17, 18, 19, 32, 33, 34]
        .into_iter()
        .zip([1, 2, 3, 4, 5, 6, 7, 8, 9, 2, 2])
    {
        reserve(start + slot, Suit::Tong, rank);
    }
    reserve(start + 35, Suit::Wan, 3);
    reserve(48 + waiting.index(), Suit::Wan, 4);
    if waiting == SeatId::EAST {
        reserve(8, Suit::Wan, 5);
        reserve(9, Suit::Wan, 5);
        reserve(10, Suit::Wan, 9);
    }
    reserve(52, Suit::Wan, east);
    reserve(53, Suit::Tiao, 1);
    reserve(54, Suit::Wan, west);
    reserve(55, Suit::Wan, 5);
    DeterministicRng::from_seed(ShuffleSeed(71), 0).shuffle(&mut stock);
    let wall = wall
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let config = GameConfig {
        id: "pooled-order".into(),
        ruleset,
        dealer_streak: 0,
        honba: 0,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(71),
        sorting: SeatCount::Four
            .seats()
            .map(|s| (s, SortPlan::Manual))
            .collect(),
        seats: SeatCount::Four
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(0),
                is_bot_placeholder: true,
            })
            .collect(),
    };
    let (mut game, _) = Game::start_with_fixed_dice(config, wall, dice).unwrap();
    let seats = game.bind_seats();
    (game, seats)
}

fn position(east: u8, west: u8) -> Decision {
    let (mut game, seats) = deal(SeatId::SOUTH, east, west);
    for _ in 0..24 {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("unexpected end")
        };
        for key in keys {
            let access = seats.get(key.seat).unwrap();
            let d = game.decision(access, key.clone()).unwrap();
            let action = match d.view().phase {
                Phase::Draw => Action::Draw,
                Phase::Discard => Action::Discard(d.view().drawn.unwrap()),
                Phase::DiscardClaims => {
                    if key.seat == SeatId::SOUTH && d.offered.unwrap().from == SeatId::NORTH {
                        return d;
                    }
                    Action::Pass
                }
                phase => panic!("unexpected phase {phase:?}"),
            };
            assert!(d.legal_actions().contains(&action));
            game.submit(access, Command::Attempt { key, action })
                .unwrap();
            game.verify_tile_conservation().unwrap();
            game.verify_ledger_conservation().unwrap();
        }
    }
    panic!("North never discarded");
}

#[test]
fn a_claimed_wait_with_public_owner_is_absent_from_pooled_ambiguity() {
    let (mut game, seats) = deal(SeatId::EAST, 5, 9);
    let wan = |rank| TileKind::suited(Suit::Wan, rank);
    for _ in 0..4 {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!("unexpected end")
        };
        for key in keys {
            let access = seats.get(key.seat).unwrap();
            let d = game.decision(access, key.clone()).unwrap();
            let action = match (key.seat, d.view().phase) {
                (SeatId::EAST, Phase::Discard) => Action::Discard(d.view().drawn.unwrap()),
                (SeatId::WEST, Phase::DiscardClaims) => d
                    .legal_actions()
                    .iter()
                    .find(|a| matches!(a, Action::Pong(Some(_))))
                    .unwrap()
                    .clone(),
                (SeatId::WEST, Phase::Discard) => Action::Discard(
                    d.view()
                        .hand
                        .iter()
                        .find(|t| t.kind == wan(9))
                        .unwrap()
                        .handle,
                ),
                (SeatId::EAST, Phase::DiscardClaims) => {
                    let input =
                        build_policy_input(&d, DiscardMode::Pooled, ArrangementMode::Hidden, true);
                    let DiscardView::Pooled { counts, coverage } = input.discards else {
                        panic!()
                    };
                    let pong = &input.table.melds.get(SeatId::WEST).unwrap()[0];
                    assert_eq!(pong.from, Some(SeatId::EAST));
                    assert_eq!(pong.tiles, vec![Some(wan(5)); 3]);
                    assert_eq!(input.offered.unwrap().kind, Some(wan(9)));
                    assert_eq!(counts, TileCounts::new());
                    assert!(!check_decision_pooled_ambiguity(&d, &[wan(9)]));
                    let waits = [wan(2), wan(5)];
                    assert!(!check_pooled_ambiguity(
                        &counts,
                        coverage,
                        &waits,
                        &d.view().own
                    ));
                    assert!(
                        !check_decision_pooled_ambiguity(&d, &waits),
                        "5m has a known source and 9m remains the current offer"
                    );
                    return;
                }
                (_, Phase::DiscardClaims) => Action::Pass,
                phase => panic!("unexpected phase {phase:?}"),
            };
            assert!(d.legal_actions().contains(&action));
            game.submit(access, Command::Attempt { key, action })
                .unwrap();
            game.verify_tile_conservation().unwrap();
            game.verify_ledger_conservation().unwrap();
        }
    }
    panic!("West never discarded");
}

#[test]
fn pooled_attempt_order_does_not_identify_a_missed_win() {
    // Passing on East's 5m expires on South's draw. Passing on West's 5m does not.
    let before = position(5, 9);
    let after = position(9, 5);
    assert!(!before.view().own.missed_win_pass && after.view().own.missed_win_pass);
    assert!(before.legal_actions().contains(&Action::Win));
    assert!(!after.legal_actions().contains(&Action::Win));
    let project = |d| build_policy_input(d, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    let (mut a, mut b) = (project(&before), project(&after));
    let a_attempts = std::mem::take(&mut a.attempts);
    let b_attempts = std::mem::take(&mut b.attempts);
    assert_eq!(a, b, "every other field must be the same");
    assert_eq!(
        a_attempts, b_attempts,
        "the order discloses who discarded 5m"
    );
}
