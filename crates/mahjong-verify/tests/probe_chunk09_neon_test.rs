use mahjong_rules_core::{
    count_roots, detect_wait_role, find_decompositions, matches_pattern, score_win, RulesetExt,
    WaitRole,
};
use mahjong_rules_presets::regional_china::nanchang;
use mahjong_types::*;

fn suited(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn nanchang_win_input(
    concealed: Vec<TileKind>,
    winning_tile: TileKind,
    wildcards: Vec<TileKind>,
) -> WinInput {
    WinInput {
        hand: CompletedHand {
            concealed,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(1),
            cause: DrawCause::Ordinary,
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
            dealer: SeatId(0),
            active_seats: vec![SeatId(0), SeatId(1), SeatId(2), SeatId(3)],
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::East,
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
            wildcards,
            post_win_flips: vec![],
        },
    }
}

#[test]
fn shi_san_lan_rejects_impossible_wildcard_hand_in_nanchang() {
    // 3m, 7m, 3p, 7p, 3s, 7s plus all 7 honors = 13 tiles.
    // Every honor is already used, and {3, 7} in each suit leaves zero ranks spaced >= 3 apart.
    // Adding a dynamic wildcard (1m) cannot form a legal 14-tile shi_san_lan hand.
    let concealed = vec![
        suited(Suit::Wan, 3),
        suited(Suit::Wan, 7),
        suited(Suit::Tong, 3),
        suited(Suit::Tong, 7),
        suited(Suit::Tiao, 3),
        suited(Suit::Tiao, 7),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::West),
        TileKind::Wind(Wind::North),
        TileKind::Dragon(Dragon::Red),
        TileKind::Dragon(Dragon::Green),
        TileKind::Dragon(Dragon::White),
    ];
    let wild = suited(Suit::Wan, 1);

    let rules = nanchang().resolve(&[]).unwrap();
    let input = nanchang_win_input(concealed, wild, vec![wild]);
    assert_eq!(
        score_win(&rules, &input),
        Err(ScoreError::InvalidHand),
        "nanchang score_win must reject impossible shi_san_lan with wildcard"
    );
}

#[test]
fn zi_shun_accepts_literal_honor_run_when_member_is_dynamic_wildcard_in_nanchang() {
    // Legal Nanchang hand containing literal honor sequence East + South + West,
    // when East happens to be the flipped dynamic wildcard.
    let concealed = vec![
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 3),
        suited(Suit::Tong, 4),
        suited(Suit::Tong, 5),
        suited(Suit::Tong, 6),
        suited(Suit::Tiao, 7),
        suited(Suit::Tiao, 8),
        suited(Suit::Tiao, 9),
        suited(Suit::Tong, 2),
        suited(Suit::Tong, 2),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::South),
    ];
    let winning = TileKind::Wind(Wind::West);
    let wild = TileKind::Wind(Wind::East);

    let rules = nanchang().resolve(&[]).unwrap();
    let input = nanchang_win_input(concealed, winning, vec![wild]);
    let res = score_win(&rules, &input);
    assert!(
        res.is_ok(),
        "nanchang score_win must accept literal East+South+West zi_shun when East is dynamic wildcard, got: {res:?}"
    );
}

#[test]
fn matches_pattern_gen_counts_declared_melds() {
    let pong_1m = Meld {
        id: MeldId(1),
        kind: MeldKind::Pong,
        tiles: vec![suited(Suit::Wan, 1); 3],
        claimed_tile: Some(suited(Suit::Wan, 1)),
        from: Some(SeatId(1)),
        concealed: false,
    };
    let concealed = vec![
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 3),
        suited(Suit::Tong, 4),
        suited(Suit::Tong, 5),
        suited(Suit::Tong, 6),
        suited(Suit::Tiao, 7),
        suited(Suit::Tiao, 8),
        suited(Suit::Tiao, 9),
        suited(Suit::Tong, 2),
        suited(Suit::Tong, 2),
    ];
    assert_eq!(count_roots(&concealed, std::slice::from_ref(&pong_1m)), 1);
    assert!(
        matches_pattern(
            &HandPattern::Custom("gen".into()),
            &concealed,
            &[pong_1m],
            &[],
            &[],
        ),
        "Custom(\"gen\") must recognize 4 copies of 1m spanning a declared Pong and concealed hand"
    );
}

#[test]
fn matches_pattern_custom_clean_flush_patterns_accept_honor_wildcard() {
    let red = TileKind::Dragon(Dragon::Red);

    // Pure triplets (qing_dui) in Wan with Red Dragon as wildcard for the 3rd 4m.
    let qing_dui_hand = vec![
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
        red,
        suited(Suit::Wan, 5),
        suited(Suit::Wan, 5),
    ];
    assert!(
        matches_pattern(
            &HandPattern::Custom("qing_dui".into()),
            &qing_dui_hand,
            &[],
            &[],
            &[red],
        ),
        "qing_dui must accept pure Wan triplets when honor wildcard substitutes for 4m"
    );

    // Pure seven pairs (qing_qi_dui) in Wan with Red Dragon as wildcard for the 2nd 4m.
    let qing_qi_dui_hand = vec![
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 1),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 2),
        suited(Suit::Wan, 3),
        suited(Suit::Wan, 3),
        suited(Suit::Wan, 5),
        suited(Suit::Wan, 5),
        suited(Suit::Wan, 7),
        suited(Suit::Wan, 7),
        suited(Suit::Wan, 9),
        suited(Suit::Wan, 9),
        suited(Suit::Wan, 4),
        red,
    ];
    assert!(
        matches_pattern(
            &HandPattern::Custom("qing_qi_dui".into()),
            &qing_qi_dui_hand,
            &[],
            &[],
            &[red],
        ),
        "qing_qi_dui must accept pure Wan seven pairs when honor wildcard substitutes for 4m"
    );

    // Pure flush (qing_yi_se) on a seven-pairs-only hand with Red Dragon as wildcard.
    assert!(
        matches_pattern(
            &HandPattern::Custom("qing_yi_se".into()),
            &qing_qi_dui_hand,
            &[],
            &[],
            &[red],
        ),
        "qing_yi_se must accept pure Wan seven-pairs hand with honor wildcard"
    );
}

#[test]
fn detect_wait_role_distinguishes_declared_meld_from_concealed_pair_wait() {
    let rules = nanchang().resolve(&[]).unwrap();
    let declared_chi = Meld {
        id: MeldId(1),
        kind: MeldKind::Chi,
        tiles: vec![
            suited(Suit::Wan, 1),
            suited(Suit::Wan, 2),
            suited(Suit::Wan, 3),
        ],
        claimed_tile: Some(suited(Suit::Wan, 2)),
        from: Some(SeatId(3)),
        concealed: false,
    };
    let concealed = vec![
        suited(Suit::Tong, 4),
        suited(Suit::Tong, 5),
        suited(Suit::Tong, 6),
        suited(Suit::Tiao, 7),
        suited(Suit::Tiao, 8),
        suited(Suit::Tiao, 9),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::East),
        suited(Suit::Wan, 2),
    ];
    let winning = suited(Suit::Wan, 2);
    let ds = find_decompositions(&rules, &concealed, winning, &[declared_chi], &[]);
    assert_eq!(ds.len(), 1);
    assert_eq!(
        detect_wait_role(&ds[0], winning),
        WaitRole::SingleWait,
        "winning on 2m to complete the concealed pair must not be classified as ClosedWait on the declared 1m-2m-3m chi"
    );
}
