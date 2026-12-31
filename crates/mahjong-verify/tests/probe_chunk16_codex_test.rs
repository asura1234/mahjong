//! Fixed-wall cases for the Japanese practice presets.
// Tile notation and seat helpers adapted from hand_calculated_fixtures.rs.
use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, ResolvedRulesetExt, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const WRC: &str = "riichi-wrc-2025";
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
fn open_set(i: &mut WinInput, kind: MeldKind, faces: &str) {
    let tiles = tiles(faces);
    i.hand.melds.push(Meld {
        id: MeldId(i.hand.melds.len() as u16 + 1),
        kind,
        claimed_tile: Some(tiles[0]),
        tiles,
        from: Some(N),
        concealed: false,
    });
}

struct Table {
    game: Game,
    access: SeatMap<SeatAccess>,
}

impl Table {
    fn fixed(id: &str, hands: &[&str]) -> Self {
        let r = rules(id);
        let n = r.seat_count().as_usize();
        assert_eq!(hands.len(), n);
        let mut pool = expand_inventory(&r.setup.tile_inventory);
        let mut order = vec![None; pool.len()];
        let mut pin = |index: usize, k: TileKind| {
            let pos = pool
                .iter()
                .position(|t| t.1 == k)
                .unwrap_or_else(|| panic!("out of {k:?} at {index}"));
            assert!(order[index].replace(pool.remove(pos)).is_none());
        };
        for (owner, hand) in hands.iter().enumerate() {
            for (j, k) in tiles(hand).into_iter().enumerate() {
                let slot = match j {
                    0..=11 => 4 * n * (j / 4) + owner * 4 + j % 4,
                    12 => 12 * n + owner,
                    _ => 13 * n,
                };
                pin(slot, k);
            }
        }
        let mut pool = pool.into_iter();
        let mut ring: Vec<_> = order
            .into_iter()
            .map(|v| v.unwrap_or_else(|| pool.next().unwrap()))
            .collect();
        let dice = vec![DiceRoll::new(vec![4, 3])];
        let offset = Wall::build_with_fixed_dice(
            r.setup.wall_procedure.clone(),
            ring.clone(),
            E,
            dice.clone(),
        )
        .unwrap()
        .break_index();
        ring.rotate_right(offset);
        let config = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: "worked".into(),
            ruleset: r,
            sorting: SeatMap::new(),
            dealer: E,
            seed: ShuffleSeed(0),
            seats: SEATS[..n]
                .iter()
                .copied()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: false,
                })
                .collect(),
        };
        Self::bind(Game::start_with_fixed_dice(config, ring, dice).unwrap().0)
    }
    fn bind(mut game: Game) -> Self {
        let access = game.bind_seats();
        Self { game, access }
    }
    fn seat(&self, p: SeatId) -> SeatSnapshot {
        self.game.snapshot().seat_states.swap_remove(p.index())
    }
    fn pending(&self) -> Vec<DecisionKey> {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("hand finished")
        };
        keys
    }
    fn decision(&self, p: SeatId) -> Decision {
        let key = self.pending().into_iter().find(|k| k.seat == p).unwrap();
        self.game
            .decision(self.access.get(p).unwrap(), key)
            .unwrap()
    }
    fn play(&mut self, p: SeatId, action: Action) {
        let d = self.decision(p);
        assert!(
            d.legal_actions().contains(&action),
            "{} {p} cannot {action:?} during {:?}",
            self.game.ruleset().id,
            self.game.snapshot().phase
        );
        self.game
            .submit(
                self.access.get(p).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.game.verify_tile_conservation().unwrap();
        self.game.verify_ledger_conservation().unwrap();
    }
    fn handle(&self, p: SeatId, k: TileKind) -> SeatTileId {
        self.seat(p).hand.iter().find(|t| t.2 == k).unwrap().1
    }
    fn discard(&mut self, p: SeatId, k: TileKind) {
        self.play(p, Action::Discard(self.handle(p, k)));
    }
    fn winners(&self) -> Vec<SeatId> {
        self.game
            .snapshot()
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Won { seat, .. } => Some(seat),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn japanese_nearest_ron_wins_even_when_west_replies_first() {
    let mut t = Table::fixed(
        WRC,
        &["3m", "123789s 456p 77m 45m", "123789s 456p 77m 45m", ""],
    );
    t.discard(E, TileKind::suited(Wan, 3));
    t.play(W, Action::Win);
    t.play(N, Action::Pass);
    t.play(S, Action::Win);
    let record = t.game.full_record();
    let replay = Game::replay(&record, record.meta.resume_point).unwrap();
    replay.verify_tile_conservation().unwrap();
    replay.verify_ledger_conservation().unwrap();
    assert_eq!(replay.status(), t.game.status());
    assert_eq!(t.winners(), vec![S]);
}

#[test]
fn japanese_mixed_triplets_alone_qualify_for_ron() {
    // Open pon, two concealed triplets and a two-sided run. No other yaku.
    let mut i = input(S, "222p 222s 99s 45m 6m", ron(E));
    open_set(&mut i, MeldKind::Pong, "222m");
    // 20 + 2 + 4 + 4 = 30 fu, 2 han, non-dealer ron.
    assert_eq!(
        rules(WRC).score_win(&i).map(|s| s.native_gain),
        Ok(NativeAmount(2000))
    );
}

#[test]
fn japanese_seven_honor_pairs_score_yakuman() {
    let mut i = input(S, "11223344z", ron(E));
    for d in [Dragon::White, Dragon::Green, Dragon::Red] {
        i.hand.concealed.extend([TileKind::Dragon(d); 2]);
    }
    assert_eq!(
        rules(WRC).score_win(&i).map(|s| s.native_gain),
        Ok(NativeAmount(32000))
    );
}

#[test]
fn japanese_false_kong_while_owing_discard_is_punishable() {
    let t = Table::fixed(WRC, &["123456789p 45s 88s 3m", "", "", ""]);
    let key = t.decision(E).key;
    let ruling = t
        .game
        .classify(
            t.access.get(E).unwrap(),
            &key,
            &Action::Kong(Kong::Unspecified),
        )
        .unwrap();
    assert!(
        matches!(
            ruling,
            Ruling::Punishable(ViolationPlan {
                recovery: Recovery::RetrySameObligation,
                ..
            })
        ),
        "{ruling:?}"
    );
}

#[test]
fn japanese_false_chi_while_owing_discard_is_punishable() {
    let t = Table::fixed(WRC, &["123456789p 45s 88s 3m", "", "", ""]);
    let key = t.decision(E).key;
    let ruling = t
        .game
        .classify(t.access.get(E).unwrap(), &key, &Action::Chi(None))
        .unwrap();
    assert!(
        matches!(
            ruling,
            Ruling::Punishable(ViolationPlan {
                recovery: Recovery::RetrySameObligation,
                ..
            })
        ),
        "{ruling:?}"
    );
}

#[test]
fn japanese_limits_for_uninterrupted_dealer_and_nondealer_draws() {
    let r = rules(WRC);
    for (winner, name, gain) in [(E, "tian_hu", 48000), (S, "di_hu", 32000)] {
        let mut i = input(
            winner,
            "123m 45677p 234789s",
            WinSource::SelfDraw {
                draw: EventId(1),
                cause: DrawCause::Ordinary,
            },
        );
        assert!(r.score_win(&i).unwrap().native_gain.0 < gain);
        i.context.dealer_opening_hand = winner == E;
        i.context.first_uninterrupted_draw = winner == S;
        let score = r.score_win(&i).unwrap();
        assert_eq!(score.native_gain.0, gain);
        assert_eq!(score.patterns.len(), 1);
        assert_eq!(score.patterns[0].pattern.as_str(), name);
    }
}

#[test]
fn supported_japanese_declarations_preserve_the_pending_obligation() {
    use mahjong_rules_core::classify_attempt;
    for id in [WRC, "riichi-red-five", "sanma-kita", "sanma-nuki"] {
        let r = rules(id);
        let sanma = r.setup.seat_count == SeatCount::Three;
        for kind in [
            ActionKind::Chi,
            ActionKind::Pong,
            ActionKind::Kong,
            ActionKind::Win,
        ] {
            let ruling = |phase| classify_attempt(&r, kind, |f| *f == phase);
            assert!(matches!(ruling(Fact::OwnDrawTurn), Ruling::Impossible(_)));
            if sanma && kind == ActionKind::Chi {
                assert!(matches!(
                    ruling(Fact::OwnDiscardTurn),
                    Ruling::Impossible(_)
                ));
                assert!(matches!(
                    ruling(Fact::DiscardResponse),
                    Ruling::Impossible(_)
                ));
                continue;
            }
            for (phase, timing, recovery) in [
                (
                    Fact::OwnDiscardTurn,
                    PaymentTiming::Now,
                    Recovery::RetrySameObligation,
                ),
                (
                    Fact::DiscardResponse,
                    PaymentTiming::AtResolution,
                    Recovery::ForfeitClaim,
                ),
                (
                    Fact::RobKongResponse,
                    PaymentTiming::AtResolution,
                    Recovery::ForfeitClaim,
                ),
            ] {
                if phase == Fact::RobKongResponse && kind != ActionKind::Win {
                    assert!(matches!(ruling(phase), Ruling::Impossible(_)));
                    continue;
                }
                let Ruling::Punishable(plan) = ruling(phase) else {
                    panic!("{id} {kind:?}")
                };
                assert_eq!((plan.penalty.timing, plan.recovery), (timing, recovery));
                assert_eq!(
                    plan.penalty.amount,
                    AmountFormula::EachBeans(ExactRatio::from_int(if sanma { 300 } else { 200 }))
                );
            }
        }
        for legal in [Fact::HasConcealedKong, Fact::HasAddedKong] {
            assert_eq!(
                classify_attempt(&r, ActionKind::Kong, |f| *f == Fact::OwnDiscardTurn
                    || *f == legal),
                Ruling::Legal
            );
        }
    }
}

#[test]
fn japanese_open_sets_and_seven_pairs_keep_their_distinct_yaku() {
    let r = rules(WRC);
    let common = input(S, "1199m 1199p 1199s 11z", ron(W));
    let score = r.score_win(&common).unwrap();
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "hun_yao_jiu" && p.fan == 2));
    assert_eq!(score.native_gain, NativeAmount(6400)); // 25 fu, four han.

    let mut three = input(S, "456s 99m", ron(W));
    for face in ["2222m", "4444p", "8888s"] {
        open_set(&mut three, MeldKind::OpenKong, face);
    }
    let score = r.score_win(&three).unwrap();
    assert_eq!(score.patterns.len(), 1);
    assert_eq!(score.patterns[0].pattern.as_str(), "san_gang");
    assert_eq!(score.native_gain, NativeAmount(3200)); // 50 fu, two han.

    for (name, hand, pongs) in [
        ("xiao_si_xi", "456m 44z", vec!["111z", "222z", "333z"]),
        ("da_si_xi", "55p", vec!["111z", "222z", "333z", "444z"]),
        ("lv_yi_se", "234666888s 44s", vec!["222s"]),
        ("si_gang", "99m", vec!["2222m", "4444p", "8888s", "3333p"]),
    ] {
        let mut i = input(S, hand, ron(W));
        for faces in pongs {
            let kind = if faces.len() == 5 {
                MeldKind::OpenKong
            } else {
                MeldKind::Pong
            };
            open_set(&mut i, kind, faces);
        }
        let score = r.score_win(&i).unwrap();
        assert_eq!(score.native_gain, NativeAmount(32000), "{name}: {score:?}");
        assert_eq!(score.patterns.len(), 1);
        assert_eq!(score.patterns[0].pattern.as_str(), name);
    }
}

