use mahjong_rules_core::resolve::classify_attempt;
use mahjong_rules_core::{resolve_ruleset, score_win};
use mahjong_rules_presets::sichuan::{
    sichuan_hongzhong, sichuan_xueliu, sichuan_xuezhan, xueliu_continuation_changes,
};
use mahjong_types::{
    ActionKind, CompletedHand, DrawCause, EventId, Fact, NativeAmount, PaymentTiming, Recovery,
    Ruling, ScoringContext, SeatCount, SeatId, SelfDrawPaymentRule, SettlementRule, Suit, TileKind,
    WinInput, WinSource, Wind,
};

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn plain_ping_hu_hand() -> CompletedHand {
    CompletedHand {
        concealed: vec![
            suited(Suit::Wan, 1),
            suited(Suit::Wan, 2),
            suited(Suit::Wan, 3),
            suited(Suit::Wan, 4),
            suited(Suit::Wan, 5),
            suited(Suit::Wan, 6),
            suited(Suit::Wan, 7),
            suited(Suit::Wan, 8),
            suited(Suit::Wan, 9),
            suited(Suit::Tong, 2),
            suited(Suit::Tong, 3),
            suited(Suit::Tong, 4),
            suited(Suit::Tong, 5),
        ],
        winning_tile: suited(Suit::Tong, 5),
        melds: vec![],
        flowers: vec![],
        animals: vec![],
    }
}

fn base_context(winner: SeatId, dealer: SeatId) -> ScoringContext {
    ScoringContext {
        winner,
        dealer,
        active_seats: vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH],
        starting_seat_count: SeatCount::Four,
        seat_wind: Wind::East,
        round_wind: Wind::East,
        missing_suit: Some(Suit::Tiao),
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

#[test]
fn sichuan_presets_score_tian_hu_and_di_hu_opening_wins_at_base_8() {
    for preset in [sichuan_xuezhan(), sichuan_xueliu(), sichuan_hongzhong()] {
        let resolved = resolve_ruleset(&preset, &[]).expect("sichuan preset must resolve");

        for (winner, name) in [(SeatId::EAST, "tian_hu"), (SeatId::SOUTH, "di_hu")] {
            let mut input = WinInput {
                hand: plain_ping_hu_hand(),
                source: WinSource::SelfDraw {
                    draw: EventId(1),
                    cause: DrawCause::Ordinary,
                },
                context: base_context(winner, SeatId::EAST),
            };
            input.context.seat_wind = Wind::ALL[winner.index()];
            let later = score_win(&resolved, &input).unwrap();
            assert!(!later
                .patterns
                .iter()
                .any(|p| matches!(p.pattern.as_str(), "tian_hu" | "di_hu" | "zi_mo")));
            input.context.dealer_opening_hand = winner == SeatId::EAST;
            input.context.first_uninterrupted_draw = winner != SeatId::EAST;
            let score = score_win(&resolved, &input).unwrap();
            assert!(score
                .patterns
                .iter()
                .any(|p| p.pattern.as_str() == name && p.qualifying && p.fan == 3));
            assert_eq!(
                score.native_gain,
                NativeAmount(27),
                "{name} in {}",
                preset.id
            );
        }
    }
}

#[test]
fn xueliu_continuation_changes_matches_xueliu_features_and_cha_hua_zhu() {
    let swapped = resolve_ruleset(&sichuan_xuezhan(), &xueliu_continuation_changes())
        .expect("xuezhan + xueliu_continuation_changes must resolve");
    let direct = resolve_ruleset(&sichuan_xueliu(), &[]).expect("sichuan_xueliu must resolve");

    let swapped_trigger = swapped.payments.settlement_rules.iter().find_map(|r| {
        if let SettlementRule::ChaHuaZhu {
            trigger_on_third_winner,
            ..
        } = r
        {
            Some(*trigger_on_third_winner)
        } else {
            None
        }
    });
    let direct_trigger = direct.payments.settlement_rules.iter().find_map(|r| {
        if let SettlementRule::ChaHuaZhu {
            trigger_on_third_winner,
            ..
        } = r
        {
            Some(*trigger_on_third_winner)
        } else {
            None
        }
    });

    assert_eq!(direct_trigger, Some(false));
    assert_eq!(
        swapped_trigger, direct_trigger,
        "xueliu_continuation_changes left ChaHuaZhu.trigger_on_third_winner={swapped_trigger:?}, diverging from sichuan_xueliu ({direct_trigger:?})"
    );
    assert_eq!(
        swapped.features(),
        direct.features(),
        "xueliu_continuation_changes canonical RuleFeatures diverged from sichuan_xueliu"
    );
}

#[test]
fn sichuan_rule_features_declare_add_base_self_draw_and_missed_win_pass_blocking() {
    let resolved = resolve_ruleset(&sichuan_xuezhan(), &[]).expect("sichuan_xuezhan must resolve");
    let features = resolved.features();

    assert_eq!(
        features.self_draw_payment,
        SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(1)),
        "sichuan_xuezhan RuleFeatures.self_draw_payment is {:?}, contradicting rulesets.md 自摸加底 (+1 base)",
        features.self_draw_payment
    );
    assert!(
        features.claim_priority.missed_win_pass_blocks_until_next_turn,
        "sichuan_xuezhan RuleFeatures.claim_priority.missed_win_pass_blocks_until_next_turn is false, contradicting rulesets.md"
    );
}

