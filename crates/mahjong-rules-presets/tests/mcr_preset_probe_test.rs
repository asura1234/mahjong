use mahjong_rules_core::{classify_attempt, score_win, RulesetExt};
use mahjong_rules_presets::{hong_kong_qingzhang, mcr_144, mcr_botzone_136, taiwan_16};
use mahjong_types::{
    ActionKind, CompletedHand, DrawCause, EventId, Fact, Flower, Meld, MeldId, MeldKind,
    NativeAmount, Ruling, ScoringContext, SeatCount, SeatId, Suit, TileKind, WinInput, WinSource,
    Wind,
};

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn wind(w: Wind) -> TileKind {
    TileKind::Wind(w)
}

fn base_context(seat_wind: Wind, round_wind: Wind) -> ScoringContext {
    let winner = match seat_wind {
        Wind::East => SeatId::EAST,
        Wind::South => SeatId::SOUTH,
        Wind::West => SeatId::WEST,
        Wind::North => SeatId::NORTH,
    };
    ScoringContext {
        winner,
        dealer: SeatId::EAST,
        active_seats: SeatCount::Four.seats().collect(),
        starting_seat_count: SeatCount::Four,
        seat_wind,
        round_wind,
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
        drawable_tiles_remaining: Some(40),
        dealer_streak: 0,
        honba: 0,
        dora_indicators: vec![],
        ura_dora_indicators: vec![],
        wildcards: vec![],
        post_win_flips: vec![],
    }
}

fn open_chi(id: u16, suit: Suit, start: u8, from: SeatId) -> Meld {
    let tiles = vec![
        suited(suit, start),
        suited(suit, start + 1),
        suited(suit, start + 2),
    ];
    Meld {
        id: MeldId(id),
        kind: MeldKind::Chi,
        claimed_tile: Some(tiles[0]),
        tiles,
        from: Some(from),
        concealed: false,
    }
}

fn open_pong(id: u16, tile: TileKind, from: SeatId) -> Meld {
    Meld {
        id: MeldId(id),
        kind: MeldKind::Pong,
        claimed_tile: Some(tile),
        tiles: vec![tile; 3],
        from: Some(from),
        concealed: false,
    }
}

#[test]
fn mcr_pure_terminal_chows_retains_concealed_hand_and_single_wait() {
    let concealed = [1, 2, 3, 1, 2, 3, 7, 8, 9, 7, 8, 9, 5]
        .into_iter()
        .map(|r| suited(Suit::Wan, r))
        .collect();
    let input = WinInput {
        hand: CompletedHand {
            concealed,
            winning_tile: suited(Suit::Wan, 5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(10),
            from: SeatId::SOUTH,
        },
        context: base_context(Wind::East, Wind::East),
    };

    for preset in [mcr_144(), mcr_botzone_136()] {
        let resolved = preset.resolve(&[]).unwrap();
        let score = score_win(&resolved, &input).unwrap();
        let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
        assert!(
            names.contains(&"yi_se_shuang_long_hui"),
            "expected yi_se_shuang_long_hui in {names:?}"
        );
        assert!(
            names.contains(&"men_qing"),
            "concealed discard-win yi_se_shuang_long_hui in {} must not transitively exclude men_qing; got {names:?}",
            resolved.id
        );
        assert!(
            names.contains(&"dan_diao_jiang"),
            "single-wait yi_se_shuang_long_hui in {} must not transitively exclude dan_diao_jiang; got {names:?}",
            resolved.id
        );
    }
}

#[test]
fn mcr_big_three_winds_excludes_terminal_or_honor_pung_on_its_winds() {
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                suited(Suit::Tong, 2),
                suited(Suit::Tong, 3),
                suited(Suit::Tong, 4),
                suited(Suit::Tiao, 5),
            ],
            winning_tile: suited(Suit::Tiao, 5),
            melds: vec![
                open_pong(1, wind(Wind::East), SeatId::SOUTH),
                open_pong(2, wind(Wind::South), SeatId::WEST),
                open_pong(3, wind(Wind::West), SeatId::NORTH),
            ],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(12),
            from: SeatId::SOUTH,
        },
        context: base_context(Wind::East, Wind::East),
    };

    for preset in [mcr_144(), mcr_botzone_136()] {
        let resolved = preset.resolve(&[]).unwrap();
        let score = score_win(&resolved, &input).unwrap();
        let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
        assert!(
            names.contains(&"san_feng_ke"),
            "expected san_feng_ke in {names:?}"
        );
        assert!(
            !names.contains(&"yao_jiu_ke"),
            "san_feng_ke in {} should not double-count South/West wind pungs as yao_jiu_ke; got {names:?}",
            resolved.id
        );
    }
}

