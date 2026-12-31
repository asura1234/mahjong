use mahjong_rules_core::*;
use mahjong_types::*;

fn fixture() -> (ResolvedRuleset, WinInput) {
    let rule = Rule {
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
    };
    let r = Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: "practice".into(),
        name: "Practice".into(),
        version: "1".into(),
        rules: vec![rule],
        allowed_changes: ChangePolicy::Locked,
    }
    .resolve(&[])
    .unwrap();
    let w = |n| TileKind::suited(Suit::Wan, n);
    let tiles = [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7].map(w);
    let i = WinInput {
        hand: CompletedHand {
            concealed: tiles.to_vec(),
            winning_tile: w(7),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(2),
            from: SeatId(1),
        },
        context: ScoringContext {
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
            winner: SeatId(0),
            dealer: SeatId(2),
            active_seats: SeatCount::Four.seats().collect(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::West,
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
    (r, i)
}
fn fan(name: &str, value: u32, excludes: &[&str]) -> PatternAwardSpec {
    PatternAwardSpec {
        pattern: name.into(),
        value: AwardValue::Fan(value),
        qualifying: true,
        excludes: excludes.iter().copied().map(PatternId::from).collect(),
    }
}
fn draw() -> WinSource {
    WinSource::SelfDraw {
        draw: EventId(1),
        cause: DrawCause::Ordinary,
    }
}
#[test]
fn exclusions_follow_the_best_decomposition() {
    let (mut r, i) = fixture();
    r.winning.accepted_shapes.push(HandPattern::SevenPairs {
        allow_duplicates: true,
    });
    r.scoring.patterns = vec![
        fan("qing_yi_se", 1, &[]),
        fan("ping_hu", 2, &["qing_yi_se"]),
        fan("qi_dui", 4, &["ping_hu"]),
    ];
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.native_gain, NativeAmount(16));
    assert_eq!(score.patterns.len(), 1);
    assert_eq!(score.patterns[0].pattern.as_str(), "qi_dui");
    r.scoring.patterns.reverse();
    assert_eq!(r.score_win(&i).unwrap(), score);
    r.scoring.max_fan = Some(3);
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(8));
    r.scoring.max_native = Some(6);
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(6));
}
#[test]
fn mutually_exclusive_mcr_patterns_keep_the_matching_interpretation() {
    let (mut r, mut i) = fixture();
    r.payments.self_draw = SelfDrawPaymentRule::McrStandard {
        base_per_seat: NativeAmount(8),
    };
    for (name, other) in [
        ("yi_se_san_tong_shun", "yi_se_san_jie_gao"),
        ("yi_se_san_jie_gao", "yi_se_san_tong_shun"),
    ] {
        let mut s = fan(name, 0, &[other]);
        s.value = AwardValue::Points(24);
        r.scoring.patterns.push(s);
    }
    i.hand.concealed = [1, 1, 1, 2, 2, 2, 3, 3, 3, 5, 6, 7, 9]
        .map(|rank| TileKind::suited(Suit::Wan, rank))
        .to_vec();
    i.hand.winning_tile = TileKind::suited(Suit::Wan, 9);
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.patterns.len(), 1);
    assert_eq!(score.patterns[0].points, 24);
}

