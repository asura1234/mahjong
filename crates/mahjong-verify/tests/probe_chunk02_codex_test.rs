use mahjong_core::{Game, ReplayJsonl};
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_types::*;

#[test]
fn replay_rejects_conflicting_hands_for_one_seat() {
    let (game, _) = Game::start(GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "duplicate-hand".into(),
        ruleset: sichuan_xuezhan().resolve(&[]).unwrap(),
        seed: ShuffleSeed(42),
        dealer: SeatId::EAST,
        seats: SeatCount::Four
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(1000),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: SeatMap::new(),
    })
    .unwrap();
    let record = game.full_record();
    let mut stream = Vec::new();
    ReplayJsonl::write_events(&mut stream, &record.events).unwrap();
    assert_eq!(
        ReplayJsonl::read_local(&record.meta, &stream[..]).unwrap(),
        record
    );

    // Add South's physical tiles under East's seat before the genuine East hand.
    let end = stream.iter().position(|b| *b == b'\n').unwrap();
    let mut opening: serde_json::Value = serde_json::from_slice(&stream[..end]).unwrap();
    let hands = opening["kind"]["HandStarted"]["hands"]
        .as_array_mut()
        .unwrap();
    let mut extra = hands[1].clone();
    extra[0] = hands[0][0].clone();
    hands.insert(0, extra);
    let mut ambiguous = serde_json::to_vec(&opening).unwrap();
    ambiguous.extend_from_slice(&stream[end..]);
    let read = ReplayJsonl::read_local(&record.meta, &ambiguous[..]);
    assert!(
        read.is_err(),
        "accepted a five-hand deal, silently restored original record: {}",
        read.as_ref().ok() == Some(&record)
    );
}

#[test]
fn forking_preserves_the_parent_draw_sequence() {
    let mut parent = DeterministicRng::from_seed(ShuffleSeed(42), 1);
    let mut control = parent.clone();
    let _child = parent.fork(7);
    assert_eq!(parent.next_u64(), control.next_u64());
}

#[test]
fn exact_ratio_reduces_before_normalizing_the_sign() {
    assert_eq!(
        ExactRatio::new(i128::MIN, -2),
        Ok(ExactRatio::from_int(1 << 126))
    );
}

#[test]
fn exact_ratio_recombines_two_equal_half_payments() {
    let half = ExactRatio::new(i128::MAX, 2).unwrap();
    assert_eq!(half.checked_add(half), Ok(ExactRatio::from_int(i128::MAX)));
}

#[test]
fn exact_ratio_cancels_a_minimum_balance() {
    let balance = ExactRatio::from_int(i128::MIN);
    assert_eq!(balance.checked_sub(balance), Ok(ExactRatio::ZERO));
}

#[test]
fn exact_ratio_divides_a_minimum_balance_by_itself() {
    let balance = ExactRatio::from_int(i128::MIN);
    assert_eq!(balance.checked_div(balance), Ok(ExactRatio::ONE));
}

#[test]
fn rng_deserialization_rejects_a_stuck_zero_state() {
    let state = serde_json::from_str::<DeterministicRng>(r#"{"state":[0,0,0,0]}"#);
    if let Ok(mut rng) = state {
        let wall = mahjong_core::wall::Wall::build(
            WallProcedure::sichuan_practice(),
            mahjong_rules_core::expand_inventory(&TileInventorySpec::Standard108),
            SeatId::EAST,
            &mut rng,
        )
        .unwrap();
        panic!(
            "accepted a zero state, opening dice {:?}, next word {}",
            wall.dice_rolls(),
            rng.next_u64()
        );
    }
}
