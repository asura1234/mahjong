use mahjong_rules_core::*;
use mahjong_types::*;
use TileKind::Dragon as D;

fn standard(sets: u8) -> HandPattern {
    HandPattern::SetsAndPair {
        sets,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: None,
    }
}
fn rule(id: &str, effects: Vec<Effect>) -> Rule {
    Rule {
        id: id.into(),
        clauses: effects
            .into_iter()
            .map(|effect| Clause {
                hook: Hook::Setup,
                when: Predicate::Always,
                effect,
            })
            .collect(),
    }
}
fn base() -> Ruleset {
    Ruleset {
        edition_status: mahjong_types::EditionStatus::Provisional,
        id: "example".into(),
        version: "1".into(),
        name: "Example".into(),
        allowed_changes: ChangePolicy::Locked,
        rules: vec![rule(
            "setup",
            vec![
                Effect::SetSeatCount(SeatCount::Four),
                Effect::AcceptShape(standard(4)),
            ],
        )],
    }
}
fn resolved() -> ResolvedRuleset {
    base().resolve(&[]).unwrap()
}
fn tiles(wan: &str, tong: &str, tiao: &str) -> Vec<TileKind> {
    Suit::ALL
        .into_iter()
        .zip([wan, tong, tiao])
        .flat_map(|(s, ranks)| ranks.bytes().map(move |n| TileKind::suited(s, n - b'0')))
        .collect()
}
fn hand(mut tiles: Vec<TileKind>) -> WinInput {
    let winning_tile = tiles.pop().unwrap();
    WinInput {
        hand: CompletedHand {
            concealed: tiles,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            from: SeatId(1),
            discard: EventId(1),
        },
        context: ScoringContext {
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
            winner: SeatId(0),
            dealer: SeatId(3),
            active_seats: SeatCount::Four.seats().collect(),
            starting_seat_count: SeatCount::Four,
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
            wildcards: vec![],
            post_win_flips: vec![],
        },
    }
}
fn draw() -> WinSource {
    WinSource::SelfDraw {
        draw: EventId(1),
        cause: DrawCause::Ordinary,
    }
}
fn award(r: &mut ResolvedRuleset, name: &str, value: AwardValue, qualifying: bool) {
    r.scoring.patterns.push(PatternAwardSpec {
        pattern: name.into(),
        value,
        qualifying,
        excludes: vec![],
    })
}
fn check(r: &ResolvedRuleset, input: &WinInput, gain: i128, beans: &[ExactRatio]) {
    let score = r.score_win(input).unwrap();
    let transfers = compute_win_transfers(r, input, &score);
    assert_eq!(score.gold_beans, ExactRatio::from_int(gain));
    assert_eq!(transfers.iter().map(|t| t.beans).collect::<Vec<_>>(), beans);
    assert_eq!(
        transfers.iter().map(|t| t.native).sum::<ExactRatio>(),
        ExactRatio::from(score.native_gain)
    );
    assert_eq!(
        transfers.iter().map(|t| t.beans).sum::<ExactRatio>(),
        score.gold_beans
    );
    for (n, t) in transfers.iter().enumerate() {
        assert_eq!(t.to, Account::Seat(input.context.winner));
        assert_eq!(t.from, Account::Seat(SeatId(n as u8 + 1)));
        assert_eq!(r.native_to_beans(t.native), t.beans);
    }
}

