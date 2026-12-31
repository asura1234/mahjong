//! Sichuan Mahjong presets: 四川血战到底, 四川血流成河, 四川红中麻将,
//! plus the SBR-style `sichuan_with_cancel_gang` variant helper.

use mahjong_types::{
    ActionKind, AmountFormula, AwardValue, BlockReason, ChangePolicy, ClaimPriorityConfig,
    ClaimTimingConfig, Clause, ContinuationMode, Dragon, Effect, ExactRatio, ExchangeDirection,
    Fact, HandPattern, Hook, KongPaymentRule, MultiWinPolicy, NativeAmount, PatternAwardSpec,
    PatternId, Payer, PaymentTiming, Penalty, Predicate, Recipients, Recovery, ReferenceWinSpec,
    Rule, RuleChange, RuleId, Ruleset, RulesetId, RulesetVersion, SeatCount, SelfDrawPaymentRule,
    SettlementRule, TileInventorySpec, TileKind, ViolationPlan, WallProcedure, WildcardConfig,
    WildcardConstraint,
};

pub(crate) fn practice_violation(
    rule: &str,
    code: &str,
    amount: AmountFormula,
    recovery: Recovery,
) -> ViolationPlan {
    ViolationPlan {
        rule: rule.into(),
        code: code.into(),
        penalty: Penalty {
            payer: Payer::Actor,
            recipients: Recipients::OtherStartingSeats,
            amount,
            timing: if recovery == Recovery::ForfeitClaim {
                PaymentTiming::AtResolution
            } else {
                PaymentTiming::Now
            },
        },
        recovery,
    }
}

/// A valid declaration and its two disjoint failure cases. Only a win can
/// answer a robbery offer, and only a pending discard can be retried.
pub(crate) fn practice_declaration(
    action: ActionKind,
    own: Option<Predicate>,
    offered: Predicate,
    fine: impl Fn(Recovery) -> ViolationPlan,
) -> [Clause; 3] {
    use Predicate::{All, Any, Fact as F, Not};
    let hook = Hook::Attempt(action);
    let response = if action == ActionKind::Win {
        Any(vec![F(Fact::DiscardResponse), F(Fact::RobKongResponse)])
    } else {
        F(Fact::DiscardResponse)
    };
    let mut legal = vec![All(vec![response.clone(), offered.clone()])];
    let mut false_on_turn = F(Fact::OwnDiscardTurn);
    if let Some(own) = own {
        legal.push(All(vec![F(Fact::OwnDiscardTurn), own.clone()]));
        false_on_turn = All(vec![false_on_turn, Not(Box::new(own))]);
    }
    [
        Clause {
            hook,
            when: Any(legal),
            effect: Effect::Legal,
        },
        Clause {
            hook,
            when: false_on_turn,
            effect: Effect::Punish(fine(Recovery::RetrySameObligation)),
        },
        Clause {
            hook,
            when: All(vec![response, Not(Box::new(offered))]),
            effect: Effect::Punish(fine(Recovery::ForfeitClaim)),
        },
    ]
}

/// Return all built-in Sichuan Mahjong practice presets.
pub fn presets() -> Vec<Ruleset> {
    vec![sichuan_xuezhan(), sichuan_xueliu(), sichuan_hongzhong()]
}

/// 四川血战到底 (`sichuan-xuezhan`): 108 suited tiles, 4 seats, 换三张 + 定缺, no 吃,
/// retire winners until 3 have won or wall exhaustion, 查花猪/查叫/退杠/呼叫转移.
pub fn sichuan_xuezhan() -> Ruleset {
    let mut rules = base_sichuan_rules(
        TileInventorySpec::Standard108,
        WallProcedure::sichuan_practice(),
        ReferenceWinSpec::standard("平胡 ron", NativeAmount(1)),
    );
    rules.push(rule_xue_zhan_dao_di());
    rules.push(rule_cha_hua_zhu(true));
    rules.push(rule_cha_jiao());
    rules.push(rule_tui_gang());
    rules.push(rule_hu_jiao_zhuan_yi());

    Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: RulesetId::new("sichuan-xuezhan"),
        version: RulesetVersion::new("1.0.0"),
        name: "四川血战到底".into(),
        rules,
        allowed_changes: sichuan_change_policy(),
    }
}

