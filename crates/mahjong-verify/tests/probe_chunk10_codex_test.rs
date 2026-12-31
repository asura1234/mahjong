use mahjong_rules_core::{find_decompositions, resolve_ruleset, shanten, winning_tiles};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::{
    Dragon, JokerSlot, Meld, MeldId, MeldKind, ResolvedRuleset, SeatId, Suit, TileKind, Wind,
};

fn rules(id: &str) -> ResolvedRuleset {
    resolve_ruleset(&preset_by_id(id).unwrap(), &[]).unwrap()
}

fn tiles(wan: &str, tong: &str, tiao: &str) -> Vec<TileKind> {
    Suit::ALL
        .into_iter()
        .zip([wan, tong, tiao])
        .flat_map(|(suit, ranks)| ranks.bytes().map(move |r| TileKind::suited(suit, r - b'0')))
        .collect()
}

fn check_wait(r: &ResolvedRuleset, mut hand: Vec<TileKind>, melds: &[Meld], draw: TileKind) {
    assert!(winning_tiles(r, &hand, melds, &[], None, None).contains(&draw));
    assert!(!find_decompositions(r, &hand, draw, melds, &[]).is_empty());
    let before = shanten(r, &hand, melds, None);
    hand.push(draw);
    assert_eq!((before, shanten(r, &hand, melds, None)), (0, -1));
}

#[test]
fn shanten_counts_nanchang_wind_run() {
    let mut hand = tiles("1235", "456", "789");
    hand.extend([Wind::East, Wind::South, Wind::West].map(TileKind::Wind));
    check_wait(
        &rules("nanchang"),
        hand,
        &[],
        TileKind::suited(Suit::Wan, 5),
    );
}

#[test]
fn shanten_counts_called_fly_pong_as_one_set() {
    let east = TileKind::Wind(Wind::East);
    let pong = Meld {
        id: MeldId(0),
        kind: MeldKind::Pong,
        tiles: vec![east, east, TileKind::Joker(JokerSlot::General)],
        from: Some(SeatId::SOUTH),
        claimed_tile: Some(east),
        concealed: false,
    };
    let five = TileKind::suited(Suit::Tong, 5);
    let mut hand = vec![five];
    for dragon in Dragon::ALL {
        hand.extend([TileKind::Dragon(dragon); 3]);
    }
    check_wait(&rules("malaysia-3p"), hand, &[pong], five);
}

fn check_no_ready_discard(r: &ResolvedRuleset, hand: &[TileKind], melds: &[Meld]) {
    let (draw, rest) = hand.split_last().unwrap();
    assert!(find_decompositions(r, rest, *draw, melds, &[]).is_empty());
    for i in 0..hand.len() {
        let mut after = hand.to_vec();
        after.remove(i);
        let waits = winning_tiles(r, &after, melds, &[], None, None);
        assert!(waits.is_empty(), "discard {:?} leaves {waits:?}", hand[i]);
    }
    assert_eq!(shanten(r, hand, melds, None), 1);
}

#[test]
fn shanten_does_not_wait_on_a_declared_kong() {
    let r = rules("kawuxing-suizhou");
    let kong = Meld {
        id: MeldId(0),
        kind: MeldKind::ConcealedKong,
        tiles: vec![TileKind::suited(Suit::Tong, 3); 4],
        from: None,
        claimed_tile: None,
        concealed: true,
    };
    let mut hand = tiles("", "12", "12345699");
    assert!(winning_tiles(&r, &hand, std::slice::from_ref(&kong), &[], None, None).is_empty());
    let before = shanten(&r, &hand, std::slice::from_ref(&kong), None);
    hand.push(TileKind::Dragon(Dragon::Red));
    let after = shanten(&r, &hand, std::slice::from_ref(&kong), None);
    assert_eq!((before, after), (1, 1));
}