#[test]
fn sichuan_classify_attempt_enforces_missing_suit_calls_and_practice_penalties() {
    let resolved = resolve_ruleset(&sichuan_xuezhan(), &[]).expect("sichuan_xuezhan must resolve");

    // 1. Attempting Pong on a declared missing-suit tile must be restricted by ding_que.
    let pong_missing = classify_attempt(&resolved, ActionKind::Pong, |f| {
        matches!(
            f,
            Fact::DiscardResponse
                | Fact::HasPairForOffered
                | Fact::MayClaim
                | Fact::TileIsMissingSuit
        )
    });
    assert!(
        matches!(pong_missing, Ruling::Impossible(_)),
        "classify_attempt allowed Pong on a missing-suit tile: {pong_missing:?}"
    );

    // 2. Attempting Win while owing a draw must be Impossible, not Punishable(AtResolution, ForfeitClaim).
    let win_on_draw = classify_attempt(&resolved, ActionKind::Win, |f| {
        matches!(f, Fact::OwnDrawTurn)
    });
    assert!(
        matches!(win_on_draw, Ruling::Impossible(_)),
        "classify_attempt classified Win during OwnDrawTurn as {win_on_draw:?} instead of Impossible"
    );

    // 3. False Win while owing a discard must charge Now and RetrySameObligation, not AtResolution/ForfeitClaim.
    let false_self_win = classify_attempt(&resolved, ActionKind::Win, |f| {
        matches!(f, Fact::OwnDiscardTurn)
    });
    match false_self_win {
        Ruling::Punishable(plan) => {
            assert_eq!(plan.penalty.timing, PaymentTiming::Now);
            assert_eq!(plan.recovery, Recovery::RetrySameObligation);
        }
        other => panic!("expected Punishable for false Win on OwnDiscardTurn, got {other:?}"),
    }
}

#[test]
fn missing_suit_kongs_are_restricted_without_fining_legal_kongs() {
    let r = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    for facts in [
        vec![Fact::OwnDiscardTurn, Fact::HasConcealedKong],
        vec![Fact::OwnDiscardTurn, Fact::HasAddedKong],
        vec![
            Fact::DiscardResponse,
            Fact::HasTripletForOffered,
            Fact::MayClaim,
        ],
    ] {
        assert_eq!(
            classify_attempt(&r, ActionKind::Kong, |f| facts.contains(f)),
            Ruling::Legal
        );
        assert!(matches!(
            classify_attempt(&r, ActionKind::Kong, |f| facts.contains(f)
                || *f == Fact::TileIsMissingSuit),
            Ruling::Impossible(_)
        ));
    }
}

#[test]
fn seven_pair_bases_do_not_count_the_quad_twice() {
    let mut r = resolve_ruleset(&sichuan_xuezhan(), &[]).unwrap();
    r.scoring.max_fan = None;
    for (wan, tong, name, expected_fan, roots) in [
        ("11223344556677", "", "qing_qi_dui", 3, 0),
        ("11112233", "445566", "long_qi_dui", 2, 1),
        ("11112233445566", "", "qing_long_qi_dui", 3, 1),
    ] {
        let mut hand = plain_ping_hu_hand();
        hand.concealed = [(wan, Suit::Wan), (tong, Suit::Tong)]
            .into_iter()
            .flat_map(|(digits, suit)| digits.bytes().map(move |digit| suited(suit, digit - b'0')))
            .collect();
        hand.winning_tile = hand.concealed.pop().unwrap();
        let i = WinInput {
            hand,
            source: WinSource::Discard {
                discard: EventId(7),
                from: SeatId::SOUTH,
            },
            context: base_context(SeatId::EAST, SeatId::EAST),
        };
        let score = score_win(&r, &i).unwrap();
        assert_eq!(score.native_gain, NativeAmount(1 << (expected_fan + roots)));
        assert!(score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == name && p.fan == expected_fan && p.qualifying));
        assert_eq!(
            score
                .patterns
                .iter()
                .filter(|p| p.pattern.as_str() == "gen")
                .map(|p| p.fan)
                .sum::<u32>(),
            roots
        );
    }
}
