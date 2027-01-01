//! Wuhan, three-seat 卡五星 and Hunan practice editions.

use crate::guangdong_dazhong::practice::{
    award, award_excluding, clause, guarded_award, missed_win, multiplier, negate, own, push,
    reference, self_or_rob, setup, seven_pairs, shapes, standard, table, wildcard,
};
use mahjong_types::{
    ActionKind, AwardValue, BlockReason, ClaimPriorityConfig, Clause, DeadWallSpec,
    DeclarationConfig, DeclarationKind, Dragon, Effect, Fact, HandPattern, Hook, IndicatorSpec,
    KongPaymentRule, NativeAmount, PostWinFlipRule, PostWinFlipSpec, Predicate, ReferenceWinSpec,
    Ruleset, SettlementRule, TileInventorySpec, WallProcedure, WildcardConfig, WildcardConstraint,
};
use Predicate::{All, Any, Fact as Is};

pub fn hubei_hunan_presets() -> Vec<Ruleset> {
    vec![
        wuhan_kaikoufan(),
        wuhan_qipi_silai(),
        wuhan_hongzhong_gang(),
        wuhan_hongzhong_facai_gang(),
        hubei_kawuxing(),
        kawuxing_xiaogan(),
        kawuxing_suizhou(),
        kawuxing_shiyan(),
        kawuxing_yicheng(),
        changsha(),
        hunan_hongzhong(),
        hunan_zhuanzhuan(),
    ]
}

fn small_hand() -> HandPattern {
    HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: Some(vec![2, 5, 8]),
    }
}

fn all_triplets() -> HandPattern {
    HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: true,
        pair_ranks: None,
    }
}

// A pure suit waives the pair rank, but still needs a complete four-set hand.
fn pure_suit() -> HandPattern {
    HandPattern::AllOf(vec![standard(), HandPattern::Custom("qing_yi_se".into())])
}

fn block(action: ActionKind, when: Predicate, rule: &str) -> Clause {
    clause(
        Hook::Restrict(action),
        when,
        Effect::Impossible(BlockReason::RestrictedBy(rule.into())),
    )
}

pub fn wuhan_kaikoufan() -> Ruleset {
    wuhan(
        "wuhan-kaikoufan",
        "武汉开口翻",
        Some(IndicatorSpec::WildcardNextRank {
            flower_fallback: None,
        }),
        Some("lai_zi"),
    )
}

pub fn wuhan_qipi_silai() -> Ruleset {
    wuhan(
        "wuhan-qipi-silai",
        "武汉七皮四赖",
        Some(IndicatorSpec::PiAndLaiZi),
        Some("pi"),
    )
}

pub fn wuhan_hongzhong_gang() -> Ruleset {
    wuhan("wuhan-hongzhong-gang", "武汉红中杠", None, None)
}

pub fn wuhan_hongzhong_facai_gang() -> Ruleset {
    wuhan(
        "wuhan-hongzhong-facai-gang",
        "武汉红中发财杠",
        None,
        Some("fa_cai"),
    )
}