/// 四川血流成河 (`sichuan-xueliu`): same as `sichuan-xuezhan`, swapping 血战到底 for
/// 血流成河 (winners stay active with a win area until wall exhaustion) while keeping 定缺 intact.
pub fn sichuan_xueliu() -> Ruleset {
    let mut rules = base_sichuan_rules(
        TileInventorySpec::Standard108,
        WallProcedure::sichuan_practice(),
        ReferenceWinSpec::standard("平胡 ron", NativeAmount(1)),
    );
    rules.push(rule_xue_liu_cheng_he());
    rules.push(rule_cha_hua_zhu(false));
    rules.push(rule_cha_jiao());
    rules.push(rule_tui_gang());
    rules.push(rule_hu_jiao_zhuan_yi());

    Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: RulesetId::new("sichuan-xueliu"),
        version: RulesetVersion::new("1.0.0"),
        name: "四川血流成河".into(),
        rules,
        allowed_changes: sichuan_change_policy(),
    }
}

/// 四川红中麻将 (`sichuan-hongzhong`): 112 tiles (108 suited + 4 红中 wildcards), 4 seats,
/// 14/14/14/14 stacks, 换三张 (红中 non-exchangeable) + 定缺, 杀鬼 ×2 (+1 fan), 血战到底.
pub fn sichuan_hongzhong() -> Ruleset {
    let mut wall = WallProcedure::sichuan_practice();
    wall.seat_stacks = vec![14, 14, 14, 14];

    let mut rules = base_sichuan_rules(
        TileInventorySpec::SichuanHongzhong112,
        wall,
        ReferenceWinSpec::standard("soft 平胡 ron", NativeAmount(1)),
    );
    rules.push(rule_hongzhong_wildcard());
    rules.push(rule_xue_zhan_dao_di());
    rules.push(rule_cha_hua_zhu(true));
    rules.push(rule_cha_jiao());
    rules.push(rule_tui_gang());
    rules.push(rule_hu_jiao_zhuan_yi());

    Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: RulesetId::new("sichuan-hongzhong"),
        version: RulesetVersion::new("1.0.0"),
        name: "四川红中麻将".into(),
        rules,
        allowed_changes: sichuan_change_policy(),
    }
}

/// Convenience variant of `sichuan_xuezhan` replacing 呼叫转移 (`TransferToWinners`)
/// with SBR-style gang cancellation (`CancelOnGangShangPao`) for transfer-vs-cancel tests.
pub fn sichuan_with_cancel_gang() -> Ruleset {
    let mut ruleset = sichuan_xuezhan();
    ruleset.id = RulesetId::new("sichuan-xuezhan-cancel-gang");
    ruleset.name = "四川血战到底（杠上炮取消杠钱）".into();
    ruleset.rules.retain(|r| {
        !matches!(
            r.id.as_str(),
            "hu_jiao_zhuan_yi" | "sichuan_priority_timing"
        )
    });
    ruleset
        .rules
        .extend([rule_cancel_gang(), rule_priority_and_timing(true)]);
    ruleset
}

/// Reusable `RuleChange` set that swaps `hu_jiao_zhuan_yi` for `cancel_gang` on `sichuan_xuezhan`.
pub fn cancel_gang_changes() -> Vec<RuleChange> {
    vec![
        RuleChange::Remove(RuleId::new("hu_jiao_zhuan_yi")),
        RuleChange::Set(rule_cancel_gang()),
        RuleChange::Set(rule_priority_and_timing(true)),
    ]
}

