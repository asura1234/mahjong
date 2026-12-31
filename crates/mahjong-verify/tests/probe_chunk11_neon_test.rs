use mahjong_rules_core::{score_win, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Wan};

fn base_context(winner: SeatId, dealer: SeatId) -> ScoringContext {
    ScoringContext {
        winner,
        dealer,
        active_seats: SeatCount::Four.seats().collect(),
        starting_seat_count: SeatCount::Four,
        seat_wind: Wind::ALL[winner.index()],
        round_wind: Wind::East,
        missing_suit: None,
        declared: vec![],
        is_last_wall_tile: false,
        is_last_discard: false,
        first_discard_after_kong: false,
        chained_kong: false,
        linked_kong_event: None,
        ippatsu_eligible: false,
        dealer_opening_hand: false,
        first_uninterrupted_draw: false,
        direct_kong_supplier: None,
        visible_copies_of_winning_tile: 0,
        wait_count: 0,
        nine_gates_true_wait: false,
        drawable_tiles_remaining: None,
        dealer_streak: 0,
        honba: 0,
        dora_indicators: vec![],
        ura_dora_indicators: vec![],
        wildcards: vec![],
        post_win_flips: vec![],
    }
}

fn minimal_ruleset(score_clauses: Vec<Clause>) -> Ruleset {
    Ruleset {
        edition_status: EditionStatus::Provisional,
        id: "probe-scoring".into(),
        version: "1".into(),
        name: "Probe Scoring".into(),
        allowed_changes: ChangePolicy::Locked,
        rules: vec![
            Rule {
                id: "core".into(),
                clauses: vec![
                    Clause {
                        hook: Hook::Setup,
                        when: Predicate::Always,
                        effect: Effect::SetSeatCount(SeatCount::Four),
                    },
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
                ],
            },
            Rule {
                id: "scoring".into(),
                clauses: score_clauses,
            },
        ],
    }
}

fn award_clause(when: Predicate, pattern: &str, points: i128, excludes: &[&str]) -> Clause {
    Clause {
        hook: Hook::ScoreWin,
        when,
        effect: Effect::Award(PatternAwardSpec {
            pattern: pattern.into(),
            value: AwardValue::Points(points),
            qualifying: true,
            excludes: excludes.iter().copied().map(PatternId::from).collect(),
        }),
    }
}

#[test]
fn transitive_exclusion_across_mutual_cycle_is_independent_of_clause_order() {
    // A (matching) excludes B (non-matching); B excludes A; C (matching) excludes B.
    // Regardless of clause ordering, C transitively excludes B and therefore A.
    let a = award_clause(
        Predicate::Matches(HandPattern::Custom("yi_se_san_tong_shun".into())),
        "yi_se_san_tong_shun",
        24,
        &["yi_se_san_jie_gao"],
    );
    let b = award_clause(
        Predicate::Matches(HandPattern::Custom("yi_se_san_jie_gao".into())),
        "yi_se_san_jie_gao",
        24,
        &["yi_se_san_tong_shun"],
    );
    let c = award_clause(
        Predicate::Always,
        "super_pattern",
        48,
        &["yi_se_san_jie_gao"],
    );

    let r_c_first = minimal_ruleset(vec![c.clone(), a.clone(), b.clone()])
        .resolve(&[])
        .unwrap();
    let r_a_first = minimal_ruleset(vec![a, c, b]).resolve(&[]).unwrap();

    // 123m 123m 123m 567m 99m (matches yi_se_san_tong_shun on sequence decomposition)
    let w = |n| TileKind::suited(Wan, n);
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 1, 2, 3, 1, 2, 3, 5, 6, 7, 9].map(w).to_vec(),
            winning_tile: w(9),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatId::EAST, SeatId::EAST),
    };

    let score_c_first = score_win(&r_c_first, &input).unwrap();
    let score_a_first = score_win(&r_a_first, &input).unwrap();
    assert_eq!(score_a_first.native_gain, NativeAmount(49));
    assert_eq!(
        score_a_first, score_c_first,
        "clause order changed transitive exclusion result"
    );
}

