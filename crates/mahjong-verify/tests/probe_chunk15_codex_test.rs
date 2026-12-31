use mahjong_core::{wall::Wall, Game};
use mahjong_rules_core::expand_inventory;
use mahjong_rules_core::{compute_win_transfers, ResolvedRulesetExt, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const HK: &str = "hong-kong-qingzhang";
const TW: &str = "taiwan-16";
const MCR: &str = "mcr-144";

fn rules(id: &str) -> ResolvedRuleset {
    preset_by_id(id).unwrap().resolve(&[]).unwrap()
}

// Standard m/p/s notation, with 0 for a red five and 1z..4z for winds.
fn tiles(text: &str) -> Vec<TileKind> {
    let mut result = vec![];
    for group in text.split_whitespace() {
        let (ranks, suffix) = group.split_at(group.len() - 1);
        for digit in ranks.chars() {
            let rank = digit.to_digit(10).unwrap() as u8;
            if suffix == "z" {
                result.push(TileKind::Wind(Wind::ALL[rank as usize - 1]));
            } else {
                let suit = match suffix {
                    "m" => Wan,
                    "p" => Tong,
                    "s" => Tiao,
                    _ => panic!("bad group {group}"),
                };
                result.push(if rank == 0 {
                    TileKind::red_five(suit)
                } else {
                    TileKind::suited(suit, rank)
                });
            }
        }
    }
    result
}

fn ron(from: SeatId) -> WinSource {
    WinSource::Discard {
        discard: EventId(20),
        from,
    }
}
fn input(winner: SeatId, hand: &str, source: WinSource) -> WinInput {
    let mut concealed = tiles(hand);
    let winning_tile = concealed.pop().unwrap();
    WinInput {
        hand: CompletedHand {
            concealed,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source,
        context: ScoringContext {
            winner,
            dealer: E,
            active_seats: SEATS.to_vec(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::ALL[winner.index()],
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
            post_win_flips: vec![],
        },
    }
}

#[test]
fn mcr_seven_pairs_is_not_all_melded() {
    let i = input(E, "1122m 4455p 7788s 11z", ron(S));
    let score = rules("mcr-botzone-136").score_win(&i).unwrap();
    assert_eq!(score.native_gain, NativeAmount(24 + 24), "{score:?}");
}

#[test]
fn nine_gates_ron_requires_nine_sided_wait() {
    // The last 1m completes the terminal pung. East held only two 1m tiles.
    let i = input(E, "1123455678999m 1m", ron(S));
    let awards = [MCR, "mcr-botzone-136", HK].map(|id| {
        let score = rules(id).score_win(&i).unwrap();
        score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "jiu_lian_bao_deng")
    });
    assert_eq!(awards, [false; 3]);
    let true_wait = input(E, "1112345678999m 5m", ron(S));
    for id in [MCR, "mcr-botzone-136", HK] {
        assert!(rules(id)
            .score_win(&true_wait)
            .unwrap()
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "jiu_lian_bao_deng"));
    }
}

fn concealed_kong() -> Meld {
    Meld {
        id: MeldId(1),
        kind: MeldKind::ConcealedKong,
        tiles: tiles("2222m"),
        claimed_tile: None,
        from: None,
        concealed: true,
    }
}

#[test]
fn hk_concealed_kong_excludes_four_concealed_triplets() {
    let mut i = input(E, "444p 777s 888m 55p", ron(S));
    i.hand.melds.push(concealed_kong());
    // All triplets and no flowers, four faan.
    let score = rules(HK).score_win(&i).unwrap();
    assert_eq!(score.native_gain, NativeAmount(2 * 16), "{score:?}");
}

#[test]
fn hk_concealed_kong_cannot_supply_closed_hand_floor() {
    let mut i = input(E, "111z 456p 789s 55p", ron(S));
    i.hand.flowers.push(TileKind::Flower(Flower::Summer));
    i.hand.melds.push(concealed_kong());
    // Only East as seat and prevailing wind, two faan.
    assert_eq!(rules(HK).score_win(&i), Err(ScoreError::IneligibleWin));
}

#[test]
fn mcr_mixed_kongs_and_all_simples_meet_the_minimum() {
    let mut i = input(E, "345s 55p 67m 8m", ron(S));
    i.hand.melds.push(concealed_kong());
    i.hand.melds.push(Meld {
        id: MeldId(2),
        kind: MeldKind::OpenKong,
        tiles: tiles("8888p"),
        claimed_tile: Some(TileKind::suited(Tong, 8)),
        from: Some(N),
        concealed: false,
    });
    for id in [MCR, "mcr-botzone-136"] {
        let quote = rules(id).score_win(&i).unwrap();
        assert_eq!(quote.native_gain, NativeAmount(32), "{quote:?}");
        let kong_points = |name| {
            quote
                .patterns
                .iter()
                .filter(|p| p.pattern.as_str() == name)
                .map(|p| p.points)
                .sum::<i128>()
        };
        assert_eq!(
            [
                kong_points("shuang_ming_gang"),
                kong_points("an_gang"),
                kong_points("ming_gang")
            ],
            [4, 2, 0]
        );
    }
}

#[test]
fn botzone_private_cursor_is_part_of_the_resolved_features() {
    let mut bot = preset_by_id("mcr-botzone-136").unwrap();
    bot.id = "practice-botzone".into();
    let features = bot.resolve(&[]).unwrap().features();
    assert_eq!(features, rules("mcr-botzone-136").features());
    assert_eq!(
        features.gameplay.unwrap().wall_procedure.deal_order,
        DealOrder::PrivateReverseSegments
    );
    assert_eq!(
        rules(MCR).setup.wall_procedure.deal_order,
        DealOrder::SharedHead
    );
}

#[test]
fn hk_promoter_pays_three_shares_including_one_robbery_fan() {
    let r = rules(HK);
    assert!(r
        .features()
        .settlement_rules
        .contains(&SettlementRule::RobbedAddedKong(
            RobbedKongPayment::PromoterAllShares
        )));
    let mut i = input(S, "123m 45677p 234789s", ron(W));
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(16));
    i.source = WinSource::RobKong {
        offer: EventId(21),
        from: W,
    };
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.native_gain, NativeAmount(48));
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "qiang_gang_hu" && p.fan == 1));
    let payments = compute_win_transfers(&r, &i, &score);
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0].from, Account::Seat(W));
    assert_eq!(payments[0].native, ExactRatio::from_int(48));
}

