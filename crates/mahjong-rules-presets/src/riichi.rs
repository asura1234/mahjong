//! Japanese Riichi & Sanma ruleset presets (WRC 2025, Red-Five, Sanma Nuki, Sanma Kita).

use mahjong_types::{
    ActionKind, AmountFormula, AwardValue, BonusConfig, BonusRole, ChangePolicy,
    ClaimPriorityConfig, ClaimTimingConfig, Clause, ContinuationMode, DeadWallSpec,
    DeclarationConfig, DeclarationKind, DiceSpec, DrawWalkDirection, Effect, ExactRatio, Fact,
    HandPattern, Hook, IndicatorSpec, LastTileFlowerPolicy, MultiWinPolicy, NativeAmount,
    OpeningFlowerPolicy, PatternAwardSpec, PatternId, Payer, PaymentTiming, Predicate, Recipients,
    Recovery, ReferenceWinSpec, ReplacementOrigin, Rule, RuleId, Ruleset, RulesetId,
    RulesetVersion, SeatCount, SeatCountRule, SelfDrawPaymentRule, StackReadOrder, StackSkipRule,
    TileInventorySpec, TileKind, ViolationCode, ViolationPlan, WallBreakPolicy, WallProcedure,
    Wind,
};

/// Return all four Japanese Riichi & Sanma practice presets.
pub fn presets() -> Vec<Ruleset> {
    vec![
        riichi_wrc_2025(),
        riichi_red_five(),
        sanma_nuki(),
        sanma_kita(),
    ]
}

/// 日本四人立直 WRC 2025 (`riichi-wrc-2025`): 136 tiles without red fives.
pub fn riichi_wrc_2025() -> Ruleset {
    build_riichi_4p(
        "riichi-wrc-2025",
        "日本四人立直 WRC 2025",
        TileInventorySpec::Standard136,
        false,
    )
}

/// 日本四人立直 Red-Five (`riichi-red-five`): 136 tiles with red 5m/5p/5s (+1 non-qualifying han each).
pub fn riichi_red_five() -> Ruleset {
    build_riichi_4p(
        "riichi-red-five",
        "日本四人立直 Red-Five",
        TileInventorySpec::RiichiRedFives136,
        true,
    )
}

/// 日本三人麻雀 抜きドラ (`sanma-nuki`): 108 tiles, 3 seats, 18/18/18 stacks, no chi, extractable 北.
pub fn sanma_nuki() -> Ruleset {
    build_sanma_3p("sanma-nuki", "日本三人麻雀 抜きドラ", true)
}

/// 日本三人麻雀 在手北 (`sanma-kita`): 108 tiles, 3 seats, 18/18/18 stacks, no chi, held 北 bonus.
pub fn sanma_kita() -> Ruleset {
    build_sanma_3p("sanma-kita", "日本三人麻雀 在手北", false)
}

fn build_riichi_4p(
    id: &str,
    name: &str,
    inventory: TileInventorySpec,
    with_red_fives: bool,
) -> Ruleset {
    let mut rules = vec![
        Rule {
            id: RuleId::from("setup.table"),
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
                    effect: Effect::SetWallProcedure(WallProcedure::riichi_wrc_136()),
                },
            ],
        },
        core_actions_rule(true, 200),
        riichi_declaration_rule(),
        riichi_priority_and_timing_rule(),
        riichi_shapes_and_floor_rule(),
        riichi_yaku_rule(with_red_fives, false),
        Rule {
            id: RuleId::from("payment.riichi_4p"),
            clauses: vec![
                Clause {
                    hook: Hook::Settlement,
                    when: Predicate::Always,
                    effect: Effect::ConfigureSelfDrawPayment(
                        SelfDrawPaymentRule::AllActiveDealerDouble,
                    ),
                },
                Clause {
                    hook: Hook::Settlement,
                    when: Predicate::Always,
                    effect: Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
                        "nondealer ron 1 han 30 fu",
                        NativeAmount(1000),
                    )),
                },
                Clause {
                    hook: Hook::WinsResolved,
                    when: Predicate::Always,
                    effect: Effect::ConfigureContinuation(ContinuationMode::EndOnFirstWin),
                },
            ],
        },
    ];

    // Ensure missed-discard violation plan is registered for 4-seat tables (200 beans each).
    rules.push(missed_discard_rule(200));

    Ruleset {
        id: RulesetId::from(id),
        version: RulesetVersion::from("1.0.0"),
        name: name.to_owned(),
        rules,
        allowed_changes: ChangePolicy::AllowAny,
    }
}

