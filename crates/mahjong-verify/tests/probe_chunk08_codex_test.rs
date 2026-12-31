use mahjong_core::Game;
use mahjong_rules_core::{classify_attempt, RulesetExt};
use mahjong_rules_presets::{riichi_wrc_2025, sanma_nuki, sichuan_xuezhan};
use mahjong_types::*;

fn config(ruleset: ResolvedRuleset) -> GameConfig {
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "resolution".into(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(7),
        seats: ruleset
            .seat_count()
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: SeatMap::new(),
        ruleset,
    }
}

#[test]
fn resolution_rejects_overlapping_dealer_discard_outcomes() {
    let mut base = riichi_wrc_2025();
    let owner = base
        .rules
        .iter_mut()
        .find(|r| {
            r.clauses
                .iter()
                .any(|c| c.hook == Hook::Attempt(ActionKind::Discard))
        })
        .unwrap();
    owner.clauses.push(Clause {
        hook: Hook::Attempt(ActionKind::Discard),
        when: Predicate::All(vec![
            Predicate::Fact(Fact::OwnDiscardTurn),
            Predicate::Fact(Fact::IsDealer),
        ]),
        effect: Effect::Impossible(BlockReason::RestrictedBy(owner.id.clone())),
    });
    let ruling = |rules: &Ruleset| {
        rules.resolve(&[]).map(|r| {
            classify_attempt(&r, ActionKind::Discard, |f| {
                matches!(f, Fact::IsDealer | Fact::OwnDiscardTurn)
            })
        })
    };
    let first = ruling(&base);
    for rule in &mut base.rules {
        rule.clauses.reverse();
    }
    let reversed = ruling(&base);
    assert!(
        first.is_err() && reversed.is_err(),
        "expected rejection in both orders, got {first:?} and {reversed:?}"
    );
}

#[test]
fn resolution_does_not_apply_all_honors_restriction_to_suited_tiles() {
    let change = RuleChange::Set(Rule {
        id: "honors".into(),
        clauses: vec![Clause {
            hook: Hook::Restrict(ActionKind::Discard),
            when: Predicate::Matches(HandPattern::AllHonors),
            effect: Effect::Impossible(BlockReason::RestrictedBy("honors".into())),
        }],
    });
    // Reject unsupported shape guards, or evaluate them on the actual hand.
    let Ok(rules) = riichi_wrc_2025().resolve(&[change]) else {
        return;
    };
    let (mut game, _) = Game::start(config(rules)).unwrap();
    let access = game.bind_seats();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("missing opening turn")
    };
    let key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let d = game
        .decision(access.get(SeatId::EAST).unwrap(), key)
        .unwrap();
    assert_eq!(d.view().phase, Phase::Discard);
    assert!(d.view().hand.iter().any(|t| t.kind.suit().is_some()));
    assert!(
        d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Discard(_))),
        "expected a discard, got {:?}",
        d.legal_actions()
    );
}

#[test]
fn resolution_blocks_hidden_wall_guard_on_qualifying_yaku() {
    let change = RuleChange::Set(Rule {
        id: "hidden_qualifier".into(),
        clauses: vec![Clause {
            hook: Hook::ScoreWin,
            when: Predicate::Not(Box::new(Predicate::Fact(Fact::HiddenWallTileMatches(
                TileKind::Wind(Wind::East),
            )))),
            effect: Effect::Award(PatternAwardSpec {
                pattern: "hidden_qualifier".into(),
                value: AwardValue::Fan(1),
                qualifying: true,
                excludes: vec![],
            }),
        }],
    });
    let result = riichi_wrc_2025()
        .resolve(&[change])
        .map(|r| r.winning.min_score_points);
    assert!(
        matches!(result, Err(RuleError::HiddenFactInActionHook { .. })),
        "expected hidden-fact error, got {result:?}"
    );
}

#[test]
fn resolution_limits_allowed_sichuan_changes_to_their_mechanic() {
    let change = RuleChange::Set(Rule {
        id: "cha_hua_zhu".into(),
        clauses: vec![Clause {
            hook: Hook::Setup,
            when: Predicate::Always,
            effect: Effect::ConfigureReferenceWin(ReferenceWinSpec::standard(
                "different rate",
                NativeAmount(10),
            )),
        }],
    });
    let base = sichuan_xuezhan();
    assert_eq!(
        base.resolve(&[]).unwrap().reference_rate,
        ExactRatio::from_int(100)
    );
    let result = base.resolve(&[change]).map(|r| r.reference_rate);
    assert!(
        result.is_err(),
        "unapproved reference rate resolved to {result:?}"
    );
}

