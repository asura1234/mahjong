//! Guangdong practice editions. Shared practice rulings also serve the Hubei and Hunan tables.

use mahjong_types::{
    AwardValue, BonusConfig, BonusRole, ClaimPriorityConfig, DirectKongLiability, Dragon, Effect,
    Fact, Flower, HandPattern, KongPaymentRule, MultiWinPolicy, NativeAmount, OpeningFlowerPolicy,
    PostWinFlipRule, PostWinFlipSpec, RobbedKongPayment, Ruleset, SettlementRule,
    TileInventorySpec, TileKind, WallProcedure, WildcardConstraint,
};
use practice::{
    accept, award_excluding, guarded_award, missed_win, multiplier, own, push, reference,
    self_or_rob, setup, seven_pairs, shapes, standard, table, wildcard,
};

pub(crate) fn guangdong_presets() -> Vec<Ruleset> {
    vec![
        guangdong_jipinghu(),
        guangdong_tuidaohu(),
        guangdong_100(),
        guangdong_huizhou(),
        guangdong_hongzhong_wang(),
    ]
}

fn guangdong_jipinghu() -> Ruleset {
    let mut preset = table(
        "guangdong-jipinghu",
        "广东鸡平胡",
        TileInventorySpec::Standard136,
        WallProcedure::standard_136(),
        true,
        ClaimPriorityConfig {
            missed_win_pass_blocks_until_next_turn: true,
            ..Default::default()
        },
        reference("鸡胡 ron", 1),
    );
    missed_win(&mut preset, own("passed_win_face"));
    shapes(&mut preset, [standard(), HandPattern::ThirteenOrphans]);
    setup(
        &mut preset,
        "ordinary_cap",
        Effect::ConfigureSettlement(SettlementRule::JiPingHuCap { max_fan: 3 }),
    );

    // Fixed hands replace the entire ordinary table. A higher fixed tier also
    // excludes every lower fixed tier, even if several decompositions match.
    let mut scoring = Vec::new();
    let mut lower = Vec::new();
    for (id, fan) in [
        ("ji_hu", 0),
        ("ping_hu", 1),
        ("peng_peng_hu", 2),
        ("hun_yi_se", 2),
        ("zi_mo", 1),
        ("seat_wind", 1),
        ("round_wind", 1),
        ("hong_zhong", 1),
        ("fa_cai", 1),
        ("bai_ban", 1),
        ("hai_di", 3),
        ("gang_shang_hua", 3),
        ("qiang_gang_hu", 3),
        ("qing_yi_se", 4),
        ("hun_peng", 4),
        ("qing_peng", 5),
        ("xiao_san_yuan", 5),
        ("xiao_si_xi", 5),
        ("da_san_yuan", 6),
        ("da_si_xi", 6),
        ("zi_yi_se", 6),
        ("jiu_lian_bao_deng", 6),
        ("shi_san_yao", 6),
    ] {
        let excludes = match id {
            "ping_hu" | "peng_peng_hu" | "hun_yi_se" => lower.clone(),
            _ if fan >= 4 => lower.clone(),
            _ => Vec::new(),
        };
        scoring.push(award_excluding(id, AwardValue::Fan(fan), excludes));
        lower.push(id.into());
    }
    push(&mut preset, "ji_ping_hu", scoring);
    preset
}

fn self_draw_table(
    id: &str,
    name: &str,
    inventory: TileInventorySpec,
    wall: WallProcedure,
    priority: ClaimPriorityConfig,
    description: &str,
) -> Ruleset {
    let mut preset = table(
        id,
        name,
        inventory,
        wall,
        false,
        priority,
        reference(description, 3),
    );
    shapes(&mut preset, [standard(), seven_pairs()]);
    setup(
        &mut preset,
        "robbery_liability",
        Effect::ConfigureSettlement(SettlementRule::RobbedAddedKong(
            RobbedKongPayment::PromoterAllShares,
        )),
    );
    preset
}