/// Reusable `RuleChange` set that swaps `xue_zhan_dao_di` for `xue_liu_cheng_he`.
pub fn xueliu_continuation_changes() -> Vec<RuleChange> {
    vec![
        RuleChange::Remove(RuleId::new("xue_zhan_dao_di")),
        RuleChange::Set(rule_xue_liu_cheng_he()),
        RuleChange::Set(rule_cha_hua_zhu(false)),
    ]
}

/// Standalone 血战到底 continuation rule.
pub fn rule_xue_zhan_dao_di() -> Rule {
    Rule {
        id: RuleId::new("xue_zhan_dao_di"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureContinuation(ContinuationMode::XueZhanDaoDi {
                    stop_at_winners: 3,
                }),
            },
            Clause {
                hook: Hook::WinsResolved,
                when: Predicate::Always,
                effect: Effect::RetireWinners,
            },
        ],
    }
}

/// Standalone 血流成河 continuation rule.
pub fn rule_xue_liu_cheng_he() -> Rule {
    Rule {
        id: RuleId::new("xue_liu_cheng_he"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureContinuation(ContinuationMode::XueLiuChengHe {
                    keep_win_area: true,
                }),
            },
            Clause {
                hook: Hook::WinsResolved,
                when: Predicate::Always,
                effect: Effect::KeepWinnersActive,
            },
        ],
    }
}

/// Standalone 呼叫转移 rule (transfer kong proceeds to 杠上炮 winner(s)).
pub fn rule_hu_jiao_zhuan_yi() -> Rule {
    Rule {
        id: RuleId::new("hu_jiao_zhuan_yi"),
        clauses: vec![Clause {
            hook: Hook::WinsResolved,
            when: Predicate::All(vec![
                Predicate::Fact(Fact::DiscardWin),
                Predicate::Fact(Fact::FirstDiscardAfterKong),
            ]),
            effect: Effect::AdjustKong(KongPaymentRule::TransferToWinners),
        }],
    }
}

/// Standalone SBR-style kong cancellation rule on 杠上炮 (mutually exclusive with 呼叫转移).
pub fn rule_cancel_gang() -> Rule {
    Rule {
        id: RuleId::new("cancel_gang"),
        clauses: vec![Clause {
            hook: Hook::WinsResolved,
            when: Predicate::All(vec![
                Predicate::Fact(Fact::DiscardWin),
                Predicate::Fact(Fact::FirstDiscardAfterKong),
            ]),
            effect: Effect::AdjustKong(KongPaymentRule::CancelOnGangShangPao),
        }],
    }
}

fn sichuan_change_policy() -> ChangePolicy {
    ChangePolicy::AllowRules(vec![
        RuleId::new("xue_zhan_dao_di"),
        RuleId::new("xue_liu_cheng_he"),
        RuleId::new("hu_jiao_zhuan_yi"),
        RuleId::new("cancel_gang"),
        RuleId::new("sichuan_priority_timing"),
        RuleId::new("huan_san_zhang"),
        RuleId::new("cha_hua_zhu"),
    ])
}

fn base_sichuan_rules(
    inventory: TileInventorySpec,
    wall: WallProcedure,
    reference_win: ReferenceWinSpec,
) -> Vec<Rule> {
    vec![
        rule_table_setup(inventory, wall),
        rule_huan_san_zhang(),
        rule_ding_que(),
        rule_core_actions(),
        rule_practice_penalties(),
        rule_priority_and_timing(false),
        rule_shapes_and_floor(),
        rule_sichuan_patterns(),
        rule_payments(reference_win),
    ]
}

fn rule_table_setup(inventory: TileInventorySpec, wall: WallProcedure) -> Rule {
    Rule {
        id: RuleId::new("sichuan_table_setup"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::SetSeatCount(SeatCount::Four),
            },
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::SetStartingHandSize(13),
            },
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::SetTileInventory(inventory),
            },
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::SetWallProcedure(wall),
            },
        ],
    }
}

