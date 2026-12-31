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

#[test]
fn local_botzone_history_without_deal_order_preserves_the_private_deal() {
    use mahjong_core::{Game, ReplayJsonl};
    use mahjong_rules_core::RulesetExt;
    use mahjong_rules_presets::preset_by_id;
    use mahjong_types::{GameConfig, GameMeta, NativeScore, SeatMap, ShuffleSeed, StartingSeat};

    let ruleset = preset_by_id("mcr-botzone-136")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let ring = expand_inventory(&ruleset.setup.tile_inventory);
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "botzone-local".into(),
        seats: ruleset
            .seat_count()
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: SeatMap::new(),
        ruleset,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(0),
    };
    let (game, _) = Game::start_with_fixed_dice(config, ring, vec![]).unwrap();
    let record = game.full_record();
    let mut events = Vec::new();
    ReplayJsonl::write_events(&mut events, &record.events).unwrap();
    let json = serde_json::to_string(&record.meta).unwrap();
    let current: GameMeta = serde_json::from_str(&json).unwrap();
    let control = ReplayJsonl::read_local(&current, events.as_slice()).unwrap();
    assert_eq!(control.events, record.events);

    // The original v1 game.json omitted deal_order in both the setup and the rule.
    let legacy = json.replace(r#""deal_order":"PrivateReverseSegments","#, "");
    assert!(!legacy.contains("\"deal_order\""));
    let meta: GameMeta = serde_json::from_str(&legacy).unwrap();
    let replay = ReplayJsonl::read_local(&meta, events.as_slice()).unwrap_or_else(|err| {
        panic!(
            "v1 Botzone deal decoded as {:?}, replay failed with {err:?}",
            meta.ruleset.setup.wall_procedure.deal_order
        )
    });
    assert_eq!(replay.events, record.events);
}