fn guangdong_tuidaohu() -> Ruleset {
    let mut preset = self_draw_table(
        "guangdong-tuidaohu",
        "广东推倒胡",
        TileInventorySpec::Standard136,
        WallProcedure::standard_136(),
        self_or_rob(),
        "小胡 self 3×1",
    );
    push(
        &mut preset,
        "thirteen_orphans",
        vec![accept(HandPattern::ThirteenOrphans)],
    );
    // Several simultaneous 大胡 still double the share only once.
    let mut lower = Vec::new();
    let mut awards = Vec::new();
    for id in [
        "tian_hu",
        "qing_yi_se",
        "zi_yi_se",
        "qi_dui",
        "si_an_ke",
        "si_gang",
        "da_san_yuan",
        "da_si_xi",
        "xiao_si_xi",
        "shi_san_yao",
    ] {
        awards.push(award_excluding(id, multiplier(2), lower.clone()));
        lower.push(id.into());
    }
    push(&mut preset, "da_hu", awards);
    setup(
        &mut preset,
        "direct_kong_win",
        Effect::ConfigureSettlement(SettlementRule::DirectKongWin(
            DirectKongLiability::SupplierAllShares,
        )),
    );
    setup(
        &mut preset,
        "kong_payment",
        Effect::AdjustKong(KongPaymentRule::PayImmediate),
    );
    setup(
        &mut preset,
        "kong_tariffs",
        Effect::ConfigureSettlement(SettlementRule::KongTariffs {
            open_supplier: NativeAmount(3),
            added_each: NativeAmount(1),
            concealed_each: NativeAmount(2),
        }),
    );
    preset
}

struct Horses {
    count: u8,
    from_tail: bool,
    multiply_kongs: bool,
}

fn horse_table(
    id: &str,
    name: &str,
    inventory: TileInventorySpec,
    mut wall: WallProcedure,
    horses: Horses,
    priority: ClaimPriorityConfig,
) -> Ruleset {
    let Horses {
        count,
        from_tail,
        multiply_kongs,
    } = horses;
    wall.post_win_flips.push(PostWinFlipSpec {
        label: "买马".into(),
        count,
        from_tail,
        rule: PostWinFlipRule::MaiMa,
    });
    let mut preset = self_draw_table(id, name, inventory, wall, priority, "鸡胡 self 3×1");
    setup(
        &mut preset,
        "mai_ma",
        Effect::ConfigureSettlement(SettlementRule::MaMultiplier {
            count,
            from_tail,
            multiply_kongs,
        }),
    );
    preset
}

fn guangdong_100() -> Ruleset {
    let mut preset = horse_table(
        "guangdong-100",
        "广东100张",
        TileInventorySpec::Guangdong100,
        WallProcedure {
            seat_stacks: vec![13, 12, 13, 12],
            ..WallProcedure::standard_136()
        },
        Horses {
            count: 4,
            from_tail: false,
            multiply_kongs: false,
        },
        self_or_rob(),
    );
    wildcard(&mut preset, Dragon::White, WildcardConstraint::AnyPlayable);
    push(
        &mut preset,
        "four_ghosts",
        vec![guarded_award(
            "si_gui",
            multiplier(2),
            Fact::WildcardCountEq(4),
        )],
    );
    preset
}

