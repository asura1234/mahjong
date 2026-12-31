use mahjong_bots::{Bot, TreeSearchBot, TreeSearchConfig};
use mahjong_types::*;

fn sichuan_108_ruleset() -> ResolvedRuleset {
    ResolvedRuleset {
        id: RulesetId::new("probe-sichuan-108"),
        version: RulesetVersion::new("1.0"),
        rules: Vec::new(),
        setup: SetupRules {
            seat_count: SeatCount::Four,
            starting_hand_size: 13,
            tile_inventory: TileInventorySpec::Standard108,
            wall_procedure: WallProcedure::sichuan_practice(),
            exchange: None,
            require_missing_suit: true,
            bonuses: Vec::new(),
            wildcards: Vec::new(),
        },
        actions: ActionRules {
            supported_actions: vec![ActionKind::Pong, ActionKind::Kong, ActionKind::Win],
            declarations: Vec::new(),
            priority: ClaimPriorityConfig::default(),
            timing: ClaimTimingConfig::default(),
        },
        winning: WinRules {
            accepted_shapes: vec![
                HandPattern::SetsAndPair {
                    sets: 4,
                    require_sequences: false,
                    forbid_sequences: false,
                    pair_ranks: None,
                },
                HandPattern::SevenPairs {
                    allow_duplicates: true,
                },
            ],
            min_score_points: 0,
            min_score_excludes_bonus: false,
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
            reference_win: ReferenceWinSpec {
                description: "probe".to_string(),
                reference_native_gain: NativeAmount(1),
                target_beans: ExactRatio::from_int(100),
            },
        },
        continuation: EndRules {
            continuation: ContinuationMode::XueLiuChengHe {
                keep_win_area: false,
            },
        },
        reference_rate: ExactRatio::from_int(100),
        provisional: true,
        edition_note: "probe".to_string(),
    }
}

fn make_hand(kinds: &[TileKind]) -> Vec<TileRef> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, &kind)| TileRef {
            handle: SeatTileId(i as u32),
            kind,
        })
        .collect()
}

fn base_scoring_context() -> SeatScoringContext {
    SeatScoringContext {
        seat: SeatId(0),
        dealer: SeatId(0),
        active_seats: vec![SeatId(0), SeatId(1), SeatId(2), SeatId(3)],
        seat_wind: Wind::East,
        round_wind: Wind::East,
        is_last_wall_tile: false,
        dora_indicators: Vec::new(),
        wildcards: Vec::new(),
        flowers: Vec::new(),
    }
}

#[test]
fn declare_action_removes_discard_and_distinguishes_candidates() {
    let mut ruleset = sichuan_108_ruleset();
    ruleset.actions.supported_actions.push(ActionKind::Declare);
    ruleset.actions.declarations.push(DeclarationConfig {
        kind: DeclarationKind::BaoTing,
        deposit_native: NativeAmount(0),
        requires_closed: false,
        requires_ready: true,
        exposes_hand: false,
        locks_hand: true,
        refund_deposit_on_ron: false,
        first_declarer_draw_fee: NativeAmount(0),
    });
    let rule_features = ruleset.features();
    let bot = TreeSearchBot::with_config(
        ruleset,
        TreeSearchConfig {
            max_depth: 1,
            ..TreeSearchConfig::default()
        },
    );

    // 12345678万 + 234559筒:
    // - Discarding 9筒 (handle 13) leaves 3 waits (3万/6万/9万 = 10/94).
    // - Discarding 2筒 (handle 8) leaves shanten 1 (0/94).
    let kinds = vec![
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
        TileKind::suited(Suit::Wan, 8),
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 4),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 9),
    ];
    let hand = make_hand(&kinds);

    let bad_declare = Action::Declare(Declaration {
        kind: DeclarationKind::BaoTing,
        discard: Some(SeatTileId(8)),
        exposed_tiles: Vec::new(),
    });
    let good_declare = Action::Declare(Declaration {
        kind: DeclarationKind::BaoTing,
        discard: Some(SeatTileId(13)),
        exposed_tiles: Vec::new(),
    });

    let input = TreeSearchInput {
        hand,
        drawn: Some(SeatTileId(13)),
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::Discard,
        offered: None,
        // Place bad_declare first to expose cache collision and missing discard removal.
        legal: vec![bad_declare, good_declare.clone()],
    };

    let evals = bot.evaluate_actions(&input).expect("evaluation succeeds");
    let good_eval = evals
        .iter()
        .find(|e| e.action == good_declare)
        .expect("good_declare evaluated");

    assert_eq!(
        good_eval.win_prob,
        ExactRatio::new(10, 94).unwrap(),
        "Action::Declare must remove decl.discard so 13-tile hand evaluates to 10/94"
    );
    assert_eq!(
        bot.choose(&input),
        Ok(good_declare),
        "distinct Action::Declare discards must not collide in cache"
    );
}

