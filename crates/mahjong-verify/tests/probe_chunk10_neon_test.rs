use mahjong_rules_core::{find_decompositions, shanten, winning_tiles, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

fn rules(id: &str) -> ResolvedRuleset {
    preset_by_id(id).unwrap().resolve(&[]).unwrap()
}

fn suited(suit: Suit, ranks: &str) -> Vec<TileKind> {
    ranks
        .chars()
        .map(|c| TileKind::suited(suit, c.to_digit(10).unwrap() as u8))
        .collect()
}

fn meld(kind: MeldKind, tiles: Vec<TileKind>) -> Meld {
    Meld {
        id: MeldId(0),
        tiles,
        kind,
        claimed_tile: None,
        from: Some(SeatId::SOUTH),
        concealed: false,
    }
}

#[test]
fn all_of_shape_distance_does_not_report_ready_on_non_flush_14_tile_hand() {
    let r = rules("wuhan-hongzhong-gang");
    let mut hand = suited(Wan, "12399");
    hand.extend(suited(Tong, "456"));
    hand.extend(suited(Tiao, "789111"));
    assert_eq!(hand.len(), 14);
    assert!(find_decompositions(&r, &hand[..13], hand[13], &[], &[]).is_empty());
    for drop_idx in 0..hand.len() {
        let mut rem = hand.clone();
        rem.remove(drop_idx);
        assert!(
            winning_tiles(&r, &rem, &[], &[], None, None).is_empty(),
            "discarding index {drop_idx} should not be tenpai"
        );
    }
    assert!(
        shanten(&r, &hand, &[], None) >= 1,
        "14-tile hand with no win and no tenpai discard must have shanten >= 1, got {}",
        shanten(&r, &hand, &[], None)
    );
}

#[test]
fn zi_shun_complete_and_tenpai_hands_report_negative_one_and_zero_shanten() {
    let r = rules("nanchang");
    let mut hand = vec![
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::West),
        TileKind::Dragon(Dragon::Red),
        TileKind::Dragon(Dragon::Green),
        TileKind::Dragon(Dragon::White),
    ];
    hand.extend(suited(Wan, "123"));
    hand.extend(suited(Tong, "456"));
    hand.extend(suited(Tiao, "77"));
    assert_eq!(hand.len(), 14);
    assert!(
        !find_decompositions(&r, &hand[..13], hand[13], &[], &[]).is_empty(),
        "zi_shun 14-tile hand must decompose as a legal win"
    );
    assert!(
        winning_tiles(&r, &hand[..13], &[], &[], None, None).contains(&TileKind::suited(Tiao, 7)),
        "zi_shun 13-tile hand must wait on 7s"
    );
    assert_eq!(shanten(&r, &hand, &[], None), -1);
    assert_eq!(shanten(&r, &hand[..13], &[], None), 0);
}

#[test]
fn four_of_a_kind_split_across_meld_and_concealed_is_not_tenpai() {
    let r = rules("riichi-wrc-2025");
    let one_m = TileKind::suited(Wan, 1);
    let melds = [meld(MeldKind::Pong, vec![one_m; 3])];
    let mut concealed = vec![one_m];
    concealed.extend(suited(Tong, "456"));
    concealed.extend(suited(Tiao, "789234"));
    assert_eq!(concealed.len(), 10);
    assert!(
        winning_tiles(&r, &concealed, &melds, &[], None, None).is_empty(),
        "all four copies of 1m are held across meld and concealed"
    );
    assert!(
        shanten(&r, &concealed, &melds, None) >= 1,
        "hand with zero winning tiles must not report shanten <= 0, got {}",
        shanten(&r, &concealed, &melds, None)
    );
}

#[test]
fn fourth_copy_of_honor_after_triplet_does_not_reduce_shanten() {
    let r = rules("riichi-wrc-2025");
    let concealed = vec![
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::East),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::South),
        TileKind::Wind(Wind::West),
        TileKind::Wind(Wind::West),
        TileKind::Wind(Wind::West),
        TileKind::Wind(Wind::North),
        TileKind::Wind(Wind::North),
    ];
    assert_eq!(concealed.len(), 13);
    // 3 triplets + pair = 11 tiles; 4th E and 4th S cannot start a 4th set (honors have no sequences
    // and no 5th copy exists). Needs 3 copies of another tile => 2 draws to tenpai => shanten 2.
    assert_eq!(shanten(&r, &concealed, &[], None), 2);
}