fn rule_huan_san_zhang() -> Rule {
    Rule {
        id: RuleId::new("huan_san_zhang"),
        clauses: vec![
            Clause {
                hook: Hook::Opening,
                when: Predicate::Always,
                effect: Effect::RequireExchange {
                    count: 3,
                    same_suit: true,
                    direction_rule: ExchangeDirection::CounterClockwise,
                },
            },
            Clause {
                hook: Hook::Attempt(ActionKind::Exchange),
                when: Predicate::Fact(Fact::OpeningPhase),
                effect: Effect::Legal,
            },
        ],
    }
}

fn rule_ding_que() -> Rule {
    Rule {
        id: RuleId::new("ding_que"),
        clauses: vec![
            Clause {
                hook: Hook::Opening,
                when: Predicate::Always,
                effect: Effect::RequireMissingSuit,
            },
            Clause {
                hook: Hook::Attempt(ActionKind::ChooseMissingSuit),
                when: Predicate::Fact(Fact::OpeningPhase),
                effect: Effect::Legal,
            },
            Clause {
                hook: Hook::Restrict(ActionKind::Discard),
                when: Predicate::All(vec![
                    Predicate::Fact(Fact::HoldsMissingSuit),
                    Predicate::Not(Box::new(Predicate::Fact(Fact::TileIsMissingSuit))),
                ]),
                effect: Effect::Impossible(BlockReason::RestrictedBy(RuleId::new("ding_que"))),
            },
            Clause {
                hook: Hook::Restrict(ActionKind::Pong),
                when: Predicate::Fact(Fact::TileIsMissingSuit),
                effect: Effect::Impossible(BlockReason::RestrictedBy(RuleId::new("ding_que"))),
            },
            Clause {
                hook: Hook::Restrict(ActionKind::Kong),
                when: Predicate::Fact(Fact::TileIsMissingSuit),
                effect: Effect::Impossible(BlockReason::RestrictedBy(RuleId::new("ding_que"))),
            },
            Clause {
                hook: Hook::CheckWin,
                when: Predicate::Fact(Fact::WinningHandHasMissingSuit),
                effect: Effect::DenyWin(PatternId::new("missing_suit_uncleared")),
            },
        ],
    }
}

fn rule_core_actions() -> Rule {
    Rule {
        id: RuleId::new("sichuan_actions"),
        clauses: vec![
            Clause {
                hook: Hook::Attempt(ActionKind::Draw),
                when: Predicate::Fact(Fact::OwnDrawTurn),
                effect: Effect::Legal,
            },
            Clause {
                hook: Hook::Attempt(ActionKind::Discard),
                when: Predicate::Fact(Fact::OwnDiscardTurn),
                effect: Effect::Legal,
            },
            // Sichuan forbids 吃 (Chi).
            Clause {
                hook: Hook::Attempt(ActionKind::Chi),
                when: Predicate::Always,
                effect: Effect::Impossible(BlockReason::UnsupportedAction),
            },
            Clause {
                hook: Hook::Attempt(ActionKind::Pass),
                when: Predicate::Any(vec![
                    Predicate::Fact(Fact::DiscardResponse),
                    Predicate::Fact(Fact::RobKongResponse),
                ]),
                effect: Effect::Legal,
            },
        ],
    }
}