fn after_call(id: &str, hands: &[&str], chi: bool) -> Table {
    let mut t = Table::fixed(id, hands);
    t.discard(E, TileKind::suited(Tong, 3));
    for key in t.pending() {
        let action =
            if key.seat != S {
                Action::Pass
            } else if chi {
                let a = t.handle(S, TileKind::suited(Tong, 4));
                let b = t.handle(S, TileKind::suited(Tong, 5));
                t.decision(S).legal_actions().iter().find(|act|
                matches!(act, Action::Chi(Some(h)) if h.contains(&a) && h.contains(&b))
            ).unwrap().clone()
            } else {
                t.decision(S)
                    .legal_actions()
                    .iter()
                    .find(|act| matches!(act, Action::Pong(Some(_))))
                    .unwrap()
                    .clone()
            };
        t.play(key.seat, action);
    }
    assert_eq!(t.game.snapshot().phase, Phase::Discard);
    t
}

#[test]
fn japanese_chi_forbids_both_swap_ends() {
    let t = after_call(WRC, &["3p", "3456p 123789s 123m", "", ""], true);
    let legal = t.decision(S);
    let allowed = [3, 6].map(|k| {
        legal
            .legal_actions()
            .contains(&Action::Discard(t.handle(S, TileKind::suited(Tong, k))))
    });
    assert_eq!(allowed, [false, false], "3p called with 4p and 5p");
}