#[test]
fn constrained_wildcard_14_tile_hand_without_tenpai_discard_is_not_zero_shanten() {
    let mut r = rules("riichi-wrc-2025");
    let j = TileKind::Joker(JokerSlot::General);
    r.setup.wildcards.push(WildcardConfig {
        wildcards: vec![j],
        constraint: WildcardConstraint::HonorOnly,
        dynamic_indicator: None,
        max_per_hand: None,
        no_wildcard_bonus_fan: None,
    });
    let mut hand = suited(Wan, "123456789");
    hand.extend(suited(Tong, "15"));
    hand.extend(suited(Tiao, "9"));
    hand.push(j);
    hand.push(j);
    assert_eq!(hand.len(), 14);
    assert!(find_decompositions(&r, &hand[..13], hand[13], &[], &[]).is_empty());
    for drop_idx in 0..hand.len() {
        let mut rem = hand.clone();
        rem.remove(drop_idx);
        assert!(
            winning_tiles(&r, &rem, &[], &[], None, None).is_empty(),
            "discarding index {drop_idx} should not be tenpai"
        );
    }
    assert!(
        shanten(&r, &hand, &[], None) >= 1,
        "14-tile hand with HonorOnly wildcards and no tenpai discard must have shanten >= 1, got {}",
        shanten(&r, &hand, &[], None)
    );
}

#[test]
fn all_honors_distance_rejects_suited_declared_melds() {
    let mut r = rules("riichi-wrc-2025");
    r.winning.accepted_shapes = vec![HandPattern::AllHonors];
    let melds = [
        meld(MeldKind::Chi, suited(Wan, "123")),
        meld(MeldKind::Chi, suited(Tong, "456")),
        meld(MeldKind::Chi, suited(Tiao, "789")),
        meld(MeldKind::Pong, suited(Wan, "222")),
    ];
    let concealed = vec![TileKind::Wind(Wind::East), TileKind::Wind(Wind::South)];
    assert!(find_decompositions(&r, &concealed[..1], concealed[1], &melds, &[]).is_empty());
    assert!(winning_tiles(&r, &concealed[..1], &melds, &[], None, None).is_empty());
    assert_eq!(shanten(&r, &concealed, &melds, None), 99);
}

#[test]
fn a_single_called_fly_can_complete_a_chi_but_two_cannot() {
    let r = rules("malaysia-3p");
    let fly = TileKind::Joker(JokerSlot::General);
    let mut chi = meld(
        MeldKind::Chi,
        vec![TileKind::suited(Tong, 2), TileKind::suited(Tong, 3), fly],
    );
    let hand = suited(Tong, "4567891119");
    assert_eq!(shanten(&r, &hand, std::slice::from_ref(&chi), None), 0);
    chi.tiles[0] = fly;
    assert_eq!(shanten(&r, &hand, &[chi], None), 99);
}

#[test]
fn multiple_vietnamese_slots_must_fit_their_own_groups() {
    let r = rules("vietnam-160");
    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    let mut hand = suited(Wan, "123456");
    hand.extend(suited(Tong, "12"));
    hand.extend(suited(Tiao, "789"));
    hand.extend([TileKind::Dragon(Dragon::Green), joker(1), joker(5)]);
    assert_eq!(shanten(&r, &hand, &[], None), -1);
    hand[13] = joker(6);
    assert!(shanten(&r, &hand, &[], None) >= 0);
}

