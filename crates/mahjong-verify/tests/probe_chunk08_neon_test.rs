use mahjong_core::Game;
use mahjong_rules_core::{
    classify_attempt, eval_predicate, resolve_ruleset, score_win, validate_rules,
    validate_wall_geometry,
};
use mahjong_types::*;

fn setup_clause(effect: Effect) -> Clause {
    Clause {
        hook: Hook::Setup,
        when: Predicate::Always,
        effect,
    }
}

fn base_ruleset(rules: Vec<Rule>) -> Ruleset {
    Ruleset {
        edition_status: Default::default(),
        id: RulesetId::new("probe_ruleset"),
        version: RulesetVersion::new("1"),
        name: "Probe Ruleset".into(),
        rules,
        allowed_changes: ChangePolicy::AllowAny,
    }
}

fn game_config(ruleset: ResolvedRuleset) -> GameConfig {
    let seats = ruleset
        .seat_count()
        .seats()
        .map(|seat| StartingSeat {
            seat,
            id: format!("seat-{}", seat.0),
            starting_score: NativeScore(1000),
            is_bot_placeholder: true,
        })
        .collect();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("probe-game"),
        ruleset,
        seats,
        sorting: SeatMap::new(),
        dealer: SeatId(0),
        seed: ShuffleSeed(42),
    }
}

#[test]
fn resolved_default_wall_procedure_for_non_standard_inventory_must_start_game() {
    let ruleset = base_ruleset(vec![Rule {
        id: RuleId::new("setup"),
        clauses: vec![
            setup_clause(Effect::SetSeatCount(SeatCount::Four)),
            setup_clause(Effect::SetTileInventory(
                TileInventorySpec::SichuanHongzhong112,
            )),
            setup_clause(Effect::AcceptShape(HandPattern::SetsAndPair {
                sets: 4,
                require_sequences: false,
                forbid_sequences: false,
                pair_ranks: None,
            })),
        ],
    }]);

    let resolved =
        resolve_ruleset(&ruleset, &[]).expect("ruleset without explicit wall procedure resolves");
    let started = Game::start(game_config(resolved));
    assert!(
        started.is_ok(),
        "resolved ruleset with default wall procedure for SichuanHongzhong112 failed Game::start: {:?}",
        started.err()
    );
}

#[test]
fn validate_wall_geometry_rejects_empty_and_zero_stacks_and_oversized_dead_wall() {
    let mut empty_wall = WallProcedure::standard_136();
    empty_wall.seat_stacks.clear();
    assert!(
        validate_wall_geometry(
            SeatCount::Four,
            &TileInventorySpec::Standard136,
            &empty_wall
        )
        .is_err(),
        "validate_wall_geometry must reject empty seat_stacks"
    );

    let mut zero_seat_wall = WallProcedure::standard_136();
    zero_seat_wall.seat_stacks = vec![34, 34, 0, 0];
    assert!(
        validate_wall_geometry(
            SeatCount::Four,
            &TileInventorySpec::Standard136,
            &zero_seat_wall
        )
        .is_err(),
        "validate_wall_geometry must reject zero-stack seats"
    );

    let mut oversized_dead_wall = WallProcedure::standard_136();
    oversized_dead_wall.dead_wall.reserved_tiles = 200;
    assert!(
        validate_wall_geometry(
            SeatCount::Four,
            &TileInventorySpec::Standard136,
            &oversized_dead_wall
        )
        .is_err(),
        "validate_wall_geometry must reject dead_wall.reserved_tiles exceeding inventory length"
    );
}

#[test]
fn hidden_wall_and_settlement_facts_rejected_in_gameplay_hooks() {
    let cases = [
        (
            Hook::ScoreWin,
            Fact::HiddenWallTileMatches(TileKind::Dragon(Dragon::Red)),
        ),
        (Hook::ScoreWin, Fact::SeatIsReady),
        (
            Hook::OpeningWin,
            Fact::HiddenWallTileMatches(TileKind::Dragon(Dragon::Red)),
        ),
        (Hook::OpeningWin, Fact::SeatIsWinner),
        (
            Hook::ObligationExpired,
            Fact::HiddenWallTileMatches(TileKind::Dragon(Dragon::Red)),
        ),
        (Hook::ObligationExpired, Fact::SeatHasMissingSuit),
        (
            Hook::Opening,
            Fact::HiddenWallTileMatches(TileKind::Dragon(Dragon::Red)),
        ),
    ];

    for (hook, fact) in cases {
        let rules = vec![
            Rule {
                id: RuleId::new("setup"),
                clauses: vec![setup_clause(Effect::SetSeatCount(SeatCount::Four))],
            },
            Rule {
                id: RuleId::new("leak"),
                clauses: vec![Clause {
                    hook,
                    when: Predicate::Fact(fact.clone()),
                    effect: Effect::EndHand,
                }],
            },
        ];

        let res = validate_rules(&rules);
        assert!(
            matches!(res, Err(RuleError::HiddenFactInActionHook { .. })),
            "expected HiddenFactInActionHook for hook={hook:?} fact={fact:?}, got {res:?}"
        );
    }
}