#[test]
fn resolution_never_supplies_unusable_sanma_wall() {
    let preset = sanma_nuki();
    let mut table = preset
        .rules
        .iter()
        .find(|r| r.id.as_str() == "setup.table")
        .unwrap()
        .clone();
    table
        .clauses
        .retain(|c| !matches!(c.effect, Effect::SetWallProcedure(_)));
    // A missing mandatory procedure must fail resolution or get a usable default.
    let Ok(rules) = preset.resolve(&[RuleChange::Set(table)]) else {
        return;
    };
    let stacks = rules.setup.wall_procedure.seat_stacks.clone();
    let result = Game::start(config(rules)).map(|(g, _)| g.status());
    assert!(
        matches!(result, Ok(GameStatus::Waiting(_))),
        "resolved stacks {stacks:?}, start returned {result:?}"
    );
}

#[test]
fn resolution_rejects_missing_repeat_win_terms() {
    let base = mahjong_rules_presets::sichuan_xueliu();
    let result = base
        .resolve(&[RuleChange::Remove("xue_liu_cheng_he".into())])
        .map(|r| r.continuation.continuation);
    assert!(
        result.is_err(),
        "expected missing continuation error, got {result:?}"
    );
}

#[test]
fn resolution_rejects_immediate_expiration_fine_without_possible_payees() {
    let base = riichi_wrc_2025();
    let mut missed = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "penalty.missed_discard")
        .unwrap()
        .clone();
    let Effect::Punish(plan) = &mut missed.clauses[0].effect else {
        panic!("missing plan")
    };
    plan.penalty.recipients = Recipients::Winners;
    plan.penalty.amount = AmountFormula::TotalBeans(ExactRatio::from_int(600));
    let Ok(rules) = base.resolve(&[RuleChange::Set(missed)]) else {
        return;
    };
    let (mut game, _) = Game::start(config(rules)).unwrap();
    let access = game.bind_seats();
    let token = access.get(SeatId::EAST).unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("missing opening turn")
    };
    let key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let obligation = game.decision(token, key.clone()).unwrap().obligation;
    let tr = game
        .submit(token, Command::Expire { key, obligation })
        .unwrap();
    assert!(tr
        .events
        .iter()
        .any(|e| matches!(&e.kind, EventKind::Violation(_))));
    let paid = tr
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Paid(t) => Some(t.beans),
            _ => None,
        })
        .sum::<ExactRatio>();
    assert_eq!(
        paid,
        ExactRatio::from_int(600),
        "accepted an unpayable fine and emitted a violation"
    );
}

#[test]
fn resolution_keeps_shape_eligibility_guard_when_scoring() {
    let mut base = riichi_wrc_2025();
    let mut tiles = vec![];
    for (suit, ranks) in [
        (Suit::Wan, vec![1, 3, 9]),
        (Suit::Tong, vec![2, 6]),
        (Suit::Tiao, vec![4, 8]),
    ] {
        for n in ranks {
            tiles.extend([TileKind::suited(suit, n); 2]);
        }
    }
    let input = WinInput {
        hand: CompletedHand {
            winning_tile: tiles.pop().unwrap(),
            concealed: tiles,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            from: SeatId::WEST,
            discard: EventId(7),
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
            winner: SeatId::SOUTH,
            dealer: SeatId::EAST,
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
    };
    let quote = |rules: &ResolvedRuleset| {
        mahjong_rules_core::score_win(rules, &input).map(|q| q.native_gain)
    };
    assert!(quote(&base.resolve(&[]).unwrap()).unwrap().0 > 0);
    let seven_pairs = base
        .rules
        .iter_mut()
        .flat_map(|r| &mut r.clauses)
        .find(|c| {
            matches!(
                c.effect,
                Effect::AcceptShape(HandPattern::SevenPairs { .. })
            )
        })
        .unwrap();
    seven_pairs.when = Predicate::Fact(Fact::SelfDraw);
    let rules = base.resolve(&[]).unwrap();
    let result = quote(&rules);
    assert!(
        result.is_err(),
        "discard win on self-draw-only seven pairs scored {result:?}"
    );
    let mut self_draw = input;
    self_draw.source = WinSource::SelfDraw {
        draw: EventId(7),
        cause: DrawCause::Ordinary,
    };
    assert!(
        mahjong_rules_core::score_win(&rules, &self_draw)
            .unwrap()
            .native_gain
            .0
            > 0
    );
}

#[test]
fn resolution_prevents_custom_inventory_physical_id_aliasing() {
    let mut preset = riichi_wrc_2025();
    let mut entries = vec![(TileKind::Wind(Wind::East), 255); 257];
    entries.push((TileKind::Wind(Wind::West), 2));
    let table = preset
        .rules
        .iter_mut()
        .find(|r| r.id.as_str() == "setup.table")
        .unwrap();
    table
        .clauses
        .retain(|c| !matches!(c.effect, Effect::SetWallProcedure(_)));
    let inventory = table
        .clauses
        .iter_mut()
        .find(|c| matches!(c.effect, Effect::SetTileInventory(_)))
        .unwrap();
    inventory.effect = Effect::SetTileInventory(TileInventorySpec::Custom(entries));
    let Ok(rules) = preset.resolve(&[]) else {
        return;
    };
    let tiles = mahjong_rules_core::expand_inventory(&rules.setup.tile_inventory);
    let unique = tiles
        .iter()
        .map(|t| t.0)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        unique.len(),
        tiles.len(),
        "first and last physical copies: {:?} {:?}",
        tiles.first(),
        tiles.last()
    );
}