#[test]
fn honor_quad_with_wildcard_still_reports_tenpai_and_win() {
    let r = rules("malaysia-3p");
    let east = TileKind::Wind(Wind::East);
    let south = TileKind::Wind(Wind::South);
    let fly = TileKind::Joker(JokerSlot::General);

    // 13-tile tenpai: 4xE + 123p + 456p + 77p + 1xFly (wildcard).
    // Drawing 7p forms Triplet(E) + Pair(E + Fly) + 123p + 456p + 777p.
    let mut tenpai = vec![east, east, east, east, fly];
    tenpai.extend(suited(Tong, "12345677"));
    assert_eq!(tenpai.len(), 13);
    assert!(
        winning_tiles(&r, &tenpai, &[], &[], None, None).contains(&TileKind::suited(Tong, 7)),
        "13-tile honor-quad + wildcard hand must wait on 7p"
    );
    assert_eq!(
        shanten(&r, &tenpai, &[], None),
        0,
        "13-tile tenpai hand with honor quad and wildcard must report shanten 0"
    );

    // 14-tile complete win: 4xE + 4xS + 123p + 3xFly (wildcards).
    // Forms Triplet(E) + Triplet(E + 2 Fly) + Triplet(S) + Pair(S + Fly) + 123p.
    let mut win = vec![
        east, east, east, east, south, south, south, south, fly, fly, fly,
    ];
    win.extend(suited(Tong, "123"));
    assert_eq!(win.len(), 14);
    assert!(
        !find_decompositions(&r, &win[..13], win[13], &[], &[]).is_empty(),
        "14-tile honor-quad + wildcard hand must decompose as a legal win"
    );
    assert_eq!(
        shanten(&r, &win, &[], None),
        -1,
        "14-tile winning hand with honor quads and wildcards must report shanten -1"
    );
}

#[test]
fn negated_yao_jiu_with_honor_only_jokers_matches_exact_solver() {
    let mut r = rules("vietnam-160");
    r.winning.accepted_shapes = vec![HandPattern::Not(Box::new(HandPattern::Custom(
        "yao_jiu".into(),
    )))];
    let dragon_joker = TileKind::Joker(JokerSlot::Specific(5));
    let wind_joker = TileKind::Joker(JokerSlot::Specific(6));

    // 13-tile hand: 11 simples + 2 HonorOnly jokers (len == start == 13).
    let mut tenpai = suited(Wan, "2345678");
    tenpai.extend(suited(Tong, "2345"));
    tenpai.extend([dragon_joker, wind_joker]);
    assert_eq!(tenpai.len(), usize::from(r.setup.starting_hand_size));

    let waits = winning_tiles(&r, &tenpai, &[], &[], None, None);
    assert!(
        !waits.is_empty(),
        "13-tile hand with simples and HonorOnly jokers has live waits under solver"
    );
    assert_eq!(
        shanten(&r, &tenpai, &[], None),
        0,
        "hand with live winning_tiles must report shanten 0"
    );

    let mut win = tenpai;
    win.push(waits[0]);
    assert!(
        !find_decompositions(&r, &win[..win.len() - 1], *win.last().unwrap(), &[], &[]).is_empty(),
        "14-tile hand must decompose as a legal win under solver"
    );
    assert_eq!(
        shanten(&r, &win, &[], None),
        -1,
        "complete winning hand must report shanten -1"
    );
}

#[test]
fn standalone_negated_yao_jiu_counts_printed_honor_wildcards_as_removals() {
    use mahjong_rules_core::{shanten_with_wildcards, winning_tiles_with_wildcards};

    let mut r = rules("riichi-wrc-2025");
    r.winning.accepted_shapes = vec![HandPattern::Not(Box::new(HandPattern::Custom(
        "yao_jiu".into(),
    )))];
    let east = TileKind::Wind(Wind::East);
    let dynamic = [east];

    // 13-tile hand: 11 simples + 2 dynamic East wildcards.
    // Standalone Not(yao_jiu) inspects printed tiles, so both Easts must be discarded.
    let mut hand = suited(Wan, "2345678");
    hand.extend(suited(Tong, "2345"));
    hand.extend([east, east]);
    assert_eq!(hand.len(), 13);
    assert!(winning_tiles_with_wildcards(&r, &hand, &[], &[], None, None, &dynamic).is_empty());

    // Replacing only one East still leaves a printed honor tile, so no single exchange can wait.
    let mut one_exchange = hand.clone();
    one_exchange[11] = TileKind::suited(Tong, 6);
    assert!(
        winning_tiles_with_wildcards(&r, &one_exchange, &[], &[], None, None, &dynamic).is_empty()
    );

    // Replacing both Easts yields a live wait on any simple tile.
    let mut two_exchanges = one_exchange;
    two_exchanges[12] = TileKind::suited(Tong, 7);
    assert!(
        !winning_tiles_with_wildcards(&r, &two_exchanges, &[], &[], None, None, &dynamic)
            .is_empty()
    );

    let before = shanten_with_wildcards(&r, &hand, &[], None, &dynamic);
    hand.push(TileKind::suited(Tong, 6));
    let after = shanten_with_wildcards(&r, &hand, &[], None, &dynamic);
    assert_eq!(
        (before, after),
        (2, 1),
        "drawing a simple tile must reduce shanten from 2 to 1 when two printed honor wildcards must be discarded"
    );
}