#[test]
fn classify_attempt_does_not_clobber_ruling_with_non_ruling_clause() {
    let ruleset = base_ruleset(vec![
        Rule {
            id: RuleId::new("setup"),
            clauses: vec![setup_clause(Effect::SetSeatCount(SeatCount::Four))],
        },
        Rule {
            id: RuleId::new("discard_rule"),
            clauses: vec![
                Clause {
                    hook: Hook::Attempt(ActionKind::Discard),
                    when: Predicate::Fact(Fact::OwnDiscardTurn),
                    effect: Effect::Legal,
                },
                Clause {
                    hook: Hook::Attempt(ActionKind::Discard),
                    when: Predicate::Fact(Fact::IsDealer),
                    effect: Effect::EndHand,
                },
            ],
        },
    ]);

    let resolved = resolve_ruleset(&ruleset, &[]).expect("ruleset resolves");
    let ruling = classify_attempt(&resolved, ActionKind::Discard, |f| {
        matches!(f, Fact::OwnDiscardTurn | Fact::IsDealer)
    });
    assert_eq!(
        ruling,
        Ruling::Legal,
        "a matching non-ruling clause on Hook::Attempt must not clobber a matched Legal ruling"
    );
}

#[test]
fn restrict_legal_clause_must_not_bypass_another_restriction() {
    let ruleset = base_ruleset(vec![
        Rule {
            id: RuleId::new("setup"),
            clauses: vec![setup_clause(Effect::SetSeatCount(SeatCount::Four))],
        },
        Rule {
            id: RuleId::new("allow_discard"),
            clauses: vec![Clause {
                hook: Hook::Attempt(ActionKind::Discard),
                when: Predicate::Fact(Fact::OwnDiscardTurn),
                effect: Effect::Legal,
            }],
        },
        Rule {
            id: RuleId::new("dealer_noop_restrict"),
            clauses: vec![Clause {
                hook: Hook::Restrict(ActionKind::Discard),
                when: Predicate::Fact(Fact::IsDealer),
                effect: Effect::Legal,
            }],
        },
        Rule {
            id: RuleId::new("missing_suit_restrict"),
            clauses: vec![Clause {
                hook: Hook::Restrict(ActionKind::Discard),
                when: Predicate::Fact(Fact::HoldsMissingSuit),
                effect: Effect::Impossible(BlockReason::RestrictedBy(RuleId::new("ding_que"))),
            }],
        },
    ]);

    let resolved = resolve_ruleset(&ruleset, &[]).expect("ruleset resolves");
    let ruling = classify_attempt(&resolved, ActionKind::Discard, |f| {
        matches!(
            f,
            Fact::OwnDiscardTurn | Fact::IsDealer | Fact::HoldsMissingSuit
        )
    });
    assert_eq!(
        ruling,
        Ruling::Impossible(BlockReason::RestrictedBy(RuleId::new("ding_que"))),
        "an earlier Legal Restrict clause must not bypass a subsequent Impossible Restrict clause"
    );
}

