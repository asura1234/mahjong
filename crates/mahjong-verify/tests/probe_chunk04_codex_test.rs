use mahjong_rules_core::{classify_attempt, expand_inventory, RulesetExt};
use mahjong_rules_presets::{regional_china, riichi_wrc_2025, sanma_nuki};
use mahjong_types::*;

#[test]
fn rule_features_distinguish_ningbo_wildcard_scope() {
    let three = regional_china::ningbo_three().resolve(&[]).unwrap();
    let seven = regional_china::ningbo_seven().resolve(&[]).unwrap();
    assert_eq!(three.setup.wildcards[0].max_per_hand, Some(3));
    assert_eq!(seven.setup.wildcards[0].max_per_hand, Some(7));
    assert_ne!(three.features(), seven.features());
}

#[test]
fn rule_features_distinguish_wrong_pong_penalties() {
    let preset = riichi_wrc_2025();
    let original = preset.resolve(&[]).unwrap();
    let mut actions = preset
        .rules
        .iter()
        .find(|r| r.id.as_str() == "actions.core")
        .unwrap()
        .clone();
    for clause in &mut actions.clauses {
        if let (Hook::Attempt(ActionKind::Pong), Effect::Punish(plan)) =
            (clause.hook, &mut clause.effect)
        {
            plan.penalty.amount = AmountFormula::EachBeans(ExactRatio::from_int(300));
        }
    }
    let changed = preset.resolve(&[RuleChange::Set(actions)]).unwrap();
    for (rules, each) in [(&original, 200), (&changed, 300)] {
        let ruling = classify_attempt(rules, ActionKind::Pong, |f| *f == Fact::DiscardResponse);
        let Ruling::Punishable(plan) = ruling else {
            panic!("expected wrong pong")
        };
        assert_eq!(
            plan.penalty.amount,
            AmountFormula::EachBeans(ExactRatio::from_int(each))
        );
    }
    assert_ne!(original.features(), changed.features());
}

#[test]
fn rule_features_do_not_count_north_extraction_as_flowers() {
    let nuki = sanma_nuki().resolve(&[]).unwrap();
    assert_eq!(nuki.setup.bonuses[0].role, BonusRole::NukiDora);
    assert!(nuki
        .actions
        .supported_actions
        .contains(&ActionKind::ExtractBonus));
    assert!(!expand_inventory(&nuki.setup.tile_inventory)
        .iter()
        .any(|(_, kind)| kind.is_flower()));
    assert!(!nuki.features().allows_flowers);
    assert!(nuki.features().north_extraction);
}

#[test]
fn saved_ruleset_cannot_change_reference_win_value_on_restore() {
    use mahjong_core::Game;
    let ruleset = mahjong_rules_presets::sichuan_xuezhan()
        .resolve(&[])
        .unwrap();
    let n = ruleset.seat_count();
    let (game, _) = Game::start(GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("sichuan-rate"),
        ruleset,
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(17),
    })
    .unwrap();
    let mut saved = serde_json::to_value(game.snapshot()).unwrap();
    let valid = Game::restore(serde_json::from_value(saved.clone()).unwrap()).unwrap();
    assert_eq!(
        valid.ruleset().native_to_beans(NativeAmount(1)),
        ExactRatio::from_int(100)
    );

    saved["ruleset"]["reference_rate"]["num"] = serde_json::json!(1);
    // Reject a contradictory snapshot or derive the rate from its frozen reference.
    let Ok(snapshot) = serde_json::from_value::<Snapshot>(saved) else {
        return;
    };
    let Ok(restored) = Game::restore(snapshot) else {
        return;
    };
    let rules = restored.ruleset();
    let reference = &rules.payments.reference_win;
    assert_eq!(
        rules.native_to_beans(reference.reference_native_gain),
        reference.target_beans
    );
}

#[test]
fn canonical_features_retain_guards_but_ignore_rule_order_and_names() {
    let mut preset = riichi_wrc_2025();
    let original = preset.resolve(&[]).unwrap();
    assert_eq!(original.edition_status(), EditionStatus::Provisional);
    preset.edition_status = EditionStatus::Finalized;
    let mut renamed = preset.resolve(&[]).unwrap();
    assert_eq!(renamed.edition_status(), EditionStatus::Finalized);
    renamed.id = "new-id".into();
    renamed.rules.reverse();
    for rule in &mut renamed.rules {
        rule.clauses.reverse();
        rule.id = format!("renamed-{}", rule.id).into();
    }
    renamed.payments.reference_win.description = "other wording".into();
    let expected = original.features();
    assert_eq!(expected.canonical_hash, expected.compute_canonical_hash());
    assert_eq!(expected, renamed.features());
    let penalty = renamed
        .rules
        .iter_mut()
        .flat_map(|r| &mut r.clauses)
        .find(|c| matches!(c.effect, Effect::Punish(_)))
        .unwrap();
    penalty.when = Predicate::Not(Box::new(penalty.when.clone()));
    assert_ne!(expected, renamed.features());
}

#[test]
fn rule_features_preserve_precedence_when_wildcard_scopes_overlap() {
    let red = TileKind::Dragon(Dragon::Red);
    let white = TileKind::Dragon(Dragon::White);
    let wildcard = |id: &str, wildcards, constraint| {
        RuleChange::Set(Rule {
            id: id.into(),
            clauses: vec![Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureWildcard(WildcardConfig {
                    wildcards,
                    constraint,
                    dynamic_indicator: None,
                    max_per_hand: None,
                    no_wildcard_bonus_fan: None,
                }),
            }],
        })
    };
    let mut changes = [
        wildcard("red", vec![red], WildcardConstraint::AnyPlayable),
        wildcard("dragons", vec![red, white], WildcardConstraint::SuitedOnly),
    ];
    let preset = riichi_wrc_2025();
    let red_first = preset.resolve(&changes).unwrap();
    changes.reverse();
    let dragons_first = preset.resolve(&changes).unwrap();

    // Four completed runs and a lone East require the red dragon to stand for East.
    let mut tiles: Vec<_> = (1..=9).map(|r| TileKind::suited(Suit::Wan, r)).collect();
    tiles.extend((1..=3).map(|r| TileKind::suited(Suit::Tong, r)));
    tiles.push(TileKind::Wind(Wind::East));
    let completes =
        |rules| !mahjong_rules_core::find_decompositions(rules, &tiles, red, &[], &[]).is_empty();
    assert!(completes(&red_first));
    assert!(!completes(&dragons_first));
    let a = red_first.features();
    let b = dragons_first.features();
    assert_ne!(a.canonical_hash, b.canonical_hash);
    assert_ne!(a, b);
}