#[test]
fn post_claim_discard_is_invariant_to_hand_suit_order() {
    let ruleset = sichuan_108_ruleset();
    let rule_features = ruleset.features();
    let bot = TreeSearchBot::with_config(
        ruleset,
        TreeSearchConfig {
            max_depth: 1,
            ..TreeSearchConfig::default()
        },
    );

    // Response phase: offered tile is 9条? No, missing_suit is Tiao, offered tile is 8筒.
    // Hand (13 tiles): 1234567万 + 123筒 + 88筒 + 9万?
    // Let's make Pong(8筒) leave 11 tiles where two discards both give shanten == 0:
    // After Pong(8筒), remaining 11 tiles: 12345678万 (8 tiles) + 55筒 (2 tiles) + 2万? No, 11 tiles:
    // 12345678万 (8) + 55筒 (2) + 9筒 (1):
    // - Discarding 9筒 leaves 12345678万 + 55筒 (10 tiles, 3 waits: 3万/6万/9万 = 10 copies).
    // - Discarding 2万 leaves 1345678万 + 559筒? Shanten 1.
    // Better: remaining 11 tiles = 12345678万 (8) + 555筒 (3):
    // Wait: 12345678万 + 55筒 + 9万?
    // Remaining 11 tiles = 2345678万 (7) + 55筒 (2) + 99筒 (2):
    // Wait: if remaining 11 tiles = 234567万 (6) + 23万 (2) + 55筒 (2) + 9筒 (1) -> no.
    // Simpler: remaining 11 tiles = 1234567万 (7) + 234筒 (3) + 5筒 (1)? No, that's 3 sets + 2 singles.
    // Let's use: 12345678万 (8) + 55筒 (2) + 8万? No, 11 tiles = 12345678万 + 55筒 + 9筒:
    // - Discard 1万 -> 2345678万 + 559筒 (shanten 1)
    // - Discard 9筒 -> 12345678万 + 55筒 (shanten 0, waits: 3万/6万/9万 = 10 copies)
    // What if we want TWO discards that BOTH give shanten 0, one in Wan and one in Tong?
    // Remaining 11 tiles = 12345678万 (8) + 234筒 (3)? No, needs a pair.
    // Remaining 11 tiles = 111万 + 234万 + 56万 + 23筒 + 5筒?
    // Try: 1234567万 (7) + 2345筒 (4):
    // - Discard 1万 -> 234567万 + 2345筒 (10 tiles: 234m 567m 234p + 5p tanki, wait 2p/5p = 6 copies, shanten 0!)
    // - Discard 7万 -> 123456万 + 2345筒 (shanten 0, wait 2p/5p = 6 copies)
    // - Discard 5筒 -> 1234567万 + 234筒 (10 tiles: 234p + 1234567m -> waits 1m/4m/7m = 9 copies, shanten 0!)
    // YES! 1234567万 (7) + 2345筒 (4) = 11 tiles!
    // Check:
    // - Discard 1万 -> 234m 567m 234p 5p (waits 2p, 5p: 3+3 = 6 copies, shanten 0)
    // - Discard 5筒 -> 1234567m 234p (waits 1m, 4m, 7m: 3+4+3 = 10 copies, shanten 0)!
    // Add two 9筒 for Pong(9筒) -> 13 tiles!
    let wan_first = vec![
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 4),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 9),
        TileKind::suited(Suit::Tong, 9),
    ];
    let tong_first = vec![
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 4),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 9),
        TileKind::suited(Suit::Tong, 9),
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
    ];

    let offered = Some(OfferedTile {
        from: SeatId(1),
        kind: Some(TileKind::suited(Suit::Tong, 9)),
        source: ClaimSource::Discard,
    });

    let input_wan = TreeSearchInput {
        hand: make_hand(&wan_first),
        drawn: None,
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::DiscardClaims,
        offered,
        legal: vec![
            Action::Pass,
            Action::Pong(Some([SeatTileId(11), SeatTileId(12)])),
        ],
    };

    let input_tong = TreeSearchInput {
        hand: make_hand(&tong_first),
        drawn: None,
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::DiscardClaims,
        offered,
        legal: vec![
            Action::Pass,
            Action::Pong(Some([SeatTileId(4), SeatTileId(5)])),
        ],
    };

    let eval_wan = bot
        .evaluate_actions(&input_wan)
        .unwrap()
        .into_iter()
        .find(|e| matches!(e.action, Action::Pong(_)))
        .unwrap();
    let eval_tong = bot
        .evaluate_actions(&input_tong)
        .unwrap()
        .into_iter()
        .find(|e| matches!(e.action, Action::Pong(_)))
        .unwrap();

    assert_eq!(
        eval_wan.win_prob, eval_tong.win_prob,
        "Pong evaluation must be invariant to hand suit order (wan_first={:?} waits={:?}, tong_first={:?} waits={:?})",
        eval_wan.win_prob, eval_wan.waits, eval_tong.win_prob, eval_tong.waits
    );
}

