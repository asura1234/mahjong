//! Version 1 practice rules for MCR, Botzone, Hong Kong and Taiwan.
//! Edition details without an Effect live in the reference description so
//! they survive resolution. Ruleset itself has no edition_note field.

use mahjong_types::{
    ActionKind, AmountFormula, AwardValue, BonusConfig, BonusRole, ChangePolicy,
    ClaimPriorityConfig, Clause, ContinuationMode, DealOrder, Effect, ExactRatio, Fact,
    FactVisibility, Flower, HandPattern, Hook, MultiWinPolicy, NativeAmount, OpeningFlowerPolicy,
    PatternAwardSpec, PatternId, Payer, PaymentTiming, Penalty, Predicate, Recipients, Recovery,
    ReferenceWinSpec, ReplacementOrigin, RobbedKongPayment, Rule, Ruleset, SeatCount,
    SelfDrawPaymentRule, SettlementRule, TileInventorySpec, TileKind, ViolationPlan,
    WallBreakPolicy, WallProcedure,
};

pub fn presets() -> Vec<Ruleset> {
    vec![
        mcr_144(),
        mcr_botzone_136(),
        hong_kong_qingzhang(),
        taiwan_16(),
    ]
}

fn clause(hook: Hook, when: Predicate, effect: Effect) -> Clause {
    Clause { hook, when, effect }
}

fn rule(id: &str, clauses: Vec<Clause>) -> Rule {
    Rule {
        id: id.into(),
        clauses,
    }
}

fn sets_and_pair(sets: u8) -> HandPattern {
    HandPattern::SetsAndPair {
        sets,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: None,
    }
}

fn other_shape(id: &str) -> HandPattern {
    HandPattern::Custom(id.into())
}

fn setup(effect: Effect) -> Clause {
    clause(Hook::Setup, Predicate::Always, effect)
}

fn shape(pattern: HandPattern) -> Clause {
    clause(
        Hook::CheckShape,
        Predicate::Always,
        Effect::AcceptShape(pattern),
    )
}

fn not(when: Predicate) -> Predicate {
    Predicate::Not(Box::new(when))
}

fn fine(rule: &str, code: &str, response: bool) -> Effect {
    Effect::Punish(ViolationPlan {
        rule: rule.into(),
        code: code.into(),
        penalty: Penalty {
            payer: Payer::Actor,
            recipients: Recipients::OtherStartingSeats,
            amount: AmountFormula::EachBeans(ExactRatio::from_int(200)),
            timing: if response {
                PaymentTiming::AtResolution
            } else {
                PaymentTiming::Now
            },
        },
        recovery: if response {
            Recovery::ForfeitClaim
        } else {
            Recovery::RetrySameObligation
        },
    })
}

fn play_rules() -> Vec<Rule> {
    use ActionKind::{Arrange, Chi, Discard, Draw, EndTurn, Kong, Pass, Pong, Win};
    use Predicate::{All, Any, Fact as F};

    let response = Any(vec![F(Fact::DiscardResponse), F(Fact::RobKongResponse)]);
    let mut rules = vec![
        rule(
            "turn",
            vec![
                clause(Hook::Attempt(Draw), F(Fact::OwnDrawTurn), Effect::Legal),
                clause(
                    Hook::Attempt(Discard),
                    F(Fact::OwnDiscardTurn),
                    Effect::Legal,
                ),
                clause(Hook::Attempt(Pass), response.clone(), Effect::Legal),
                clause(Hook::Attempt(Arrange), Predicate::Always, Effect::Legal),
            ],
        ),
        rule(
            "missed_discard",
            vec![
                clause(
                    Hook::Attempt(EndTurn),
                    F(Fact::OwnDiscardTurn),
                    fine("missed_discard", "漏打", false),
                ),
                clause(
                    Hook::ObligationExpired,
                    F(Fact::OwnDiscardTurn),
                    fine("missed_discard", "漏打", false),
                ),
            ],
        ),
    ];

    for (action, id, code, offered, own) in [
        (Chi, "chi", "错吃", Fact::HasSequenceForOffered, None),
        (Pong, "pong", "错碰", Fact::HasPairForOffered, None),
        (
            Kong,
            "kong",
            "错杠",
            Fact::HasTripletForOffered,
            Some(Any(vec![F(Fact::HasConcealedKong), F(Fact::HasAddedKong)])),
        ),
        (
            Win,
            "win",
            "诈胡",
            Fact::CanWinOnOffered,
            Some(F(Fact::CanSelfDrawWin)),
        ),
    ] {
        let hook = Hook::Attempt(action);
        let window = if action == Win {
            response.clone()
        } else {
            F(Fact::DiscardResponse)
        };
        let eligible = All(vec![F(Fact::MayClaim), F(offered)]);
        let mut clauses = vec![
            clause(
                hook,
                All(vec![window.clone(), eligible.clone()]),
                Effect::Legal,
            ),
            clause(hook, All(vec![window, not(eligible)]), fine(id, code, true)),
        ];
        let mut invalid = F(Fact::OwnDiscardTurn);
        if let Some(own) = own {
            clauses.push(clause(
                hook,
                All(vec![F(Fact::OwnDiscardTurn), own.clone()]),
                Effect::Legal,
            ));
            invalid = All(vec![invalid, not(own)]);
        }
        clauses.push(clause(hook, invalid, fine(id, code, false)));
        rules.push(rule(id, clauses));
    }
    rules
}

