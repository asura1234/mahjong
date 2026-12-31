use mahjong_types::*;

#[test]
fn exact_ratio_arithmetic_ordering_and_serde() {
    let third = ExactRatio::new(100, 3).unwrap();
    assert_eq!(third.num(), 100);
    assert_eq!(third.den(), 3);
    assert_eq!(third + third + third, ExactRatio::from_int(100));

    // Sign normalization and GCD reduction
    let neg = ExactRatio::new(6, -9).unwrap();
    assert_eq!(neg.num(), -2);
    assert_eq!(neg.den(), 3);
    assert!(neg.is_negative());
    assert_eq!(neg.abs().unwrap(), ExactRatio::new(2, 3).unwrap());

    // Zero denominator rejected
    assert_eq!(ExactRatio::new(1, 0), Err(RatioError::ZeroDenominator));
    assert_eq!(
        ExactRatio::ONE.checked_div(ExactRatio::ZERO),
        Err(RatioError::ZeroDenominator)
    );

    // Ordering including large i128 values that would overflow naive cross-multiplication
    let max = i128::MAX;
    let big_a = ExactRatio::new(max - 1, max).unwrap();
    let big_b = ExactRatio::new(max - 2, max - 1).unwrap();
    assert!(big_a.num().checked_mul(big_b.den()).is_none());
    assert!(big_b.num().checked_mul(big_a.den()).is_none());
    // The two cross products differ by exactly one.
    assert!(big_a > big_b);

    // Both scaled numerators overflow i128, yet their difference is one.
    let a = ExactRatio::new(max, 3).unwrap();
    let b = ExactRatio::new((max / 3) * 2 + 1, 2).unwrap();
    assert_eq!(b.checked_sub(a), ExactRatio::new(1, 6));
    assert_eq!(a.checked_sub(b), ExactRatio::new(-1, 6));
    // The sum needs a high word before the common denominator cancels.
    let tenth = ExactRatio::new(max, 10).unwrap();
    let fifteenth = ExactRatio::new(max, 15).unwrap();
    assert_eq!(tenth.checked_add(fifteenth), ExactRatio::new(max, 6));
    let x = ExactRatio::new(max - 2, 6).unwrap();
    let y = ExactRatio::new(max - 2, 4).unwrap();
    assert_eq!(x.checked_sub(y), ExactRatio::new(-(max - 2), 12));
    assert_eq!(x.checked_add(y), Err(RatioError::Overflow));
    assert_eq!(ExactRatio::new(i128::MIN, i128::MIN), Ok(ExactRatio::ONE));
    assert_eq!(ExactRatio::new(i128::MIN, -1), Err(RatioError::Overflow));
    assert_eq!(
        ExactRatio::from_int(max).checked_add(ExactRatio::ONE),
        Err(RatioError::Overflow)
    );

    // JSON round-trip preserves exact integer num/den without floats
    let json = serde_json::to_string(&third).unwrap();
    assert_eq!(json, r#"{"num":100,"den":3}"#);
    let parsed: ExactRatio = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, third);

    // Deserialize rejects den == 0 and normalizes unreduced fractions
    assert!(serde_json::from_str::<ExactRatio>(r#"{"num":1,"den":0}"#).is_err());
    let unreduced: ExactRatio = serde_json::from_str(r#"{"num":4,"den":-6}"#).unwrap();
    assert_eq!(unreduced, ExactRatio::new(-2, 3).unwrap());
}

#[test]
fn tile_kind_helpers_and_tile_counts_serde() {
    let red_5p = TileKind::red_five(Suit::Tong);
    let normal_5p = TileKind::suited(Suit::Tong, 5);
    assert!(red_5p.is_red());
    assert!(!normal_5p.is_red());
    assert_eq!(red_5p.base_kind(), normal_5p);
    assert!(normal_5p.is_simple());
    assert!(!normal_5p.is_terminal());

    let one_m = TileKind::suited(Suit::Wan, 1);
    let nine_m = TileKind::suited(Suit::Wan, 9);
    assert!(one_m.is_terminal());
    assert!(nine_m.is_terminal());
    assert_eq!(nine_m.next_in_cycle(), Some(one_m));

    let east = TileKind::Wind(Wind::East);
    assert!(east.is_honor());
    assert!(east.is_terminal_or_honor());
    assert_eq!(east.next_in_cycle(), Some(TileKind::Wind(Wind::South)));

    let flower = TileKind::Flower(Flower::Extra(3));
    let animal = TileKind::Animal(Animal::Cat);
    let joker = TileKind::Joker(JokerSlot::SuitRestricted(Suit::Tiao));
    assert!(flower.is_bonus());
    assert!(animal.is_bonus());
    assert!(joker.is_joker());
    assert!(!joker.is_bonus());

    let mut counts = TileCounts::new();
    counts.add(red_5p, 1);
    counts.add(normal_5p, 2);
    counts.add(flower, 1);
    assert_eq!(counts.total(), 4);
    assert_eq!(counts.get(normal_5p), 2);
    assert!(!counts.remove(normal_5p, 3));
    assert!(counts.remove(normal_5p, 1));
    assert_eq!(counts.get(normal_5p), 1);

    let json = serde_json::to_string(&counts).unwrap();
    let decoded: TileCounts = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, counts);
}

#[test]
fn deterministic_rng_reproducibility_and_snapshot() {
    let mut r1 = DeterministicRng::from_seed(ShuffleSeed(42), 1);
    let mut r2 = DeterministicRng::from_seed(ShuffleSeed(42), 1);
    let mut r_other = DeterministicRng::from_seed(ShuffleSeed(42), 2);

    let seq1: Vec<u64> = (0..16).map(|_| r1.next_u64()).collect();
    let seq2: Vec<u64> = (0..16).map(|_| r2.next_u64()).collect();
    let seq_other: Vec<u64> = (0..16).map(|_| r_other.next_u64()).collect();
    assert_eq!(seq1, seq2);
    assert_ne!(seq1, seq_other);

    // Snapshot mid-stream and verify identical continuation
    let saved = serde_json::to_string(&r1).unwrap();
    let mut restored: DeterministicRng = serde_json::from_str(&saved).unwrap();
    for _ in 0..32 {
        assert_eq!(r1.next_u64(), restored.next_u64());
    }

    // Shuffle and dice bounds
    let mut deck: Vec<u16> = (0..108).collect();
    r1.shuffle(&mut deck);
    let mut sorted = deck.clone();
    sorted.sort();
    assert_eq!(sorted, (0..108).collect::<Vec<u16>>());

    for _ in 0..100 {
        let d = r1.roll_die(6);
        assert!((1..=6).contains(&d));
    }
}

#[test]
fn hand_layout_edits_and_apply_invariants() {
    let t1 = SeatTileId(1);
    let t2 = SeatTileId(2);
    let t3 = SeatTileId(3);
    let layout = HandLayout {
        rows: vec![vec![t1, t2, t3]],
    };

    let edits = layout.edits();
    // Every enumerated edit must apply cleanly and produce a distinct valid layout
    for edit in &edits {
        let next = layout.apply(*edit).expect("enumerated edit must apply");
        assert_ne!(next, layout);
        assert_eq!(next.tile_count(), 3);
        assert!(next.rows.len() <= 2);
        assert!(next.rows.iter().all(|r| !r.is_empty()));
    }

    // Split after t1 -> [[t1], [t2, t3]], then merge -> original
    let split = layout.apply(LayoutEdit::Split { after: t1 }).unwrap();
    assert_eq!(split.rows, vec![vec![t1], vec![t2, t3]]);
    let merged = split.apply(LayoutEdit::Merge).unwrap();
    assert_eq!(merged, layout);

    // Reject no-op move, 3rd row, split on last tile, foreign handle
    assert!(layout
        .apply(LayoutEdit::Move {
            tile: t1,
            row: 0,
            gap: 0
        })
        .is_none());
    assert!(layout
        .apply(LayoutEdit::Move {
            tile: t1,
            row: 2,
            gap: 0
        })
        .is_none());
    assert!(layout.apply(LayoutEdit::Split { after: t3 }).is_none());
    assert!(layout
        .apply(LayoutEdit::Move {
            tile: SeatTileId(999),
            row: 0,
            gap: 1
        })
        .is_none());
}

#[test]
fn fact_visibility_and_ruleset_feature_invariance() {
    assert_eq!(Fact::OwnDiscardTurn.visibility(), FactVisibility::Public);
    assert_eq!(Fact::HoldsMissingSuit.visibility(), FactVisibility::OwnSeat);
    assert_eq!(
        Fact::HasPairForOffered.visibility(),
        FactVisibility::OfferContext
    );
    assert_eq!(
        Fact::SeatIsReady.visibility(),
        FactVisibility::SettlementOnly
    );
    assert_eq!(
        Fact::HiddenWallTileMatches(TileKind::suited(Suit::Wan, 3)).visibility(),
        FactVisibility::HiddenWall
    );

    let make_ruleset = |id: &str, reverse_shapes: bool| ResolvedRuleset {
        id: RulesetId::new(id),
        version: RulesetVersion::new("1.0"),
        rules: Vec::new(),
        setup: SetupRules {
            seat_count: SeatCount::Four,
            starting_hand_size: 13,
            tile_inventory: TileInventorySpec::Standard108,
            wall_procedure: WallProcedure::sichuan_practice(),
            exchange: Some(ExchangeSpec {
                count: 3,
                same_suit: true,
                direction_rule: ExchangeDirection::DiceDetermined,
            }),
            require_missing_suit: true,
            bonuses: Vec::new(),
            wildcards: Vec::new(),
        },
        actions: ActionRules {
            supported_actions: vec![
                ActionKind::Discard,
                ActionKind::Pong,
                ActionKind::Kong,
                ActionKind::Win,
            ],
            declarations: Vec::new(),
            priority: ClaimPriorityConfig::default(),
            timing: ClaimTimingConfig::default(),
        },
        winning: WinRules {
            accepted_shapes: if reverse_shapes {
                vec![
                    HandPattern::SevenPairs {
                        allow_duplicates: true,
                    },
                    HandPattern::SetsAndPair {
                        sets: 4,
                        require_sequences: false,
                        forbid_sequences: false,
                        pair_ranks: None,
                    },
                ]
            } else {
                vec![
                    HandPattern::SetsAndPair {
                        sets: 4,
                        require_sequences: false,
                        forbid_sequences: false,
                        pair_ranks: None,
                    },
                    HandPattern::SevenPairs {
                        allow_duplicates: true,
                    },
                ]
            },
            min_score_points: 0,
            min_score_excludes_bonus: true,
            require_qualifying_pattern: false,
            allow_opening_win: false,
            allow_flower_win: false,
        },
        scoring: ScoringRules {
            patterns: Vec::new(),
            max_fan: Some(4),
            max_native: None,
            base_points: 1,
        },
        payments: PaymentRules {
            self_draw: SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(1)),
            kong_rules: vec![
                KongPaymentRule::PayImmediate,
                KongPaymentRule::RefundIfUnready,
            ],
            settlement_rules: vec![SettlementRule::ChaJiao {
                use_max_eligible_hand: true,
                exclude_circumstance_bonuses: true,
                pay_retired_winners: false,
            }],
            reference_win: ReferenceWinSpec::standard("Sichuan PingHu", NativeAmount(1)),
        },
        continuation: EndRules {
            continuation: ContinuationMode::XueZhanDaoDi { stop_at_winners: 3 },
        },
        reference_rate: ExactRatio::from_int(100),
        provisional: true,
        edition_note: "Sichuan practice".into(),
    };

    let rs_a = make_ruleset("sichuan-xuezhan", false);
    let rs_b = make_ruleset("renamed-edition", true);
    assert_eq!(rs_a.features(), rs_b.features());
    assert_eq!(
        rs_a.features().canonical_hash,
        rs_b.features().canonical_hash
    );
    assert_eq!(
        rs_a.native_to_beans(NativeAmount(3)),
        ExactRatio::from_int(300)
    );

    let mut rs_c = make_ruleset("sichuan-xueliu", false);
    rs_c.continuation.continuation = ContinuationMode::XueLiuChengHe {
        keep_win_area: true,
    };
    assert_ne!(
        rs_a.features().canonical_hash,
        rs_c.features().canonical_hash
    );
}

#[test]
fn decision_projections_and_full_record_serde_roundtrip() {
    let rs = ResolvedRuleset {
        id: RulesetId::new("test"),
        version: RulesetVersion::new("0.1"),
        rules: Vec::new(),
        setup: SetupRules {
            seat_count: SeatCount::Four,
            starting_hand_size: 13,
            tile_inventory: TileInventorySpec::Standard108,
            wall_procedure: WallProcedure::sichuan_practice(),
            exchange: None,
            require_missing_suit: false,
            bonuses: Vec::new(),
            wildcards: Vec::new(),
        },
        actions: ActionRules {
            supported_actions: vec![ActionKind::Discard, ActionKind::Pass],
            declarations: Vec::new(),
            priority: ClaimPriorityConfig::default(),
            timing: ClaimTimingConfig::default(),
        },
        winning: WinRules {
            accepted_shapes: vec![HandPattern::SetsAndPair {
                sets: 4,
                require_sequences: false,
                forbid_sequences: false,
                pair_ranks: None,
            }],
            min_score_points: 0,
            min_score_excludes_bonus: true,
            require_qualifying_pattern: false,
            allow_opening_win: false,
            allow_flower_win: false,
        },
        scoring: ScoringRules {
            patterns: Vec::new(),
            max_fan: None,
            max_native: None,
            base_points: 1,
        },
        payments: PaymentRules {
            self_draw: SelfDrawPaymentRule::AllActiveEqual,
            kong_rules: Vec::new(),
            settlement_rules: Vec::new(),
            reference_win: ReferenceWinSpec::standard("ref", NativeAmount(1)),
        },
        continuation: EndRules {
            continuation: ContinuationMode::EndOnFirstWin,
        },
        reference_rate: ExactRatio::from_int(100),
        provisional: true,
        edition_note: String::new(),
    };

    let tile_a = TileRef {
        handle: SeatTileId(10),
        kind: TileKind::suited(Suit::Wan, 3),
    };
    let mut others = SeatMap::new();
    others.insert(
        SeatId::SOUTH,
        ArrangementView::WithMoves {
            layout: VisibleLayout {
                rows: vec![vec![VisibleSlot { revealed: None }]],
            },
            moves: vec![VisibleMovement {
                seat: SeatId::SOUTH,
                kind: MovementKind::Move,
                from_row: Some(0),
                from_slot: Some(0),
                to_row: Some(0),
                to_slot: Some(1),
            }],
        },
    );

    let view = SeatView {
        public_indicator_faces: vec![TileKind::Wind(Wind::East)],
        seat: SeatId::EAST,
        phase: Phase::Discard,
        dealer: SeatId::EAST,
        turn: Some(SeatId::EAST),
        hand: vec![tile_a],
        drawn: Some(tile_a.handle),
        own: SeatRestrictions::default(),
        layout: HandLayout {
            rows: vec![vec![tile_a.handle]],
        },
        others,
        table: vec![PublicSeat {
            seat: SeatId::EAST,
            active: true,
            score: NativeScore(1000),
            concealed_count: 1,
            melds: Vec::new(),
            discards: vec![VisibleDiscard {
                tile: TileKind::suited(Suit::Tong, 9),
                claimed: false,
                riichi_declaration: false,
            }],
            revealed: Vec::new(),
            declared: vec![DeclarationKind::BaoTing],
            missing_suit: Some(Suit::Tiao),
        }],
        remaining: 50,
        history: vec![
            VisibleEvent::OwnDraw(tile_a),
            VisibleEvent::Arranged(VisibleMovement {
                seat: SeatId::SOUTH,
                kind: MovementKind::Merge,
                from_row: None,
                from_slot: None,
                to_row: None,
                to_slot: None,
            }),
        ],
    };

    let key = DecisionKey {
        game: GameId::new("g-1"),
        hand: HandId(0),
        branch: BranchId(0),
        window: WindowId(1),
        seat: SeatId::EAST,
        decision: DecisionId(1),
    };
    let decision = Decision::new(
        key,
        ObligationId(1),
        None,
        vec![Action::Discard(tile_a.handle), Action::Pong(None)],
        vec![Action::Discard(tile_a.handle)],
        view,
        rs.features(),
        Vec::new(),
        SeatScoringContext {
            seat: SeatId::EAST,
            dealer: SeatId::EAST,
            active_seats: vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH],
            seat_wind: Wind::East,
            round_wind: Wind::East,
            is_last_wall_tile: false,
            dora_indicators: Vec::new(),
            wildcards: Vec::new(),
            flowers: Vec::new(),
        },
    );

    // Pooled discards must downgrade WithMoves -> LayoutOnly
    let pooled = decision.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    assert!(matches!(
        pooled.others.get(SeatId::SOUTH),
        Some(ArrangementView::LayoutOnly(_))
    ));
    assert!(matches!(
        pooled.discards,
        DiscardView::Pooled {
            coverage: Coverage::Complete,
            ..
        }
    ));

    assert_eq!(
        pooled.table.declared.get(SeatId::EAST),
        Some(&vec![DeclarationKind::BaoTing])
    );
    assert_eq!(
        pooled.table.missing_suits.get(SeatId::EAST),
        Some(&Some(Suit::Tiao))
    );
    assert_eq!(
        pooled.table.public_indicator_faces,
        [TileKind::Wind(Wind::East)]
    );

    let layout = decision.policy_input(DiscardMode::OrderedBySeat, ArrangementMode::LayoutOnly);
    assert_eq!(
        layout.others.get(SeatId::SOUTH),
        Some(&ArrangementView::LayoutOnly(VisibleLayout {
            rows: vec![vec![VisibleSlot { revealed: None }]],
        }))
    );
    let DiscardView::OrderedBySeat {
        history: Some(history),
        ..
    } = layout.discards
    else {
        panic!("expected ordered history")
    };
    assert_eq!(history, vec![VisibleEvent::OwnDraw(tile_a)]);
    let moves = decision.policy_input(DiscardMode::OrderedBySeat, ArrangementMode::WithMoves);
    let DiscardView::OrderedBySeat {
        history: Some(history),
        ..
    } = moves.discards
    else {
        panic!("expected ordered history")
    };
    assert_eq!(history, decision.view().history);
    assert!(matches!(history.last(), Some(VisibleEvent::Arranged(_))));

    // Hidden arrangement mode must strip VisibleEvent::Arranged from ordered history
    let hidden = decision.policy_input(DiscardMode::OrderedBySeat, ArrangementMode::Hidden);
    assert_eq!(
        hidden.others.get(SeatId::SOUTH),
        Some(&ArrangementView::Hidden)
    );
    if let DiscardView::OrderedBySeat {
        history: Some(hist),
        ..
    } = hidden.discards
    {
        assert_eq!(hist, vec![VisibleEvent::OwnDraw(tile_a)]);
    } else {
        panic!("expected OrderedBySeat with history");
    }

    // DrawDiscardInput and TreeSearchInput carry only legal actions
    let dd = decision.draw_discard_input();
    assert_eq!(dd.legal, vec![Action::Discard(tile_a.handle)]);
    let ts = decision.tree_search_input();
    assert_eq!(ts.legal, vec![Action::Discard(tile_a.handle)]);

    // FullRecord serde_json round-trip
    let record = FullRecord {
        meta: GameMeta {
            format_version: HISTORY_FORMAT_VERSION,
            engine_version: "0.1.0".into(),
            game_id: GameId::new("g-1"),
            source: GameSource::EngineTest,
            view: RecordView::Full,
            ruleset: rs,
            seats: vec![StartingSeat {
                seat: SeatId::EAST,
                id: "p0".into(),
                starting_score: NativeScore(1000),
                is_bot_placeholder: false,
            }],
            sorting: SeatMap::from_entries([(SeatId::EAST, SortPlan::Automatic)]),
            active_branch: BranchId(0),
            branches: vec![BranchMeta {
                branch: BranchId(0),
                parent: None,
                fork_point: None,
            }],
            resume_point: ReplayPoint {
                hand: HandId(0),
                branch: BranchId(0),
                sequence: EventId(0),
            },
            last_durable_sequence: EventId(0),
            status: GameStatus::Waiting(Vec::new()),
        },
        events: Vec::new(),
    };
    let json = serde_json::to_string(&record).unwrap();
    let roundtrip: FullRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, record);
}

