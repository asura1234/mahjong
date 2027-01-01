//! Version 1 practice profiles for Singapore, Malaysia and Vietnam.

use crate::regional_china::{clause, flowers, Practice, PracticeInventory};
use mahjong_types::{
    ActionKind, Animal, AwardValue, BonusConfig, BonusRole, Effect, Fact, Flower, HandPattern,
    Hook, JokerSlot, NativeAmount, OpeningFlowerPolicy, Predicate, RobbedKongPayment, Ruleset,
    SettlementRule, Suit, TileKind, WildcardConfig, WildcardConstraint,
};

pub fn asian_variant_presets() -> Vec<Ruleset> {
    vec![singapore(), malaysia_3p(), vietnam_160()]
}

fn fan(p: &mut Practice, id: &str, value: u32) {
    p.award(
        id,
        Predicate::Matches(HandPattern::Custom(id.into())),
        AwardValue::Fan(value),
        &[],
    );
}

fn animal_table(p: &mut Practice, max_fan: u32) {
    p.wall.opening_flower_policy = OpeningFlowerPolicy::RoundRobinFromDealer;
    // Score only matching flowers, not all exposed flowers.
    p.bonus("flowers", BonusRole::Flower, flowers(), 0, true);
    p.bonus(
        "animals",
        BonusRole::Animal,
        Animal::ALL.map(TileKind::Animal).into(),
        1,
        true,
    );
    p.effect(
        "fan_cap",
        Hook::ScoreWin,
        Effect::SetCap {
            max_fan: Some(max_fan),
            max_native: None,
        },
    );
    for id in ["seat_flower", "dragon_triplet", "seat_wind_triplet"] {
        fan(p, id, 1);
    }
}

pub fn singapore() -> Ruleset {
    let mut p = Practice::new("singapore", "Singapore Mahjong", PracticeInventory::Singapore148, "1台 ron", 2,
        "Share = 2^min(台, 5). Each cat–rat or rooster–centipede pair pays 1 per opponent once, immediately on exposure before replacement, including during opening.");
    p.minimum = 1;
    p.wall.dice.num_dice = 3;
    p.wall.dead_wall.reserved_tiles = 15;
    animal_table(&mut p, 5);
    fan(&mut p, "round_wind_triplet", 1);
    p.award(
        "zi_mo",
        Predicate::Fact(Fact::SelfDraw),
        AwardValue::Fan(1),
        &[],
    );
    p.effect(
        "animal_pair",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::AnimalPairBonus {
            native_per_pair: NativeAmount(1),
        }),
    );
    p.finish()
}

pub fn malaysia_3p() -> Ruleset {
    let mut p = Practice::new("malaysia-3p", "Malaysian 3-player Mahjong", PracticeInventory::Malaysian3p84, "5 fan ron 200+100", 300,
        "Four distinct face bonuses and four Fly. Fly limits including calls are chow ≤1, pong/pair ≤2, kong 0. Four dealt Fly win immediately at 10 fan. Count each eligible wind once. Share = 20 × fan. Ron pays 2+1 shares and self-draw collects two shares each.");
    p.effect(
        "robbery_liability",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::RobbedAddedKong(
            RobbedKongPayment::AsDiscard,
        )),
    );
    p.seven_pairs = true;
    p.minimum = 5;
    animal_table(&mut p, 10);
    p.bonus(
        "faces",
        BonusRole::Custom("face".into()),
        (0..4).map(|i| TileKind::Flower(Flower::Extra(i))).collect(),
        1,
        true,
    );
    p.effect(
        "fly",
        Hook::Setup,
        Effect::ConfigureWildcard(WildcardConfig {
            wildcards: vec![TileKind::Joker(JokerSlot::General)],
            constraint: WildcardConstraint::AnyPlayable,
            dynamic_indicator: None,
            max_per_hand: Some(4),
            no_wildcard_bonus_fan: None,
        }),
    );
    let four_fly = Predicate::All(vec![
        Predicate::Fact(Fact::OpeningPhase),
        Predicate::Fact(Fact::WildcardCountEq(4)),
    ]);
    p.rule(
        "four_fly_win",
        vec![clause(
            Hook::Attempt(ActionKind::OpeningWin),
            four_fly.clone(),
            Effect::Legal,
        )],
    );
    p.award("four_fly", four_fly, AwardValue::Fan(10), &[]);
    for (id, value) in [
        ("fourth_flower", 1),
        ("bonus_series", 1),
        ("east_or_north_nonseat_triplet", 1),
        ("hun_yi_se", 1),
        ("all_runs_dots_pair", 1),
        ("qi_dui", 1),
        ("peng_peng_hu", 2),
        ("qing_yi_se", 3),
    ] {
        fan(&mut p, id, value);
    }
    p.award(
        "replacement_win",
        Predicate::Any(vec![
            Predicate::Fact(Fact::DrawCauseKongReplacement),
            Predicate::Fact(Fact::DrawCauseFlowerReplacement),
        ]),
        AwardValue::Fan(1),
        &[],
    );
    p.finish()
}