fn flowers(allow_discard: bool, flower_win_min: Option<u8>) -> Rule {
    let mut clauses = vec![
        setup(Effect::ConfigureBonus(BonusConfig {
            bonus_tiles: Flower::STANDARD_EIGHT
                .into_iter()
                .map(TileKind::Flower)
                .collect(),
            role: BonusRole::Flower,
            auto_replace: true,
            allow_discard,
            flower_win_min,
            // HK/Taiwan award seat flowers and complete series separately.
            score_per_bonus: if allow_discard { 1 } else { 0 },
            counts_toward_minimum: flower_win_min.is_some(),
        })),
        clause(
            Hook::Attempt(ActionKind::ExposeFlower),
            Predicate::Fact(Fact::HasFlower),
            Effect::Legal,
        ),
    ];
    if let Some(min_flowers) = flower_win_min {
        clauses.push(shape(HandPattern::FlowerHand { min_flowers }));
        // Count the pending exposure before replacing it. Taking a replacement
        // closes this window. Only a dealt seven can be deferred to the first draw.
        let pending = Predicate::All(vec![
            Predicate::Fact(Fact::FlowerCountGte(min_flowers)),
            public_fact("flower_win_pending"),
        ]);
        let when = if min_flowers == 8 {
            Predicate::Any(vec![pending, seven_steals_one()])
        } else {
            Predicate::Any(vec![
                Predicate::All(vec![
                    pending,
                    Predicate::Any(vec![
                        not(public_fact("deferred_seven_flower_win")),
                        Predicate::Fact(Fact::IsDealer),
                        Predicate::Fact(Fact::FlowerCountGte(8)),
                    ]),
                ]),
                Predicate::All(vec![
                    Predicate::Fact(Fact::OwnDrawTurn),
                    not(Predicate::Fact(Fact::IsDealer)),
                    Predicate::Fact(Fact::FlowerCountGte(7)),
                    not(Predicate::Fact(Fact::FlowerCountGte(8))),
                    public_fact("deferred_seven_flower_win"),
                ]),
            ])
        };
        clauses.push(clause(
            Hook::Attempt(ActionKind::FlowerWin),
            when,
            Effect::Legal,
        ));
    }
    rule("flowers", clauses)
}

fn public_fact(name: &str) -> Predicate {
    Predicate::Fact(Fact::Custom {
        name: name.into(),
        visibility: FactVisibility::Public,
    })
}

fn seven_steals_one() -> Predicate {
    Predicate::All(vec![
        Predicate::Fact(Fact::FlowerCountGte(7)),
        public_fact("other_seat_exposes_eighth_flower"),
    ])
}

fn practice(id: &str, name: &str, mut rules: Vec<Rule>) -> Ruleset {
    rules.push(rule(
        "table",
        vec![
            setup(Effect::SetSeatCount(SeatCount::Four)),
            setup(Effect::ConfigureContinuation(
                ContinuationMode::EndOnFirstWin,
            )),
        ],
    ));
    rules.extend(play_rules());
    Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: id.into(),
        version: "1".into(),
        name: name.into(),
        rules,
        allowed_changes: ChangePolicy::Locked,
    }
}

fn priority(multi_win: MultiWinPolicy) -> Clause {
    setup(Effect::ConfigurePriority(ClaimPriorityConfig {
        multi_win,
        ..Default::default()
    }))
}

fn reference(description: &str, gain: i128) -> Clause {
    setup(Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
        description,
        NativeAmount(gain),
    )))
}

/// 国标 with two throws and chained opening replacements.
pub fn mcr_144() -> Ruleset {
    let mut wall = WallProcedure::standard_144();
    wall.dice.rolls_per_hand = 2;
    wall.opening_flower_policy = OpeningFlowerPolicy::DealerAllThenNext;
    practice(
        "mcr-144",
        "国标 MCR",
        vec![
            rule(
                "deal",
                vec![
                    setup(Effect::SetTileInventory(TileInventorySpec::Standard144)),
                    setup(Effect::SetWallProcedure(wall)),
                    reference("8pt ron 16+8+8, no flowers", 32),
                ],
            ),
            flowers(true, None),
            mcr_win(),
            mcr_patterns(true),
        ],
    )
}