fn wuhan(
    id: &str,
    name: &str,
    indicator: Option<IndicatorSpec>,
    extra_special: Option<&str>,
) -> Ruleset {
    // The public marker is the first head tile after dealing, separate from the ten reserved tail tiles.
    let wall = WallProcedure {
        dead_wall: DeadWallSpec {
            reserved_tiles: 10,
            reveal_first_indicator: indicator.is_some(),
            ..Default::default()
        },
        indicators: indicator.iter().cloned().collect(),
        ..WallProcedure::standard_136()
    };
    let description = if indicator.is_some() {
        "open soft ron"
    } else {
        "open ron"
    };
    let mut preset = table(
        id,
        name,
        TileInventorySpec::Standard136,
        wall,
        true,
        ClaimPriorityConfig::default(),
        reference(description, 2),
    );
    shapes(&mut preset, [small_hand(), all_triplets(), pure_suit()]);
    setup(
        &mut preset,
        "one_fan",
        Effect::SetMinScore {
            points: 1,
            excludes_bonus: true,
        },
    );
    push(
        &mut preset,
        "kai_kou",
        vec![
            clause(
                Hook::CheckWin,
                negate(Is(Fact::OpenHand)),
                Effect::DenyWin("closed_hand".into()),
            ),
            guarded_award("kai_men", AwardValue::Fan(1), Fact::OpenHand),
            award("peng_peng_hu", multiplier(2)),
            award_excluding("qing_yi_se", multiplier(2), vec!["peng_peng_hu".into()]),
            award("ming_gang", AwardValue::Fan(1)),
            guarded_award("an_gang", AwardValue::Fan(2), Fact::HasConcealedKong),
        ],
    );
    if let Some(marker) = indicator {
        setup(
            &mut preset,
            "lai_zi",
            Effect::ConfigureWildcard(WildcardConfig {
                wildcards: vec![],
                constraint: WildcardConstraint::AnyPlayable,
                dynamic_indicator: Some(marker),
                max_per_hand: None,
                no_wildcard_bonus_fan: Some(1),
            }),
        );
        push(
            &mut preset,
            "small_hand_lai_limit",
            vec![clause(
                Hook::CheckWin,
                All(vec![
                    Is(Fact::WildcardCountGte(2)),
                    negate(Predicate::Matches(HandPattern::AnyOf(vec![
                        all_triplets(),
                        pure_suit(),
                    ]))),
                ]),
                Effect::DenyWin("too_many_lai_zi".into()),
            )],
        );
    }

    // Test the selected tile, not merely whether the seat holds a special.
    // A single-tile 杠 neither occupies a set nor satisfies the open-hand test.
    let mut choices = vec![];
    let mut special = vec![];
    let mut forced = vec![];
    for tile in ["hong_zhong"].into_iter().chain(extra_special) {
        let pattern = format!("{tile}_gang");
        choices.push(Is(own(&format!("selected_{tile}"))));
        if tile != "lai_zi" {
            forced.push(Is(own(&format!("holds_{tile}"))));
        }
        let fan = if tile == "lai_zi" { 2 } else { 1 };
        special.push(award(&pattern, AwardValue::Fan(fan)));
    }
    special.push(clause(
        Hook::Attempt(ActionKind::SpecialKong),
        All(vec![
            Any(vec![Is(Fact::OwnDiscardTurn), Is(Fact::OpeningPhase)]),
            Any(choices),
            negate(Is(Fact::WallRemainingLte(3))),
        ]),
        Effect::Legal,
    ));
    push(&mut preset, "special_kong", special);
    // Check physical copies still in hand, never already extracted single-tile kongs.
    let pending = Any(forced);
    let mut restrictions = vec![clause(
        Hook::CheckWin,
        pending.clone(),
        Effect::DenyWin("forced_special_in_hand".into()),
    )];
    for action in [
        ActionKind::Chi,
        ActionKind::Pong,
        ActionKind::Kong,
        ActionKind::Win,
    ] {
        restrictions.push(block(action, pending.clone(), "forced_special"));
    }
    push(&mut preset, "forced_special", restrictions);
    push(
        &mut preset,
        "last_four",
        vec![
            block(ActionKind::Kong, Is(Fact::WallRemainingLte(4)), "last_four"),
            block(
                ActionKind::Discard,
                Is(Fact::WallRemainingLte(3)),
                "last_four",
            ),
            clause(
                Hook::CheckWin,
                All(vec![
                    // The preceding draw still owes a discard. With four tiles
                    // left, only self-draw may win from here on.
                    Is(Fact::WallRemainingLte(4)),
                    negate(Is(Fact::SelfDraw)),
                ]),
                Effect::DenyWin("last_four_self_only".into()),
            ),
        ],
    );
    preset
}

pub fn hubei_kawuxing() -> Ruleset {
    kawuxing(
        "hubei-kawuxing",
        "湖北卡五星 襄阳",
        16,
        NativeAmount(1),
        "流局时首家亮倒者向另两家各付 1",
    )
}

pub fn kawuxing_xiaogan() -> Ruleset {
    let mut preset = kawuxing(
        "kawuxing-xiaogan",
        "孝感卡五星",
        16,
        NativeAmount::ZERO,
        "余牌至少 13 张才可亮倒，封顶后数坎，流局按最高听牌倍数查叫",
    );
    push(
        &mut preset,
        "liang_dao_cutoff",
        vec![block(
            ActionKind::Declare,
            Is(Fact::WallRemainingLte(12)),
            "liang_dao_cutoff",
        )],
    );
    push(
        &mut preset,
        "shu_kan",
        vec![award("shu_kan", AwardValue::Points(1))],
    );
    draw_check(&mut preset, true);
    preset
}