#[test]
fn standalone_negated_gen_counts_printed_fly_joker_quad_as_removal() {
    let mut r = rules("malaysia-3p");
    r.winning.accepted_shapes = vec![HandPattern::Not(Box::new(HandPattern::Custom(
        "gen".into(),
    )))];
    let fly = TileKind::Joker(JokerSlot::General);

    // 13-tile hand: 4x 1-Tong + 4x Fly + 5 singletons (2..6-Tong).
    // Standalone Not(gen) inspects printed TileCounts, so both 4-of-a-kind roots must be broken.
    let mut hand = suited(Tong, "111123456");
    hand.extend([fly; 4]);
    assert_eq!(hand.len(), 13);
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Breaking only the 1-Tong quad leaves 4x Fly, so no single exchange can wait.
    let mut break_tong = hand.clone();
    break_tong[0] = TileKind::suited(Tong, 7);
    assert!(winning_tiles(&r, &break_tong, &[], &[], None, None).is_empty());

    // Breaking only the Fly quad leaves 4x 1-Tong, so no single exchange can wait.
    let mut break_fly = hand.clone();
    break_fly[9] = TileKind::suited(Tong, 7);
    assert!(winning_tiles(&r, &break_fly, &[], &[], None, None).is_empty());

    // Breaking both quads yields a live wait.
    let mut break_both = break_tong;
    break_both[9] = TileKind::suited(Tong, 8);
    assert!(!winning_tiles(&r, &break_both, &[], &[], None, None).is_empty());

    let before = shanten(&r, &hand, &[], None);
    hand.push(TileKind::suited(Tong, 7));
    let after = shanten(&r, &hand, &[], None);
    assert_eq!(
        (before, after),
        (2, 1),
        "drawing a singleton must reduce shanten from 2 to 1 when both a natural quad and a printed Fly quad must be broken"
    );
}

#[test]
fn negated_gen_locked_kongs_require_matching_wildcard_domains() {
    let mut r = rules("guangdong-hongzhong-wang");
    r.setup.wildcards[0].constraint = WildcardConstraint::SuitedOnly;
    r.setup.wildcards[0].max_per_hand = Some(1);
    r.setup.wildcards.push(WildcardConfig {
        wildcards: vec![TileKind::Dragon(Dragon::Green)],
        constraint: WildcardConstraint::HonorOnly,
        ..r.setup.wildcards[0].clone()
    });
    r.winning.accepted_shapes = vec![HandPattern::AllOf(vec![HandPattern::Not(Box::new(
        HandPattern::Custom("gen".into()),
    ))])];

    // Two locked honor kongs compete for a single HonorOnly wildcard (Green Dragon).
    // A concealed suited quad (1111 Wan) plus a SuitedOnly wildcard (Red Dragon) cannot
    // extend either locked honor kong, so no winning hand is reachable from these melds.
    let melds = [
        meld(MeldKind::OpenKong, vec![TileKind::Wind(Wind::East); 4]),
        meld(MeldKind::OpenKong, vec![TileKind::Wind(Wind::South); 4]),
    ];
    let hand = {
        let mut h = suited(Wan, "1111");
        h.extend(suited(Tong, "258"));
        h
    };
    assert_eq!(hand.len(), 7);

    // Even after breaking 1111 Wan and holding the sole HonorOnly wildcard, no draw can win.
    let best_possible = vec![
        TileKind::Dragon(Dragon::Green),
        TileKind::suited(Tong, 1),
        TileKind::suited(Tong, 2),
        TileKind::suited(Tong, 3),
        TileKind::suited(Tong, 5),
        TileKind::suited(Tong, 7),
        TileKind::suited(Tong, 8),
    ];
    assert!(winning_tiles(&r, &best_possible, &melds, &[], None, None).is_empty());

    assert_eq!(
        shanten(&r, &hand, &melds, None),
        99,
        "two locked honor kongs with only one HonorOnly wildcard are impossible even when a concealed suited quad has a SuitedOnly wildcard"
    );
}