#[test]
fn hk_kong_replacement_does_not_stack_extra_self_draw_fan() {
    let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                suited(Suit::Tong, 6),
                suited(Suit::Tong, 6),
                suited(Suit::Tong, 6),
                suited(Suit::Tiao, 2),
                suited(Suit::Tiao, 3),
                suited(Suit::Tiao, 5),
                suited(Suit::Tiao, 5),
            ],
            winning_tile: suited(Suit::Tiao, 4),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::OpenKong,
                tiles: vec![suited(Suit::Wan, 7); 4],
                claimed_tile: Some(suited(Suit::Wan, 7)),
                from: Some(SeatId::WEST),
                concealed: false,
            }],
            flowers: vec![TileKind::Flower(Flower::Summer)],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(20),
            cause: DrawCause::KongReplacement(EventId(19)),
        },
        context: base_context(Wind::East, Wind::East),
    };

    let result = score_win(&hk, &input);
    assert!(
        result.is_err(),
        "0-fan open hand winning on kong replacement should total 2 fan (< 3 fan min), not pass with {:?}",
        result
    );
}

#[test]
fn hk_four_concealed_triplets_scores_eight_fan_instead_of_capping_at_ten() {
    let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 8),
                suited(Suit::Wan, 8),
                suited(Suit::Wan, 8),
                suited(Suit::Tong, 4),
                suited(Suit::Tong, 4),
                suited(Suit::Tong, 4),
                suited(Suit::Tiao, 6),
                suited(Suit::Tiao, 6),
                suited(Suit::Tiao, 6),
                suited(Suit::Tiao, 3),
            ],
            winning_tile: suited(Suit::Tiao, 3),
            melds: vec![],
            flowers: vec![TileKind::Flower(Flower::Summer)],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(30),
            from: SeatId::SOUTH,
        },
        context: base_context(Wind::East, Wind::East),
    };

    let score = score_win(&hk, &input).unwrap();
    let total_fan: u32 = score.patterns.iter().map(|p| p.fan).sum();
    assert_eq!(
        total_fan, 8,
        "bare si_an_ke ron should score 8 fan (64/share), got {total_fan} fan from {:?}",
        score.patterns
    );
    assert_eq!(score.native_gain, NativeAmount(128));
}

#[test]
fn taiwan_ping_hu_applies_when_robbing_added_kong() {
    let tw = taiwan_16().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 6),
                suited(Suit::Tong, 2),
                suited(Suit::Tong, 3),
                suited(Suit::Tong, 4),
                suited(Suit::Tiao, 4),
                suited(Suit::Tiao, 5),
                suited(Suit::Tong, 8),
                suited(Suit::Tong, 8),
            ],
            winning_tile: suited(Suit::Tiao, 3),
            melds: vec![open_chi(1, Suit::Wan, 7, SeatId::EAST)],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::RobKong {
            offer: EventId(40),
            from: SeatId::WEST,
        },
        context: base_context(Wind::South, Wind::East),
    };

    let score = score_win(&tw, &input).unwrap();
    let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
    assert!(
        names.contains(&"qiang_gang_hu"),
        "expected qiang_gang_hu in {names:?}"
    );
    assert!(
        names.contains(&"ping_hu"),
        "robbing an added kong with a valid open-wait all-sequences hand in taiwan-16 should award ping_hu; got {names:?}"
    );
}

#[test]
fn hk_small_four_winds_is_awarded() {
    let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                wind(Wind::North),
            ],
            winning_tile: wind(Wind::North),
            melds: vec![
                open_pong(1, wind(Wind::East), SeatId::EAST),
                open_pong(2, wind(Wind::South), SeatId::SOUTH),
                open_pong(3, wind(Wind::West), SeatId::WEST),
            ],
            flowers: vec![TileKind::Flower(Flower::Spring)],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(50),
            from: SeatId::WEST,
        },
        context: base_context(Wind::North, Wind::East),
    };

    let score = score_win(&hk, &input).unwrap();
    let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
    assert!(
        names.contains(&"xiao_si_xi"),
        "expected xiao_si_xi in hong-kong-qingzhang; got {names:?}"
    );
}

#[test]
fn mcr_hk_tw_presets_emit_canonical_ascii_violation_codes() {
    for preset in [
        mcr_144(),
        mcr_botzone_136(),
        hong_kong_qingzhang(),
        taiwan_16(),
    ] {
        let resolved = preset.resolve(&[]).unwrap();
        for (action, phase, expected) in [
            (ActionKind::Chi, Fact::DiscardResponse, "wrong_chi"),
            (ActionKind::Pong, Fact::OwnDiscardTurn, "wrong_pong"),
            (ActionKind::Kong, Fact::OwnDiscardTurn, "wrong_kong"),
            (ActionKind::Win, Fact::DiscardResponse, "false_win"),
            (ActionKind::EndTurn, Fact::OwnDiscardTurn, "missed_discard"),
        ] {
            let Ruling::Punishable(plan) = classify_attempt(&resolved, action, |f| *f == phase)
            else {
                panic!(
                    "expected punishable violation for {action:?} in {}",
                    resolved.id
                );
            };
            assert_eq!(plan.code.0.as_str(), expected);
        }
    }
}