/// Botzone uses a private descending cursor for both normal and kong draws.
pub fn mcr_botzone_136() -> Ruleset {
    let mut wall = WallProcedure::standard_136();
    wall.dice.num_dice = 0;
    wall.dice.rolls_per_hand = 0;
    wall.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    wall.deal_order = DealOrder::PrivateReverseSegments;
    wall.replacement_origin = ReplacementOrigin::SameEndAsHead;
    practice("mcr-botzone-136", "Botzone 国标", vec![
        rule("deal", vec![
            setup(Effect::SetTileInventory(TileInventorySpec::Standard136)),
            setup(Effect::SetWallProcedure(wall)),
            reference("8pt ron 16+8+8. Botzone uses 4 independent per-seat segment cursors. Each 34-tile segment runs backwards from offset 33 through 21 for the deal, then 20 down to 0 for draws and kong replacements.", 32),
        ]),
        mcr_win(),
        mcr_patterns(false),
    ])
}

fn mcr_win() -> Rule {
    rule(
        "mcr_win",
        vec![
            setup(Effect::SetStartingHandSize(13)),
            priority(MultiWinPolicy::SingleClosest),
            shape(sets_and_pair(4)),
            shape(HandPattern::SevenPairs {
                allow_duplicates: true,
            }),
            shape(HandPattern::ThirteenOrphans),
            shape(other_shape("qi_xing_bu_kao")),
            shape(other_shape("quan_bu_kao")),
            shape(other_shape("zu_he_long")),
            setup(Effect::SetMinScore {
                points: 8,
                excludes_bonus: true,
            }),
            setup(Effect::ConfigureSelfDrawPayment(
                SelfDrawPaymentRule::McrStandard {
                    base_per_seat: NativeAmount(8),
                },
            )),
        ],
    )
}

// 2021 MCR Appendix 1, in official order. The last column uses 1-based
// pattern numbers. Exclude implied lower awards even if an intermediate
// award is suppressed. Set-level reuse still depends on the decomposition.
const MCR: [(&str, i128, &[usize]); 81] = [
    ("da_si_xi", 88, &[38, 49, 60, 61, 73]), // 1 大四喜
    ("da_san_yuan", 88, &[54, 59]),
    ("lv_yi_se", 88, &[]),
    ("jiu_lian_bao_deng", 88, &[22, 62, 73, 76]),
    ("si_gang", 88, &[17, 49, 57, 74, 79]),
    ("lian_qi_dui", 88, &[19, 22, 62, 76, 79]),
    ("shi_san_yao", 88, &[52, 62, 79]),
    ("qing_yao_jiu", 64, &[49, 55, 73, 76]), // 8 清幺九
    ("xiao_si_xi", 64, &[38, 73]),
    ("xiao_san_yuan", 64, &[54, 59]),
    ("zi_yi_se", 64, &[49, 55, 73]),
    ("si_an_ke", 64, &[33, 49, 62, 66]),
    ("yi_se_shuang_long_hui", 64, &[19, 22, 63, 69, 72, 76]),
    ("yi_se_si_tong_shun", 48, &[23, 24, 64, 69]), // 14 一色四同顺
    ("yi_se_si_jie_gao", 48, &[23, 24, 49]),
    ("yi_se_si_bu_gao", 32, &[30, 71, 72]), // 16 一色四步高
    ("san_gang", 32, &[57, 74]),
    ("hun_yao_jiu", 32, &[49, 55, 73]),
    ("qi_dui", 24, &[62, 79]), // 19 七对
    ("qi_xing_bu_kao", 24, &[34, 52, 62]),
    ("quan_shuang_ke", 24, &[49, 68, 76]),
    ("qing_yi_se", 24, &[76]),
    ("yi_se_san_tong_shun", 24, &[24, 69]),
    ("yi_se_san_jie_gao", 24, &[23]),
    ("quan_da", 24, &[36, 76]),
    ("quan_zhong", 24, &[68, 76]),
    ("quan_xiao", 24, &[37, 76]),
    ("qing_long", 16, &[71, 72]), // 28 清龙
    ("san_se_shuang_long_hui", 16, &[63, 70, 72, 76]),
    ("yi_se_san_bu_gao", 16, &[]),
    ("quan_dai_wu", 16, &[68, 76]),
    ("san_tong_ke", 16, &[65]),
    ("san_an_ke", 16, &[66]),
    ("quan_bu_kao", 12, &[52, 62]), // 34 全不靠
    ("zu_he_long", 12, &[]),
    ("da_yu_wu", 12, &[76]),
    ("xiao_yu_wu", 12, &[76]),
    ("san_feng_ke", 12, &[]),
    ("hua_long", 8, &[]), // 39 花龙
    ("tui_bu_dao", 8, &[75]),
    ("san_se_san_tong_shun", 8, &[70]),
    ("san_se_san_jie_gao", 8, &[]),
    ("wu_fan_hu", 8, &[]),
    ("miao_shou_hui_chun", 8, &[80]),
    ("hai_di_lao_yue", 8, &[]),
    ("gang_shang_hua", 8, &[80]),
    ("qiang_gang_hu", 8, &[58]),
    ("shuang_an_gang", 8, &[66, 67]),
    ("peng_peng_hu", 6, &[]), // 49 碰碰和
    ("hun_yi_se", 6, &[]),
    ("san_se_san_bu_gao", 6, &[]),
    ("wu_men_qi", 6, &[]),
    ("quan_qiu_ren", 6, &[79]),
    ("shuang_jian_ke", 6, &[59]),
    ("quan_dai_yao", 4, &[]), // 55 全带幺
    ("bu_qiu_ren", 4, &[62, 80]),
    ("shuang_ming_gang", 4, &[74]),
    ("hu_jue_zhang", 4, &[]),
    ("jian_ke", 2, &[]), // 59 箭刻
    ("quan_feng_ke", 2, &[]),
    ("men_feng_ke", 2, &[]),
    ("men_qing", 2, &[]),
    ("ping_hu", 2, &[76]),
    ("si_gui_yi", 2, &[]),
    ("shuang_tong_ke", 2, &[]),
    ("shuang_an_ke", 2, &[]),
    ("an_gang", 2, &[]),
    ("duan_yao", 2, &[76]),
    ("yi_ban_gao", 1, &[]), // 69 一般高
    ("xi_xiang_feng", 1, &[]),
    ("lian_liu", 1, &[]),
    ("lao_shao_fu", 1, &[]),
    ("yao_jiu_ke", 1, &[]),
    ("ming_gang", 1, &[]),
    ("que_yi_men", 1, &[]),
    ("wu_zi", 1, &[]),
    ("bian_hu", 1, &[]),
    ("kan_zhang", 1, &[]),
    ("dan_diao_jiang", 1, &[]),
    ("zi_mo", 1, &[]),
    ("hua_pai", 1, &[]), // 81 花牌
];