fn build_sanma_3p(id: &str, name: &str, extract_north: bool) -> Ruleset {
    let mut rules = vec![
        Rule {
            id: RuleId::from("setup.table"),
            clauses: vec![
                Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::SetSeatCount(SeatCount::Three),
                },
                Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::SetStartingHandSize(13),
                },
                Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::SetTileInventory(TileInventorySpec::Sanma108),
                },
                Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::SetWallProcedure(sanma_108_wall_procedure()),
                },
            ],
        },
        core_actions_rule(false, 300),
        riichi_declaration_rule(),
        riichi_priority_and_timing_rule(),
        riichi_shapes_and_floor_rule(),
        riichi_yaku_rule(false, !extract_north),
        Rule {
            id: RuleId::from("payment.sanma_3p"),
            clauses: vec![
                Clause {
                    hook: Hook::Settlement,
                    when: Predicate::Always,
                    effect: Effect::ConfigureSelfDrawPayment(
                        SelfDrawPaymentRule::AllActiveDealerDouble,
                    ),
                },
                Clause {
                    hook: Hook::Settlement,
                    when: Predicate::Always,
                    effect: Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
                        "nondealer tsumo 300+500",
                        NativeAmount(800),
                    )),
                },
                Clause {
                    hook: Hook::WinsResolved,
                    when: Predicate::Always,
                    effect: Effect::ConfigureContinuation(ContinuationMode::EndOnFirstWin),
                },
            ],
        },
        missed_discard_rule(300),
    ];

    if extract_north {
        rules.push(Rule {
            id: RuleId::from("bonus.sanma_nuki"),
            clauses: vec![
                Clause {
                    hook: Hook::Setup,
                    when: Predicate::Always,
                    effect: Effect::ConfigureBonus(BonusConfig {
                        bonus_tiles: vec![TileKind::Wind(Wind::North)],
                        role: BonusRole::NukiDora,
                        auto_replace: false,
                        allow_discard: true,
                        flower_win_min: None,
                        score_per_bonus: 1,
                        counts_toward_minimum: false,
                    }),
                },
                Clause {
                    hook: Hook::Attempt(ActionKind::ExtractBonus),
                    when: Predicate::Fact(Fact::OwnDiscardTurn),
                    effect: Effect::Legal,
                },
            ],
        });
    }

    Ruleset {
        id: RulesetId::from(id),
        version: RulesetVersion::from("1.0.0"),
        name: name.to_owned(),
        rules,
        allowed_changes: ChangePolicy::AllowAny,
    }
}

fn sanma_108_wall_procedure() -> WallProcedure {
    WallProcedure {
        seat_stacks: vec![18, 18, 18],
        dice: DiceSpec {
            num_dice: 2,
            sides: 6,
            rolls_per_hand: 1,
            break_policy: WallBreakPolicy::StandardDiceSum {
                seat_count_rule: SeatCountRule::FromDealerCounterClockwise,
                skip_rule: StackSkipRule::Sum,
            },
        },
        draw_direction: DrawWalkDirection::Clockwise,
        stack_order: StackReadOrder::UpperThenLower,
        replacement_origin: ReplacementOrigin::DeadWallTail,
        dead_wall: DeadWallSpec {
            reserved_tiles: 14,
            dora_indicators: 1,
            ura_dora_indicators: 1,
            kan_dora_indicators: 4,
            shift_live_boundary_on_kan: true,
            reveal_first_indicator: true,
        },
        indicators: vec![IndicatorSpec::Dora],
        post_win_flips: Vec::new(),
        opening_flower_policy: OpeningFlowerPolicy::None,
        allow_discard_unreplaced_flower: false,
        last_tile_flower_policy: LastTileFlowerPolicy::ExhaustImmediately,
        reveal_wall_break_seed_in_full_record: true,
    }
}