fn rule_practice_penalties() -> Rule {
    use Predicate::{All, Any, Fact as F};
    let id = "sichuan_practice_penalties";
    let fine = |code: &str, recovery| {
        practice_violation(
            id,
            code,
            AmountFormula::TotalBeans(ExactRatio::from_int(600)),
            recovery,
        )
    };
    let mut clauses = Vec::new();
    for (action, code, own, offered) in [
        (
            ActionKind::Pong,
            "wrong_pong",
            None,
            All(vec![F(Fact::HasPairForOffered), F(Fact::MayClaim)]),
        ),
        (
            ActionKind::Kong,
            "wrong_kong",
            Some(Any(vec![F(Fact::HasConcealedKong), F(Fact::HasAddedKong)])),
            All(vec![F(Fact::HasTripletForOffered), F(Fact::MayClaim)]),
        ),
        (
            ActionKind::Win,
            "false_win",
            Some(F(Fact::CanSelfDrawWin)),
            F(Fact::CanWinOnOffered),
        ),
    ] {
        clauses.extend(practice_declaration(action, own, offered, |recovery| {
            fine(code, recovery)
        }));
    }
    for hook in [Hook::Attempt(ActionKind::EndTurn), Hook::ObligationExpired] {
        clauses.push(Clause {
            hook,
            when: F(Fact::OwnDiscardTurn),
            effect: Effect::Punish(fine("missed_discard", Recovery::RetrySameObligation)),
        });
    }
    Rule {
        id: RuleId::new(id),
        clauses,
    }
}

fn rule_priority_and_timing(sbr_cancellation: bool) -> Rule {
    Rule {
        id: RuleId::new("sichuan_priority_timing"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigurePriority(ClaimPriorityConfig {
                    concealed_kong_visible: false,
                    allow_two_tile_kong_replacement: false,
                    win_over_kong_pong: true,
                    kong_pong_over_chi: true,
                    multi_win: MultiWinPolicy::MultiRonAllowed,
                    forbid_ordinary_discard_win: false,
                    allow_rob_added_kong: true,
                    allow_rob_concealed_kong: false,
                    allow_rob_second_kong: false,
                    chained_kong_counts_as_gang_shang_pao: sbr_cancellation,
                    post_chi_same_tile_forbidden: false,
                    missed_win_pass_blocks_until_next_turn: true,
                    furiten_blocks_discard_win: false,
                }),
            },
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureClaimTiming(ClaimTimingConfig::default()),
            },
        ],
    }
}

fn rule_shapes_and_floor() -> Rule {
    Rule {
        id: RuleId::new("sichuan_shapes"),
        clauses: vec![
            Clause {
                hook: Hook::CheckShape,
                when: Predicate::Always,
                effect: Effect::AcceptShape(HandPattern::SetsAndPair {
                    sets: 4,
                    require_sequences: false,
                    forbid_sequences: false,
                    pair_ranks: None,
                }),
            },
            Clause {
                hook: Hook::CheckShape,
                when: Predicate::Always,
                effect: Effect::AcceptShape(HandPattern::SevenPairs {
                    allow_duplicates: true,
                }),
            },
            Clause {
                hook: Hook::CheckWin,
                when: Predicate::Always,
                effect: Effect::SetMinScore {
                    points: 0,
                    excludes_bonus: false,
                },
            },
        ],
    }
}

fn fan_award(pattern: &str, fan: u32, qualifying: bool, excludes: &[&str]) -> Effect {
    Effect::Award(PatternAwardSpec {
        pattern: PatternId::new(pattern),
        value: AwardValue::Fan(fan),
        qualifying,
        excludes: excludes.iter().map(|s| PatternId::new(*s)).collect(),
    })
}