#[test]
fn set_min_score_override_to_zero_clears_require_qualifying_pattern() {
    let ruleset = base_ruleset(vec![
        Rule {
            id: RuleId::new("setup"),
            clauses: vec![
                setup_clause(Effect::SetSeatCount(SeatCount::Four)),
                setup_clause(Effect::AcceptShape(HandPattern::SetsAndPair {
                    sets: 4,
                    require_sequences: false,
                    forbid_sequences: false,
                    pair_ranks: None,
                })),
                setup_clause(Effect::SetMinScore {
                    points: 8,
                    excludes_bonus: true,
                }),
            ],
        },
        Rule {
            id: RuleId::new("override_min_score"),
            clauses: vec![setup_clause(Effect::SetMinScore {
                points: 0,
                excludes_bonus: false,
            })],
        },
    ]);

    let resolved = resolve_ruleset(&ruleset, &[]).expect("ruleset resolves");
    assert_eq!(resolved.winning.min_score_points, 0);
    assert!(
        !resolved.winning.require_qualifying_pattern,
        "overriding SetMinScore to 0 must clear require_qualifying_pattern"
    );

    let tiles = |wan: &str, tong: &str, tiao: &str| -> Vec<TileKind> {
        Suit::ALL
            .into_iter()
            .zip([wan, tong, tiao])
            .flat_map(|(s, ranks)| ranks.bytes().map(move |n| TileKind::suited(s, n - b'0')))
            .collect()
    };
    let mut hand_tiles = tiles("123456", "333789", "55");
    let winning_tile = hand_tiles.pop().unwrap();
    let input = WinInput {
        hand: CompletedHand {
            concealed: hand_tiles,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            from: SeatId(1),
            discard: EventId(1),
        },
        context: ScoringContext {
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            nine_gates_true_wait: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
            winner: SeatId(0),
            dealer: SeatId(3),
            active_seats: SeatCount::Four.seats().collect(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::South,
            round_wind: Wind::East,
            missing_suit: None,
            declared: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
        },
    };
    assert!(
        score_win(&resolved, &input).is_ok(),
        "valid hand must score when SetMinScore was overridden to 0"
    );
}

#[test]
fn eval_predicate_does_not_treat_unmatched_hand_pattern_as_always_true() {
    // A Restrict(Win) guard using Not(Matches(ThirteenOrphans)) is admitted by validate_rules,
    // but eval_predicate evaluates Matches(_) => true unconditionally, making the guard false.
    let pred = Predicate::Not(Box::new(Predicate::Matches(HandPattern::ThirteenOrphans)));
    assert!(
        eval_predicate(&pred, &|_| false),
        "eval_predicate should not assume Predicate::Matches(ThirteenOrphans) is true without a hand"
    );
}

#[test]
fn matching_patterns_block_a_discard_and_competing_blocks_are_order_independent() {
    use mahjong_rules_core::{classify_attempt_with_patterns, matches_pattern};
    let discard = ActionKind::Discard;
    let mut rule = Rule {
        id: "discard".into(),
        clauses: vec![
            setup_clause(Effect::SetSeatCount(SeatCount::Four)),
            Clause {
                hook: Hook::Attempt(discard),
                when: Predicate::Always,
                effect: Effect::Legal,
            },
        ],
    };
    for id in ["second", "first"] {
        rule.clauses.push(Clause {
            hook: Hook::Restrict(discard),
            when: Predicate::Matches(HandPattern::AllHonors),
            effect: Effect::Impossible(BlockReason::RestrictedBy(id.into())),
        });
    }
    for _ in 0..2 {
        let r = resolve_ruleset(&base_ruleset(vec![rule.clone()]), &[]).unwrap();
        let classify = |hand: &[TileKind]| {
            classify_attempt_with_patterns(
                &r,
                discard,
                |_| false,
                |p| matches_pattern(p, hand, &[], &[], &[]),
            )
        };
        assert_eq!(
            classify(&[TileKind::Wind(Wind::West)]),
            Ruling::Impossible(BlockReason::RestrictedBy("first".into()))
        );
        assert_eq!(classify(&[TileKind::suited(Suit::Wan, 2)]), Ruling::Legal);
        rule.clauses.reverse();
    }
}

#[test]
fn a_qualifying_award_cannot_hide_its_dependency_on_a_late_hook() {
    let rule = Rule {
        id: "award".into(),
        clauses: vec![
            setup_clause(Effect::SetSeatCount(SeatCount::Four)),
            Clause {
                hook: Hook::Settlement,
                when: Predicate::Any(vec![Predicate::Fact(Fact::SeatIsReady)]),
                effect: Effect::Award(PatternAwardSpec {
                    pattern: "late".into(),
                    value: AwardValue::Fan(1),
                    qualifying: true,
                    excludes: vec![],
                }),
            },
        ],
    };
    assert!(matches!(
        validate_rules(&[rule]),
        Err(RuleError::HiddenFactInActionHook { .. })
    ));
}