#[test]
fn japanese_pong_forbids_same_face_swap() {
    let t = after_call(WRC, &["3p", "333p 123789s 1234m", "", ""], false);
    let action = Action::Discard(t.handle(S, TileKind::suited(Tong, 3)));
    assert!(!t.decision(S).legal_actions().contains(&action));
}

#[test]
fn japanese_renho_alone_wins_on_the_dealers_first_discard() {
    // WRC §11.5.4. The closed wait on 5s rules out pinfu. South has yet to draw.
    let mut t = Table::fixed(WRC, &["5s", "123m 45622p 78946s", "", ""]);
    t.discard(E, TileKind::suited(Tiao, 5));
    let key = t.decision(S).key;
    assert_eq!(
        t.game
            .classify(t.access.get(S).unwrap(), &key, &Action::Win)
            .unwrap(),
        Ruling::Legal
    );
    t.play(S, Action::Win);
    t.play(W, Action::Pass);
    t.play(N, Action::Pass);
    assert_eq!(t.seat(S).score, NativeScore(25000 + 8000));
}

#[test]
fn japanese_big_winds_and_four_quads_split_ron_with_the_last_meld_supplier() {
    // WRC §§9.1.1 and 11.2.1. North fed the fourth visible set, West the winning pair.
    let r = rules(WRC);
    let payments = [
        ("55p", MeldKind::Pong, ["111z", "222z", "333z", "444z"]),
        (
            "99m",
            MeldKind::OpenKong,
            ["2222m", "4444p", "8888s", "3333p"],
        ),
    ]
    .map(|(pair, kind, sets)| {
        let mut i = input(S, pair, ron(W));
        for faces in sets {
            open_set(&mut i, kind, faces);
        }
        let (score, transfers) = mahjong_rules_core::quote_with_marker(&r, &i, None).unwrap();
        assert_eq!(score.native_gain, NativeAmount(32000));
        let mut paid: Vec<_> = transfers.iter().map(|t| (t.from, t.to, t.native)).collect();
        paid.sort_by_key(|t| t.0);
        paid
    });
    let split = [W, N].map(|p| {
        (
            Account::Seat(p),
            Account::Seat(S),
            ExactRatio::from_int(16000),
        )
    });
    assert_eq!(payments, [split.to_vec(), split.to_vec()]);
}