#[test]
fn hk_and_taiwan_dealt_wins_require_the_opening_fact() {
    for (id, hand) in [
        (HK, "123m 45677p 234789s"),
        (TW, "123m 45677p 234789s 567m"),
    ] {
        let r = rules(id);
        let mut i = input(
            E,
            hand,
            WinSource::SelfDraw {
                draw: EventId(1),
                cause: DrawCause::Ordinary,
            },
        );
        assert!(!r
            .score_win(&i)
            .unwrap()
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "tian_hu"));
        i.context.dealer_opening_hand = true;
        let score = r.score_win(&i).unwrap();
        let award = score
            .patterns
            .iter()
            .find(|p| p.pattern.as_str() == "tian_hu")
            .unwrap();
        if id == HK {
            assert_eq!(score.native_gain, NativeAmount(384));
        } else {
            assert_eq!(award.points, 240);
        }
    }
}

#[test]
fn declared_flower_awards_keep_fixed_values_and_the_exposer_as_payer() {
    let flowers = Flower::STANDARD_EIGHT.map(TileKind::Flower);
    for (id, count, name, gain) in [
        (HK, 7, "xiao_hua_hu", 24),
        (HK, 8, "da_hua_hu", 384),
        (TW, 8, "ba_xian_guo_hai", 340),
    ] {
        let mut i = input(
            S,
            "123m 45677p 23478s 1s",
            WinSource::Other(WinOrigin::FlowerWin),
        );
        i.hand.winning_tile = flowers[count - 1];
        i.hand.flowers = flowers[..count].to_vec();
        if id == TW {
            i.hand.concealed.extend(tiles("567m"));
        }
        let r = rules(id);
        let score = r.score_win(&i).unwrap();
        assert_eq!(score.native_gain, NativeAmount(gain), "{score:?}");
        assert!(score.patterns.iter().any(|p| p.pattern.as_str() == name));
        if id == TW {
            i.hand.flowers.pop();
            i.source = ron(W);
            let score = r.score_win(&i).unwrap();
            assert_eq!(score.native_gain, NativeAmount(110));
            assert!(score
                .patterns
                .iter()
                .any(|p| p.pattern.as_str() == "qi_qiang_yi"));
            let transfers = compute_win_transfers(&r, &i, &score);
            assert_eq!(transfers.len(), 1);
            assert_eq!(transfers[0].from, Account::Seat(W));
        }
    }
}