fn award(
    id: &str,
    when: Predicate,
    value: AwardValue,
    qualifying: bool,
    excludes: Vec<PatternId>,
) -> Clause {
    clause(
        Hook::ScoreWin,
        when,
        Effect::Award(PatternAwardSpec {
            pattern: id.into(),
            value,
            qualifying,
            excludes,
        }),
    )
}

fn condition(id: &str) -> Predicate {
    use Predicate::{All, Fact as F, Matches};
    match id {
        "shi_san_yao" => Matches(HandPattern::ThirteenOrphans),
        "qi_dui" => Matches(HandPattern::SevenPairs {
            allow_duplicates: true,
        }),
        "zi_yi_se" => Matches(HandPattern::AllHonors),
        "zi_mo" => F(Fact::SelfDraw),
        "qiang_gang_hu" => F(Fact::RobAddedKongWin),
        "gang_shang_hua" => All(vec![F(Fact::SelfDraw), F(Fact::DrawCauseKongReplacement)]),
        "miao_shou_hui_chun" => All(vec![F(Fact::SelfDraw), F(Fact::LastWallTile)]),
        "hai_di_lao_yu" => All(vec![F(Fact::DiscardWin), F(Fact::LastDiscard)]),
        "men_qing" => F(Fact::ClosedHand),
        "bu_qiu_ren" | "men_qing_zi_mo" => All(vec![F(Fact::ClosedHand), F(Fact::SelfDraw)]),
        "wu_hua" => not(F(Fact::FlowerCountGte(1))),
        "hua_pai" => F(Fact::FlowerCountGte(1)),
        // Flower counts persist after replacement. Only a flower-hand
        // decomposition receives the fixed declaration price.
        "xiao_hua_hu" => All(vec![
            F(Fact::FlowerCountGte(7)),
            not(F(Fact::FlowerCountGte(8))),
            not(Matches(sets_and_pair(4))),
            not(Matches(HandPattern::ThirteenOrphans)),
        ]),
        "da_hua_hu" => All(vec![
            F(Fact::FlowerCountGte(8)),
            not(Matches(sets_and_pair(4))),
            not(Matches(HandPattern::ThirteenOrphans)),
        ]),
        "ba_xian_guo_hai" => All(vec![
            F(Fact::FlowerCountGte(8)),
            not(Matches(sets_and_pair(5))),
        ]),
        "qi_qiang_yi" => seven_steals_one(),
        _ => Matches(other_shape(id)),
    }
}