fn guangdong_huizhou() -> Ruleset {
    let mut preset = horse_table(
        "guangdong-huizhou",
        "广东惠州麻将",
        TileInventorySpec::Standard144,
        WallProcedure {
            seat_stacks: vec![18; 4],
            opening_flower_policy: OpeningFlowerPolicy::DealerAllThenNext,
            ..WallProcedure::standard_136()
        },
        Horses {
            count: 6,
            from_tail: true,
            multiply_kongs: true,
        },
        ClaimPriorityConfig {
            multi_win: MultiWinPolicy::SingleClosest,
            ..self_or_rob()
        },
    );
    setup(
        &mut preset,
        "flowers",
        Effect::ConfigureBonus(BonusConfig {
            bonus_tiles: Flower::STANDARD_EIGHT
                .into_iter()
                .map(TileKind::Flower)
                .collect(),
            role: BonusRole::Flower,
            auto_replace: true,
            allow_discard: false,
            flower_win_min: None,
            score_per_bonus: 1,
            counts_toward_minimum: false,
        }),
    );
    setup(
        &mut preset,
        "flower_bonus",
        Effect::ConfigureSettlement(SettlementRule::FlowerBonus {
            native_per_flower: NativeAmount(1),
            exclude_chicken_hand: false,
        }),
    );
    setup(
        &mut preset,
        "kong_payment",
        Effect::AdjustKong(KongPaymentRule::PayImmediate),
    );
    setup(
        &mut preset,
        "kong_tariffs",
        Effect::ConfigureSettlement(SettlementRule::KongTariffs {
            open_supplier: NativeAmount(3),
            added_each: NativeAmount(1),
            concealed_each: NativeAmount(2),
        }),
    );
    preset
}

fn guangdong_hongzhong_wang() -> Ruleset {
    let mut preset = self_draw_table(
        "guangdong-hongzhong-wang",
        "广东红中王",
        TileInventorySpec::Standard136,
        WallProcedure::standard_136(),
        self_or_rob(),
        "self 3×1",
    );
    wildcard(&mut preset, Dragon::Red, WildcardConstraint::AnyPlayable);
    push(
        &mut preset,
        "hongzhong_wang",
        (1..=4)
            .map(|n| {
                guarded_award(
                    &format!("hong_zhong_{n}"),
                    AwardValue::Fan(1),
                    Fact::WildcardCountGte(n),
                )
            })
            .collect(),
    );
    preset
}

/// Regional tables share the same 13-tile deal, claim priority and practice fines.
pub(crate) mod practice {
    use mahjong_types::{
        ActionKind, AmountFormula, AwardValue, BlockReason, ChangePolicy, ClaimPriorityConfig,
        Clause, ContinuationMode, Dragon, Effect, ExactRatio, Fact, FactVisibility, HandPattern,
        Hook, NativeAmount, PatternAwardSpec, PatternId, Payer, PaymentTiming, Penalty, Predicate,
        Recipients, Recovery, ReferenceWinSpec, Rule, Ruleset, SeatCount, SelfDrawPaymentRule,
        TileInventorySpec, TileKind, ViolationPlan, WallProcedure, WildcardConfig,
        WildcardConstraint,
    };
    #[cfg(test)]
    use mahjong_types::{ReplacementOrigin, ResolvedRuleset};
    use Predicate::{All, Any, Fact as Is};

    pub(crate) fn reference(description: &str, gain: i128) -> ReferenceWinSpec {
        ReferenceWinSpec::standard(description, NativeAmount(gain))
    }

    pub(crate) fn self_or_rob() -> ClaimPriorityConfig {
        ClaimPriorityConfig {
            forbid_ordinary_discard_win: true,
            allow_rob_added_kong: true,
            ..Default::default()
        }
    }