#[test]
fn resolution_excludes_last_discard_when_seven_pairs_forbids_it() {
    let mut base = riichi_wrc_2025();
    let mut tiles = vec![];
    for (suit, ranks) in [
        (Suit::Wan, vec![1, 3, 9]),
        (Suit::Tong, vec![2, 6]),
        (Suit::Tiao, vec![4, 8]),
    ] {
        for n in ranks {
            tiles.extend([TileKind::suited(suit, n); 2]);
        }
    }
    let input = WinInput {
        hand: CompletedHand {
            winning_tile: tiles.pop().unwrap(),
            concealed: tiles,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            from: SeatId::WEST,
            discard: EventId(7),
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
            winner: SeatId::SOUTH,
            dealer: SeatId::EAST,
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
    };
    let quote = |rules: &ResolvedRuleset| {
        mahjong_rules_core::score_win(rules, &input).map(|q| q.native_gain)
    };
    assert!(quote(&base.resolve(&[]).unwrap()).unwrap().0 > 0);
    let seven_pairs = base
        .rules
        .iter_mut()
        .flat_map(|r| &mut r.clauses)
        .find(|c| {
            matches!(
                c.effect,
                Effect::AcceptShape(HandPattern::SevenPairs { .. })
            )
        })
        .unwrap();
    seven_pairs.when = Predicate::Not(Box::new(Predicate::Fact(Fact::LastDiscard)));
    let Ok(rules) = base.resolve(&[]) else {
        return;
    };
    assert!(quote(&rules).unwrap().0 > 0);
    let mut last = input;
    last.context.is_last_discard = true;
    last.context.drawable_tiles_remaining = Some(0);
    let result = mahjong_rules_core::score_win(&rules, &last).map(|s| s.native_gain);
    assert!(
        result.is_err(),
        "seven pairs forbidden on the last discard scored {result:?}"
    );
}

#[test]
fn resolution_protects_sichuan_self_draw_terms_from_settlement_override() {
    let base = sichuan_xuezhan();
    let original = base.resolve(&[]).unwrap().payments.self_draw;
    assert_eq!(
        original,
        SelfDrawPaymentRule::AllActiveAddBase(NativeAmount(1))
    );
    let change = RuleChange::Set(Rule {
        id: "cha_hua_zhu".into(),
        clauses: vec![Clause {
            hook: Hook::Setup,
            when: Predicate::Always,
            effect: Effect::ConfigureSelfDrawPayment(SelfDrawPaymentRule::AllActiveAddBase(
                NativeAmount(100),
            )),
        }],
    });
    let result = base.resolve(&[change]).map(|r| r.payments.self_draw);
    assert!(
        result.is_err(),
        "unapproved self-draw payment resolved to {result:?}"
    );
}

#[test]
fn resolution_rejects_unpayable_end_turn_restriction_on_expiry() {
    let base = riichi_wrc_2025();
    let mut missed = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "penalty.missed_discard")
        .unwrap()
        .clone();
    missed.clauses[0].hook = Hook::Restrict(ActionKind::EndTurn);
    missed.clauses.push(Clause {
        hook: Hook::Attempt(ActionKind::EndTurn),
        when: Predicate::Fact(Fact::OwnDiscardTurn),
        effect: Effect::Legal,
    });
    let Effect::Punish(plan) = &mut missed.clauses[0].effect else {
        panic!("missing plan")
    };
    plan.penalty.recipients = Recipients::Winners;
    plan.penalty.amount = AmountFormula::TotalBeans(ExactRatio::from_int(600));
    let Ok(rules) = base.resolve(&[RuleChange::Set(missed)]) else {
        return;
    };
    let (mut game, _) = Game::start(config(rules)).unwrap();
    let access = game.bind_seats();
    let token = access.get(SeatId::EAST).unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("missing opening turn")
    };
    let key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let obligation = game.decision(token, key.clone()).unwrap().obligation;
    let tr = game
        .submit(token, Command::Expire { key, obligation })
        .unwrap();
    assert!(tr
        .events
        .iter()
        .any(|e| matches!(&e.kind, EventKind::Violation(_))));
    let paid = tr
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Paid(t) => Some(t.beans),
            _ => None,
        })
        .sum::<ExactRatio>();
    assert_eq!(
        paid,
        ExactRatio::from_int(600),
        "accepted an unpayable fine and emitted a violation"
    );
}