#[test]
fn shanten_requires_a_live_discard_after_drawing_with_four_copies() {
    let r = rules("kawuxing-suizhou");
    let kong = Meld {
        id: MeldId(0),
        kind: MeldKind::ConcealedKong,
        tiles: vec![TileKind::suited(Suit::Tong, 3); 4],
        from: None,
        claimed_tile: None,
        concealed: true,
    };
    let mut hand = tiles("", "12", "55777789");
    assert_eq!(shanten(&r, &hand, std::slice::from_ref(&kong), None), 1);
    hand.push(TileKind::Dragon(Dragon::Red));
    check_no_ready_discard(&r, &hand, &[kong]);
}

#[test]
fn shanten_requires_a_legal_changsha_pair_after_discard() {
    let r = rules("changsha");
    check_no_ready_discard(&r, &tiles("123456", "12399", "789"), &[]);
}

#[test]
fn shanten_respects_dragon_only_joker_beyond_tenpai() {
    let r = rules("vietnam-160");
    let melds: Vec<_> = [2, 5, 8]
        .into_iter()
        .enumerate()
        .map(|(i, rank)| {
            let tile = TileKind::suited(Suit::Tong, rank);
            Meld {
                id: MeldId(i as _),
                kind: MeldKind::Pong,
                tiles: vec![tile; 3],
                from: Some(SeatId::SOUTH),
                claimed_tile: Some(tile),
                concealed: false,
            }
        })
        .collect();
    let mut hand = tiles("1", "", "9");
    hand.extend([
        TileKind::Wind(Wind::East),
        TileKind::Joker(JokerSlot::Specific(5)),
    ]);
    // The four faces belong to disjoint groups. A set and pair can retain at most two.
    let faces: std::collections::BTreeSet<_> =
        mahjong_rules_core::expand_inventory(&r.setup.tile_inventory)
            .into_iter()
            .map(|(_, tile)| tile)
            .filter(|t| !t.is_bonus())
            .collect();
    for i in 0..hand.len() {
        for &replacement in &faces {
            let mut after = hand.clone();
            after[i] = replacement;
            let waits = winning_tiles(&r, &after, &melds, &[], None, None);
            assert!(waits.is_empty(), "{after:?} waits on {waits:?}");
        }
    }
    let ready = tiles("111", "", "9");
    assert!(winning_tiles(&r, &ready, &melds, &[], None, None)
        .contains(&TileKind::suited(Suit::Tiao, 9)));
    assert_eq!(shanten(&r, &hand, &melds, None), 2);
}

#[test]
fn active_indicator_wild_changes_shanghai_distance() {
    use mahjong_rules_core::shanten_with_wildcards;
    let r = rules("shanghai-baida");
    let east = TileKind::Wind(Wind::East);
    let mut hand = tiles("123456", "1235", "789");
    assert_eq!(shanten_with_wildcards(&r, &hand, &[], None, &[east]), 0);
    hand.push(east);
    assert_eq!(shanten(&r, &hand, &[], None), 0);
    assert_eq!(shanten_with_wildcards(&r, &hand, &[], None, &[east]), -1);
}

#[test]
fn fourth_east_can_pair_with_a_vietnamese_wind_joker() {
    let r = rules("vietnam-160");
    let mut hand = tiles("123456", "123", "");
    hand.extend([TileKind::Wind(Wind::East); 4]);
    let joker = TileKind::Joker(JokerSlot::Specific(6));
    // Three East form a pung. The fourth and hỉ form the pair.
    check_wait(&r, hand, &[], joker);
}

#[test]
fn mixed_flush_conjunction_keeps_a_legal_standard_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            *shape =
                HandPattern::AllOf(vec![shape.clone(), HandPattern::Custom("hun_yi_se".into())]);
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("1234567895", "", "");
    hand.extend([TileKind::Wind(Wind::East); 3]);
    check_wait(&r, hand, &[], TileKind::suited(Suit::Wan, 5));
}

