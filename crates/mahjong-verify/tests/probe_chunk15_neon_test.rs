use mahjong_rules_core::{score_win, RulesetExt};
use mahjong_rules_presets::{hong_kong_qingzhang, taiwan_16};
use mahjong_types::{
    CompletedHand, DrawCause, EventId, Flower, NativeAmount, ScoringContext, SeatCount, SeatId,
    Suit, TileKind, WinInput, WinSource, Wind,
};

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn all_eight_flowers() -> Vec<TileKind> {
    Flower::STANDARD_EIGHT
        .into_iter()
        .map(TileKind::Flower)
        .collect()
}

fn base_context(winner: SeatId) -> ScoringContext {
    ScoringContext {
        winner,
        dealer: SeatId::EAST,
        round_wind: Wind::East,
        seat_wind: Wind::South,
        starting_seat_count: SeatCount::Four,
        active_seats: SeatCount::Four.seats().collect(),
        missing_suit: None,
        declared: vec![],
        wildcards: vec![],
        dora_indicators: vec![],
        ura_dora_indicators: vec![],
        post_win_flips: vec![],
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
    }
}

#[test]
fn hong_kong_ordinary_win_after_replacing_eighth_flower_does_not_score_da_hua_hu() {
    let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            // 123m 456m 123p 789s + 9p9p (ordinary 4-sets-and-pair hand, open or closed)
            concealed: vec![
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 6),
                suited(Suit::Tong, 1),
                suited(Suit::Tong, 2),
                suited(Suit::Tong, 3),
                suited(Suit::Tiao, 7),
                suited(Suit::Tiao, 8),
                suited(Suit::Tiao, 9),
                suited(Suit::Tong, 9),
            ],
            winning_tile: suited(Suit::Tong, 9),
            melds: vec![],
            flowers: all_eight_flowers(),
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::WEST,
        },
        context: base_context(SeatId::SOUTH),
    };

    let score = score_win(&hk, &input).expect("ordinary hand with 8 exposed flowers should score");
    let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
    assert!(
        !names.contains(&"da_hua_hu"),
        "ordinary discard win after replacing the 8th flower must not score da_hua_hu; got patterns={names:?}, native_gain={:?}",
        score.native_gain
    );
    assert!(
        names.contains(&"ping_hu"),
        "ordinary discard win should keep its ordinary patterns; got {names:?}"
    );
    // ping_hu(1) + men_qing(1) + zheng_hua(2) + four_seasons(2) + four_plants(2) = 8 fan -> 64 share -> 128 on ron
    assert_eq!(score.native_gain, NativeAmount(128));
}

#[test]
fn taiwan_ordinary_win_with_eight_exposed_flowers_does_not_score_ba_xian_guo_hai() {
    let tw = taiwan_16().resolve(&[]).unwrap();
    let input = WinInput {
        hand: CompletedHand {
            // 5 triplets + pair all in Wan: 111m 222m 333m 444m 555m + 9m9m
            concealed: vec![
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 9),
            ],
            winning_tile: suited(Suit::Wan, 9),
            melds: vec![],
            flowers: all_eight_flowers(),
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: SeatId::WEST,
        },
        context: base_context(SeatId::SOUTH),
    };

    let score =
        score_win(&tw, &input).expect("ordinary Taiwan 16 hand with 8 flowers should score");
    let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
    assert!(
        !names.contains(&"ba_xian_guo_hai"),
        "ordinary 5-set discard win must not be replaced by ba_xian_guo_hai; got patterns={names:?}, native_gain={:?}",
        score.native_gain
    );
    assert!(
        names.contains(&"qing_yi_se"),
        "ordinary 5-set win should preserve qing_yi_se and other ordinary awards; got {names:?}"
    );
}

#[test]
fn kong_replacement_on_last_tile_does_not_stack_hai_di_lao_yue() {
    let hk = hong_kong_qingzhang().resolve(&[]).unwrap();
    let mut ctx = base_context(SeatId::SOUTH);
    ctx.is_last_wall_tile = true;

    let mut input = WinInput {
        hand: CompletedHand {
            // 123m 456m 123p 789s + 9p9p
            concealed: vec![
                suited(Suit::Wan, 1),
                suited(Suit::Wan, 2),
                suited(Suit::Wan, 3),
                suited(Suit::Wan, 4),
                suited(Suit::Wan, 5),
                suited(Suit::Wan, 6),
                suited(Suit::Tong, 1),
                suited(Suit::Tong, 2),
                suited(Suit::Tong, 3),
                suited(Suit::Tiao, 7),
                suited(Suit::Tiao, 8),
                suited(Suit::Tiao, 9),
                suited(Suit::Tong, 9),
            ],
            winning_tile: suited(Suit::Tong, 9),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(10),
            cause: DrawCause::KongReplacement(EventId(9)),
        },
        context: ctx,
    };

    let score = score_win(&hk, &input).expect("kong replacement win should score");
    let names: Vec<&str> = score.patterns.iter().map(|p| p.pattern.as_str()).collect();
    assert!(
        names.contains(&"gang_shang_hua"),
        "expected gang_shang_hua; got {names:?}"
    );
    assert!(
        !names.contains(&"hai_di_lao_yue"),
        "kong replacement draw on last wall tile must not bypass patterns.rs !kong_draw() and stack hai_di_lao_yue; got {names:?}"
    );

    let tw = taiwan_16().resolve(&[]).unwrap();
    input
        .hand
        .concealed
        .extend([4, 5, 6].map(|rank| suited(Suit::Tong, rank)));
    let score = score_win(&tw, &input).unwrap();
    assert!(score
        .patterns
        .iter()
        .any(|a| a.pattern.as_str() == "gang_shang_hua"));
    assert!(!score
        .patterns
        .iter()
        .any(|a| a.pattern.as_str() == "hai_di_lao_yue"));
    input.source = WinSource::SelfDraw {
        draw: EventId(10),
        cause: DrawCause::Ordinary,
    };
    let ordinary = score_win(&tw, &input).unwrap();
    assert!(ordinary
        .patterns
        .iter()
        .any(|a| a.pattern.as_str() == "hai_di_lao_yue"));
}