fn rule_sichuan_patterns() -> Rule {
    Rule {
        id: RuleId::new("sichuan_patterns"),
        clauses: vec![
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::SetsAndPair {
                    sets: 4,
                    require_sequences: false,
                    forbid_sequences: false,
                    pair_ranks: None,
                }),
                effect: fan_award("ping_hu", 0, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::SetsAndPair {
                    sets: 4,
                    require_sequences: false,
                    forbid_sequences: true,
                    pair_ranks: None,
                }),
                effect: fan_award("dui_dui_hu", 1, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("qing_yi_se"))),
                effect: fan_award("qing_yi_se", 2, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::SevenPairs {
                    allow_duplicates: true,
                }),
                effect: fan_award("qi_dui", 2, true, &[]),
            },
            // Quads are doubled separately by gen, including in seven pairs.
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("long_qi_dui"))),
                effect: fan_award("long_qi_dui", 2, true, &["qi_dui"]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("jin_gou_diao"))),
                effect: fan_award("jin_gou_diao", 2, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("qing_dui"))),
                effect: fan_award("qing_dui", 3, true, &["qing_yi_se", "dui_dui_hu"]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("qing_qi_dui"))),
                effect: fan_award("qing_qi_dui", 3, true, &["qing_yi_se", "qi_dui"]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("qing_long_qi_dui"))),
                effect: fan_award(
                    "qing_long_qi_dui",
                    3,
                    true,
                    &["qing_yi_se", "long_qi_dui", "qi_dui"],
                ),
            },
            // These are complete ordinary hands after exchange and missing-suit
            // selection. A special OpeningWin would run before those obligations.
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Fact(Fact::SelfDraw),
                effect: fan_award("tian_hu", 3, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Fact(Fact::SelfDraw),
                effect: fan_award("di_hu", 3, true, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Matches(HandPattern::Custom(PatternId::new("gen"))),
                effect: fan_award("gen", 1, false, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::All(vec![
                    Predicate::Fact(Fact::SelfDraw),
                    Predicate::Fact(Fact::DrawCauseKongReplacement),
                ]),
                effect: fan_award("gang_shang_hua", 2, false, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::All(vec![
                    Predicate::Fact(Fact::DiscardWin),
                    Predicate::Fact(Fact::FirstDiscardAfterKong),
                ]),
                effect: fan_award("gang_shang_pao", 1, false, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Fact(Fact::RobAddedKongWin),
                effect: fan_award("qiang_gang_hu", 1, false, &[]),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Any(vec![
                    Predicate::Fact(Fact::LastWallTile),
                    Predicate::Fact(Fact::LastDiscard),
                ]),
                effect: fan_award("hai_di", 1, false, &[]),
            },
        ],
    }
}

fn rule_payments(reference_win: ReferenceWinSpec) -> Rule {
    Rule {
        id: RuleId::new("sichuan_payments"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureSelfDrawPayment(SelfDrawPaymentRule::AllActiveAddBase(
                    NativeAmount(1),
                )),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Always,
                effect: Effect::SetCap {
                    max_fan: Some(3),
                    max_native: None,
                },
            },
            Clause {
                hook: Hook::Settlement,
                when: Predicate::Always,
                effect: Effect::ConfigureSettlement(SettlementRule::DirectKongWin(
                    mahjong_types::DirectKongLiability::SupplierOneShare,
                )),
            },
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureReferenceWin(reference_win),
            },
            Clause {
                hook: Hook::Settlement,
                when: Predicate::Always,
                effect: Effect::AdjustKong(KongPaymentRule::PayImmediate),
            },
        ],
    }
}

fn rule_cha_hua_zhu(trigger_on_third_winner: bool) -> Rule {
    Rule {
        id: RuleId::new("cha_hua_zhu"),
        clauses: vec![Clause {
            hook: Hook::Settlement,
            when: Predicate::Always,
            effect: Effect::ConfigureSettlement(SettlementRule::ChaHuaZhu {
                trigger_on_third_winner,
                trigger_on_wall_exhausted: true,
                penalty_native: NativeAmount(8),
                pay_to_non_huazhu_only: true,
            }),
        }],
    }
}

fn rule_cha_jiao() -> Rule {
    Rule {
        id: RuleId::new("cha_jiao"),
        clauses: vec![Clause {
            hook: Hook::Settlement,
            when: Predicate::Always,
            effect: Effect::ConfigureSettlement(SettlementRule::ChaJiao {
                use_max_eligible_hand: true,
                exclude_circumstance_bonuses: true,
                pay_retired_winners: false,
            }),
        }],
    }
}