#[test]
fn duplicate_pattern_award_spec_with_disjoint_guards_evaluates_each_clause() {
    // Two disjoint ways to earn the same PatternAwardSpec (SelfDraw vs DiscardWin).
    // On a DiscardWin, the second clause matches and the first does not, so it must award once.
    let self_clause = award_clause(Predicate::Fact(Fact::SelfDraw), "bonus_win", 5, &[]);
    let discard_clause = award_clause(Predicate::Fact(Fact::DiscardWin), "bonus_win", 5, &[]);

    let r = minimal_ruleset(vec![self_clause, discard_clause])
        .resolve(&[])
        .unwrap();
    let w = |n| TileKind::suited(Wan, n);
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5].map(w).to_vec(),
            winning_tile: w(5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatId::EAST, SeatId::EAST),
    };

    let score = score_win(&r, &input).unwrap();
    assert_eq!(
        score.patterns.len(),
        1,
        "second clause for bonus_win should have matched on DiscardWin"
    );
    assert_eq!(score.patterns[0].pattern.as_str(), "bonus_win");
    let mut draw = input;
    draw.source = WinSource::SelfDraw {
        draw: EventId(2),
        cause: DrawCause::Ordinary,
    };
    assert_eq!(score_win(&r, &draw).unwrap().native_gain, NativeAmount(18));
}

#[test]
fn sichuan_respects_configured_max_fan_above_three() {
    let mut r = preset_by_id("sichuan-xuezhan")
        .unwrap()
        .resolve(&[])
        .unwrap();
    r.scoring.max_fan = Some(4);
    let w = |n| TileKind::suited(Wan, n);
    let mut ctx = base_context(SeatId::EAST, SeatId::EAST);
    ctx.missing_suit = Some(Tiao);
    // Pure seven pairs (3 fan) with one natural root (1 fan).
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6].map(w).to_vec(),
            winning_tile: w(6),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::SOUTH,
        },
        context: ctx,
    };

    let score = score_win(&r, &input).unwrap();
    assert_eq!(
        score.native_gain,
        NativeAmount(16),
        "sichuan max_fan = Some(4) should allow pure seven pairs plus a root (16), got {:?}",
        score.native_gain
    );
    r.scoring.max_fan = None;
    assert_eq!(score_win(&r, &input).unwrap().native_gain, NativeAmount(16));
    r.scoring.max_fan = Some(3);
    let mut last = input;
    last.context.is_last_discard = true;
    assert_eq!(score_win(&r, &last).unwrap().native_gain, NativeAmount(16));
}

#[test]
fn hong_kong_kong_replacement_on_last_wall_tile_does_not_award_hai_di_lao_yue() {
    let r = preset_by_id("hong-kong-qingzhang")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let w = |n| TileKind::suited(Wan, n);
    let mut ctx = base_context(SeatId::EAST, SeatId::EAST);
    ctx.is_last_wall_tile = true;
    // Open pung + 3 sequences + pair, won on KongReplacement with is_last_wall_tile = true.
    // patterns.rs:277 defines hai_di_lao_yue as !self.kong_draw(), so it must not stack with gang_shang_hua.
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 4, 5, 6, 7, 8, 9, 2].map(w).to_vec(),
            winning_tile: w(2),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::OpenKong,
                tiles: vec![TileKind::Dragon(Dragon::Red); 4],
                claimed_tile: Some(TileKind::Dragon(Dragon::Red)),
                from: Some(SeatId::SOUTH),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(10),
            cause: DrawCause::KongReplacement(EventId(9)),
        },
        context: ctx,
    };

    let score = score_win(&r, &input).unwrap();
    assert!(
        !score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "hai_di_lao_yue"),
        "hai_di_lao_yue should not be awarded on KongReplacement draw: {:?}",
        score.patterns
    );
}

#[test]
fn qualifying_fixed_beans_award_counts_toward_min_score_points() {
    let mut r = minimal_ruleset(vec![Clause {
        hook: Hook::ScoreWin,
        when: Predicate::Always,
        effect: Effect::Award(PatternAwardSpec {
            pattern: "fixed_award".into(),
            value: AwardValue::FixedBeans(ExactRatio::from_int(100)),
            qualifying: true,
            excludes: vec![],
        }),
    }])
    .resolve(&[])
    .unwrap();
    r.winning.min_score_points = 1;
    r.winning.require_qualifying_pattern = true;

    let w = |n| TileKind::suited(Wan, n);
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5].map(w).to_vec(),
            winning_tile: w(5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatId::EAST, SeatId::EAST),
    };

    let score = score_win(&r, &input).expect(
        "qualifying FixedBeans(100) at reference_rate=100 is 1 native point >= min_score_points(1)",
    );
    assert_eq!(score.native_gain, NativeAmount(2));
    assert_eq!(score.patterns[0].points, 1);
    r.winning.min_score_points = 2;
    assert_eq!(score_win(&r, &input), Err(ScoreError::IneligibleWin));
}