pub fn vietnam_160() -> Ruleset {
    use WildcardConstraint::{AnyPlayable, HonorOnly, RestrictedSuit, SuitedOnly};
    let mut p = Practice::new("vietnam-160", "Vietnamese Mahjong", PracticeInventory::Vietnamese160, "Ron 2+1+1", 4,
        "Slots 0–6 may substitute in sets or pairs, even on a winning discard. Slot 5 is dragons only, 6 winds only. Slot 7 大花 must be exposed and replaced for 2 phán and never substitutes. On a drawn turn voluntarily expose a wild for 1 phán and replace it. Share = 1 + phán. Supplier covers four shares at ≤4 drawable tiles, otherwise two and others one. Self-draw pays two shares each.");
    p.wall.opening_flower_policy = OpeningFlowerPolicy::DealerAllThenNext;
    p.effect(
        "robbery_liability",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::RobbedAddedKong(
            RobbedKongPayment::AsDiscard,
        )),
    );
    p.effect(
        "late_discard",
        Hook::Settlement,
        Effect::ConfigureSettlement(SettlementRule::LateDiscardLiability {
            max_drawable_tiles: 4,
            supplier_shares: 4,
        }),
    );
    let mut all_flowers = flowers();
    all_flowers.extend((0..8).map(|i| TileKind::Flower(Flower::Extra(i))));
    p.bonus("flowers", BonusRole::Flower, all_flowers, 0, false);
    p.award(
        "seat_flower",
        Predicate::Matches(HandPattern::Custom("seat_flower".into())),
        AwardValue::Points(1),
        &[],
    );
    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    p.bonus(
        "dai_hoa",
        BonusRole::Custom("大花".into()),
        vec![joker(7)],
        2,
        false,
    );
    p.effect(
        "expose_joker",
        Hook::Setup,
        Effect::ConfigureBonus(BonusConfig {
            bonus_tiles: (0..7).map(joker).collect(),
            role: BonusRole::Custom("exposed_joker".into()),
            auto_replace: false,
            allow_discard: true,
            flower_win_min: None,
            score_per_bonus: 1,
            counts_toward_minimum: false,
        }),
    );
    p.rule(
        "optional_joker",
        vec![clause(
            Hook::Attempt(ActionKind::ExtractBonus),
            Predicate::All(vec![
                Predicate::Fact(Fact::OwnDiscardTurn),
                Predicate::Not(Box::new(Predicate::Fact(Fact::AfterClaim))),
                Predicate::Fact(Fact::WildcardCountGte(1)),
            ]),
            Effect::Legal,
        )],
    );
    // HonorOnly is the narrowest shared constraint. Retain the physical slot
    // and its named rule to distinguish nguyên from hỉ. Mandatory 大花 takes
    // precedence over substitution and has no usable wildcard allowance.
    for (slot, (id, constraint)) in (0_u8..).zip([
        ("tong_any", AnyPlayable),
        ("thung_dots", RestrictedSuit(Suit::Tong)),
        ("sooc_bamboo", RestrictedSuit(Suit::Tiao)),
        ("man_characters", RestrictedSuit(Suit::Wan)),
        ("hop_suited", SuitedOnly),
        ("nguyen_dragons", HonorOnly),
        ("hi_winds", HonorOnly),
    ]) {
        p.effect(
            id,
            Hook::Setup,
            Effect::ConfigureWildcard(WildcardConfig {
                wildcards: vec![joker(slot)],
                constraint,
                dynamic_indicator: None,
                max_per_hand: Some(1),
                no_wildcard_bonus_fan: None,
            }),
        );
    }
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_rules_core::{expand_inventory, RulesetExt};
    use mahjong_types::{
        AmountFormula, ExactRatio, Recipients, ReplacementOrigin, Ruling, SeatCount,
    };
    use std::collections::BTreeSet;

    #[test]
    fn asian_catalog_resolves_with_exact_rates_and_fines() {
        let presets = asian_variant_presets();
        assert_eq!(presets.len(), 3);
        let mut ids = BTreeSet::new();
        for (p, (id, seats, stacks, gain, each)) in presets.iter().zip([
            ("singapore", SeatCount::Four, vec![19, 18, 19, 18], 2, 200),
            ("malaysia-3p", SeatCount::Three, vec![14; 3], 300, 300),
            ("vietnam-160", SeatCount::Four, vec![20; 4], 4, 200),
        ]) {
            assert!(ids.insert(&p.id));
            assert_eq!(p.id.as_str(), id);
            let r = p.resolve(&[]).unwrap();
            assert_eq!(r.seat_count(), seats);
            assert_eq!(r.setup.starting_hand_size, 13);
            let wall = &r.setup.wall_procedure;
            assert_eq!(wall.seat_stacks, stacks);
            assert_eq!(
                stacks.iter().map(|&n| 2 * n as usize).sum::<usize>(),
                expand_inventory(&r.setup.tile_inventory).len()
            );
            assert_eq!(wall.replacement_origin, ReplacementOrigin::WallTail);
            assert_eq!(r.reference_rate, ExactRatio::new(100, gain).unwrap());
            assert_eq!(
                r.payments.reference_win.reference_native_gain,
                NativeAmount(gain)
            );
            let mut codes = BTreeSet::new();
            for rule in &p.rules {
                for c in &rule.clauses {
                    if let Effect::Punish(plan) = &c.effect {
                        assert_eq!(plan.rule, rule.id);
                        assert_eq!(plan.penalty.recipients, Recipients::OtherStartingSeats);
                        assert_eq!(
                            plan.penalty.amount,
                            AmountFormula::EachBeans(ExactRatio::from_int(each))
                        );
                        codes.insert(plan.code.as_str());
                    }
                }
            }
            for required in ["wrong_pong", "false_win", "missed_discard"] {
                assert!(codes.contains(required));
            }
        }
    }

    #[test]
    fn singapore_and_malaysia_have_different_floors_and_bonuses() {
        let sg = singapore().resolve(&[]).unwrap();
        assert_eq!(sg.setup.wall_procedure.dice.num_dice, 3);
        assert_eq!(sg.setup.wall_procedure.dead_wall.reserved_tiles, 15);
        assert_eq!(sg.winning.min_score_points, 1);
        assert_eq!(
            sg.payments.settlement_rules,
            [SettlementRule::AnimalPairBonus {
                native_per_pair: NativeAmount(1)
            }]
        );
        let my = malaysia_3p().resolve(&[]).unwrap();
        assert_eq!(my.setup.wildcards[0].max_per_hand, Some(4));
        assert_eq!(my.winning.min_score_points, 5);
        assert_eq!(my.scoring.max_fan, Some(10));
        for (r, count) in [(sg, 12), (my, 16)] {
            assert_eq!(
                r.setup.wall_procedure.opening_flower_policy,
                OpeningFlowerPolicy::RoundRobinFromDealer
            );
            assert_eq!(
                r.setup
                    .bonuses
                    .iter()
                    .flat_map(|b| &b.bonus_tiles)
                    .collect::<BTreeSet<_>>()
                    .len(),
                count
            );
        }
    }

    #[test]
    fn vietnam_separates_flower_joker_and_optional_exposures() {
        let r = vietnam_160().resolve(&[]).unwrap();
        let expose = |after_claim| {
            mahjong_rules_core::classify_attempt(&r, ActionKind::ExtractBonus, |f| {
                matches!(f, Fact::OwnDiscardTurn | Fact::WildcardCountGte(1))
                    || (after_claim && *f == Fact::AfterClaim)
            })
        };
        assert_eq!(expose(false), Ruling::Legal);
        assert!(matches!(expose(true), Ruling::Impossible(_)));
        assert_eq!(r.setup.wildcards.len(), 7);
        for (slot, wc) in r.setup.wildcards.iter().enumerate() {
            assert_eq!(
                wc.wildcards,
                [TileKind::Joker(JokerSlot::Specific(slot as u8))]
            );
            assert_eq!(wc.max_per_hand, Some(1));
        }
        assert_eq!(
            r.setup
                .bonuses
                .iter()
                .filter(|b| b.auto_replace)
                .flat_map(|b| &b.bonus_tiles)
                .count(),
            17
        );
        assert_eq!(
            r.setup
                .bonuses
                .iter()
                .filter(|b| !b.auto_replace)
                .flat_map(|b| &b.bonus_tiles)
                .count(),
            7
        );
    }
}