pub fn kawuxing_suizhou() -> Ruleset {
    let mut preset = kawuxing(
        "kawuxing-suizhou",
        "随州卡五星",
        8,
        NativeAmount::ZERO,
        "未听未亮者有安全牌时须避开亮倒听口，流局查叫每家 1",
    );
    push(
        &mut preset,
        "safe_discard",
        vec![block(
            ActionKind::Discard,
            All(vec![
                Is(Fact::NotDeclared(DeclarationKind::LiangDao)),
                negate(Is(Fact::IsReady)),
                Is(own("discard_hits_exposed_wait")),
                Is(own("has_safe_discard")),
            ]),
            "safe_discard",
        )],
    );
    draw_check(&mut preset, false);
    preset
}

pub fn kawuxing_shiyan() -> Ruleset {
    let mut preset = kawuxing(
        "kawuxing-shiyan",
        "十堰卡五星",
        8,
        NativeAmount::ZERO,
        "流局按最高听牌倍数查叫",
    );
    draw_check(&mut preset, true);
    preset
}

pub fn kawuxing_yicheng() -> Ruleset {
    kawuxing(
        "kawuxing-yicheng",
        "宜城卡五星",
        16,
        NativeAmount::ZERO,
        "流局免付亮倒费用，不查叫",
    )
}

fn draw_check(preset: &mut Ruleset, use_max_eligible_hand: bool) {
    setup(
        preset,
        "draw_check",
        Effect::ConfigureSettlement(SettlementRule::ChaJiao {
            use_max_eligible_hand,
            exclude_circumstance_bonuses: true,
            pay_retired_winners: false,
        }),
    );
}

fn kawuxing(
    id: &str,
    name: &str,
    cap: i128,
    first_declarer_draw_fee: NativeAmount,
    edition_note: &str,
) -> Ruleset {
    let wall = WallProcedure {
        seat_stacks: vec![14; 3],
        ..WallProcedure::standard_136()
    };
    // The source Ruleset has no edition_note field. Keep the city terms in
    // the versioned reference text so that they survive resolution and replay.
    let mut preset = table(
        id,
        name,
        TileInventorySpec::Kaxing84,
        wall,
        false,
        ClaimPriorityConfig::default(),
        reference(&format!("self 2×1（{edition_note}）"), 2),
    );
    shapes(&mut preset, [standard(), seven_pairs()]);
    setup(
        &mut preset,
        "cap",
        Effect::SetCap {
            max_native: Some(cap),
            max_fan: None,
        },
    );
    setup(
        &mut preset,
        "kong_payment",
        Effect::AdjustKong(KongPaymentRule::PayImmediate),
    );
    push(
        &mut preset,
        "liang_dao",
        vec![
            clause(
                Hook::Setup,
                Predicate::Always,
                Effect::ConfigureDeclaration(DeclarationConfig {
                    kind: DeclarationKind::LiangDao,
                    deposit_native: NativeAmount::ZERO,
                    requires_closed: false,
                    requires_ready: true,
                    exposes_hand: true,
                    locks_hand: true,
                    refund_deposit_on_ron: false,
                    first_declarer_draw_fee,
                }),
            ),
            clause(
                Hook::Attempt(ActionKind::Declare),
                All(vec![
                    Is(Fact::OwnDiscardTurn),
                    Is(Fact::IsReady),
                    Is(Fact::NotDeclared(DeclarationKind::LiangDao)),
                ]),
                Effect::Legal,
            ),
            guarded_award(
                "liang_dao",
                multiplier(2),
                Fact::Declared(DeclarationKind::LiangDao),
            ),
        ],
    );
    push(
        &mut preset,
        "ka_wu_xing",
        vec![
            award("ka_wu_xing", multiplier(2)),
            award("peng_peng_hu", multiplier(2)),
            award("qing_yi_se", multiplier(4)),
            award("qi_dui", multiplier(4)),
            award("qi_dui_gen", multiplier(2)),
            guarded_award("qiang_gang_hu", multiplier(2), Fact::RobAddedKongWin),
            guarded_award(
                "gang_shang_hua",
                multiplier(2),
                Fact::DrawCauseKongReplacement,
            ),
            clause(
                Hook::CheckWin,
                All(vec![
                    Any(vec![Is(Fact::DiscardWin), Is(Fact::RobAddedKongWin)]),
                    Any(vec![
                        Is(own("multiplier_below_two")),
                        Is(own("passed_equal_or_higher_ron")),
                    ]),
                ]),
                Effect::DenyWin("ron_below_minimum".into()),
            ),
        ],
    );
    preset
}

