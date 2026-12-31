use mahjong_rules_core::{score_win, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::Suited {
        suit,
        rank,
        red: false,
    }
}

fn huizhou_win_input(post_win_flips: Vec<TileKind>) -> WinInput {
    // Valid chicken hand (4 sets + 1 pair): 123m 456m 789p 234s 55s
    let concealed = vec![
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 3),
        suited(Suit::Wan, 4),
        suited(Suit::Wan, 5),
        suited(Suit::Wan, 6),
        suited(Suit::Tong, 7),
        suited(Suit::Tong, 8),
        suited(Suit::Tong, 9),
        suited(Suit::Tiao, 2),
        suited(Suit::Tiao, 3),
        suited(Suit::Tiao, 4),
        suited(Suit::Tiao, 5),
    ];
    let winning_tile = suited(Suit::Tiao, 5);
    WinInput {
        hand: CompletedHand {
            concealed,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(20),
            cause: DrawCause::Ordinary,
        },
        context: ScoringContext {
            winner: SeatId::WEST,
            dealer: SeatId::EAST,
            active_seats: vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH],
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
            post_win_flips,
        },
    }
}

#[test]
fn guangdong_huizhou_horse_flower_order_matches_meilanzhuju_spec() {
    let ruleset = preset_by_id("guangdong-huizhou")
        .expect("guangdong-huizhou preset")
        .resolve(&[])
        .expect("resolve guangdong-huizhou");

    // Per docs/product/rulesets.md:415:
    // "Map 东南西北中发白 to 1–7, 春夏秋冬 and 梅兰竹菊 to 1–4. A hit maps to the winner, multiplier = 1 + hits."
    // With East as dealer (rank 1), West is rank 3 (offset 2).
    // Under 梅(1) 兰(2) 竹(3) 菊(4), Bamboo (竹) = 3 must hit West (multiplier = 2 -> 3 * 2 = 6),
    // and Chrysanthemum (菊) = 4 must miss West (multiplier = 1 -> 3 * 1 = 3).
    let bamboo_score = score_win(
        &ruleset,
        &huizhou_win_input(vec![TileKind::Flower(Flower::Bamboo)]),
    )
    .expect("score with Bamboo horse");
    assert_eq!(
        bamboo_score.native_gain,
        NativeAmount(6),
        "Bamboo (竹) should map to rank 3 (West) under 梅兰竹菊 and double the 3-point self-draw to 6"
    );

    let chrysanthemum_score = score_win(
        &ruleset,
        &huizhou_win_input(vec![TileKind::Flower(Flower::Chrysanthemum)]),
    )
    .expect("score with Chrysanthemum horse");
    assert_eq!(
        chrysanthemum_score.native_gain,
        NativeAmount(3),
        "Chrysanthemum (菊) should map to rank 4 (North) under 梅兰竹菊 and not hit West"
    );
}