    pub(crate) fn table(
        id: &str,
        name: &str,
        inventory: TileInventorySpec,
        wall: WallProcedure,
        chi: bool,
        priority: ClaimPriorityConfig,
        reference: ReferenceWinSpec,
    ) -> Ruleset {
        let seats = match inventory {
            TileInventorySpec::Kaxing84 => SeatCount::Three,
            TileInventorySpec::Standard108
            | TileInventorySpec::Standard136
            | TileInventorySpec::Standard144
            | TileInventorySpec::SichuanHongzhong112
            | TileInventorySpec::Guangdong100
            | TileInventorySpec::RiichiRedFives136
            | TileInventorySpec::Sanma108
            | TileInventorySpec::Singapore148
            | TileInventorySpec::Malaysian3p84
            | TileInventorySpec::Vietnamese160
            | TileInventorySpec::Custom(_) => SeatCount::Four,
        };
        let mut preset = Ruleset {
            edition_status: mahjong_types::EditionStatus::Provisional,
            id: id.into(),
            version: "1.0.0".into(),
            name: name.into(),
            allowed_changes: ChangePolicy::Locked,
            rules: vec![],
        };
        let win_response = if priority.forbid_ordinary_discard_win {
            Is(Fact::RobKongResponse)
        } else {
            Any(vec![Is(Fact::DiscardResponse), Is(Fact::RobKongResponse)])
        };
        push(
            &mut preset,
            "table",
            [
                Effect::SetSeatCount(seats),
                Effect::SetStartingHandSize(13),
                Effect::SetTileInventory(inventory),
                Effect::SetWallProcedure(wall),
                Effect::ConfigurePriority(priority),
                Effect::ConfigureClaimTiming(Default::default()),
                Effect::ConfigureSelfDrawPayment(SelfDrawPaymentRule::AllActiveEqual),
                Effect::ConfigureReferenceWin(reference),
                Effect::ConfigureContinuation(ContinuationMode::EndOnFirstWin),
            ]
            .into_iter()
            .map(|effect| clause(Hook::Setup, Predicate::Always, effect))
            .collect(),
        );
        actions(&mut preset, seats, chi, win_response);
        preset
    }

    pub(crate) fn missed_win(preset: &mut Ruleset, restriction: Fact) {
        push(
            preset,
            "missed_win",
            vec![clause(
                Hook::Restrict(ActionKind::Win),
                All(vec![
                    Any(vec![Is(Fact::DiscardResponse), Is(Fact::RobKongResponse)]),
                    Is(restriction),
                ]),
                Effect::Impossible(BlockReason::RestrictedBy("missed_win".into())),
            )],
        );
    }

    pub(crate) fn push(preset: &mut Ruleset, id: &str, clauses: Vec<Clause>) {
        preset.rules.push(Rule {
            id: id.into(),
            clauses,
        });
    }

    pub(crate) fn clause(hook: Hook, when: Predicate, effect: Effect) -> Clause {
        Clause { hook, when, effect }
    }

    pub(crate) fn setup(preset: &mut Ruleset, id: &str, effect: Effect) {
        push(
            preset,
            id,
            vec![clause(Hook::Setup, Predicate::Always, effect)],
        );
    }

    pub(crate) fn standard() -> HandPattern {
        HandPattern::SetsAndPair {
            sets: 4,
            require_sequences: false,
            forbid_sequences: false,
            pair_ranks: None,
        }
    }

    pub(crate) fn seven_pairs() -> HandPattern {
        HandPattern::SevenPairs {
            allow_duplicates: true,
        }
    }

    pub(crate) fn accept(shape: HandPattern) -> Clause {
        let when = if matches!(shape, HandPattern::SevenPairs { .. }) {
            Is(Fact::ClosedHand)
        } else {
            Predicate::Always
        };
        clause(Hook::CheckShape, when, Effect::AcceptShape(shape))
    }

    pub(crate) fn shapes(preset: &mut Ruleset, shapes: impl IntoIterator<Item = HandPattern>) {
        push(preset, "shapes", shapes.into_iter().map(accept).collect());
    }

    pub(crate) fn wildcard(preset: &mut Ruleset, dragon: Dragon, constraint: WildcardConstraint) {
        setup(
            preset,
            "wildcard",
            Effect::ConfigureWildcard(WildcardConfig {
                wildcards: vec![TileKind::Dragon(dragon)],
                constraint,
                dynamic_indicator: None,
                max_per_hand: None,
                no_wildcard_bonus_fan: None,
            }),
        );
        // Fixed dragon wildcards are playable in the concealed hand only.
        let selected = match dragon {
            Dragon::White => "selected_wildcard",
            Dragon::Red => "selected_hong_zhong",
            Dragon::Green => "selected_fa_cai",
        };
        push(
            preset,
            "wildcard_calls",
            [ActionKind::Pong, ActionKind::Kong]
                .into_iter()
                .map(|action| {
                    clause(
                        Hook::Restrict(action),
                        Is(own(selected)),
                        Effect::Impossible(BlockReason::RestrictedBy("wildcard_calls".into())),
                    )
                })
                .collect(),
        );
    }