enum BirdDraw {
    Head,
    Tail,
}

fn bird_table(
    id: &str,
    name: &str,
    inventory: TileInventorySpec,
    draw: BirdDraw,
    chi: bool,
    priority: ClaimPriorityConfig,
    reference: ReferenceWinSpec,
) -> Ruleset {
    let stacks = if inventory == TileInventorySpec::SichuanHongzhong112 {
        vec![14; 4]
    } else {
        vec![14, 13, 14, 13]
    };
    let wall = WallProcedure {
        seat_stacks: stacks,
        post_win_flips: vec![PostWinFlipSpec {
            label: "抓鸟".into(),
            count: 2,
            from_tail: matches!(draw, BirdDraw::Tail),
            rule: PostWinFlipRule::ZhuaNiao,
        }],
        ..WallProcedure::standard_136()
    };
    let mut preset = table(id, name, inventory, wall, chi, priority, reference);
    setup(
        &mut preset,
        "zhua_niao",
        Effect::ConfigureSettlement(SettlementRule::ZhuaNiao {
            count: 2,
            native_per_bird: NativeAmount(1),
        }),
    );
    preset
}

pub fn changsha() -> Ruleset {
    let mut preset = bird_table(
        "changsha",
        "长沙麻将",
        TileInventorySpec::Standard108,
        BirdDraw::Head,
        true,
        ClaimPriorityConfig {
            allow_two_tile_kong_replacement: true,
            ..Default::default()
        },
        reference("小胡 ron", 1),
    );
    shapes(
        &mut preset,
        [
            small_hand(),
            seven_pairs(),
            all_triplets(),
            pure_suit(),
            HandPattern::Custom("jiang_jiang_hu".into()),
        ],
    );
    let mut big: Vec<_> = ["peng_peng_hu", "jiang_jiang_hu", "qing_yi_se", "qi_dui"]
        .into_iter()
        .map(|id| award(id, AwardValue::Points(6)))
        .collect();
    big.push(guarded_award(
        "gang_shang_hua",
        AwardValue::Points(6),
        Fact::DrawCauseKongReplacement,
    ));
    big.push(Clause {
        when: All(vec![Is(Fact::DiscardWin), Is(Fact::FirstDiscardAfterKong)]),
        ..award("gang_shang_pao", AwardValue::Points(6))
    });
    push(&mut preset, "da_hu", big);
    push(
        &mut preset,
        "qi_shou_hu",
        vec![
            clause(
                Hook::Attempt(ActionKind::OpeningWin),
                All(vec![
                    Is(Fact::OpeningPhase),
                    Any(["si_xi", "ban_ban_hu", "que_yi_se", "liu_liu_shun"]
                        .into_iter()
                        .map(|name| Is(own(name)))
                        .collect()),
                ]),
                Effect::Legal,
            ),
            clause(
                Hook::OpeningWin,
                Is(Fact::OpeningHandWin),
                Effect::ConfigureSettlement(SettlementRule::OpeningHandBonus {
                    ends_hand: false,
                    apply_birds: false,
                    native_per_opponent: NativeAmount(1),
                }),
            ),
        ],
    );
    preset
}