#[test]
fn honor_run_spending_shared_joker_cannot_leave_allowance_for_wind_quad() {
    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    let mut r = rules("vietnam-160");
    r.setup.wildcards = vec![WildcardConfig {
        wildcards: vec![joker(5), joker(6)],
        constraint: WildcardConstraint::HonorOnly,
        max_per_hand: Some(1),
        dynamic_indicator: None,
        no_wildcard_bonus_fan: None,
    }];
    r.winning.accepted_shapes = vec![HandPattern::Custom("zi_shun".into())];
    // Inventory has only East and South winds (no West/North, so no wind honor run),
    // all three dragons, Wan 1m, plus one dragon joker (slot 5) and one wind joker (slot 6)
    // sharing max_per_hand = 1.
    r.setup.tile_inventory = TileInventorySpec::Custom(vec![
        (TileKind::Wind(Wind::East), 4),
        (TileKind::Wind(Wind::South), 4),
        (TileKind::suited(Wan, 1), 4),
        (TileKind::Dragon(Dragon::Red), 4),
        (TileKind::Dragon(Dragon::Green), 4),
        (TileKind::Dragon(Dragon::White), 4),
        (joker(5), 1),
        (joker(6), 1),
    ]);

    let red = TileKind::Dragon(Dragon::Red);
    let mut hand = vec![TileKind::Wind(Wind::East); 4];
    hand.extend([TileKind::Wind(Wind::South); 4]);
    hand.extend([TileKind::suited(Wan, 1); 3]);
    hand.extend([red, joker(5)]);
    assert_eq!(hand.len(), 13);
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Exhaustively verify no single exchange (discard one held tile, draw one remaining tile)
    // can reach tenpai: spending joker(5) on the dragon honor run exhausts the shared limit,
    // so joker(6) cannot be drawn to extend East or South, while discarding joker(5) leaves
    // both wind quads unbroken and still needs both Green and White.
    let mut available = TileCounts::from_tiles(
        mahjong_rules_core::expand_inventory(&r.setup.tile_inventory)
            .into_iter()
            .map(|(_, t)| t),
    );
    for &t in &hand {
        available.remove(t, 1);
    }
    let draws: Vec<_> = available.iter().map(|(t, _)| t).collect();
    for i in [0, 4, 8, 11, 12] {
        let mut after = hand.clone();
        for &draw in &draws {
            after[i] = draw;
            available.remove(draw, 1);
            assert!(
                winning_tiles(&r, &after, &[], &[], None, Some(&available)).is_empty(),
                "replacing index {i} with {draw:?} should not reach tenpai"
            );
            available.add(draw, 1);
        }
    }

    // Two exchanges (e.g., break East quad and South quad to draw Green and White) reach tenpai
    // waiting on Red/Green/White/1m; specifically replacing one East with Green and one South
    // with Green gives East*3 + South*3 + 1m*3 + [Red, Green, joker(5)] + Green (wait on Green).
    let mut two_exchanges = hand.clone();
    two_exchanges[0] = TileKind::Dragon(Dragon::Green);
    two_exchanges[4] = TileKind::Dragon(Dragon::Green);
    assert!(
        !winning_tiles(&r, &two_exchanges, &[], &[], None, None).is_empty(),
        "two exchanges should reach tenpai"
    );

    assert_eq!(
        shanten(&r, &hand, &[], None),
        2,
        "spending joker(5) on the dragon honor run consumes the shared max_per_hand=1 allowance, so neither wind quad can draw joker(6)"
    );
}