fn rule_tui_gang() -> Rule {
    Rule {
        id: RuleId::new("tui_gang"),
        clauses: vec![Clause {
            hook: Hook::Settlement,
            when: Predicate::Always,
            effect: Effect::AdjustKong(KongPaymentRule::RefundIfUnready),
        }],
    }
}

fn rule_hongzhong_wildcard() -> Rule {
    Rule {
        id: RuleId::new("hongzhong_wildcard"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureWildcard(WildcardConfig {
                    wildcards: vec![TileKind::Dragon(Dragon::Red)],
                    constraint: WildcardConstraint::SuitedOnly,
                    dynamic_indicator: None,
                    max_per_hand: None,
                    no_wildcard_bonus_fan: Some(1),
                }),
            },
            Clause {
                hook: Hook::ScoreWin,
                when: Predicate::Fact(Fact::WildcardCountEq(0)),
                effect: fan_award("sha_gui", 1, false, &[]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_rules_core::resolve::resolve_ruleset;

    #[test]
    fn presets_count_and_ids() {
        let all = presets();
        assert_eq!(all.len(), 3);
        let ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["sichuan-xuezhan", "sichuan-xueliu", "sichuan-hongzhong"]
        );
    }

    #[test]
    fn all_sichuan_presets_resolve_and_match_invariants() {
        for preset in presets() {
            let resolved = resolve_ruleset(&preset, &[])
                .unwrap_or_else(|e| panic!("preset {} failed to resolve: {e}", preset.id));
            assert_eq!(resolved.setup.seat_count, SeatCount::Four);
            assert_eq!(resolved.setup.starting_hand_size, 13);
            assert!(resolved.setup.require_missing_suit);
            assert!(resolved.setup.exchange.is_some());
            assert!(!resolved
                .actions
                .supported_actions
                .contains(&ActionKind::Chi));
            assert_eq!(resolved.reference_rate, ExactRatio::from_int(100));

            let stack_tiles: usize = resolved
                .setup
                .wall_procedure
                .seat_stacks
                .iter()
                .map(|&s| (s as usize) * 2)
                .sum();
            let expected_tiles = match preset.id.as_str() {
                "sichuan-hongzhong" => 112,
                _ => 108,
            };
            assert_eq!(stack_tiles, expected_tiles);
        }
    }

    #[test]
    fn xuezhan_allows_swapping_to_xueliu_and_cancel_gang() {
        let base = sichuan_xuezhan();

        let as_xueliu = resolve_ruleset(&base, &xueliu_continuation_changes())
            .expect("swapping xue_zhan_dao_di -> xue_liu_cheng_he should resolve");
        assert_eq!(
            as_xueliu.continuation.continuation,
            ContinuationMode::XueLiuChengHe {
                keep_win_area: true
            }
        );
        assert!(as_xueliu.setup.require_missing_suit);

        let as_cancel = resolve_ruleset(&base, &cancel_gang_changes())
            .expect("swapping hu_jiao_zhuan_yi -> cancel_gang should resolve");
        assert!(as_cancel
            .payments
            .kong_rules
            .contains(&KongPaymentRule::CancelOnGangShangPao));
        assert!(!as_cancel
            .payments
            .kong_rules
            .contains(&KongPaymentRule::TransferToWinners));

        let direct_cancel = resolve_ruleset(&sichuan_with_cancel_gang(), &[])
            .expect("sichuan_with_cancel_gang should resolve");
        assert!(
            !as_xueliu
                .actions
                .priority
                .chained_kong_counts_as_gang_shang_pao
        );
        assert!(
            direct_cancel
                .actions
                .priority
                .chained_kong_counts_as_gang_shang_pao
        );
        assert_eq!(as_cancel.features(), direct_cancel.features());
        assert!(direct_cancel
            .payments
            .kong_rules
            .contains(&KongPaymentRule::CancelOnGangShangPao));
    }
}