    pub(crate) fn multiplier(n: i128) -> AwardValue {
        AwardValue::Multiplier(ExactRatio::from_int(n))
    }

    pub(crate) fn award_excluding(id: &str, value: AwardValue, excludes: Vec<PatternId>) -> Clause {
        clause(
            Hook::ScoreWin,
            Predicate::Matches(HandPattern::Custom(id.into())),
            Effect::Award(PatternAwardSpec {
                pattern: id.into(),
                value,
                qualifying: true,
                excludes,
            }),
        )
    }

    pub(crate) fn award(id: &str, value: AwardValue) -> Clause {
        award_excluding(id, value, vec![])
    }

    pub(crate) fn guarded_award(id: &str, value: AwardValue, fact: Fact) -> Clause {
        Clause {
            when: Is(fact),
            ..award(id, value)
        }
    }

    pub(crate) fn own(name: &str) -> Fact {
        Fact::Custom {
            name: name.into(),
            visibility: FactVisibility::OwnSeat,
        }
    }

    pub(crate) fn negate(guard: Predicate) -> Predicate {
        Predicate::Not(Box::new(guard))
    }

    fn fine(seats: SeatCount, rule: &str, code: &str, response: bool) -> Effect {
        let each = match seats {
            SeatCount::Three => 300,
            SeatCount::Four => 200,
        };
        let (timing, recovery) = if response {
            (PaymentTiming::AtResolution, Recovery::ForfeitClaim)
        } else {
            (PaymentTiming::Now, Recovery::RetrySameObligation)
        };
        Effect::Punish(ViolationPlan {
            rule: rule.into(),
            code: code.into(),
            penalty: Penalty {
                payer: Payer::Actor,
                recipients: Recipients::OtherStartingSeats,
                amount: AmountFormula::EachBeans(ExactRatio::from_int(each)),
                timing,
            },
            recovery,
        })
    }

    #[cfg(test)]
    pub(crate) fn check_table(
        preset: &Ruleset,
        seats: SeatCount,
        stacks: &[u8],
        gain: i128,
    ) -> ResolvedRuleset {
        use mahjong_rules_core::{inventory::inventory_len, resolve::resolve_ruleset};
        let resolved = resolve_ruleset(preset, &[]).unwrap();
        let wall = &resolved.setup.wall_procedure;
        assert_eq!(resolved.seat_count(), seats);
        assert_eq!(resolved.setup.starting_hand_size, 13);
        assert_eq!(wall.seat_stacks, stacks);
        assert_eq!(
            stacks.iter().map(|&n| 2 * usize::from(n)).sum::<usize>(),
            inventory_len(&resolved.setup.tile_inventory)
        );
        assert_eq!(wall.dice, WallProcedure::standard_136().dice);
        assert_eq!(wall.replacement_origin, ReplacementOrigin::WallTail);
        assert_eq!(resolved.reference_rate, ExactRatio::new(100, gain).unwrap());
        assert_eq!(
            resolved.payments.reference_win.reference_native_gain,
            NativeAmount(gain)
        );
        let mut codes = std::collections::BTreeSet::new();
        let each = match seats {
            SeatCount::Three => 300,
            SeatCount::Four => 200,
        };
        for rule in &preset.rules {
            for clause in &rule.clauses {
                if let Effect::Punish(plan) = &clause.effect {
                    assert_eq!(plan.rule, rule.id);
                    assert_eq!(
                        plan.penalty.amount,
                        AmountFormula::EachBeans(ExactRatio::from_int(each))
                    );
                    assert_eq!(plan.penalty.recipients, Recipients::OtherStartingSeats);
                    codes.insert(plan.code.as_str());
                }
            }
        }
        for code in ["wrong_pong", "false_win", "missed_discard"] {
            assert!(codes.contains(code));
        }
        resolved
    }

