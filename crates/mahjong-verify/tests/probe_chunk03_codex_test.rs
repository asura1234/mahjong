use mahjong_core::wall::Wall;
use mahjong_rules_core::expand_inventory;
use mahjong_types::{DiceRoll, DiscardView, SeatId, TileInventorySpec, WallProcedure};

#[test]
fn pooled_discards_reject_overflow_when_merging_duplicate_faces() {
    let json = r#"{"Pooled":{"counts":[[{"Wind":"East"},4294967295],[{"Wind":"East"},1]],"coverage":"Complete"}}"#;
    let result = std::panic::catch_unwind(|| serde_json::from_str::<DiscardView>(json));
    assert!(
        matches!(result, Ok(Err(_))),
        "expected a decode error, got {result:?}"
    );
}

#[test]
fn pooled_discards_reject_or_preserve_an_oversized_total_across_faces() {
    let json = r#"{"Pooled":{"counts":[[{"Wind":"East"},4294967295],[{"Wind":"West"},1]],"coverage":"Complete"}}"#;
    match serde_json::from_str::<DiscardView>(json) {
        Err(_) => (),
        Ok(DiscardView::Pooled { counts, .. }) => assert_eq!(u64::from(counts.total()), 4294967296),
        Ok(_) => panic!("wrong discard representation"),
    }
}

#[test]
fn fixed_wall_rejects_a_stale_total_or_breaks_using_the_actual_dice() {
    let Ok(roll) = serde_json::from_str::<DiceRoll>(r#"{"dice":[4,3],"sum":8}"#) else {
        return;
    };
    let wall = Wall::build_with_fixed_dice(
        WallProcedure::sichuan_practice(),
        expand_inventory(&TileInventorySpec::Standard108),
        SeatId::EAST,
        vec![roll],
    );
    if let Ok(wall) = wall {
        // With 4 + 3, skip East's 14 stacks, North's 13, then three on West.
        assert_eq!(wall.break_index(), 60);
    }
}