#[test]
fn inventories() {
    use TileInventorySpec::*;
    for (spec, len) in [
        (Standard108, 108),
        (Standard136, 136),
        (Standard144, 144),
        (SichuanHongzhong112, 112),
        (Guangdong100, 100),
        (Kaxing84, 84),
        (RiichiRedFives136, 136),
        (Sanma108, 108),
        (Singapore148, 148),
        (Malaysian3p84, 84),
        (Vietnamese160, 160),
        (Custom(vec![(D(Dragon::Red), 3)]), 3),
    ] {
        let v = expand_inventory(&spec);
        assert_eq!(v.len(), len);
        assert_eq!(inventory_len(&spec), len);
        for (i, (id, _)) in v.iter().enumerate() {
            assert_eq!(id.0 as usize, i)
        }
        let counts = TileCounts::from_tiles(v.into_iter().map(|(_, t)| t));
        if spec == Malaysian3p84 {
            for j in 0..4 {
                assert_eq!(counts.get(TileKind::Flower(Flower::Extra(j))), 1)
            }
            assert_eq!(counts.get(TileKind::Joker(JokerSlot::General)), 4);
            assert_eq!(counts.iter().filter(|(k, _)| k.is_flower()).count(), 12);
        }
        if spec == RiichiRedFives136 {
            for s in Suit::ALL {
                assert_eq!(counts.get(TileKind::red_five(s)), 1);
                assert_eq!(counts.get(TileKind::suited(s, 5)), 3)
            }
        }
    }
}
#[test]
fn invalid_rule_combinations() {
    use RuleError::*;
    let mut r = base();
    assert_eq!(validate_rules(&[]), Err(MissingSeatCount));
    assert!(matches!(
        r.resolve(&[RuleChange::Remove("setup".into())]),
        Err(ForbiddenChange(_))
    ));
    r.rules.push(r.rules[0].clone());
    assert!(matches!(r.resolve(&[]), Err(DuplicateRuleId(_))));
    r.rules[1] = rule("second", vec![Effect::SetSeatCount(SeatCount::Three)]);
    assert_eq!(r.resolve(&[]), Err(MultipleSeatCounts));
    r.rules[1] = rule(
        "second",
        vec![Effect::RetireWinners, Effect::KeepWinnersActive],
    );
    assert_eq!(r.resolve(&[]), Err(ConflictingContinuation));
    r.rules[1] = rule(
        "second",
        vec![
            Effect::AdjustKong(KongPaymentRule::TransferToWinners),
            Effect::AdjustKong(KongPaymentRule::CancelOnGangShangPao),
        ],
    );
    assert!(matches!(r.resolve(&[]), Err(ConflictingEffect(_))));
    r.rules[1] = rule(
        "second",
        vec![Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
            "invalid",
            NativeAmount(0),
        ))],
    );
    assert_eq!(r.resolve(&[]), Err(InvalidReferenceWin));
    r.rules[1] = rule(
        "second",
        vec![Effect::Punish(ViolationPlan {
            code: "".into(),
            rule: "second".into(),
            penalty: Penalty {
                payer: Payer::Actor,
                recipients: Recipients::OtherActiveSeats,
                amount: AmountFormula::EachNative(NativeAmount(0)),
                timing: PaymentTiming::Now,
            },
            recovery: Recovery::EndHand,
        })],
    );
    assert!(matches!(r.resolve(&[]), Err(IncompleteViolationPlan(_))));
}
#[test]
fn visibility_is_checked_recursively() {
    for f in [
        Fact::SeatIsWinner,
        Fact::HiddenWallTileMatches(D(Dragon::Red)),
        Fact::CanWinOnOffered,
    ] {
        let mut r = base();
        r.rules[0].clauses.push(Clause {
            hook: Hook::Attempt(ActionKind::Discard),
            when: Predicate::Not(Box::new(Predicate::Fact(f))),
            effect: Effect::Legal,
        });
        assert!(matches!(
            r.resolve(&[]),
            Err(RuleError::HiddenFactInActionHook { .. })
        ));
    }
}
#[test]
fn features_ignore_names_and_order() {
    let mut r = base();
    r.rules.push(rule(
        "extra",
        vec![
            Effect::AcceptShape(HandPattern::ThirteenOrphans),
            Effect::RequireMissingSuit,
        ],
    ));
    let features = r.resolve(&[]).unwrap().features();
    r.name = "renamed".into();
    r.id = "other".into();
    r.rules.reverse();
    for rule in &mut r.rules {
        rule.clauses.reverse()
    }
    assert_eq!(features, r.resolve(&[]).unwrap().features())
}
#[test]
fn multiple_interpretations_and_pair_policy() {
    let mut r = resolved();
    let seven = HandPattern::SevenPairs {
        allow_duplicates: true,
    };
    r.winning.accepted_shapes.push(seven.clone());
    let t = tiles("11223344556677", "", "");
    let ds = find_decompositions(&r, &t[..13], t[13], &[], &[]);
    assert_eq!(ds.len(), 4);
    assert!(ds.iter().any(|d| d.pattern == seven));
    let dup = tiles("11112233445566", "", "");
    assert!(matches_pattern(&seven, &dup, &[], &[], &[]));
    assert!(!matches_pattern(
        &HandPattern::SevenPairs {
            allow_duplicates: false
        },
        &dup,
        &[],
        &[],
        &[]
    ));
    assert_eq!(shanten(&r, &t, &[], None), -1);
}
#[test]
fn thirteen_orphans_and_red_five() {
    let mut t = tiles("19", "19", "19");
    t.extend(Wind::ALL.map(TileKind::Wind));
    t.extend(Dragon::ALL.map(D));
    let mut r = resolved();
    r.winning.accepted_shapes.push(HandPattern::ThirteenOrphans);
    assert_eq!(shanten(&r, &t, &[], None), 0);
    assert_eq!(winning_tiles(&r, &t, &[], &[], None, None).len(), 13);
    t.push(t[0]);
    assert!(matches_pattern(
        &HandPattern::ThirteenOrphans,
        &t,
        &[],
        &[],
        &[]
    ));
    let mut t = tiles("123456", "333", "78955");
    t[4] = TileKind::red_five(Suit::Wan);
    assert!(matches_pattern(&standard(4), &t, &[], &[], &[]));
    assert!(can_pong(
        &[
            TileKind::red_five(Suit::Wan),
            TileKind::suited(Suit::Wan, 5)
        ],
        TileKind::suited(Suit::Wan, 5)
    ));
}
#[test]
fn taiwan_and_changsha() {
    let mut r = resolved();
    r.winning.accepted_shapes = vec![standard(5)];
    r.setup.starting_hand_size = 16;
    let t = tiles("123456", "222345", "78955");
    assert!(matches_pattern(&standard(5), &t, &[], &[], &[]));
    assert_eq!(shanten(&r, &t[..16], &[], None), 0);
    assert_eq!(shanten(&r, &t, &[], None), -1);
    let p = HandPattern::SetsAndPair {
        sets: 4,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: Some(vec![2, 5, 8]),
    };
    for (rank, ok) in [("22", true), ("55", true), ("88", true), ("66", false)] {
        assert_eq!(
            matches_pattern(&p, &tiles("123456", "123789", rank), &[], &[], &[]),
            ok
        );
    }
}
#[test]
fn constrained_jokers() {
    use WildcardConstraint::*;
    let j = TileKind::Joker(JokerSlot::General);
    let mut r = resolved();
    r.setup.wildcards.push(WildcardConfig {
        wildcards: vec![j],
        constraint: RestrictedSuit(Suit::Tong),
        dynamic_indicator: None,
        max_per_hand: None,
        no_wildcard_bonus_fan: None,
    });
    let set = tiles("123456", "12", "77755");
    let pair = tiles("123456", "1235", "777");
    let wins =
        |r: &ResolvedRuleset, t: &[TileKind]| !find_decompositions(r, t, j, &[], &[]).is_empty();
    assert!(wins(&r, &set) && wins(&r, &pair));
    r.setup.wildcards[0].constraint = RestrictedSuit(Suit::Tiao);
    assert!(!wins(&r, &set));
    r.setup.wildcards[0].constraint = SetsOnly;
    assert!(wins(&r, &set));
    assert!(!wins(&r, &pair));
    r.setup.wildcards[0].constraint = HonorOnly;
    assert!(!wins(&r, &pair));
    let mut honors = tiles("123456", "123", "777");
    honors.push(D(Dragon::Green));
    assert!(wins(&r, &honors));
}
#[test]
fn waits_and_stock() {
    let r = resolved();
    for (wan, win, role) in [
        ("13", 2, WaitRole::ClosedWait),
        ("12", 3, WaitRole::EdgeWait),
        ("89", 7, WaitRole::EdgeWait),
        ("23", 4, WaitRole::OpenWait),
    ] {
        let t = tiles(wan, "123456", "77755");
        let w = TileKind::suited(Suit::Wan, win);
        assert_eq!(shanten(&r, &t, &[], None), 0);
        assert_eq!(
            detect_wait_role(&find_decompositions(&r, &t, w, &[], &[])[0], w),
            role
        );
        assert!(winning_tiles(&r, &t, &[], &[], None, None).contains(&w));
        assert!(winning_tiles(&r, &t, &[], &[], None, Some(&TileCounts::new())).is_empty());
        assert!(winning_tiles(&r, &t, &[], &[], Some(Suit::Tong), None).is_empty());
    }
    let t = tiles("123", "456789", "7775");
    let w = TileKind::suited(Suit::Tiao, 5);
    assert_eq!(
        detect_wait_role(&find_decompositions(&r, &t, w, &[], &[])[0], w),
        WaitRole::SingleWait
    );
    assert_eq!(shanten(&r, &tiles("13579", "1357", "1357"), &[], None), 4);
}