fn mcr_patterns(include_flowers: bool) -> Rule {
    let count = if include_flowers { 81 } else { 80 };
    let clauses = MCR[..count]
        .iter()
        .map(|&(id, points, excluded)| {
            let excludes = excluded
                .iter()
                .map(|&n| PatternId::from(MCR[n - 1].0))
                .collect();
            let when = match id {
                // MCR uses 海底捞月 for the last discard, HK and Taiwan for the last draw.
                "hai_di_lao_yue" => condition("hai_di_lao_yu"),
                _ => condition(id),
            };
            award(
                id,
                when,
                AwardValue::Points(points),
                id != "hua_pai",
                excludes,
            )
        })
        .collect();
    rule("mcr_patterns", clauses)
}

fn pass_wall(reserved_tiles: u16) -> WallProcedure {
    let mut wall = WallProcedure::standard_144();
    wall.dice.num_dice = 3;
    wall.allow_discard_unreplaced_flower = false;
    wall.dead_wall.reserved_tiles = reserved_tiles;
    wall
}

type RegionalPattern = (&'static str, u32, &'static [&'static str]);

// E/S/W/N correspond to 春夏秋冬 and 梅兰菊竹 respectively. Each
// completed series still earns the matching seat flower as well.
const COMMON: &[RegionalPattern] = &[
    ("zheng_hua", 1, &[]),
    ("four_seasons", 2, &[]),
    ("four_plants", 2, &[]),
    ("men_feng_ke", 1, &[]),
    ("quan_feng_ke", 1, &[]),
    ("jian_ke", 1, &[]),
    ("men_qing", 1, &[]),
    ("zi_mo", 1, &[]),
    ("qiang_gang_hu", 1, &[]),
    ("hai_di_lao_yue", 1, &[]),
];

fn regional_scores(
    sets: u8,
    table: &[RegionalPattern],
    flower_wins: &[(&str, u32)],
    value: impl Fn(u32) -> AwardValue,
) -> Vec<Clause> {
    let mut scores = Vec::new();
    let mut ordinary = Vec::new();
    for &(id, units, excludes) in COMMON.iter().chain(table) {
        ordinary.push(PatternId::from(id));
        let when = match id {
            "men_qing" | "si_an_ke" if sets == 4 => Predicate::All(vec![
                condition(id),
                not(Predicate::Fact(Fact::HasConcealedKong)),
            ]),
            "dui_dui_hu" | "peng_peng_hu" => Predicate::Matches(HandPattern::SetsAndPair {
                sets,
                require_sequences: false,
                forbid_sequences: true,
                pair_ranks: None,
            }),
            "ping_hu" if sets == 4 => Predicate::Matches(HandPattern::SetsAndPair {
                sets,
                require_sequences: true,
                forbid_sequences: false,
                pair_ranks: None,
            }),
            "ping_hu" => Predicate::All(vec![
                Predicate::Fact(Fact::DiscardWin),
                condition("wu_hua"),
                condition("wu_zi"),
                condition("ping_hu"),
                not(condition("du_ting")),
            ]),
            _ => condition(id),
        };
        scores.push(award(
            id,
            when,
            value(units),
            true,
            excludes.iter().copied().map(PatternId::from).collect(),
        ));
    }
    // A declared flower win has a fixed value, with no ordinary hand awards.
    for &(id, units) in flower_wins {
        scores.push(award(
            id,
            condition(id),
            value(units),
            true,
            ordinary.clone(),
        ));
    }
    scores
}

/// 香港清章 with the HKMA flower option and a ten-faan practice ceiling.
pub fn hong_kong_qingzhang() -> Ruleset {
    let scores = regional_scores(
        4,
        &[
            ("wu_hua", 1, &[]),
            ("ping_hu", 1, &[]),
            ("gang_shang_hua", 2, &[]),
            ("hun_yi_se", 3, &[]),
            ("dui_dui_hu", 3, &[]),
            ("xiao_san_yuan", 3, &[]),
            ("hun_yao_jiu", 3, &[]),
            ("da_san_yuan", 5, &[]),
            ("qing_yi_se", 7, &["hun_yi_se"]),
            ("si_an_ke", 8, &[]),
            ("zi_yi_se", 10, &[]),
            ("da_si_xi", 13, &[]),
            ("shi_ba_luo_han", 13, &[]),
            ("qing_yao_jiu", 13, &[]),
            ("tian_hu", 13, &[]),
            ("di_hu", 13, &[]),
            ("ren_hu", 13, &[]),
            ("shi_san_yao", 13, &[]),
            ("jiu_lian_bao_deng", 13, &[]),
        ],
        &[("xiao_hua_hu", 3), ("da_hua_hu", 10)],
        AwardValue::Fan,
    );

    practice("hong-kong-qingzhang", "香港清章", vec![
        rule("deal", vec![
            setup(Effect::SetStartingHandSize(13)),
            setup(Effect::SetTileInventory(TileInventorySpec::Standard144)),
            setup(Effect::SetWallProcedure(pass_wall(0))),
            priority(MultiWinPolicy::SingleClosest),
            shape(sets_and_pair(4)),
            shape(HandPattern::ThirteenOrphans),
            setup(Effect::SetMinScore { points: 3, excludes_bonus: false }),
            setup(Effect::SetCap { max_fan: Some(10), max_native: Some(128) }),
            setup(Effect::ConfigureSelfDrawPayment(SelfDrawPaymentRule::AllActiveEqual)),
            clause(Hook::Settlement, Predicate::Always, Effect::ConfigureSettlement(
                SettlementRule::RobbedAddedKong(RobbedKongPayment::PromoterAllShares),
            )),
            reference("3番 ron 2×8. Shares from 3 to 10番 are 8/16/24/32/48/64/96/128. Ron costs two shares, robbing an added kong costs three. Declare 花糊 before replacement.", 16),
        ]),
        flowers(false, Some(7)),
        rule("hk_patterns", scores),
    ])
}

const TAIWAN_BASE: i128 = 30;
const PER_TAI: i128 = 10;

/// 台湾十六张 with five sets, no 台 floor, and a sixteen-tile reserve.
pub fn taiwan_16() -> Ruleset {
    // The rule vocabulary has no SetBasePoints. Encode 底 as a guaranteed
    // award and 台 as additive native points, with zero minimum.
    let mut scores = regional_scores(
        5,
        &[
            ("men_qing_zi_mo", 3, &["men_qing", "zi_mo"]),
            ("du_ting", 1, &[]),
            ("hai_di_lao_yu", 1, &[]),
            ("gang_shang_hua", 1, &[]),
            ("ping_hu", 2, &[]),
            ("quan_qiu_ren", 2, &[]),
            ("san_an_ke", 2, &[]),
            ("si_an_ke", 5, &["san_an_ke"]),
            ("wu_an_ke", 8, &["san_an_ke", "si_an_ke"]),
            ("peng_peng_hu", 4, &[]),
            ("hun_yi_se", 4, &[]),
            ("qing_yi_se", 8, &["hun_yi_se"]),
            ("zi_yi_se", 16, &[]),
            ("xiao_san_yuan", 4, &["jian_ke"]),
            ("da_san_yuan", 8, &["jian_ke"]),
            ("xiao_si_xi", 8, &[]),
            ("da_si_xi", 16, &["men_feng_ke", "quan_feng_ke"]),
            ("tian_hu", 24, &[]),
            ("di_hu", 16, &[]),
        ],
        &[("ba_xian_guo_hai", 8), ("qi_qiang_yi", 8)],
        |tai| AwardValue::Points(i128::from(tai) * PER_TAI),
    );
    scores.push(award(
        "di",
        Predicate::Always,
        AwardValue::Points(TAIWAN_BASE),
        false,
        vec![],
    ));
    practice("taiwan-16", "台湾十六张", vec![
        rule("deal", vec![
            setup(Effect::SetStartingHandSize(16)),
            setup(Effect::SetTileInventory(TileInventorySpec::Standard144)),
            setup(Effect::SetWallProcedure(pass_wall(16))),
            priority(MultiWinPolicy::MultiRonAllowed),
            shape(sets_and_pair(5)),
            setup(Effect::SetMinScore { points: 0, excludes_bonus: false }),
            setup(Effect::ConfigureSelfDrawPayment(SelfDrawPaymentRule::AllActiveEqual)),
            reference("0台 ron between nondealers. 底30 + 10/台. Dealer transfers add 1台 plus 2台 per repeat. 八仙过海 pays as self-draw, 七搶一 as ron.", TAIWAN_BASE),
        ]),
        flowers(false, Some(8)),
        rule("taiwan_patterns", scores),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_rules_core::{classify_attempt, eval_predicate, inventory_len, RulesetExt};
    use mahjong_types::{DrawWalkDirection, Ruling, StackReadOrder, StackSkipRule};
    use std::collections::BTreeSet;

    #[test]
    fn four_valid_profiles_and_exact_reference_rates() {
        let profiles = presets();
        assert_eq!(profiles.len(), 4);
        for (preset, (id, stacks, gain, minimum, dice, rolls)) in profiles.iter().zip([
            ("mcr-144", 18, 32, 8, 2, 2),
            ("mcr-botzone-136", 17, 32, 8, 0, 0),
            ("hong-kong-qingzhang", 18, 16, 3, 3, 1),
            ("taiwan-16", 18, 30, 0, 3, 1),
        ]) {
            let r = preset.resolve(&[]).unwrap();
            assert_eq!(r.id.as_str(), id);
            assert_eq!(r.seat_count(), SeatCount::Four);
            let wall = &r.setup.wall_procedure;
            assert_eq!(wall.seat_stacks, vec![stacks; 4]);
            assert_eq!(
                wall.seat_stacks
                    .iter()
                    .copied()
                    .map(usize::from)
                    .sum::<usize>()
                    * 2,
                inventory_len(&r.setup.tile_inventory)
            );
            assert_eq!(
                (wall.dice.num_dice, wall.dice.rolls_per_hand),
                (dice, rolls)
            );
            if dice == 0 {
                assert_eq!(wall.dice.break_policy, WallBreakPolicy::SequentialFromIndex);
                assert!(r.setup.bonuses.is_empty());
            } else {
                assert!(matches!(
                    wall.dice.break_policy,
                    WallBreakPolicy::StandardDiceSum {
                        skip_rule: StackSkipRule::Sum,
                        ..
                    }
                ));
                assert_eq!(wall.draw_direction, DrawWalkDirection::Clockwise);
                assert_eq!(wall.stack_order, StackReadOrder::UpperThenLower);
                assert_eq!(wall.replacement_origin, ReplacementOrigin::WallTail);
                assert_eq!(r.setup.bonuses[0].bonus_tiles.len(), 8);
            }
            assert_eq!(r.winning.min_score_points, minimum);
            assert_eq!(r.reference_rate, ExactRatio::new(100, gain).unwrap());
            assert_eq!(
                r.native_to_beans(NativeAmount(gain)),
                ExactRatio::from_int(100)
            );
            assert_eq!(r.continuation.continuation, ContinuationMode::EndOnFirstWin);
            assert!(r.features().allows_chi);
            for (action, phase, recovery) in [
                (
                    ActionKind::Pong,
                    Fact::OwnDiscardTurn,
                    Recovery::RetrySameObligation,
                ),
                (
                    ActionKind::Win,
                    Fact::DiscardResponse,
                    Recovery::ForfeitClaim,
                ),
                (
                    ActionKind::EndTurn,
                    Fact::OwnDiscardTurn,
                    Recovery::RetrySameObligation,
                ),
            ] {
                let Ruling::Punishable(plan) = classify_attempt(&r, action, |f| *f == phase) else {
                    panic!("missing practice penalty for {action:?} in {id}");
                };
                assert_eq!(
                    plan.penalty.amount,
                    AmountFormula::EachBeans(ExactRatio::from_int(200))
                );
                assert_eq!(plan.penalty.recipients, Recipients::OtherStartingSeats);
                assert_eq!(plan.recovery, recovery);
            }
        }
    }

    #[test]
    fn mcr_catalog_and_flower_qualification() {
        let mcr = mcr_144().resolve(&[]).unwrap();
        let bot = mcr_botzone_136().resolve(&[]).unwrap();
        let patterns = &mcr.scoring.patterns;
        assert_eq!(patterns.len(), 81);
        assert_eq!(bot.scoring.patterns, patterns[..80]);
        let ids: BTreeSet<_> = patterns.iter().map(|p| &p.pattern).collect();
        assert_eq!(ids.len(), 81);
        for p in patterns {
            assert!(p
                .excludes
                .iter()
                .all(|e| ids.contains(e) && *e != p.pattern));
        }
        for (value, count) in [
            (88, 7),
            (64, 6),
            (48, 2),
            (32, 3),
            (24, 9),
            (16, 6),
            (12, 5),
            (8, 10),
            (6, 6),
            (4, 4),
            (2, 10),
            (1, 13),
        ] {
            assert_eq!(
                patterns
                    .iter()
                    .filter(|p| p.value == AwardValue::Points(value))
                    .count(),
                count
            );
        }
        assert!(patterns[..80].iter().all(|p| p.qualifying));
        assert!(!patterns[80].qualifying);
        assert!(mcr.winning.min_score_excludes_bonus && bot.winning.min_score_excludes_bonus);
        assert!(!mcr.setup.bonuses[0].counts_toward_minimum);
        assert_eq!(mcr.setup.bonuses[0].score_per_bonus, 1);
        assert_eq!(
            mcr.setup.wall_procedure.opening_flower_policy,
            OpeningFlowerPolicy::DealerAllThenNext
        );
        assert!(mcr.setup.wall_procedure.allow_discard_unreplaced_flower);
        assert_eq!(patterns[45].excludes, [patterns[79].pattern.clone()]);
        let direct = &mcr_patterns(true).clauses[45].when;
        assert!(eval_predicate(direct, &|f| matches!(
            f,
            Fact::SelfDraw | Fact::DrawCauseKongReplacement
        )));
        assert!(!eval_predicate(direct, &|f| matches!(
            f,
            Fact::SelfDraw | Fact::DrawCauseFlowerReplacement
        )));
    }

    #[test]
    fn taiwan_needs_a_fifth_set() {
        use mahjong_rules_core::find_decompositions;
        use mahjong_types::Suit;
        let tw = taiwan_16().resolve(&[]).unwrap();
        let hand = [1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3, 5, 6, 7, 8]
            .map(|n| TileKind::suited(Suit::Wan, n));
        let winning = TileKind::suited(Suit::Wan, 5);
        assert!(!find_decompositions(&tw, &hand, winning, &[], &[]).is_empty());
        assert!(find_decompositions(&tw, &hand[..13], winning, &[], &[]).is_empty());
    }

    #[test]
    fn pass_flowers_and_taiwan_five_sets() {
        let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
        let tw = taiwan_16().resolve(&[]).unwrap();
        for r in [&hk, &tw] {
            assert_eq!(
                r.setup.wall_procedure.opening_flower_policy,
                OpeningFlowerPolicy::RoundRobinFromDealer
            );
            assert!(!r.setup.wall_procedure.allow_discard_unreplaced_flower);
        }
        let seven = |f: &Fact| matches!(f, Fact::FlowerCountGte(7));
        assert!(matches!(
            classify_attempt(&hk, ActionKind::FlowerWin, seven),
            Ruling::Impossible(_)
        ));
        let pending =
            |f: &Fact| matches!(f, Fact::Custom { name, .. } if name == "flower_win_pending");
        assert_eq!(
            classify_attempt(&hk, ActionKind::FlowerWin, |f| seven(f) || pending(f)),
            Ruling::Legal
        );
        let opening_seven = |f: &Fact| seven(f) || pending(f) || matches!(f, Fact::OpeningPhase);
        assert_eq!(
            classify_attempt(&hk, ActionKind::FlowerWin, opening_seven),
            Ruling::Legal
        );
        let deferred_seven = |f: &Fact| matches!(f, Fact::Custom { name, .. } if name == "deferred_seven_flower_win");
        let dealt_seven = |f: &Fact| opening_seven(f) || deferred_seven(f);
        assert!(matches!(
            classify_attempt(&hk, ActionKind::FlowerWin, dealt_seven),
            Ruling::Impossible(_)
        ));
        for extra in [Fact::IsDealer, Fact::FlowerCountGte(8)] {
            assert_eq!(
                classify_attempt(&hk, ActionKind::FlowerWin, |f| dealt_seven(f)
                    || *f == extra),
                Ruling::Legal
            );
        }
        let deferred = |f: &Fact| seven(f) || matches!(f, Fact::OwnDrawTurn) || deferred_seven(f);
        assert_eq!(
            classify_attempt(&hk, ActionKind::FlowerWin, deferred),
            Ruling::Legal
        );
        assert!(matches!(
            classify_attempt(&hk, ActionKind::FlowerWin, |f| deferred(f)
                || matches!(f, Fact::IsDealer)),
            Ruling::Impossible(_)
        ));
        assert_eq!(
            classify_attempt(&tw, ActionKind::FlowerWin, |f| pending(f)
                || matches!(f, Fact::FlowerCountGte(8))),
            Ruling::Legal
        );
        assert!(matches!(
            classify_attempt(&tw, ActionKind::FlowerWin, seven),
            Ruling::Impossible(_)
        ));
        assert_eq!(
            classify_attempt(&tw, ActionKind::FlowerWin, |f| seven(f)
                || matches!(f, Fact::Custom { name, .. } if name == "other_seat_exposes_eighth_flower")),
            Ruling::Legal
        );
        assert_eq!(tw.setup.starting_hand_size, 16);
        assert_eq!(tw.setup.wall_procedure.dead_wall.reserved_tiles, 16);
        assert!(tw.winning.accepted_shapes.contains(&sets_and_pair(5)));
        assert!(!tw.winning.accepted_shapes.contains(&sets_and_pair(4)));
        assert!(tw
            .scoring
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "di" && p.value == AwardValue::Points(30)));
    }
}