fn config(id: &str, seed: u64) -> GameConfig {
    let ruleset = preset_by_id(id).unwrap().resolve(&[]).unwrap();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: id.into(),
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
        dealer: E,
        seed: ShuffleSeed(seed),
    }
}

// Reserve particular draw indices, filling the rest with the remaining physical copies.
fn fixed_game(id: &str, slots: &[(usize, TileKind)]) -> (Game, Transition) {
    let cfg = config(id, 0);
    let p = &cfg.ruleset.setup.wall_procedure;
    let mut pool = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    let mut order = vec![None; pool.len()];
    for &(idx, k) in slots {
        let i = pool.iter().position(|t| t.1 == k).unwrap();
        assert!(order[idx].replace(pool.remove(i)).is_none());
    }
    let mut pool = pool.into_iter();
    let mut ring: Vec<_> = order
        .into_iter()
        .map(|v| v.unwrap_or_else(|| pool.next().unwrap()))
        .collect();
    let rolls =
        vec![DiceRoll::new(vec![2; p.dice.num_dice as usize]); p.dice.rolls_per_hand as usize];
    let start = Wall::build_with_fixed_dice(p.clone(), ring.clone(), E, rolls.clone())
        .unwrap()
        .break_index();
    ring.rotate_right(start);
    Game::start_with_fixed_dice(cfg, ring, rolls).unwrap()
}

fn play(g: &mut Game, seat: SeatId, choose: impl Fn(&Action) -> bool) -> Transition {
    let bindings = g.bind_seats();
    let access = bindings.get(seat).unwrap();
    let GameStatus::Waiting(keys) = g.status() else {
        panic!("game finished")
    };
    let key = keys.into_iter().find(|k| k.seat == seat).unwrap();
    let decision = g.decision(access, key.clone()).unwrap();
    let action = decision
        .legal_actions()
        .iter()
        .find(|a| choose(a))
        .unwrap()
        .clone();
    let transition = g.submit(access, Command::Attempt { key, action }).unwrap();
    g.verify_tile_conservation().unwrap();
    transition
}

fn respond(g: &mut Game, claim: Option<(SeatId, Action)>) {
    let GameStatus::Waiting(keys) = g.status() else {
        panic!("expected claim window")
    };
    for key in keys {
        let requested = match &claim {
            Some((seat, action)) if *seat == key.seat => action,
            _ => &Action::Pass,
        };
        play(g, key.seat, |a| a == requested);
    }
}

fn dealer_win(id: &str, hand: &str) -> WinScore {
    let slots: Vec<_> = [
        0, 1, 2, 3, 16, 17, 18, 19, 32, 33, 34, 35, 48, 49, 50, 51, 64,
    ]
    .into_iter()
    .map(|index| if id == HK && index == 49 { 52 } else { index })
    .zip(tiles(hand))
    .collect();
    let (mut g, _) = fixed_game(id, &slots);
    let t = play(&mut g, E, |a| matches!(a, Action::Win | Action::OpeningWin));
    t.events
        .into_iter()
        .find_map(|e| match e.kind {
            EventKind::Won { score, .. } => Some(score),
            _ => None,
        })
        .unwrap()
}

#[test]
fn hk_dealer_dealt_win_gets_heavenly_hand() {
    let score = dealer_win(HK, "123m 45677p 234789s");
    assert_eq!(score.native_gain, NativeAmount(3 * 128), "{score:?}");
}

#[test]
fn taiwan_dealer_dealt_win_gets_heavenly_hand() {
    let score = dealer_win(TW, "123m 45677p 234789s 567m");
    assert!(
        score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "tian_hu" && p.points == 240),
        "{score:?}"
    );
}