#[test]
fn sichuan_examples() {
    let mut r = resolved();
    r.setup.require_missing_suit = true;
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(1));
    award(&mut r, "gen", AwardValue::Fan(1), false);
    award(&mut r, "zi_mo", AwardValue::Fan(1), false);
    award(&mut r, "dui_dui_hu", AwardValue::Fan(1), true);
    let mut i = hand(tiles("123456", "33378955", ""));
    i.context.missing_suit = Some(Suit::Tiao);
    check(&r, &i, 100, &[ExactRatio::from_int(100)]);
    i.source = draw();
    check(&r, &i, 600, &[ExactRatio::from_int(200); 3]);
    i.context.active_seats.pop();
    check(&r, &i, 400, &[ExactRatio::from_int(200); 2]);
    let mut i = hand(tiles("111333", "44466622", ""));
    i.context.missing_suit = Some(Suit::Tiao);
    i.source = draw();
    check(&r, &i, 900, &[ExactRatio::from_int(300); 3]);
    r.payments.self_draw = SelfDrawPaymentRule::AllActiveAddFan(1);
    check(&r, &i, 1200, &[ExactRatio::from_int(400); 3]);
    i.context.missing_suit = Some(Suit::Wan);
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
}
#[test]
fn mcr_minimum_and_transfers() {
    let mut r = resolved();
    r.payments.self_draw = SelfDrawPaymentRule::McrStandard {
        base_per_seat: NativeAmount(8),
    };
    r.reference_rate = ExactRatio::new(100, 32).unwrap();
    r.winning.min_score_points = 8;
    r.winning.min_score_excludes_bonus = true;
    for (name, value) in [
        ("wu_fan_hu", 8),
        ("hun_yi_se", 6),
        ("lian_liu", 1),
        ("zi_mo", 1),
        ("si_gui_yi", 2),
        ("bian_hu", 1),
    ] {
        award(&mut r, name, AwardValue::Points(value), true);
    }
    award(&mut r, "hua_pai", AwardValue::Points(1), false);
    let mut t = tiles("123", "456", "345");
    t.extend([TileKind::Wind(Wind::West); 2]);
    t.swap(6, 10);
    let mut i = hand(t);
    i.hand.melds.push(Meld {
        id: MeldId(0),
        tiles: tiles("", "777", ""),
        kind: MeldKind::Pong,
        claimed_tile: None,
        concealed: false,
        from: Some(SeatId(3)),
    });
    check(&r, &i, 100, &[50, 25, 25].map(ExactRatio::from_int));
    let mut t = tiles("", "123456777", "");
    t.extend([TileKind::Wind(Wind::West); 2]);
    t.swap(5, 10);
    let mut j = hand(t);
    j.hand.melds = i.hand.melds;
    j.hand.melds[0].tiles = tiles("", "888", "");
    j.hand.flowers.push(TileKind::Flower(Flower::Summer));
    assert_eq!(r.score_win(&j), Err(ScoreError::IneligibleWin));
    j.hand.flowers.clear();
    j.source = draw();
    check(&r, &j, 150, &[ExactRatio::from_int(50); 3]);
}
#[test]
fn wrc_pinfu_and_dora() {
    let mut r = resolved();
    r.reference_rate = ExactRatio::new(100, 1000).unwrap();
    r.winning.require_qualifying_pattern = true;
    r.winning.min_score_points = 1;
    r.winning.min_score_excludes_bonus = true;
    award(&mut r, "pinfu", AwardValue::Fan(1), true);
    award(&mut r, "dora", AwardValue::Fan(1), false);
    award(&mut r, "ura_dora", AwardValue::Fan(1), false);
    let mut i = hand(tiles("12355", "345678", "234"));
    check(&r, &i, 100, &[ExactRatio::from_int(100)]);
    i.context.dora_indicators = tiles("4", "", "");
    i.context.ura_dora_indicators = tiles("4", "", "");
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(3900));
    i.hand.concealed.swap_remove(4);
    i.hand.concealed.push(i.hand.winning_tile);
    i.hand.winning_tile = TileKind::suited(Suit::Wan, 5);
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
}
#[test]
fn fractional_self_draw_and_source_restrictions() {
    let mut r = resolved();
    r.reference_rate = ExactRatio::new(100, 3).unwrap();
    r.actions.priority.forbid_ordinary_discard_win = true;
    let mut i = hand(tiles("123456", "333789", "55"));
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
    i.source = draw();
    check(&r, &i, 100, &[ExactRatio::new(100, 3).unwrap(); 3]);
    i.hand.concealed.pop();
    assert_eq!(r.score_win(&i), Err(ScoreError::InvalidHand));
}