fn tail_birds(
    id: &str,
    name: &str,
    inventory: TileInventorySpec,
    open_supplier: NativeAmount,
    priority: ClaimPriorityConfig,
    reference: ReferenceWinSpec,
) -> Ruleset {
    let mut preset = bird_table(
        id,
        name,
        inventory,
        BirdDraw::Tail,
        false,
        priority,
        reference,
    );
    shapes(&mut preset, [standard(), seven_pairs()]);
    setup(
        &mut preset,
        "kong_payment",
        Effect::AdjustKong(KongPaymentRule::PayImmediate),
    );
    setup(
        &mut preset,
        "kong_tariffs",
        Effect::ConfigureSettlement(SettlementRule::KongTariffs {
            open_supplier,
            added_each: NativeAmount(1),
            concealed_each: NativeAmount(2),
        }),
    );
    push(
        &mut preset,
        "call_limits",
        vec![
            block(
                ActionKind::Pong,
                Any(vec![
                    Is(Fact::WallRemainingLte(4)),
                    Is(own("passed_pong_face")),
                ]),
                "call_limits",
            ),
            block(
                ActionKind::Kong,
                Is(Fact::WallRemainingLte(1)),
                "call_limits",
            ),
        ],
    );
    preset
}

pub fn hunan_hongzhong() -> Ruleset {
    let mut preset = tail_birds(
        "hunan-hongzhong",
        "湖南红中麻将",
        TileInventorySpec::SichuanHongzhong112,
        NativeAmount(3),
        self_or_rob(),
        reference("self 3×2", 6),
    );
    wildcard(&mut preset, Dragon::Red, WildcardConstraint::SuitedOnly);
    push(
        &mut preset,
        "hong_zhong",
        vec![
            guarded_award("zi_mo", AwardValue::Points(1), Fact::SelfDraw),
            guarded_award("qiang_gang_hu", multiplier(6), Fact::RobAddedKongWin),
            clause(
                Hook::Attempt(ActionKind::OpeningWin),
                All(vec![Is(Fact::OpeningPhase), Is(Fact::WildcardCountEq(4))]),
                Effect::Legal,
            ),
            clause(
                Hook::OpeningWin,
                Is(Fact::WildcardCountEq(4)),
                Effect::ConfigureSettlement(SettlementRule::OpeningHandBonus {
                    ends_hand: true,
                    apply_birds: true,
                    native_per_opponent: NativeAmount(2),
                }),
            ),
            clause(
                Hook::CheckShape,
                All(vec![Is(Fact::SelfDraw), Is(Fact::WildcardCountEq(4))]),
                Effect::AcceptShape(HandPattern::Custom("si_hong_zhong".into())),
            ),
        ],
    );
    preset
}