#[test]
fn hk_taking_replacement_forfeits_seventh_flower() {
    let slots: Vec<_> = [4, 5, 6, 7, 20, 21, 53, 75]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (mut g, _) = fixed_game(HK, &slots);
    play(&mut g, E, |a| matches!(a, Action::Discard(_)));
    respond(&mut g, None);
    play(&mut g, S, |a| *a == Action::Draw);
    let can_declare = |g: &mut Game| {
        let GameStatus::Waiting(keys) = g.status() else {
            panic!()
        };
        let bindings = g.bind_seats();
        g.decision(bindings.get(S).unwrap(), keys[0].clone())
            .unwrap()
            .legal_actions()
            .contains(&Action::FlowerWin)
    };
    assert!(can_declare(&mut g));
    play(&mut g, S, |a| matches!(a, Action::ExposeFlower(_)));
    assert!(
        !can_declare(&mut g),
        "FlowerWin still legal after replacement"
    );
}

#[test]
fn taiwan_seven_holder_can_claim_eighth_exposure() {
    let slots: Vec<_> = [0, 1, 2, 3, 16, 17, 18, 4]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (mut g, t) = fixed_game(TW, &slots);
    let exposed: Vec<_> = t
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::FlowerExposed(f) => Some(f.seat),
            _ => None,
        })
        .collect();
    assert_eq!(exposed, [E, E, E, E, E, E, E, S]);
    let GameStatus::Waiting(keys) = g.status() else {
        panic!()
    };
    let bindings = g.bind_seats();
    let actions = g
        .decision(
            bindings.get(E).unwrap(),
            keys.into_iter().find(|k| k.seat == E).unwrap(),
        )
        .unwrap();
    assert!(
        actions.legal_actions().contains(&Action::FlowerWin),
        "no FlowerWin after South exposed flower eight"
    );
    let r = g.full_record();
    let mut passed = Game::replay(&r, r.meta.resume_point).unwrap();
    let resumed = play(&mut passed, E, |a| *a == Action::Pass);
    assert!(resumed
        .events
        .iter()
        .any(|e| matches!(&e.kind,EventKind::Drawn(d) if d.seat==S)));
    let exposure = t
        .events
        .iter()
        .rev()
        .find(|e| matches!(e.kind, EventKind::FlowerExposed(_)))
        .unwrap()
        .sequence;
    let tr = play(&mut g, E, |a| *a == Action::FlowerWin);
    assert!(tr.events.iter().any(|e|matches!(&e.kind,EventKind::Won{seat:E,source:WinSource::Discard{discard,from:S},..} if *discard==exposure)));
    assert!(matches!(g.status(), GameStatus::Finished(_)));
    let r = g.full_record();
    assert_eq!(
        g.status(),
        Game::replay(&r, r.meta.resume_point).unwrap().status()
    );
}

#[test]
fn hong_kong_dealt_seven_can_declare_before_first_draw() {
    let slots: Vec<_> = [4, 5, 6, 7, 20, 21, 22, 75]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (mut g, _) = fixed_game(HK, &slots);
    play(&mut g, E, |a| matches!(a, Action::Discard(_)));
    respond(&mut g, None);
    let GameStatus::Waiting(keys) = g.status() else {
        panic!()
    };
    let bindings = g.bind_seats();
    let d = g
        .decision(bindings.get(S).unwrap(), keys[0].clone())
        .unwrap();
    assert!(d.legal_actions().contains(&Action::Draw));
    assert!(
        d.legal_actions().contains(&Action::FlowerWin),
        "{:?}",
        d.legal_actions()
    );
    let tr = play(&mut g, S, |a| *a == Action::FlowerWin);
    assert!(!tr
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Drawn(_))));
    assert!(matches!(g.status(), GameStatus::Finished(_)));
    let r = g.full_record();
    assert_eq!(
        g.status(),
        Game::replay(&r, r.meta.resume_point).unwrap().status()
    );
}

#[test]
fn taiwan_dealt_eight_wins_before_replacement() {
    let slots: Vec<_> = [0, 1, 2, 3, 16, 17, 18, 19]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (g, t) = fixed_game(TW, &slots);
    let replacements = t
        .events
        .iter()
        .filter(|e| matches!(e.kind, EventKind::Drawn(_)))
        .count();
    assert!(replacements < 8, "took {replacements} replacements");
    assert!(matches!(g.status(), GameStatus::Finished(_)));
}