#[test]
fn riichi_adds_ura_and_red_only_after_a_qualifying_yaku() {
    let mut r = resolved();
    r.setup.tile_inventory = TileInventorySpec::RiichiRedFives136;
    r.winning.require_qualifying_pattern = true;
    r.winning.min_score_points = 1;
    r.winning.min_score_excludes_bonus = true;
    r.actions.declarations.push(DeclarationConfig {
        kind: DeclarationKind::Riichi,
        deposit_native: NativeAmount(1000),
        requires_closed: true,
        requires_ready: true,
        exposes_hand: false,
        locks_hand: true,
        refund_deposit_on_ron: true,
        first_declarer_draw_fee: Default::default(),
    });
    for name in ["riichi", "aka_dora", "ura_dora", "dora"] {
        award(&mut r, name, AwardValue::Fan(1), name == "riichi")
    }
    let mut i = hand(tiles("12355", "345678", "234"));
    i.hand.concealed[3] = TileKind::red_five(Suit::Wan);
    i.context.dora_indicators = tiles("4", "", "");
    i.context.ura_dora_indicators = tiles("", "4", "");
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
    i.context.declared.push(DeclarationKind::Riichi);
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.patterns.iter().map(|a| a.fan).sum::<u32>(), 5);
    assert_eq!(score.native_gain, NativeAmount(8000));
}