#[test]
fn allowing_all_honors_as_an_alternative_preserves_the_mixed_flush_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            *shape = HandPattern::AllOf(vec![
                shape.clone(),
                HandPattern::AnyOf(vec![
                    HandPattern::Custom("hun_yi_se".into()),
                    HandPattern::AllHonors,
                ]),
            ]);
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("1234567895", "", "");
    hand.extend([TileKind::Wind(Wind::East); 3]);
    check_wait(&r, hand, &[], TileKind::suited(Suit::Wan, 5));
}

#[test]
fn allowing_seven_pairs_preserves_the_standard_mixed_flush_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            *shape = HandPattern::AllOf(vec![
                HandPattern::AnyOf(vec![shape.clone(), HandPattern::Custom("qi_dui".into())]),
                HandPattern::Custom("hun_yi_se".into()),
            ]);
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("1234567895", "", "");
    hand.extend([TileKind::Wind(Wind::East); 3]);
    check_wait(&r, hand, &[], TileKind::suited(Suit::Wan, 5));
}

#[test]
fn kokushi_alias_preserves_two_replacements_to_a_standard_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    let original = resolve_ruleset(&preset, &[]).unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(HandPattern::ThirteenOrphans) = &clause.effect {
            clause.effect = Effect::AcceptShape(HandPattern::Custom("kokushi".into()));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("123456789", "1", "9");
    hand.extend([TileKind::Wind(Wind::East), TileKind::Wind(Wind::South)]);
    assert_eq!(shanten(&original, &hand, &[], None), 2);

    // No single replacement reaches tenpai. Replacing both winds with 1-tong does.
    let faces: std::collections::BTreeSet<_> =
        mahjong_rules_core::expand_inventory(&r.setup.tile_inventory)
            .into_iter()
            .map(|(_, tile)| tile)
            .collect();
    for i in 0..hand.len() {
        for &tile in &faces {
            let mut after = hand.clone();
            after[i] = tile;
            assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
        }
    }
    let ready = tiles("123456789", "111", "9");
    assert!(
        winning_tiles(&r, &ready, &[], &[], None, None).contains(&TileKind::suited(Suit::Tiao, 9))
    );
    let before = shanten(&r, &hand, &[], None);
    hand.push(TileKind::suited(Suit::Tong, 1));
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn a_pair_is_one_replacement_from_a_gen_wait_even_with_a_standard_alternative() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    for rule in &mut preset.rules {
        rule.clauses.retain(|c| {
            !matches!(
                c.effect,
                Effect::AcceptShape(HandPattern::SevenPairs { .. })
            )
        });
        for clause in &mut rule.clauses {
            if let Effect::AcceptShape(HandPattern::ThirteenOrphans) = &clause.effect {
                clause.effect = Effect::AcceptShape(HandPattern::Custom("gen".into()));
            }
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("113579", "2468", "13");
    hand.push(TileKind::Wind(Wind::East));
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Replacing East with a third 1-wan leaves a live wait on the fourth.
    let one = TileKind::suited(Suit::Wan, 1);
    let mut ready = hand.clone();
    *ready.last_mut().unwrap() = one;
    check_wait(&r, ready, &[], one);

    // Drawing 2-wan makes a sequence but no discard leaves a wait.
    let mut drawn = hand.clone();
    drawn.push(TileKind::suited(Suit::Wan, 2));
    for i in 0..drawn.len() {
        let mut after = drawn.clone();
        after.remove(i);
        assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
    }
    assert_eq!(
        (
            shanten(&r, &hand, &[], None),
            shanten(&r, &drawn, &[], None)
        ),
        (1, 1)
    );
}

#[test]
fn a_called_fly_counts_as_the_third_east_for_a_gen_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("malaysia-3p").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(HandPattern::SevenPairs { .. }) = &clause.effect {
            clause.effect = Effect::AcceptShape(HandPattern::Custom("gen".into()));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let east = TileKind::Wind(Wind::East);
    let pong = Meld {
        id: MeldId(0),
        kind: MeldKind::Pong,
        tiles: vec![east, east, TileKind::Joker(JokerSlot::General)],
        from: Some(SeatId::SOUTH),
        claimed_tile: Some(east),
        concealed: false,
    };
    let mut hand = tiles("", "13579", "");
    hand.extend([Wind::South, Wind::West, Wind::North].map(TileKind::Wind));
    hand.extend([Dragon::Red, Dragon::Green].map(TileKind::Dragon));
    check_wait(&r, hand, &[pong], east);
}

#[test]
fn an_all_simples_alternative_preserves_the_improving_draw_to_a_standard_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("riichi-wrc-2025").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(HandPattern::ThirteenOrphans) = &clause.effect {
            let terminal_or_honor = HandPattern::Custom("yao_jiu".into());
            clause.effect = Effect::AcceptShape(HandPattern::Not(Box::new(terminal_or_honor)));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("123456789", "1", "9");
    hand.extend([Wind::East, Wind::South].map(TileKind::Wind));
    let one = TileKind::suited(Suit::Tong, 1);
    let nine = TileKind::suited(Suit::Tiao, 9);

    // Six terminals or honors rule out all simples after either replacement.
    let faces: std::collections::BTreeSet<_> =
        mahjong_rules_core::expand_inventory(&r.setup.tile_inventory)
            .into_iter()
            .map(|(_, t)| t)
            .collect();
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());
    for i in 0..hand.len() {
        for &tile in &faces {
            let mut after = hand.clone();
            after[i] = tile;
            assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
        }
    }
    let ready = tiles("123456789", "111", "9");
    assert!(winning_tiles(&r, &ready, &[], &[], None, None).contains(&nine));
    let before = shanten(&r, &hand, &[], None);
    hand.push(one);
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn a_fly_pong_and_a_natural_pair_can_satisfy_negated_gen() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("malaysia-3p").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            let root = HandPattern::Custom("gen".into());
            *shape = HandPattern::AllOf(vec![shape.clone(), HandPattern::Not(Box::new(root))]);
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let east = TileKind::Wind(Wind::East);
    let pong = Meld {
        id: MeldId(0),
        kind: MeldKind::Pong,
        tiles: vec![east, east, TileKind::Joker(JokerSlot::General)],
        from: Some(SeatId::SOUTH),
        claimed_tile: Some(east),
        concealed: false,
    };
    let mut hand = vec![east];
    for dragon in Dragon::ALL {
        hand.extend([TileKind::Dragon(dragon); 3]);
    }
    // Four physical East plus the Fly represent five East. A root needs exactly four.
    check_wait(&r, hand, &[pong], east);
}

#[test]
fn a_standalone_negated_terminal_check_keeps_the_wait_with_a_wind_joker() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("vietnam-160").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            let terminal_or_honor = HandPattern::Custom("yao_jiu".into());
            *shape = HandPattern::AnyOf(vec![
                shape.clone(),
                HandPattern::Not(Box::new(terminal_or_honor)),
            ]);
        }
    }
    let mut hand = tiles("2468", "2468", "2468");
    hand.push(TileKind::Joker(JokerSlot::Specific(6)));
    let draw = TileKind::suited(Suit::Wan, 3);
    assert!(find_decompositions(&rules("vietnam-160"), &hand, draw, &[], &[]).is_empty());
    let r = resolve_ruleset(&preset, &[]).unwrap();
    check_wait(&r, hand, &[], draw);
}