    fn actions(preset: &mut Ruleset, seats: SeatCount, chi: bool, win_response: Predicate) {
        use ActionKind::{
            Arrange, Chi, ChooseKongReplacement, ChooseMissingSuit, Declare, Discard, Draw,
            EndTurn, Exchange, ExposeFlower, ExtractBonus, FlowerWin, Kong, OpeningWin, Pass, Pong,
            Riichi, SpecialKong, Win, WinKongCandidate,
        };
        use Fact::{
            CanSelfDrawWin, CanWinOnOffered, DiscardResponse, HasAddedKong, HasConcealedKong,
            HasPairForOffered, HasSequenceForOffered, HasTripletForOffered, MayClaim,
            OwnDiscardTurn, OwnDrawTurn, RobKongResponse,
        };
        use Hook::Attempt;

        push(
            preset,
            "turn",
            vec![
                clause(Attempt(Draw), Is(OwnDrawTurn), Effect::Legal),
                clause(Attempt(Discard), Is(OwnDiscardTurn), Effect::Legal),
                clause(
                    Attempt(Pass),
                    Any(vec![Is(DiscardResponse), Is(RobKongResponse)]),
                    Effect::Legal,
                ),
            ],
        );
        let missed = fine(seats, "discard_due", "missed_discard", false);
        push(
            preset,
            "discard_due",
            vec![
                clause(Attempt(EndTurn), Is(OwnDiscardTurn), missed.clone()),
                clause(Hook::ObligationExpired, Is(OwnDiscardTurn), missed),
            ],
        );

        for (action, id, code, requirement) in [
            (Pong, "pong", "wrong_pong", HasPairForOffered),
            (Chi, "chi", "wrong_chi", HasSequenceForOffered),
            (Kong, "kong", "wrong_kong", HasTripletForOffered),
            (Win, "win", "false_win", CanWinOnOffered),
        ] {
            if action == Chi && !chi {
                continue;
            }
            let response = match action {
                Win => win_response.clone(),
                Exchange
                | ChooseMissingSuit
                | Draw
                | ExposeFlower
                | ExtractBonus
                | Discard
                | Chi
                | Pong
                | Kong
                | SpecialKong
                | ChooseKongReplacement
                | WinKongCandidate
                | FlowerWin
                | OpeningWin
                | Pass
                | Riichi
                | Declare
                | Arrange
                | EndTurn => Is(DiscardResponse),
            };
            let eligible = All(vec![Is(requirement), Is(MayClaim)]);
            let mut clauses = vec![
                clause(
                    Attempt(action),
                    All(vec![response.clone(), eligible.clone()]),
                    Effect::Legal,
                ),
                clause(
                    Attempt(action),
                    All(vec![response, negate(eligible)]),
                    fine(seats, id, code, true),
                ),
            ];
            let own = match action {
                Kong => Some(Any(vec![Is(HasConcealedKong), Is(HasAddedKong)])),
                Win => Some(Is(CanSelfDrawWin)),
                Exchange
                | ChooseMissingSuit
                | Draw
                | ExposeFlower
                | ExtractBonus
                | Discard
                | Chi
                | Pong
                | SpecialKong
                | ChooseKongReplacement
                | WinKongCandidate
                | FlowerWin
                | OpeningWin
                | Pass
                | Riichi
                | Declare
                | Arrange
                | EndTurn => None,
            };
            let mut invalid = Is(OwnDiscardTurn);
            if let Some(condition) = own {
                clauses.push(clause(
                    Attempt(action),
                    All(vec![Is(OwnDiscardTurn), condition.clone()]),
                    Effect::Legal,
                ));
                invalid = All(vec![invalid, negate(condition)]);
            }
            clauses.push(clause(
                Attempt(action),
                invalid,
                fine(seats, id, code, false),
            ));
            push(preset, id, clauses);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guangdong_dazhong::practice::check_table;
    use mahjong_rules_core::resolve::{classify_attempt, RulesetExt};
    use mahjong_types::{ActionKind, ResolvedRuleset, Ruling, SeatCount};
    use std::collections::BTreeSet;

    #[test]
    fn guangdong_tables_resolve() {
        let presets = guangdong_presets();
        assert_eq!(presets.len(), 5);
        let mut ids = BTreeSet::new();
        for preset in &presets {
            assert!(ids.insert(&preset.id));
            let stacks = match preset.id.as_str() {
                "guangdong-100" => [13, 12, 13, 12],
                "guangdong-huizhou" => [18; 4],
                _ => [17; 4],
            };
            let ji = preset.id.as_str() == "guangdong-jipinghu";
            let resolved = check_table(preset, SeatCount::Four, &stacks, if ji { 1 } else { 3 });
            assert_eq!(resolved.features().allows_chi, ji);
            assert_eq!(resolved.actions.priority.forbid_ordinary_discard_win, !ji);
            assert_eq!(
                resolved
                    .actions
                    .priority
                    .missed_win_pass_blocks_until_next_turn,
                ji
            );
            assert!(resolved.actions.priority.allow_rob_added_kong);
            assert_eq!(
                resolved.winning.accepted_shapes.contains(&seven_pairs()),
                !ji
            );
        }
    }

    #[test]
    fn discard_robbery_and_pass_lock() {
        let ji = guangdong_jipinghu().resolve(&[]).unwrap();
        let tui = guangdong_tuidaohu().resolve(&[]).unwrap();
        let win = |table: &ResolvedRuleset, phase, passed| {
            classify_attempt(table, ActionKind::Win, |fact| {
                *fact == phase
                    || matches!(fact, Fact::CanWinOnOffered | Fact::MayClaim)
                    || *fact == Fact::InMissedWinPass
                    || (passed && *fact == own("passed_win_face"))
            })
        };
        for phase in [Fact::DiscardResponse, Fact::RobKongResponse] {
            assert_eq!(win(&ji, phase.clone(), false), Ruling::Legal);
            assert!(matches!(win(&ji, phase, true), Ruling::Impossible(_)));
        }
        assert_eq!(
            classify_attempt(&ji, ActionKind::Win, |f| {
                matches!(f, Fact::OwnDiscardTurn | Fact::CanSelfDrawWin)
                    || *f == own("passed_win_face")
            }),
            Ruling::Legal
        );
        assert!(matches!(
            win(&tui, Fact::DiscardResponse, false),
            Ruling::Impossible(_)
        ));
        assert_eq!(win(&tui, Fact::RobKongResponse, false), Ruling::Legal);
    }

    #[test]
    fn horse_flips_agree_with_settlement() {
        for (preset, count, from_tail) in
            [(guangdong_100(), 4, false), (guangdong_huizhou(), 6, true)]
        {
            let resolved = preset.resolve(&[]).unwrap();
            let flips = &resolved.setup.wall_procedure.post_win_flips;
            assert_eq!(flips.len(), 1);
            assert_eq!(
                (flips[0].count, flips[0].from_tail, flips[0].rule),
                (count, from_tail, PostWinFlipRule::MaiMa)
            );
            assert!(resolved
                .payments
                .settlement_rules
                .contains(&SettlementRule::MaMultiplier {
                    count,
                    from_tail,
                    multiply_kongs: preset.id.as_str() == "guangdong-huizhou"
                }));
        }
        let hz = guangdong_huizhou().resolve(&[]).unwrap();
        assert_eq!(
            hz.setup.wall_procedure.opening_flower_policy,
            OpeningFlowerPolicy::DealerAllThenNext
        );
        assert_eq!(hz.setup.bonuses[0].bonus_tiles.len(), 8);
        assert!(hz
            .payments
            .settlement_rules
            .contains(&SettlementRule::FlowerBonus {
                native_per_flower: NativeAmount(1),
                exclude_chicken_hand: false,
            }));
    }
}