#[test]
fn declarations_gate_wins_only_where_required() {
    for kind in [
        DeclarationKind::Qiao,
        DeclarationKind::LiangDao,
        DeclarationKind::ChiTing,
        DeclarationKind::PongTing,
        DeclarationKind::BaoTing,
        DeclarationKind::Riichi,
    ] {
        let (mut r, mut i) = fixture();
        r.actions.declarations.push(DeclarationConfig {
            kind,
            deposit_native: NativeAmount::ZERO,
            requires_closed: kind == DeclarationKind::Riichi,
            requires_ready: true,
            exposes_hand: false,
            locks_hand: true,
            refund_deposit_on_ron: false,
            first_declarer_draw_fee: Default::default(),
        });
        r.rules[0].clauses.push(Clause {
            hook: Hook::CheckWin,
            when: Predicate::Fact(Fact::NotDeclared(kind)),
            effect: Effect::DenyWin("declaration_required".into()),
        });
        assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
        i.context.declared.push(kind);
        assert!(r.score_win(&i).is_ok());
        if kind == DeclarationKind::Riichi {
            // Move one of each 123 into a chi, leaving 123 456 456 77.
            for index in [4, 2, 0] {
                i.hand.concealed.remove(index);
            }
            i.hand.melds.push(Meld {
                id: MeldId(0),
                kind: MeldKind::Chi,
                tiles: [1, 2, 3].map(|n| TileKind::suited(Suit::Wan, n)).into(),
                claimed_tile: Some(TileKind::suited(Suit::Wan, 3)),
                from: Some(SeatId(3)),
                concealed: false,
            });
            r.scoring.patterns.push(fan("riichi", 1, &[]));
            assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
            r.actions.declarations[0].requires_closed = false;
            assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(1000));
        }
    }
}
#[test]
fn dealer_and_bonus_payments() {
    let (mut r, mut i) = fixture();
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveDealerDouble;
    i.source = draw();
    let score = r.score_win(&i).unwrap();
    assert_eq!(
        compute_win_transfers(&r, &i, &score)
            .iter()
            .map(|t| t.native)
            .collect::<Vec<_>>(),
        [1, 2, 1].map(ExactRatio::from_int)
    );
    i.hand.animals = vec![Animal::Cat, Animal::Rat];
    i.hand.flowers.push(TileKind::Flower(Flower::Plum));
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveEqual;
    r.payments.settlement_rules = vec![
        SettlementRule::AnimalPairBonus {
            native_per_pair: NativeAmount(2),
        },
        SettlementRule::FlowerBonus {
            native_per_flower: NativeAmount(1),
            exclude_chicken_hand: false,
        },
    ];
    // The animal pair is already settled at exposure. Only the flower
    // increases this win, to two per opponent.
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(6));
    assert!(compute_win_transfers(&r, &i, &score).is_empty());
    r.payments.settlement_rules.clear();
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(2));
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(9));
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveAddFan(2);
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(12));
    r.payments.self_draw = SelfDrawPaymentRule::DiscarderOnly;
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
}
#[test]
fn flips_use_winner_and_physical_faces() {
    let (mut r, mut i) = fixture();
    i.context.post_win_flips = vec![TileKind::suited(Suit::Wan, 5)];
    r.payments.settlement_rules = vec![SettlementRule::ZhuoJi {
        include_lower: true,
        native_per_chicken: NativeAmount(1),
    }];
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(5));
    let mut wild = i.clone();
    let red = TileKind::Dragon(Dragon::Red);
    wild.context.wildcards.push(red);
    // The wildcard replaces a four. Only one four and two sixes are physical.
    wild.hand.concealed[6] = red;
    assert_eq!(r.score_win(&wild).unwrap().native_gain, NativeAmount(4));
    r.payments.settlement_rules = vec![SettlementRule::ZhuaNiao {
        count: 1,
        native_per_bird: NativeAmount(2),
    }];
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(3));
    r.payments.settlement_rules = vec![SettlementRule::MaMultiplier {
        multiply_kongs: false,
        count: 1,
        from_tail: false,
    }];
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(1));
    i.context.dealer = i.context.winner;
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(2));
    r.payments.settlement_rules = vec![SettlementRule::ChongGuan {
        basis: mahjong_types::ChongGuanBasis::WinShare,
        threshold: 1,
        multiplier: ExactRatio::from_int(3),
    }];
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(3));
    r.payments.settlement_rules = vec![SettlementRule::JiPingHuCap { max_fan: 3 }];
    r.scoring.patterns = vec![fan("first", 2, &[]), fan("second", 2, &[])];
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(8));
}
#[test]
fn seven_star_knitted_shape_and_shanten() {
    let (mut r, _) = fixture();
    let p = HandPattern::Custom("qi_xing_bu_kao".into());
    r.winning.accepted_shapes.push(p.clone());
    let mut t: Vec<_> = Wind::ALL
        .into_iter()
        .map(TileKind::Wind)
        .chain(Dragon::ALL.into_iter().map(TileKind::Dragon))
        .collect();
    for n in 1..=7 {
        t.push(TileKind::suited(Suit::ALL[(n - 1) % 3], n as u8))
    }
    assert!(matches_pattern(&p, &t, &[], &[], &[]));
    assert_eq!(shanten(&r, &t, &[], None), -1);
    assert_eq!(shanten(&r, &t[..13], &[], None), 0);
}
#[test]
fn composite_shapes_and_flower_win() {
    let (mut r, mut i) = fixture();
    let mut t = i.hand.concealed.clone();
    t.push(i.hand.winning_tile);
    let p = HandPattern::AllOf(vec![
        HandPattern::AnyOf(vec![
            HandPattern::ThirteenOrphans,
            r.winning.accepted_shapes[0].clone(),
        ]),
        HandPattern::Not(Box::new(HandPattern::AllHonors)),
        HandPattern::Custom("qing_yi_se".into()),
    ]);
    assert!(matches_pattern(&p, &t, &[], &[], &[]));
    r.winning
        .accepted_shapes
        .push(HandPattern::FlowerHand { min_flowers: 7 });
    r.winning.allow_flower_win = true;
    i.hand.flowers = Flower::STANDARD_EIGHT[..7]
        .iter()
        .copied()
        .map(TileKind::Flower)
        .collect();
    i.hand.winning_tile = i.hand.flowers[6];
    i.source = WinSource::Other(WinOrigin::FlowerWin);
    assert!(r.score_win(&i).is_ok());
    i.hand.flowers.pop();
    assert_eq!(r.score_win(&i), Err(ScoreError::InvalidHand));
}