pub fn hunan_zhuanzhuan() -> Ruleset {
    let mut preset = tail_birds(
        "hunan-zhuanzhuan",
        "湖南转转麻将",
        TileInventorySpec::Standard108,
        NativeAmount(1),
        ClaimPriorityConfig {
            missed_win_pass_blocks_until_next_turn: true,
            ..Default::default()
        },
        reference("ron", 1),
    );
    missed_win(&mut preset, Fact::InMissedWinPass);
    push(
        &mut preset,
        "self_draw",
        vec![guarded_award(
            "zi_mo",
            AwardValue::Points(1),
            Fact::SelfDraw,
        )],
    );
    preset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guangdong_dazhong::practice::check_table;
    use mahjong_rules_core::resolve::{classify_attempt, RulesetExt};
    use mahjong_types::{AmountFormula, ExactRatio, PaymentTiming, Recovery, Ruling, SeatCount};
    use std::collections::BTreeSet;

    #[test]
    fn all_twelve_tables_resolve() {
        let presets = hubei_hunan_presets();
        assert_eq!(presets.len(), 12);
        let mut ids = BTreeSet::new();
        for preset in &presets {
            assert!(ids.insert(&preset.id));
            let id = preset.id.as_str();
            let (seats, stacks, gain) = match id {
                "changsha" | "hunan-zhuanzhuan" => (SeatCount::Four, vec![14, 13, 14, 13], 1),
                "hunan-hongzhong" => (SeatCount::Four, vec![14; 4], 6),
                _ if id.starts_with("wuhan-") => (SeatCount::Four, vec![17; 4], 2),
                _ => (SeatCount::Three, vec![14; 3], 2),
            };
            let resolved = check_table(preset, seats, &stacks, gain);
            assert_eq!(
                resolved.features().allows_chi,
                id.starts_with("wuhan-") || id == "changsha"
            );
            assert_eq!(
                resolved.actions.priority.forbid_ordinary_discard_win,
                id == "hunan-hongzhong"
            );
            if seats == SeatCount::Three {
                let declaration = &resolved.actions.declarations[0];
                assert_eq!(declaration.kind, DeclarationKind::LiangDao);
                assert!(
                    declaration.locks_hand
                        && declaration.exposes_hand
                        && declaration.requires_ready
                );
                let cap = if matches!(id, "kawuxing-suizhou" | "kawuxing-shiyan") {
                    8
                } else {
                    16
                };
                assert_eq!(resolved.scoring.max_native, Some(cap));
            }
        }
    }

    #[test]
    fn wuhan_markers_are_separate_from_reserve() {
        for (preset, marker) in [
            (
                wuhan_kaikoufan(),
                Some(IndicatorSpec::WildcardNextRank {
                    flower_fallback: None,
                }),
            ),
            (wuhan_qipi_silai(), Some(IndicatorSpec::PiAndLaiZi)),
            (wuhan_hongzhong_gang(), None),
            (wuhan_hongzhong_facai_gang(), None),
        ] {
            let resolved = preset.resolve(&[]).unwrap();
            let wall = &resolved.setup.wall_procedure;
            assert_eq!(wall.dead_wall.reserved_tiles, 10);
            assert_eq!(wall.indicators, marker.as_slice());
            assert_eq!(
                resolved.setup.wildcards.len(),
                usize::from(marker.is_some())
            );
            assert_eq!(resolved.winning.min_score_points, 1);
            assert!(resolved
                .actions
                .supported_actions
                .contains(&ActionKind::SpecialKong));
        }
    }

    #[test]
    fn three_seat_fines_preserve_or_forfeit_the_right_obligation() {
        let preset = hubei_kawuxing().resolve(&[]).unwrap();
        for (action, phase, timing, recovery) in [
            (
                ActionKind::Pong,
                Fact::OwnDiscardTurn,
                PaymentTiming::Now,
                Recovery::RetrySameObligation,
            ),
            (
                ActionKind::EndTurn,
                Fact::OwnDiscardTurn,
                PaymentTiming::Now,
                Recovery::RetrySameObligation,
            ),
            (
                ActionKind::Win,
                Fact::DiscardResponse,
                PaymentTiming::AtResolution,
                Recovery::ForfeitClaim,
            ),
        ] {
            let Ruling::Punishable(plan) = classify_attempt(&preset, action, |fact| *fact == phase)
            else {
                panic!("expected a practice fine for {action:?}");
            };
            assert_eq!(
                plan.penalty.amount,
                AmountFormula::EachBeans(ExactRatio::from_int(300))
            );
            assert_eq!((plan.penalty.timing, plan.recovery), (timing, recovery));
        }
    }

    #[test]
    fn xiaogan_exposure_cutoff() {
        let preset = kawuxing_xiaogan().resolve(&[]).unwrap();
        let declare = |left| {
            classify_attempt(&preset, ActionKind::Declare, |fact| match fact {
                Fact::OwnDiscardTurn
                | Fact::IsReady
                | Fact::NotDeclared(DeclarationKind::LiangDao) => true,
                Fact::WallRemainingLte(limit) => left <= *limit,
                _ => false,
            })
        };
        assert_eq!(declare(13), Ruling::Legal);
        assert!(matches!(declare(12), Ruling::Impossible(_)));
    }

    #[test]
    fn hunan_openings_and_birds() {
        for (preset, tail) in [
            (changsha(), false),
            (hunan_hongzhong(), true),
            (hunan_zhuanzhuan(), true),
        ] {
            let resolved = preset.resolve(&[]).unwrap();
            let flip = &resolved.setup.wall_procedure.post_win_flips[0];
            assert_eq!(
                (flip.rule, flip.count, flip.from_tail),
                (PostWinFlipRule::ZhuaNiao, 2, tail)
            );
        }
        let cs = changsha().resolve(&[]).unwrap();
        assert!(cs.winning.allow_opening_win);
        assert!(cs.winning.accepted_shapes.contains(&small_hand()));
        assert!(cs.winning.accepted_shapes.contains(&all_triplets()));
        assert!(!cs.winning.accepted_shapes.contains(&standard()));
        let hz = hunan_hongzhong().resolve(&[]).unwrap();
        assert_eq!(
            hz.setup.wildcards[0].constraint,
            WildcardConstraint::SuitedOnly
        );
    }
}
