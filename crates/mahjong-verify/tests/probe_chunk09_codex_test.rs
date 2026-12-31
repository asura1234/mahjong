use mahjong_rules_core::{
    detect_wait_role, find_decompositions, score_win, winning_tiles, RulesetExt, WaitRole,
};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

fn preset(name: &str) -> ResolvedRuleset {
    preset_by_id(name).unwrap().resolve(&[]).unwrap()
}

fn ranks(s: Suit, digits: &str) -> Vec<TileKind> {
    digits
        .bytes()
        .map(|d| TileKind::suited(s, d - b'0'))
        .collect()
}

fn draw(
    r: &ResolvedRuleset,
    concealed: Vec<TileKind>,
    winning_tile: TileKind,
    wildcards: Vec<TileKind>,
) -> WinInput {
    assert_eq!(concealed.len(), 13);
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
            winner: SeatId(1),
            dealer: SeatId(0),
            active_seats: r.seat_count().seats().collect(),
            starting_seat_count: r.seat_count(),
            seat_wind: Wind::South,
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
fn solver_malaysian_fly_completes_pure_dot_seven_pairs() {
    let r = preset("malaysia-3p");
    let fly = TileKind::Joker(JokerSlot::General);
    let mut input = draw(&r, ranks(Tong, "1122445577889"), fly, vec![fly]);
    input.hand.animals.push(Animal::Cat);
    // Pure dots (3), seven pairs (1), animal (1), two opponents paying two shares each.
    assert_eq!(
        score_win(&r, &input).map(|s| s.native_gain),
        Ok(NativeAmount(400))
    );
}

#[test]
fn solver_nanchang_honor_run_includes_a_wild_wind() {
    let r = preset("nanchang");
    let mut tiles = ranks(Tong, "123456789");
    tiles.extend(ranks(Tiao, "11"));
    tiles.extend([TileKind::Wind(Wind::West), TileKind::Wind(Wind::North)]);
    let input = draw(
        &r,
        tiles,
        TileKind::Wind(Wind::East),
        [Wind::East, Wind::South].map(TileKind::Wind).into(),
    );
    // East itself is a third distinct wind, even when the indicator is East.
    assert_eq!(
        score_win(&r, &input).map(|s| s.native_gain),
        Ok(NativeAmount(6))
    );
}

#[test]
fn solver_discarded_ningbo_wild_cannot_complete_an_unrelated_pair() {
    let r = preset("ningbo-three");
    let tiles = [
        ranks(Wan, "123"),
        ranks(Tong, "1235"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let wild = TileKind::suited(Wan, 8);
    let mut input = draw(&r, tiles, wild, vec![wild]);
    assert!(score_win(&r, &input).is_ok());
    input.source = WinSource::Discard {
        from: SeatId(2),
        discard: EventId(20),
    };
    assert!(
        score_win(&r, &input).is_err(),
        "unexpected quote {:?}",
        score_win(&r, &input)
    );
}

#[test]
fn solver_declared_chi_cannot_supply_the_wait_role() {
    let r = preset("riichi-wrc-2025");
    let meld = Meld {
        id: MeldId(1),
        kind: MeldKind::Chi,
        tiles: ranks(Tong, "123"),
        claimed_tile: None,
        from: Some(SeatId(0)),
        concealed: false,
    };
    let win = TileKind::suited(Tong, 3);
    let mut tiles = ranks(Tiao, "111444777");
    tiles.push(win);
    let ds = find_decompositions(&r, &tiles, win, &[meld], &[]);
    assert_eq!(ds.len(), 1);
    assert_eq!(detect_wait_role(&ds[0], win), WaitRole::SingleWait);
}

#[test]
fn solver_exposed_unique_vietnamese_joker_cannot_be_drawn_again() {
    let r = preset("vietnam-160");
    let tiles = [
        ranks(Wan, "123"),
        ranks(Tong, "1235"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let wild = TileKind::Joker(JokerSlot::Specific(1));
    assert!(winning_tiles(&r, &tiles, &[], &[], None, None).contains(&wild));
    assert!(!winning_tiles(&r, &tiles, &[], &[wild], None, None).contains(&wild));
}

#[test]
fn solver_all_honors_cannot_also_have_a_suited_pair() {
    use mahjong_rules_core::matches_pattern;
    let wild = TileKind::Joker(JokerSlot::General);
    let mut tiles = Vec::new();
    for wind in Wind::ALL {
        tiles.extend([TileKind::Wind(wind); 3]);
    }
    tiles.extend([wild; 2]);
    let shape = HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: Some(vec![2, 5, 8]),
    };
    let conjunction = HandPattern::AllOf(vec![shape, HandPattern::AllHonors]);
    assert!(!matches_pattern(&conjunction, &tiles, &[], &[], &[wild]));
}

#[test]
fn indicator_wild_can_complete_a_pair_in_analysis_and_waits() {
    let r = preset("shanghai-baida");
    let hand = [
        ranks(Wan, "123456"),
        ranks(Tong, "1235"),
        ranks(Tiao, "789"),
    ]
    .concat();
    let east = TileKind::Wind(Wind::East);
    use mahjong_rules_core::{find_decompositions_with_wildcards, winning_tiles_with_wildcards};
    assert!(find_decompositions(&r, &hand, east, &[], &[]).is_empty());
    assert!(!find_decompositions_with_wildcards(&r, &hand, east, &[], &[], &[east]).is_empty());
    assert!(winning_tiles_with_wildcards(&r, &hand, &[], &[], None, None, &[east]).contains(&east));
}

#[test]
fn ningbo_ron_keeps_the_printed_face_and_only_the_concealed_copy_is_wild() {
    let r = preset("ningbo-three");
    let wild = TileKind::suited(Wan, 8);
    let tiles = [
        ranks(Wan, "678"),
        ranks(Tong, "1235"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let mut input = draw(&r, tiles, wild, vec![wild]);
    input.source = WinSource::Discard {
        from: SeatId(2),
        discard: EventId(20),
    };
    assert!(score_win(&r, &input).unwrap().native_gain.0 > 0);
}

#[test]
fn all_of_can_choose_a_compatible_pair_regardless_of_child_order() {
    use mahjong_rules_core::matches_pattern;
    let wild = TileKind::Joker(JokerSlot::General);
    let mut tiles = ranks(Tong, "112244557788");
    tiles.extend([wild; 2]);
    let mut patterns = vec![
        HandPattern::SevenPairs {
            allow_duplicates: false,
        },
        HandPattern::Custom("qing_yi_se".into()),
    ];
    for _ in 0..2 {
        assert!(matches_pattern(
            &HandPattern::AllOf(patterns.clone()),
            &tiles,
            &[],
            &[],
            &[wild]
        ));
        patterns.reverse();
    }
}

#[test]
fn nested_honor_properties_allow_the_same_wild_pair_in_either_order() {
    use mahjong_rules_core::matches_pattern;
    use HandPattern::*;
    let wild = TileKind::Joker(JokerSlot::General);
    let mut tiles = Vec::new();
    for wind in Wind::ALL {
        tiles.extend([TileKind::Wind(wind); 3]);
    }
    tiles.extend([TileKind::Dragon(Dragon::Red), wild]);
    let groups = SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: true,
        pair_ranks: None,
    };
    let properties = AllOf(vec![AllHonors, Custom("yao_jiu".into())]);
    let matches = |p| matches_pattern(&p, &tiles, &[], &[], &[wild]);
    // Four wind pungs leave the joker to pair with the red dragon.
    assert!(matches(AllOf(vec![groups.clone(), properties.clone()])));
    assert!(matches(AllOf(vec![properties, groups])));
}

#[test]
fn dealer_only_shape_accepts_a_dealer_draw() {
    let mut rules = preset_by_id("ningbo-three").unwrap();
    let clause = rules
        .rules
        .iter_mut()
        .flat_map(|rule| &mut rule.clauses)
        .find(|c| {
            matches!(
                c.effect,
                Effect::AcceptShape(HandPattern::SetsAndPair { .. })
            )
        })
        .unwrap();
    clause.when = Predicate::Fact(Fact::IsDealer);
    let r = rules.resolve(&[]).unwrap();
    let tiles = [
        ranks(Wan, "123"),
        ranks(Tong, "1235"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let mut input = draw(&r, tiles, TileKind::suited(Tong, 5), vec![]);
    assert!(score_win(&r, &input).is_err());
    input.context.winner = input.context.dealer;
    input.context.seat_wind = Wind::East;
    let quote = score_win(&r, &input);
    assert!(
        quote.is_ok(),
        "dealer completed a legal standard hand: {quote:?}"
    );
}

#[test]
fn action_pattern_preserves_a_called_fly_pong_in_a_conjunction() {
    use mahjong_rules_core::matches_action_pattern;
    let r = preset("malaysia-3p");
    let one = TileKind::suited(Tong, 1);
    let fly = TileKind::Joker(JokerSlot::General);
    let melds = [Meld {
        id: MeldId(1),
        kind: MeldKind::Pong,
        tiles: vec![one, one, fly],
        claimed_tile: Some(one),
        from: Some(SeatId(0)),
        concealed: false,
    }];
    let tiles = ranks(Tong, "34545678922");
    let matches =
        |p: &HandPattern| matches_action_pattern(&r, p, &tiles, &melds, &[], &[fly], false);
    let standard = HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: None,
    };
    let terminal = HandPattern::Custom("yao_jiu".into());
    // The called pong supplies the terminal in every interpretation.
    assert!(matches(&standard));
    assert!(matches(&terminal));
    assert!(matches(&HandPattern::AllOf(vec![standard, terminal])));
}

#[test]
fn alternative_nested_properties_allow_a_wild_pair_in_either_order() {
    use mahjong_rules_core::matches_pattern;
    use HandPattern::*;
    let wild = TileKind::Joker(JokerSlot::General);
    let mut tiles = ranks(Tong, "1113336668889");
    tiles.push(wild);
    let groups = SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: true,
        pair_ranks: None,
    };
    let properties = AnyOf(vec![
        AllHonors,
        AllOf(vec![Custom("qing_yi_se".into()), Custom("yao_jiu".into())]),
    ]);
    let matches = |p| matches_pattern(&p, &tiles, &[], &[], &[wild]);
    // The joker pairs the nine, leaving four dot triplets and a terminal.
    assert!(matches(AllOf(vec![groups.clone(), properties.clone()])));
    assert!(matches(AllOf(vec![properties, groups])));
}

#[test]
fn concealed_kong_only_shape_accepts_the_only_enabled_rob_source() {
    let mut rules = preset_by_id("ningbo-three").unwrap();
    for clause in rules.rules.iter_mut().flat_map(|rule| &mut rule.clauses) {
        if let Effect::ConfigurePriority(priority) = &mut clause.effect {
            priority.allow_rob_added_kong = false;
            priority.allow_rob_concealed_kong = true;
        }
    }
    let r = rules.resolve(&[]).unwrap();
    assert!(r.actions.priority.allow_rob_concealed_kong);
    assert!(!r.actions.priority.allow_rob_added_kong);
    // The supplier can hold all four 3-wan. The offered copy completes 123.
    let tiles = [
        ranks(Wan, "12"),
        ranks(Tong, "12355"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let mut input = draw(&r, tiles, TileKind::suited(Wan, 3), vec![]);
    input.source = WinSource::RobKong {
        offer: EventId(20),
        from: SeatId(2),
    };
    assert!(score_win(&r, &input).is_ok());
    let clause = rules
        .rules
        .iter_mut()
        .flat_map(|rule| &mut rule.clauses)
        .find(|c| {
            matches!(
                c.effect,
                Effect::AcceptShape(HandPattern::SetsAndPair { .. })
            )
        })
        .unwrap();
    clause.when = Predicate::Fact(Fact::RobConcealedKongWin);
    let guarded = rules.resolve(&[]).unwrap();
    let quote = score_win(&guarded, &input);
    assert!(
        quote.is_ok(),
        "only a concealed kong can be robbed: {quote:?}"
    );
}

#[test]
fn mixed_alternative_preserves_the_only_possible_four_sets_and_pair() {
    use mahjong_rules_core::find_decompositions_with_wildcards;
    use HandPattern::*;
    let mut rules = preset_by_id("ningbo-three").unwrap();
    let tiles = [
        ranks(Wan, "123"),
        ranks(Tong, "1235"),
        ranks(Tiao, "123789"),
    ]
    .concat();
    let wild = TileKind::suited(Wan, 8);
    let solve = |r: &ResolvedRuleset| {
        find_decompositions_with_wildcards(r, &tiles, wild, &[], &[], &[wild])
    };
    let expected = solve(&rules.resolve(&[]).unwrap());
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].sets.len(), 4);
    assert_eq!(expected[0].pair, Some(TileKind::suited(Tong, 5)));

    // All thirteen natural faces are distinct. One wild cannot give four copies.
    for clause in rules.rules.iter_mut().flat_map(|rule| &mut rule.clauses) {
        if let Effect::AcceptShape(shape @ SetsAndPair { .. }) = &mut clause.effect {
            *shape = AllOf(vec![
                AnyOf(vec![shape.clone(), Custom("gen".into())]),
                Not(Box::new(AllHonors)),
            ]);
        }
    }
    let actual = solve(&rules.resolve(&[]).unwrap());
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].sets, expected[0].sets);
    assert_eq!(actual[0].pair, expected[0].pair);
}