#[test]
fn different_jokers_cannot_borrow_each_others_permissions() {
    let mut r = resolved();
    r.setup.tile_inventory = TileInventorySpec::Vietnamese160;
    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    for (slot, constraint) in [
        (1, WildcardConstraint::RestrictedSuit(Suit::Tong)),
        (5, WildcardConstraint::HonorOnly),
        (6, WildcardConstraint::HonorOnly),
    ] {
        r.setup.wildcards.push(WildcardConfig {
            wildcards: vec![joker(slot)],
            constraint,
            dynamic_indicator: None,
            max_per_hand: Some(1),
            no_wildcard_bonus_fan: None,
        });
    }
    let mut t = tiles("123456", "12", "777");
    t.extend([joker(1), D(Dragon::Red)]);
    assert!(!find_decompositions(&r, &t, joker(5), &[], &[]).is_empty());
    assert!(find_decompositions(&r, &t, joker(6), &[], &[]).is_empty());
    assert!(find_decompositions(&r, &t, joker(1), &[], &[]).is_empty());
}

#[test]
fn a_declared_kong_consumes_one_set_and_four_copies() {
    let r = resolved();
    let w = D(Dragon::Red);
    let m = Meld {
        id: MeldId(0),
        tiles: vec![w; 4],
        kind: MeldKind::ConcealedKong,
        claimed_tile: None,
        from: None,
        concealed: true,
    };
    let t = tiles("123", "345", "7855");
    let melds = &mut [m];
    assert!(is_closed_hand(melds));
    assert_eq!(count_roots(&t, melds), 1);
    assert_eq!(shanten(&r, &t, melds, None), 0);
    let wins = winning_tiles(&r, &t, melds, &[], None, None);
    let six = TileKind::suited(Suit::Tiao, 6);
    let nine = TileKind::suited(Suit::Tiao, 9);
    assert_eq!(wins, [six, nine]);
    melds[0].tiles = vec![six; 4];
    assert_eq!(winning_tiles(&r, &t, melds, &[], None, None), [nine]);
}