fn core_actions_rule(allow_chi: bool, penalty_each_beans: i128) -> Rule {
    let mut clauses = vec![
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
        Clause {
            hook: Hook::Attempt(ActionKind::Pass),
            when: Predicate::Any(vec![
                Predicate::Fact(Fact::DiscardResponse),
                Predicate::Fact(Fact::RobKongResponse),
            ]),
            effect: Effect::Legal,
        },
        Clause {
            hook: Hook::Attempt(ActionKind::Pong),
            when: Predicate::All(vec![
                Predicate::Fact(Fact::DiscardResponse),
                Predicate::Fact(Fact::HasPairForOffered),
                Predicate::Fact(Fact::MayClaim),
            ]),
            effect: Effect::Legal,
        },
        Clause {
            hook: Hook::Attempt(ActionKind::Pong),
            when: Predicate::Otherwise,
            effect: Effect::Punish(practice_violation(
                "actions.core",
                "WRONG_PONG",
                penalty_each_beans,
                Recovery::ForfeitClaim,
            )),
        },
        Clause {
            hook: Hook::Attempt(ActionKind::Kong),
            when: Predicate::Any(vec![
                Predicate::All(vec![
                    Predicate::Fact(Fact::OwnDiscardTurn),
                    Predicate::Any(vec![
                        Predicate::Fact(Fact::HasConcealedKong),
                        Predicate::Fact(Fact::HasAddedKong),
                    ]),
                ]),
                Predicate::All(vec![
                    Predicate::Fact(Fact::DiscardResponse),
                    Predicate::Fact(Fact::HasTripletForOffered),
                    Predicate::Fact(Fact::MayClaim),
                ]),
            ]),
            effect: Effect::Legal,
        },
        Clause {
            hook: Hook::Attempt(ActionKind::Win),
            when: Predicate::Any(vec![
                Predicate::All(vec![
                    Predicate::Fact(Fact::OwnDiscardTurn),
                    Predicate::Fact(Fact::CanSelfDrawWin),
                ]),
                Predicate::All(vec![
                    Predicate::Any(vec![
                        Predicate::Fact(Fact::DiscardResponse),
                        Predicate::Fact(Fact::RobKongResponse),
                    ]),
                    Predicate::Fact(Fact::CanWinOnOffered),
                    Predicate::Not(Box::new(Predicate::Fact(Fact::InFuriten))),
                ]),
            ]),
            effect: Effect::Legal,
        },
        Clause {
            hook: Hook::Attempt(ActionKind::Win),
            when: Predicate::Otherwise,
            effect: Effect::Punish(practice_violation(
                "actions.core",
                "FALSE_WIN",
                penalty_each_beans,
                Recovery::RetrySameObligation,
            )),
        },
    ];

    if allow_chi {
        clauses.push(Clause {
            hook: Hook::Attempt(ActionKind::Chi),
            when: Predicate::All(vec![
                Predicate::Fact(Fact::DiscardResponse),
                Predicate::Fact(Fact::HasSequenceForOffered),
                Predicate::Fact(Fact::MayClaim),
            ]),
            effect: Effect::Legal,
        });
    }

    Rule {
        id: RuleId::from("actions.core"),
        clauses,
    }
}

fn riichi_declaration_rule() -> Rule {
    Rule {
        id: RuleId::from("declaration.riichi"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigureDeclaration(DeclarationConfig {
                    kind: DeclarationKind::Riichi,
                    deposit_native: NativeAmount(1000),
                    requires_closed: true,
                    requires_ready: true,
                    exposes_hand: false,
                    locks_hand: true,
                    refund_deposit_on_ron: true,
                }),
            },
            Clause {
                hook: Hook::Attempt(ActionKind::Riichi),
                when: Predicate::All(vec![
                    Predicate::Fact(Fact::OwnDiscardTurn),
                    Predicate::Fact(Fact::ClosedHand),
                    Predicate::Fact(Fact::IsReady),
                    Predicate::Fact(Fact::NotDeclared(DeclarationKind::Riichi)),
                ]),
                effect: Effect::Legal,
            },
        ],
    }
}