#[test]
fn two_natural_quads_need_two_replacements_for_a_negated_gen_wait() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("singapore").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            *shape = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("1111222234567", "", "");
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // No draw can supply a fifth natural copy. One exchange leaves at least one quad.
    for rank in [1, 2] {
        let mut after = hand.clone();
        let discard = after
            .iter()
            .position(|&t| t == TileKind::suited(Suit::Wan, rank))
            .unwrap();
        for (_, draw) in mahjong_rules_core::expand_inventory(&r.setup.tile_inventory) {
            if draw.is_bonus() || hand.iter().filter(|&&t| t == draw).count() == 4 {
                continue;
            }
            after[discard] = draw;
            assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
        }
    }
    let ready = tiles("1112223456789", "", "");
    check_wait(&r, ready, &[], TileKind::suited(Suit::Wan, 3));
    let before = shanten(&r, &hand, &[], None);
    hand.push(TileKind::suited(Suit::Wan, 8));
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn a_joker_cannot_remove_two_natural_terminals_from_an_all_simples_hand() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("vietnam-160").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape) = &mut clause.effect {
            let simples = HandPattern::Not(Box::new(HandPattern::Custom("yao_jiu".into())));
            *shape = HandPattern::AllOf(vec![shape.clone(), simples]);
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("123456789", "234", "");
    hand.push(TileKind::Joker(JokerSlot::Specific(0)));
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Both 1 and 9 must leave. Replacing them with 4 and 6 makes 234, 456, 678.
    let mut ready = hand.clone();
    ready[0] = TileKind::suited(Suit::Wan, 4);
    assert!(winning_tiles(&r, &ready, &[], &[], None, None).is_empty());
    ready[8] = TileKind::suited(Suit::Wan, 6);
    check_wait(&r, ready, &[], TileKind::suited(Suit::Tong, 5));
    let before = shanten(&r, &hand, &[], None);
    hand.push(TileKind::suited(Suit::Wan, 4));
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn standalone_all_simples_requires_discarding_both_printed_red_dragon_wildcards() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("guangdong-hongzhong-wang").unwrap();
    let mut hand = tiles("22558", "258", "258");
    hand.extend([TileKind::Dragon(Dragon::Red); 2]);
    let original = resolve_ruleset(&preset, &[]).unwrap();
    assert!(shanten(&original, &hand, &[], None) >= 2);
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape @ HandPattern::SevenPairs { .. }) = &mut clause.effect {
            *shape = HandPattern::Not(Box::new(HandPattern::Custom("yao_jiu".into())));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // No standard group can combine two different original 2/5/8 faces.
    // One exchange leaves at least eight such faces and one printed honor.
    let draw = TileKind::suited(Suit::Wan, 3);
    let mut ready = hand.clone();
    ready[11] = draw;
    assert!(winning_tiles(&r, &ready, &[], &[], None, None).is_empty());
    ready[12] = TileKind::suited(Suit::Tong, 4);
    check_wait(&r, ready, &[], TileKind::suited(Suit::Tiao, 6));
    let before = shanten(&r, &hand, &[], None);
    hand.push(draw);
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn negated_gen_needs_separate_discards_for_a_quad_and_the_missing_suit() {
    use mahjong_types::{Effect, HandPattern};

    let mut preset = preset_by_id("sichuan-xuezhan").unwrap();
    let mut hand = tiles("1111258", "22558", "1");
    let missing = Some(Suit::Tiao);
    let original = resolve_ruleset(&preset, &[]).unwrap();
    assert!(shanten(&original, &hand, &[], missing) >= 2);
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::AcceptShape(shape @ HandPattern::SevenPairs { .. }) = &mut clause.effect {
            *shape = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    assert!(winning_tiles(&r, &hand, &[], &[], missing, None).is_empty());

    // Only replacing the last tile can clear the missing suit in one exchange.
    let mut after = hand.clone();
    for suit in [Suit::Wan, Suit::Tong] {
        for rank in 1..=9 {
            let replacement = TileKind::suited(suit, rank);
            if hand.iter().filter(|&&t| t == replacement).count() == 4 {
                continue;
            }
            after[12] = replacement;
            assert!(winning_tiles(&r, &after, &[], &[], missing, None).is_empty());
        }
    }
    let draw = TileKind::suited(Suit::Wan, 3);
    after[12] = draw;
    after[0] = TileKind::suited(Suit::Tong, 4);
    assert!(winning_tiles(&r, &after, &[], &[], missing, None)
        .contains(&TileKind::suited(Suit::Tong, 6)));
    let before = shanten(&r, &hand, &[], missing);
    hand.push(draw);
    assert_eq!((before, shanten(&r, &hand, &[], missing)), (2, 1));
}

#[test]
fn a_fifth_suited_copy_cannot_break_either_wind_quad() {
    use mahjong_types::{Effect, HandPattern, WildcardConstraint};

    let mut preset = preset_by_id("guangdong-hongzhong-wang").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        match &mut clause.effect {
            Effect::ConfigureWildcard(w) => w.constraint = WildcardConstraint::SuitedOnly,
            Effect::AcceptShape(shape) => {
                let no_gen = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
                *shape = HandPattern::AllOf(vec![shape.clone(), no_gen]);
            }
            _ => {}
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let winds = [Wind::East, Wind::South].map(TileKind::Wind);
    let calls: Vec<_> = winds
        .into_iter()
        .enumerate()
        .map(|(i, t)| Meld {
            id: MeldId(i as _),
            kind: MeldKind::Pong,
            tiles: vec![t; 3],
            from: Some(SeatId::WEST),
            claimed_tile: Some(t),
            concealed: false,
        })
        .collect();
    let mut hand = tiles("11112", "", "");
    hand.extend(winds);
    assert!(winning_tiles(&r, &hand, &calls, &[], None, None).is_empty());

    // Each exchange can break only one wind quad. Red can supply a fifth 1-wan,
    // but it cannot represent the East or South that survives the exchange.
    let two = TileKind::suited(Suit::Wan, 2);
    for i in [5, 6] {
        let mut after = hand.clone();
        for (_, draw) in mahjong_rules_core::expand_inventory(&r.setup.tile_inventory) {
            if winds.contains(&draw) || draw == hand[0] {
                continue;
            }
            after[i] = draw;
            assert!(winning_tiles(&r, &after, &calls, &[], None, None).is_empty());
        }
    }
    check_wait(
        &r,
        tiles("1111222", "", ""),
        &calls,
        TileKind::Dragon(Dragon::Red),
    );
    let before = shanten(&r, &hand, &calls, None);
    hand.push(two);
    assert_eq!((before, shanten(&r, &hand, &calls, None)), (2, 1));
}

#[test]
fn one_red_dragon_cannot_extend_two_suited_quads_after_breaking_east() {
    use mahjong_types::{Effect, HandPattern, WildcardConstraint};

    let mut preset = preset_by_id("guangdong-hongzhong-wang").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        match &mut clause.effect {
            Effect::ConfigureWildcard(w) => {
                w.constraint = WildcardConstraint::SuitedOnly;
                w.max_per_hand = Some(1);
            }
            Effect::AcceptShape(shape @ HandPattern::SevenPairs { .. }) => {
                let no_gen = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
                *shape = HandPattern::AllOf(vec![no_gen]);
            }
            _ => {}
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("11119999", "5", "");
    hand.extend([TileKind::Wind(Wind::East); 4]);
    let mut standard = r.clone();
    standard
        .winning
        .accepted_shapes
        .retain(|p| matches!(p, HandPattern::SetsAndPair { .. }));
    assert_eq!(shanten(&standard, &hand, &[], None), 2);
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Exchanging East leaves two suited quads competing for one Red.
    // Any other exchange leaves all four East.
    for i in [0, 4, 8, 9] {
        let mut after = hand.clone();
        for (_, draw) in mahjong_rules_core::expand_inventory(&r.setup.tile_inventory) {
            if hand.iter().filter(|&&t| t == draw).count() == 4 {
                continue;
            }
            after[i] = draw;
            assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
        }
    }
    let draw = TileKind::suited(Suit::Tong, 6);
    let mut ready = hand.clone();
    ready[9] = draw;
    ready[0] = TileKind::suited(Suit::Tiao, 8);
    check_wait(&r, ready, &[], TileKind::Dragon(Dragon::Red));
    let before = shanten(&r, &hand, &[], None);
    hand.push(draw);
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn extending_east_cannot_supply_a_second_locked_suited_kong() {
    use mahjong_types::{Effect, HandPattern, WildcardConstraint};

    let mut preset = preset_by_id("guangdong-hongzhong-wang").unwrap();
    let green = TileKind::Dragon(Dragon::Green);
    for rule in &mut preset.rules {
        let mut extra = None;
        for clause in &mut rule.clauses {
            match &mut clause.effect {
                Effect::ConfigureWildcard(w) => {
                    w.constraint = WildcardConstraint::SuitedOnly;
                    w.max_per_hand = Some(1);
                    let mut honor = w.clone();
                    honor.wildcards = vec![green];
                    honor.constraint = WildcardConstraint::HonorOnly;
                    extra = Some(mahjong_types::Clause {
                        effect: Effect::ConfigureWildcard(honor),
                        ..clause.clone()
                    });
                }
                Effect::AcceptShape(shape @ HandPattern::SevenPairs { .. }) => {
                    let no_gen = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
                    *shape = HandPattern::AllOf(vec![no_gen]);
                }
                _ => {}
            }
        }
        rule.clauses.extend(extra);
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let calls: Vec<_> = tiles("", "28", "")
        .into_iter()
        .enumerate()
        .map(|(i, t)| Meld {
            id: MeldId(i as _),
            kind: MeldKind::OpenKong,
            tiles: vec![t; 4],
            from: Some(SeatId::WEST),
            claimed_tile: Some(t),
            concealed: false,
        })
        .collect();
    let mut hand = tiles("159", "", "");
    hand.extend([TileKind::Wind(Wind::East); 4]);
    let mut standard = r.clone();
    standard
        .winning
        .accepted_shapes
        .retain(|p| matches!(p, HandPattern::SetsAndPair { .. }));
    assert_eq!(shanten(&standard, &hand, &calls, None), 2);
    assert!(winning_tiles(&r, &hand, &calls, &[], None, None).is_empty());

    // Only Red can extend a suited kong. Green can extend East, but both
    // kongs must stay, so the only route to a wait is the standard shape.
    for i in 0..4 {
        let mut after = hand.clone();
        for (_, draw) in mahjong_rules_core::expand_inventory(&r.setup.tile_inventory) {
            if draw == hand[3] || calls.iter().any(|m| m.tiles.contains(&draw)) {
                continue;
            }
            after[i] = draw;
            assert!(winning_tiles(&r, &after, &calls, &[], None, None).is_empty());
        }
    }
    let mut ready = hand.clone();
    ready[1] = hand[0];
    ready[2] = hand[0];
    check_wait(&r, ready, &calls, green);
    let before = shanten(&r, &hand, &calls, None);
    hand.push(hand[0]);
    assert_eq!((before, shanten(&r, &hand, &calls, None)), (2, 1));
}

#[test]
fn either_joker_in_a_shared_allowance_can_extend_a_locked_kong_from_hand() {
    use mahjong_types::{Effect, HandPattern};

    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    let mut preset = preset_by_id("vietnam-160").unwrap();
    // Slots 0 and 1 now share one AnyPlayable allowance. Slot 4 remains suited.
    preset.rules.retain(|rule| rule.id.as_str() != "thung_dots");
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        match &mut clause.effect {
            Effect::ConfigureWildcard(w) if w.wildcards == [joker(0)] => {
                w.wildcards.push(joker(1));
            }
            Effect::AcceptShape(shape) => {
                let no_gen = HandPattern::Not(Box::new(HandPattern::Custom("gen".into())));
                *shape = HandPattern::AllOf(vec![no_gen]);
            }
            _ => {}
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let calls: Vec<_> = tiles("", "28", "")
        .into_iter()
        .enumerate()
        .map(|(i, t)| Meld {
            id: MeldId(i as _),
            kind: MeldKind::OpenKong,
            tiles: vec![t; 4],
            from: Some(SeatId::WEST),
            claimed_tile: Some(t),
            concealed: false,
        })
        .collect();
    for held in [0, 1] {
        let mut hand = tiles("159", "", "258");
        hand.push(joker(held));
        let waits = winning_tiles(&r, &hand, &calls, &[], None, None);
        assert!(!waits.contains(&joker(1 - held)));
        check_wait(&r, hand, &calls, joker(4));
    }
}

#[test]
fn standard_quad_cannot_use_a_wind_joker_while_retaining_its_dragon_sibling() {
    use mahjong_types::{Effect, WildcardConstraint};

    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    let mut preset = preset_by_id("vietnam-160").unwrap();
    // Only slots 5 and 6 can represent honors, and they share a limit of one.
    preset.rules.retain(|rule| rule.id.as_str() != "hi_winds");
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        if let Effect::ConfigureWildcard(w) = &mut clause.effect {
            if w.wildcards == [joker(0)] {
                w.constraint = WildcardConstraint::SuitedOnly;
            } else if w.wildcards == [joker(5)] {
                w.wildcards.push(joker(6));
            }
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let red = TileKind::Dragon(Dragon::Red);
    let mut hand = vec![TileKind::Wind(Wind::East); 4];
    hand.extend([TileKind::Wind(Wind::South); 4]);
    hand.extend([TileKind::Wind(Wind::West); 3]);
    hand.extend([red, joker(5)]);
    assert!(winning_tiles(&r, &hand, &[], &[], None, None).is_empty());

    // Discarding the dragon joker leaves both wind quads. Breaking just
    // one quad keeps the dragon joker and rules out drawing the wind joker.
    let draws: std::collections::BTreeSet<_> =
        mahjong_rules_core::expand_inventory(&r.setup.tile_inventory)
            .into_iter()
            .map(|(_, t)| t)
            .filter(|&t| !t.is_bonus() && t != hand[0] && t != hand[4] && t != joker(5))
            .collect();
    for i in [0, 4, 8, 11, 12] {
        let mut after = hand.clone();
        for &draw in &draws {
            after[i] = draw;
            assert!(winning_tiles(&r, &after, &[], &[], None, None).is_empty());
        }
    }
    let mut ready = hand.clone();
    ready[0] = red;
    ready[4] = red;
    check_wait(&r, ready, &[], TileKind::Dragon(Dragon::Green));
    let before = shanten(&r, &hand, &[], None);
    hand.push(red);
    assert_eq!((before, shanten(&r, &hand, &[], None)), (2, 1));
}

#[test]
fn a_wind_joker_can_pair_with_east_while_waiting_on_a_natural_dragon_run() {
    use mahjong_types::{Effect, HandPattern, WildcardConstraint};

    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    let mut preset = preset_by_id("vietnam-160").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|r| &mut r.clauses) {
        match &mut clause.effect {
            Effect::ConfigureWildcard(w) if w.wildcards == [joker(0)] => {
                // Only the held wind joker can represent East.
                w.constraint = WildcardConstraint::SuitedOnly;
            }
            Effect::AcceptShape(shape) => {
                *shape =
                    HandPattern::AnyOf(vec![shape.clone(), HandPattern::Custom("zi_shun".into())]);
            }
            _ => {}
        }
    }
    let r = resolve_ruleset(&preset, &[]).unwrap();
    let mut hand = tiles("123456", "", "");
    hand.extend([TileKind::Wind(Wind::East); 4]);
    hand.extend([
        TileKind::Dragon(Dragon::Red),
        TileKind::Dragon(Dragon::Green),
        joker(6),
    ]);
    // Three East form a pung, the fourth pairs with slot 6, and White
    // completes the three natural dragons without spending that joker.
    check_wait(&r, hand, &[], TileKind::Dragon(Dragon::White));
}
