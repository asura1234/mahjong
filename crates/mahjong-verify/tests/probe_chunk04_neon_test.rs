use std::collections::BTreeMap;

use mahjong_rules_presets::resolve_all_presets;
use mahjong_types::{
    ActionKind, ActionRules, ClaimPriorityConfig, ClaimTimingConfig, ContinuationMode, EndRules,
    ExactRatio, HandPattern, KongPaymentRule, NativeAmount, PatternId, PaymentRules,
    ReferenceWinSpec, ResolvedRuleset, RulesetId, RulesetVersion, ScoringRules, SeatCount,
    SelfDrawPaymentRule, SetupRules, Suit, TileInventorySpec, TileKind, WallProcedure, WinRules,
};

fn base_resolved_ruleset(
    tile_inventory: TileInventorySpec,
    accepted_shapes: Vec<HandPattern>,
) -> ResolvedRuleset {
    ResolvedRuleset {
        id: RulesetId::new("canonical-test"),
        version: RulesetVersion::new("1.0"),
        rules: Vec::new(),
        setup: SetupRules {
            seat_count: SeatCount::Four,
            starting_hand_size: 13,
            tile_inventory,
            wall_procedure: WallProcedure::sichuan_practice(),
            exchange: None,
            require_missing_suit: false,
            bonuses: Vec::new(),
            wildcards: Vec::new(),
        },
        actions: ActionRules {
            supported_actions: vec![
                ActionKind::Discard,
                ActionKind::Pong,
                ActionKind::Kong,
                ActionKind::Win,
            ],
            declarations: Vec::new(),
            priority: ClaimPriorityConfig::default(),
            timing: ClaimTimingConfig::default(),
        },
        winning: WinRules {
            accepted_shapes,
            min_score_points: 0,
            min_score_excludes_bonus: true,
            require_qualifying_pattern: false,
            allow_opening_win: false,
            allow_flower_win: false,
        },
        scoring: ScoringRules {
            patterns: Vec::new(),
            max_fan: None,
            max_native: None,
            base_points: 1,
        },
        payments: PaymentRules {
            self_draw: SelfDrawPaymentRule::AllActiveEqual,
            kong_rules: vec![KongPaymentRule::PayImmediate],
            settlement_rules: Vec::new(),
            reference_win: ReferenceWinSpec::standard("baseline", NativeAmount(1)),
        },
        continuation: EndRules {
            continuation: ContinuationMode::EndOnFirstWin,
        },
        reference_rate: ExactRatio::from_int(100),
        provisional: false,
        edition_note: String::new(),
    }
}

#[test]
fn distinct_built_in_presets_produce_distinct_rule_features_and_canonical_hashes() {
    let resolved = resolve_all_presets().expect("all built-in presets should resolve");
    let mut by_hash: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for ruleset in &resolved {
        let features = ruleset.features();
        by_hash
            .entry(features.canonical_hash)
            .or_default()
            .push(ruleset.id.0.clone());
    }

    let collisions: Vec<(String, Vec<String>)> = by_hash
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .collect();

    assert!(
        collisions.is_empty(),
        "distinct built-in presets collided on identical RuleFeatures/canonical_hash: {collisions:?}"
    );
}

#[test]
fn features_canonicalizes_nested_hand_pattern_and_custom_inventory_ordering() {
    let wan_1 = TileKind::suited(Suit::Wan, 1);
    let wan_2 = TileKind::suited(Suit::Wan, 2);

    let shape_a = HandPattern::AllOf(vec![
        HandPattern::SetsAndPair {
            sets: 4,
            require_sequences: false,
            forbid_sequences: false,
            pair_ranks: Some(vec![2, 5, 8]),
        },
        HandPattern::Custom(PatternId::new("qing_yi_se")),
    ]);
    let shape_b = HandPattern::AllOf(vec![
        HandPattern::Custom(PatternId::new("qing_yi_se")),
        HandPattern::SetsAndPair {
            sets: 4,
            require_sequences: false,
            forbid_sequences: false,
            pair_ranks: Some(vec![8, 5, 2]),
        },
    ]);

    let rs_a = base_resolved_ruleset(
        TileInventorySpec::Custom(vec![(wan_1, 4), (wan_2, 4)]),
        vec![shape_a],
    );
    let rs_b = base_resolved_ruleset(
        TileInventorySpec::Custom(vec![(wan_2, 4), (wan_1, 4)]),
        vec![shape_b],
    );

    assert_eq!(
        rs_a.features().canonical_hash,
        rs_b.features().canonical_hash,
        "semantically identical nested HandPattern and Custom inventory should yield equal canonical_hash"
    );
}

#[test]
fn compute_canonical_hash_is_invariant_to_feature_list_order() {
    let shape_sets = HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: None,
    };
    let shape_pairs = HandPattern::SevenPairs {
        allow_duplicates: true,
    };

    let rs = base_resolved_ruleset(
        TileInventorySpec::Standard108,
        vec![shape_sets.clone(), shape_pairs.clone()],
    );
    let mut f_a = rs.features();
    let mut f_b = f_a.clone();
    f_a.accepted_shapes = vec![shape_sets.clone(), shape_pairs.clone()];
    f_b.accepted_shapes = vec![shape_pairs, shape_sets];

    assert_eq!(
        f_a.compute_canonical_hash(),
        f_b.compute_canonical_hash(),
        "RuleFeatures::compute_canonical_hash should not depend on accepted_shapes ordering"
    );
}