fn riichi_priority_and_timing_rule() -> Rule {
    Rule {
        id: RuleId::from("actions.priority_timing"),
        clauses: vec![
            Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect: Effect::ConfigurePriority(ClaimPriorityConfig {
                    win_over_kong_pong: true,
                    kong_pong_over_chi: true,
                    multi_win: MultiWinPolicy::MultiRonAllowed,
                    forbid_ordinary_discard_win: false,
                    allow_rob_added_kong: true,
                    allow_rob_concealed_kong: false,
                    allow_rob_second_kong: false,
                    chained_kong_counts_as_gang_shang_pao: false,
                    post_chi_same_tile_forbidden: false,
                    missed_win_pass_blocks_until_next_turn: true,
                    furiten_blocks_discard_win: true,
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

fn riichi_shapes_and_floor_rule() -> Rule {
    Rule {
        id: RuleId::from("win.shapes_and_floor"),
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
                    allow_duplicates: false,
                }),
            },
            Clause {
                hook: Hook::CheckShape,
                when: Predicate::Always,
                effect: Effect::AcceptShape(HandPattern::ThirteenOrphans),
            },
            Clause {
                hook: Hook::CheckWin,
                when: Predicate::Always,
                effect: Effect::SetMinScore {
                    points: 1,
                    excludes_bonus: true,
                },
            },
        ],
    }
}

fn riichi_yaku_rule(with_aka_dora: bool, with_held_north_bonus: bool) -> Rule {
    let mut clauses = vec![
        yaku_clause("riichi", 1, true),
        yaku_clause("ippatsu", 1, true),
        yaku_clause("menzen_tsumo", 1, true),
        yaku_clause("tanyao", 1, true),
        yaku_clause("pinfu", 1, true),
        yaku_clause("iipeikou", 1, true),
        yaku_clause("yakuhai_east", 1, true),
        yaku_clause("yakuhai_south", 1, true),
        yaku_clause("yakuhai_west", 1, true),
        yaku_clause("yakuhai_north", 1, true),
        yaku_clause("yakuhai_white", 1, true),
        yaku_clause("yakuhai_green", 1, true),
        yaku_clause("yakuhai_red", 1, true),
        yaku_clause("rinshan", 1, true),
        yaku_clause("chankan", 1, true),
        yaku_clause("haitei", 1, true),
        yaku_clause("houtei", 1, true),
        yaku_clause("chiitoitsu", 2, true),
        yaku_clause("toitoi", 2, true),
        yaku_clause("sanankou", 2, true),
        yaku_clause("sanshoku_doujun", 2, true),
        yaku_clause("ittsu", 2, true),
        yaku_clause("chanta", 2, true),
        yaku_clause("shousangen", 2, true),
        yaku_clause("honitsu", 3, true),
        yaku_clause("junchan", 3, true),
        yaku_clause("chinitsu", 6, true),
        yaku_clause("daisangen", 13, true),
        yaku_clause("suuankou", 13, true),
        yaku_clause("kokushi", 13, true),
        yaku_clause("churen", 13, true),
        // Non-qualifying bonus han
        yaku_clause("dora", 1, false),
        yaku_clause("ura_dora", 1, false),
    ];

    if with_aka_dora {
        clauses.push(yaku_clause("aka_dora", 1, false));
    }

    if with_held_north_bonus {
        clauses.push(yaku_clause("held_north_bonus", 1, false));
    }

    Rule {
        id: RuleId::from("scoring.riichi_yaku"),
        clauses,
    }
}

fn yaku_clause(pattern: &str, han: u32, qualifying: bool) -> Clause {
    Clause {
        hook: Hook::ScoreWin,
        when: Predicate::Always,
        effect: Effect::Award(PatternAwardSpec {
            pattern: PatternId::from(pattern),
            value: AwardValue::Fan(han),
            qualifying,
            excludes: Vec::new(),
        }),
    }
}

fn missed_discard_rule(penalty_each_beans: i128) -> Rule {
    Rule {
        id: RuleId::from("penalty.missed_discard"),
        clauses: vec![Clause {
            hook: Hook::ObligationExpired,
            when: Predicate::Always,
            effect: Effect::Punish(practice_violation(
                "penalty.missed_discard",
                "MISSED_DISCARD",
                penalty_each_beans,
                Recovery::RetrySameObligation,
            )),
        }],
    }
}

fn practice_violation(
    rule: &str,
    code: &str,
    each_beans: i128,
    recovery: Recovery,
) -> ViolationPlan {
    ViolationPlan {
        rule: RuleId::from(rule),
        code: ViolationCode::from(code),
        penalty: mahjong_types::Penalty {
            payer: Payer::Actor,
            recipients: Recipients::OtherStartingSeats,
            amount: AmountFormula::EachBeans(ExactRatio::from_int(each_beans)),
            timing: PaymentTiming::Now,
        },
        recovery,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_rules_core::resolve::RulesetExt;

    #[test]
    fn presets_count_and_ids() {
        let all = presets();
        assert_eq!(all.len(), 4);
        let ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "riichi-wrc-2025",
                "riichi-red-five",
                "sanma-nuki",
                "sanma-kita",
            ]
        );
    }

    #[test]
    fn all_presets_resolve_and_validate() {
        for preset in presets() {
            let resolved = preset
                .resolve(&[])
                .unwrap_or_else(|err| panic!("preset {} failed validation: {err}", preset.id));
            assert!(resolved.winning.require_qualifying_pattern);
            assert_eq!(resolved.winning.min_score_points, 1);
            assert!(resolved.winning.min_score_excludes_bonus);
            assert!(resolved.actions.priority.furiten_blocks_discard_win);
            assert!(resolved
                .actions
                .supported_actions
                .contains(&ActionKind::Riichi));
            assert_eq!(
                resolved.continuation.continuation,
                ContinuationMode::EndOnFirstWin
            );
        }
    }

    #[test]
    fn wrc_vs_red_five_distinction() {
        let wrc = riichi_wrc_2025().resolve(&[]).unwrap();
        let red = riichi_red_five().resolve(&[]).unwrap();

        assert_eq!(wrc.setup.seat_count, SeatCount::Four);
        assert_eq!(red.setup.seat_count, SeatCount::Four);
        assert_eq!(wrc.setup.tile_inventory, TileInventorySpec::Standard136);
        assert_eq!(
            red.setup.tile_inventory,
            TileInventorySpec::RiichiRedFives136
        );

        let wrc_stacks_sum: usize = wrc
            .setup
            .wall_procedure
            .seat_stacks
            .iter()
            .map(|&s| (s as usize) * 2)
            .sum();
        assert_eq!(wrc_stacks_sum, 136);
        assert_eq!(wrc.setup.wall_procedure.seat_stacks, vec![17, 17, 17, 17]);
        assert_eq!(wrc.setup.wall_procedure.dead_wall.reserved_tiles, 14);

        assert!(wrc.actions.supported_actions.contains(&ActionKind::Chi));
        assert!(red.actions.supported_actions.contains(&ActionKind::Chi));

        assert!(!wrc
            .scoring
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "aka_dora"));
        let aka = red
            .scoring
            .patterns
            .iter()
            .find(|p| p.pattern.as_str() == "aka_dora")
            .expect("riichi-red-five must include aka_dora");
        assert!(!aka.qualifying);
        assert_eq!(aka.value, AwardValue::Fan(1));

        let expected_rate = ExactRatio::new(1, 10).unwrap();
        assert_eq!(wrc.reference_rate, expected_rate);
        assert_eq!(red.reference_rate, expected_rate);
    }

    #[test]
    fn sanma_nuki_vs_kita_distinction() {
        let nuki = sanma_nuki().resolve(&[]).unwrap();
        let kita = sanma_kita().resolve(&[]).unwrap();

        for r in [&nuki, &kita] {
            assert_eq!(r.setup.seat_count, SeatCount::Three);
            assert_eq!(r.setup.tile_inventory, TileInventorySpec::Sanma108);
            assert_eq!(r.setup.wall_procedure.seat_stacks, vec![18, 18, 18]);
            let stack_tiles: usize = r
                .setup
                .wall_procedure
                .seat_stacks
                .iter()
                .map(|&s| (s as usize) * 2)
                .sum();
            assert_eq!(stack_tiles, 108);
            assert_eq!(r.setup.wall_procedure.dead_wall.reserved_tiles, 14);
            assert!(!r.actions.supported_actions.contains(&ActionKind::Chi));
            assert_eq!(
                r.payments.self_draw,
                SelfDrawPaymentRule::AllActiveDealerDouble
            );
            assert_eq!(r.reference_rate, ExactRatio::new(1, 8).unwrap());
        }

        // sanma-nuki enables ExtractBonus + BonusConfig for North
        assert!(nuki
            .actions
            .supported_actions
            .contains(&ActionKind::ExtractBonus));
        assert_eq!(nuki.setup.bonuses.len(), 1);
        assert_eq!(nuki.setup.bonuses[0].role, BonusRole::NukiDora);
        assert_eq!(
            nuki.setup.bonuses[0].bonus_tiles,
            vec![TileKind::Wind(Wind::North)]
        );
        assert!(!nuki.setup.bonuses[0].auto_replace);
        assert!(nuki.setup.bonuses[0].allow_discard);
        assert!(!nuki.setup.bonuses[0].counts_toward_minimum);

        // sanma-kita excludes ExtractBonus and scores held North as non-qualifying bonus
        assert!(!kita
            .actions
            .supported_actions
            .contains(&ActionKind::ExtractBonus));
        assert!(kita.setup.bonuses.is_empty());
        let held_north = kita
            .scoring
            .patterns
            .iter()
            .find(|p| p.pattern.as_str() == "held_north_bonus")
            .expect("sanma-kita must include held_north_bonus");
        assert!(!held_north.qualifying);
        assert_eq!(held_north.value, AwardValue::Fan(1));
    }
}