#[test]
fn dice_and_wall_contract_preserves_legacy_faces_and_policy() {
    let valid = DiceRoll::try_new(vec![4, 3]).unwrap();
    assert_eq!((valid.dice(), valid.sum()), (&[4, 3][..], 7));
    assert!(DiceRoll::try_new(vec![255; 258]).is_err());
    let too_large = serde_json::json!({"dice":vec![255; 258], "sum":254});
    assert!(serde_json::from_value::<DiceRoll>(too_large).is_err());
    let mut old = serde_json::to_value(WallProcedure::sichuan_practice()).unwrap();
    old.as_object_mut().unwrap().remove("deal_order");
    let policy = &mut old["dice"]["break_policy"];
    let fields = policy
        .as_object_mut()
        .unwrap()
        .remove("StandardDiceSum")
        .unwrap();
    policy["SichuanDice"] = fields;
    assert_eq!(
        serde_json::from_value::<WallProcedure>(old).unwrap(),
        WallProcedure::sichuan_practice()
    );
    let counts: TileCounts =
        serde_json::from_str(r#"[[{"Wind":"East"},2],[{"Wind":"East"},3],[{"Wind":"West"},0]]"#)
            .unwrap();
    assert_eq!(
        counts.iter().collect::<Vec<_>>(),
        vec![(TileKind::Wind(Wind::East), 5)]
    );
}
