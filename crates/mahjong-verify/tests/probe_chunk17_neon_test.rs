use mahjong_rules_core::resolve::{classify_attempt, RulesetExt};
use mahjong_rules_core::score_win;
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn base_context(winner: SeatId, dealer: SeatId) -> ScoringContext {
    ScoringContext {
        dealer_streak: 0,
        honba: 0,
        ippatsu_eligible: false,
        dealer_opening_hand: false,
        first_uninterrupted_draw: false,
        direct_kong_supplier: None,
        visible_copies_of_winning_tile: 0,
        wait_count: 0,
        nine_gates_true_wait: false,
        drawable_tiles_remaining: None,
        winner,
        dealer,
        active_seats: SeatCount::Four.seats().collect(),
        starting_seat_count: SeatCount::Four,
        seat_wind: Wind::ALL[winner.offset_from(dealer, SeatCount::Four) as usize],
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
    }
}

fn chicken_hand_13() -> Vec<TileKind> {
    vec![
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 3),
        suited(Suit::Tong, 4),
        suited(Suit::Tong, 5),
        suited(Suit::Tong, 6),
        suited(Suit::Tiao, 7),
        suited(Suit::Tiao, 8),
        suited(Suit::Tiao, 9),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 2),
        suited(Suit::Tiao, 5),
    ]
}

#[test]
fn jipinghu_last_discard_does_not_award_last_draw_three_fan() {
    let resolved = preset_by_id("guangdong-jipinghu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let mut context = base_context(SeatId(1), SeatId(0));
    context.is_last_wall_tile = true;
    context.is_last_discard = true;

    let mut input = WinInput {
        hand: CompletedHand {
            concealed: chicken_hand_13(),
            winning_tile: suited(Suit::Tiao, 5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId(0),
        },
        context,
    };

    let score = score_win(&resolved, &input).expect("ji_hu discard win should score");
    assert!(
        !score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "hai_di"),
        "last-discard ron must not receive last-draw hai_di 3-fan bonus, got patterns: {:?}",
        score.patterns
    );
    assert_eq!(
        score.native_gain,
        NativeAmount(1),
        "0-fan ji_hu ron on last discard should pay 2^0 = 1, not 2^3 = 8"
    );
    input.source = WinSource::SelfDraw {
        draw: EventId(1),
        cause: DrawCause::Ordinary,
    };
    input.context.is_last_discard = false;
    let score = score_win(&resolved, &input).unwrap();
    assert_eq!(score.native_gain, NativeAmount(24));
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "hai_di"));
}

#[test]
fn tuidaohu_tian_hu_is_scorable_on_dealer_opening_win() {
    let resolved = preset_by_id("guangdong-tuidaohu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let mut context = base_context(SeatId(0), SeatId(0));
    context.dealer_opening_hand = true;
    let mut input = WinInput {
        hand: CompletedHand {
            concealed: chicken_hand_13(),
            winning_tile: suited(Suit::Tiao, 5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(1),
            cause: DrawCause::Ordinary,
        },
        context,
    };

    let score = score_win(&resolved, &input)
        .expect("guangdong-tuidaohu lists tian_hu so dealer opening win must be eligible");
    assert!(
        score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "tian_hu"),
        "expected tian_hu pattern, got {:?}",
        score.patterns
    );
    assert_eq!(
        score.native_gain,
        NativeAmount(6),
        "tian_hu da_hu should double 3x1 share to 6"
    );
    input.context.dealer_opening_hand = false;
    assert_eq!(
        score_win(&resolved, &input).unwrap().native_gain,
        NativeAmount(3)
    );
}

#[test]
fn guangdong_100_wildcard_calls_matches_engine_selected_wildcard_fact() {
    let resolved = preset_by_id("guangdong-100").unwrap().resolve(&[]).unwrap();
    let ruling = classify_attempt(&resolved, ActionKind::Pong, |fact| {
        matches!(
            fact,
            Fact::DiscardResponse | Fact::HasPairForOffered | Fact::MayClaim
        ) || matches!(fact, Fact::Custom { name, .. } if name == "selected_wildcard")
    });
    assert!(
        matches!(ruling, Ruling::Impossible(BlockReason::RestrictedBy(_))),
        "guangdong-100 wildcard_calls should restrict Pong when engine reports selected_wildcard, got {:?}",
        ruling
    );
}

#[test]
fn guangdong_robbery_charges_the_promoter_only_three_shares() {
    for id in [
        "guangdong-tuidaohu",
        "guangdong-100",
        "guangdong-huizhou",
        "guangdong-hongzhong-wang",
    ] {
        let rules = preset_by_id(id).unwrap().resolve(&[]).unwrap();
        let input = WinInput {
            hand: CompletedHand {
                concealed: [1, 2, 3, 4, 5, 6, 7, 8, 9]
                    .map(|n| suited(Suit::Tong, n))
                    .into_iter()
                    .chain([1, 2, 3, 5].map(|n| suited(Suit::Tiao, n)))
                    .collect(),
                winning_tile: suited(Suit::Tiao, 5),
                melds: vec![],
                flowers: vec![],
                animals: vec![],
            },
            source: WinSource::RobKong {
                offer: EventId(7),
                from: SeatId::WEST,
            },
            context: base_context(SeatId::EAST, SeatId::EAST),
        };
        let score = score_win(&rules, &input).unwrap();
        assert_eq!(score.native_gain, NativeAmount(3), "{id}");
        let transfers = mahjong_rules_core::compute_win_transfers(&rules, &input, &score);
        assert_eq!(transfers.len(), 1);
        assert_eq!(transfers[0].from, Account::Seat(SeatId::WEST));
        assert_eq!(transfers[0].native, ExactRatio::from_int(3));
    }
}