fn first_turn_win(id: &str, on_discard: bool) -> WinScore {
    let mut slots: Vec<_> = [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49, 53, 54, 55]
        .into_iter()
        .map(|i| if id == TW && i == 49 { 52 } else { i })
        .zip(tiles(if id == TW {
            "123m 45677p 23478s 567m"
        } else {
            "123m 45677p 23478s"
        }))
        .collect();
    slots.push((if on_discard { 0 } else { 53 }, TileKind::suited(Tiao, 9)));
    let (mut g, _) = fixed_game(id, &slots);
    let h = g.snapshot().seat_states[0]
        .hand
        .iter()
        .find(|t| t.2 == TileKind::suited(Tiao, 9))
        .map(|t| t.1);
    play(&mut g, E, |a| {
        if on_discard {
            *a == Action::Discard(h.unwrap())
        } else {
            matches!(a, Action::Discard(_))
        }
    });
    let t = if on_discard {
        let GameStatus::Waiting(keys) = g.status() else {
            panic!()
        };
        let mut last = None;
        for key in keys {
            last = Some(play(&mut g, key.seat, |a| {
                *a == if key.seat == S {
                    Action::Win
                } else {
                    Action::Pass
                }
            }));
        }
        last.unwrap()
    } else {
        respond(&mut g, None);
        play(&mut g, S, |a| *a == Action::Draw);
        play(&mut g, S, |a| *a == Action::Win)
    };
    t.events
        .into_iter()
        .find_map(|e| match e.kind {
            EventKind::Won { score, .. } => Some(score),
            _ => None,
        })
        .unwrap()
}

#[test]
fn hk_and_taiwan_first_discard_gets_earthly_hand() {
    let results = [HK, TW].map(|id| {
        let s = first_turn_win(id, true);
        s.patterns.iter().any(|p| p.pattern.as_str() == "di_hu")
    });
    assert_eq!(results, [true, true]);
}

#[test]
fn hk_first_self_draw_gets_blessing_of_man() {
    let s = first_turn_win(HK, false);
    assert!(
        s.patterns.iter().any(|p| p.pattern.as_str() == "ren_hu"),
        "{s:?}"
    );
}

#[test]
fn botzone_segment_deal_survives_metadata_rename() {
    let cfg = config("mcr-botzone-136", 17);
    let mut alias = cfg.clone();
    let mut definition = preset_by_id("mcr-botzone-136").unwrap();
    definition.id = "practice-botzone".into();
    alias.ruleset = definition.resolve(&[]).unwrap();
    assert_eq!(cfg.ruleset.features(), alias.ruleset.features());
    let (original, _) = Game::start(cfg).unwrap();
    let (renamed, _) = Game::start(alias).unwrap();
    let a = original.snapshot();
    let b = renamed.snapshot();
    let EventKind::HandStarted(original_deal) = &a.events[0].kind else {
        panic!()
    };
    let EventKind::HandStarted(renamed_deal) = &b.events[0].kind else {
        panic!()
    };
    assert_eq!(original_deal.wall.wall_order, renamed_deal.wall.wall_order);
    let expected = original_deal.wall.wall_order[20].0;
    let dealer_draw = |snapshot: &Snapshot| {
        let east = &snapshot.seat_states[0];
        east.hand
            .iter()
            .find(|t| Some(t.1) == east.drawn)
            .unwrap()
            .0
    };
    assert_eq!(dealer_draw(&a), expected);
    assert_eq!(dealer_draw(&b), expected);
    assert_eq!(a.wall.wall_order, b.wall.wall_order);
}

#[test]
fn hk_seventh_flower_drawn_as_an_opening_replacement_allows_immediate_win() {
    // South is dealt six flowers. The sixth replacement from the tail is flower seven.
    let slots: Vec<_> = [4, 5, 6, 7, 20, 21, 138, 75]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (mut g, opening) = fixed_game(HK, &slots);
    let draws: Vec<_> = opening
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Drawn(d) if d.seat == S => Some(d.kind),
            _ => None,
        })
        .collect();
    assert_eq!(draws[5], slots[6].1);
    assert_eq!(
        draws.len(),
        6,
        "South must be offered FlowerWin before replacing flower seven"
    );
    let win = play(&mut g, S, |a| *a == Action::FlowerWin);
    assert!(win.events.iter().any(|e| matches!(
        &e.kind,
        EventKind::Won { seat: S, score, .. } if score.native_gain == NativeAmount(24)
    )));
}