#[test]
fn depth_two_continuation_is_invariant_to_hand_suit_order() {
    let ruleset = sichuan_108_ruleset();
    let rule_features = ruleset.features();
    let bot = TreeSearchBot::with_config(
        ruleset,
        TreeSearchConfig {
            max_depth: 2,
            node_budget: 2048,
            ..TreeSearchConfig::default()
        },
    );

    // 13-tile 1-shanten hand in Response phase (2 roots: Pass and Pong, or Discard with 2 legal actions).
    // Use Discard phase with 14 tiles where only 2 discards are legal (so depth 2 runs easily).
    // After discarding 9条 (missing suit), 13-tile hand is:
    // 1234567万 + 234筒 + 888筒? No, that's 0-shanten.
    // Make it 1-shanten: 1234567万 (7) + 235筒 (3) + 888筒 (3) = 13 tiles!
    // When we draw 4筒: we have 1234567万 + 2345筒 + 888筒 (14 tiles):
    // - Discard 1万 -> waits 2筒/5筒 (6 copies)
    // - Discard 5筒 -> waits 1万/4万/7万 (10 copies)
    let wan_first = vec![
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Tiao, 9),
    ];
    let tong_first = vec![
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Tong, 8),
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
        TileKind::suited(Suit::Tiao, 9),
    ];

    let input_wan = TreeSearchInput {
        hand: make_hand(&wan_first),
        drawn: Some(SeatTileId(13)),
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::Discard,
        offered: None,
        legal: vec![
            Action::Discard(SeatTileId(13)),
            Action::Discard(SeatTileId(0)),
        ],
    };
    let input_tong = TreeSearchInput {
        hand: make_hand(&tong_first),
        drawn: Some(SeatTileId(13)),
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::Discard,
        offered: None,
        legal: vec![
            Action::Discard(SeatTileId(13)),
            Action::Discard(SeatTileId(6)),
        ],
    };

    let eval_wan = bot
        .evaluate_actions(&input_wan)
        .unwrap()
        .into_iter()
        .find(|e| e.action == Action::Discard(SeatTileId(13)))
        .unwrap();
    let eval_tong = bot
        .evaluate_actions(&input_tong)
        .unwrap()
        .into_iter()
        .find(|e| e.action == Action::Discard(SeatTileId(13)))
        .unwrap();

    assert_eq!(
        eval_wan.win_prob, eval_tong.win_prob,
        "depth-2 evaluation must be invariant to hand suit order (wan_first={:?}, tong_first={:?})",
        eval_wan.win_prob, eval_tong.win_prob
    );
}

#[test]
fn illegal_zero_score_completion_is_not_credited_as_improving_or_negative_shanten() {
    let mut ruleset = sichuan_108_ruleset();
    ruleset.winning.min_score_points = 8;
    ruleset.winning.require_qualifying_pattern = true;
    // No scoring patterns configured -> every completed hand fails score_win.
    let rule_features = ruleset.features();
    let bot = TreeSearchBot::with_config(
        ruleset,
        TreeSearchConfig {
            max_depth: 1,
            ..TreeSearchConfig::default()
        },
    );

    let kinds = vec![
        TileKind::suited(Suit::Wan, 1),
        TileKind::suited(Suit::Wan, 2),
        TileKind::suited(Suit::Wan, 3),
        TileKind::suited(Suit::Wan, 4),
        TileKind::suited(Suit::Wan, 5),
        TileKind::suited(Suit::Wan, 6),
        TileKind::suited(Suit::Wan, 7),
        TileKind::suited(Suit::Wan, 8),
        TileKind::suited(Suit::Tong, 2),
        TileKind::suited(Suit::Tong, 3),
        TileKind::suited(Suit::Tong, 4),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 5),
        TileKind::suited(Suit::Tong, 9),
    ];
    let hand = make_hand(&kinds);
    let input = TreeSearchInput {
        hand,
        drawn: Some(SeatTileId(13)),
        melds: Vec::new(),
        own: SeatRestrictions {
            missing_suit: Some(Suit::Tiao),
            ..Default::default()
        },
        scoring_context: base_scoring_context(),
        rule_features: rule_features.clone(),
        phase: Phase::Discard,
        offered: None,
        legal: vec![
            Action::Discard(SeatTileId(13)),
            Action::Discard(SeatTileId(0)),
        ],
    };

    let evals = bot.evaluate_actions(&input).unwrap();
    let d13 = evals
        .iter()
        .find(|e| e.action == Action::Discard(SeatTileId(13)))
        .unwrap();

    assert_eq!(d13.win_prob, ExactRatio::ZERO);
    assert!(d13.waits.is_empty());
    assert_eq!(
        d13.improving_copies, 0,
        "illegal completions below min_score_points must not count as improving_copies"
    );
    assert!(
        d13.expected_shanten_x100 >= 0,
        "illegal completions must not produce negative expected_shanten_x100 (got {})",
        d13.expected_shanten_x100
    );
}