#[test]
fn resolution_rejects_sanma_reserve_too_small_for_indicator_pairs() {
    let base = sanma_nuki();
    let mut table = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "setup.table")
        .unwrap()
        .clone();
    let dead = table
        .clauses
        .iter_mut()
        .find_map(|c| match &mut c.effect {
            Effect::SetWallProcedure(wall) => Some(&mut wall.dead_wall),
            _ => None,
        })
        .unwrap();
    let pairs = u16::from(dead.dora_indicators) + u16::from(dead.kan_dora_indicators);
    assert!(pairs > 0);
    dead.reserved_tiles = 4 + 2 * pairs - 2;
    let reserve = dead.reserved_tiles;
    let Ok(rules) = base.resolve(&[RuleChange::Set(table)]) else {
        return;
    };
    let result = Game::start(config(rules)).map(|(g, _)| g.status());
    assert!(
        matches!(result, Ok(GameStatus::Waiting(_))),
        "resolution accepted {reserve} reserved tiles for {pairs} pairs, start returned {result:?}"
    );
}

#[test]
fn resolution_rejects_winner_only_pong_fallback_on_own_turn() {
    let base = riichi_wrc_2025();
    let mut actions = base
        .rules
        .iter()
        .find(|rule| rule.id.as_str() == "actions.core")
        .unwrap()
        .clone();
    // The two explicit response clauses already cover legal and illegal claims.
    let wrong_pong = actions
        .clauses
        .iter_mut()
        .find(|c| {
            c.hook == Hook::Attempt(ActionKind::Pong)
                && c.when == Predicate::Fact(Fact::OwnDiscardTurn)
        })
        .unwrap();
    wrong_pong.when = Predicate::Otherwise;
    let Effect::Punish(plan) = &mut wrong_pong.effect else {
        panic!("missing wrong-pong fine")
    };
    assert_eq!(plan.penalty.timing, PaymentTiming::Now);
    plan.penalty.recipients = Recipients::Winners;
    plan.penalty.amount = AmountFormula::TotalBeans(ExactRatio::from_int(600));
    let Ok(rules) = base.resolve(&[RuleChange::Set(actions)]) else {
        return;
    };
    let (mut game, _) = Game::start(config(rules)).unwrap();
    let access = game.bind_seats();
    let token = access.get(SeatId::EAST).unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("missing opening turn")
    };
    let key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let tr = game
        .submit(
            token,
            Command::Attempt {
                key,
                action: Action::Pong(None),
            },
        )
        .unwrap();
    assert!(tr.events.iter().any(|e| matches!(
        &e.kind,
        EventKind::Violation(v) if v.plan.penalty.recipients == Recipients::Winners
    )));
    let paid = tr
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Paid(t) => Some(t.beans),
            _ => None,
        })
        .sum::<ExactRatio>();
    assert_eq!(paid, ExactRatio::from_int(600), "unpaid opening Pong fine");
}
