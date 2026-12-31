//! Hand-priced fixtures from rulesets.md and tree-search-bot.md.
//! Seat order throughout is East (A), South (B), West (C), North (D).
use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{
    compute_win_transfers, expand_inventory, find_decompositions, winning_tiles,
    ResolvedRulesetExt, RulesetExt,
};
use mahjong_rules_presets::{preset_by_id, sichuan};
use mahjong_types::*;
use Account::{DepositPool, Seat};
use ExactRatio as Q;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const SC: &str = "sichuan-xuezhan";
const MCR: &str = "mcr-144";
const WRC: &str = "riichi-wrc-2025";
const TUI: &str = "guangdong-tuidaohu";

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
fn draw(cause: DrawCause) -> WinSource {
    WinSource::SelfDraw {
        draw: EventId(20),
        cause,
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
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
        },
    }
}

fn net<'a>(payments: impl IntoIterator<Item = &'a Transfer>) -> [Q; 4] {
    let mut balances = [Q::ZERO; 4];
    for t in payments {
        let (Seat(from), Seat(to)) = (t.from, t.to) else {
            panic!("unexpected pool payment")
        };
        assert_ne!(from, to);
        balances[from.index()] -= t.beans;
        balances[to.index()] += t.beans;
    }
    balances
}

fn check_quote(
    r: &ResolvedRuleset,
    i: &WinInput,
    expected: [i128; 4],
    beans: [i128; 4],
) -> WinScore {
    let score = r.score_win(i).unwrap();
    let payments = compute_win_transfers(r, i, &score);
    let winner = i.context.winner;
    assert_eq!(
        score.native_gain,
        NativeAmount(expected[winner.index()]),
        "{score:?}"
    );
    assert_eq!(score.gold_beans, Q::from_int(beans[winner.index()]));
    assert_eq!(payments.len(), expected.iter().filter(|&&n| n < 0).count());
    for t in &payments {
        let Seat(payer) = t.from else {
            panic!("unexpected pool payment")
        };
        assert_eq!(t.to, Seat(winner));
        assert_eq!(t.native, Q::from_int(-expected[payer.index()]));
    }
    assert_eq!(net(&payments), beans.map(Q::from_int));
    score
}

#[test]
fn sichuan_four_worked_shares_and_pure_reference_quote() {
    let r = rules(SC);
    assert_eq!(r.reference_rate, Q::from_int(100));
    let mut i = input(E, "123456m 23455p 78m 9m", ron(S));
    i.context.missing_suit = Some(Tiao);
    let before = i.clone();
    let first = check_quote(&r, &i, [1, -1, 0, 0], [100, -100, 0, 0]);
    let second = r.score_win(&i).unwrap();
    assert_eq!(second, first);
    assert_eq!(second.gold_beans, Q::from_int(100));
    assert_eq!(i, before);
    i.source = draw(DrawCause::Ordinary);
    check_quote(&r, &i, [6, -2, -2, -2], [600, -200, -200, -200]);
    i.context.active_seats.pop();
    check_quote(&r, &i, [4, -2, -2, 0], [400, -200, -200, 0]);
    let mut pungs = input(E, "111444m 222888p 55m", draw(DrawCause::Ordinary));
    pungs.context.missing_suit = Some(Tiao);
    let score = check_quote(&r, &pungs, [9, -3, -3, -3], [900, -300, -300, -300]);
    assert!(score
        .patterns
        .iter()
        .any(|a| a.pattern.as_str() == "dui_dui_hu"));
}

fn open_set(i: &mut WinInput, kind: MeldKind, faces: &str) {
    let tiles = tiles(faces);
    i.hand.melds.push(Meld {
        id: MeldId(1),
        kind,
        claimed_tile: Some(tiles[0]),
        tiles,
        from: Some(N),
        concealed: false,
    });
}

#[test]
fn mcr_chicken_hand_ron_is_sixteen_plus_eight_plus_eight() {
    let r = rules(MCR);
    assert_eq!(r.reference_rate, Q::new(100, 32).unwrap());
    // Open 555p, three unrelated chows, West pair, two-sided 67s.
    let mut i = input(E, "234m 123p 33z 67s 8s", ron(S));
    open_set(&mut i, MeldKind::Pong, "555p");
    let score = check_quote(&r, &i, [32, -16, -8, -8], [100, -50, -25, -25]);
    assert_eq!(score.patterns.len(), 1);
    assert_eq!(score.patterns[0].pattern.as_str(), "wu_fan_hu");
    assert_eq!(score.patterns[0].points, 8);
}

fn points(score: &WinScore, name: &str) -> i128 {
    score
        .patterns
        .iter()
        .filter(|a| a.pattern.as_str() == name)
        .map(|a| a.points)
        .sum()
}

#[test]
fn mcr_seven_plus_self_draw_qualifies_but_seven_plus_flower_does_not() {
    let r = rules(MCR);
    // 三色三步高 6, 幺九刻 1, and either 自摸 1 or a nonqualifying 春.
    let mut i = input(E, "345s 456p 33z 23m 4m", draw(DrawCause::Ordinary));
    open_set(&mut i, MeldKind::Pong, "999m");
    let score = check_quote(&r, &i, [48, -16, -16, -16], [150, -50, -50, -50]);
    assert_eq!(points(&score, "san_se_san_bu_gao"), 6);
    assert_eq!(points(&score, "yao_jiu_ke"), 1);
    assert_eq!(points(&score, "zi_mo"), 1);
    i.source = ron(S);
    i.hand.flowers.push(TileKind::Flower(Flower::Spring));
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
}

#[test]
fn mcr_six_dots_after_spring_loses_pattern_46() {
    let r = rules(MCR);
    // The open kong adds one point to the seven-point shape above.
    let mut i = input(
        E,
        "234m 345s 33z 45p 6p",
        draw(DrawCause::KongReplacement(EventId(18))),
    );
    open_set(&mut i, MeldKind::OpenKong, "9999m");
    i.context.linked_kong_event = Some(EventId(18));
    let direct = r.score_win(&i).unwrap();
    assert_eq!(points(&direct, "gang_shang_hua"), 8);
    assert_eq!(points(&direct, "zi_mo"), 0);
    assert_eq!(direct.native_gain, NativeAmount(3 * (8 + 8 + 8)));
    i.source = draw(DrawCause::FlowerReplacement(EventId(19)));
    i.hand.flowers.push(TileKind::Flower(Flower::Spring));
    let via_flower = r.score_win(&i).unwrap();
    assert_eq!(points(&via_flower, "gang_shang_hua"), 0);
    assert_eq!(points(&via_flower, "zi_mo"), 1);
    assert_eq!(points(&via_flower, "hua_pai"), 1);
    assert_eq!(via_flower.native_gain, NativeAmount(3 * (8 + 8 + 1 + 1)));
}

#[test]
fn nondealer_pinfu_ron_rounds_960_to_1000_and_red_five_needs_a_yaku() {
    let wrc = rules(WRC);
    let red = rules("riichi-red-five");
    assert_eq!(wrc.reference_rate, Q::new(100, 1000).unwrap());
    assert_eq!(red.reference_rate, wrc.reference_rate);
    assert!(!expand_inventory(&wrc.setup.tile_inventory)
        .iter()
        .any(|t| t.1.is_red()));
    let ordinary = input(S, "123789s 456p 77m 45m 3m", ron(E));
    let plain = check_quote(&wrc, &ordinary, [-1000, 1000, 0, 0], [-100, 100, 0, 0]);
    assert_eq!(plain.patterns.len(), 1);
    assert_eq!(plain.patterns[0].pattern.as_str(), "pinfu");
    assert_eq!(plain.patterns[0].fan, 1);
    assert_eq!(red.score_win(&ordinary).unwrap(), plain);
    let aka = input(S, "123789s 456p 77m 40m 3m", ron(E));
    let score = check_quote(&red, &aka, [-2000, 2000, 0, 0], [-200, 200, 0, 0]);
    assert!(score
        .patterns
        .iter()
        .any(|a| a.pattern.as_str() == "aka_dora" && a.fan == 1 && !a.qualifying));
    // Same shape completed on a closed wait instead of a two-sided wait.
    let no_yaku = input(S, "123789s 456p 77m 30m 4m", ron(E));
    assert_eq!(red.score_win(&no_yaku), Err(ScoreError::IneligibleWin));
}

#[test]
fn guangdong_same_discard_robbery_and_three_exact_shares() {
    let ji = rules("guangdong-jipinghu");
    let tui = rules(TUI);
    let mut i = input(E, "456m 666p 789s 55m 12m 3m", ron(S));
    check_quote(&ji, &i, [1, -1, 0, 0], [100, -100, 0, 0]);
    assert_eq!(tui.score_win(&i), Err(ScoreError::IneligibleWin));
    i.source = WinSource::RobKong {
        offer: EventId(20),
        from: S,
    };
    assert!(tui.score_win(&i).is_ok());
    i.source = draw(DrawCause::Ordinary);
    let score = tui.score_win(&i).unwrap();
    let transfers = compute_win_transfers(&tui, &i, &score);
    let share = Q::new(100, 3).unwrap();
    assert_eq!(tui.reference_rate, share);
    assert_eq!(score.native_gain, NativeAmount(3));
    assert_eq!(transfers.len(), 3);
    assert!(transfers
        .iter()
        .all(|t| t.beans == share && t.native == Q::from_int(1)));
    assert_eq!(
        transfers.iter().map(|t| t.beans).sum::<Q>(),
        Q::new(100, 1).unwrap()
    );
    assert_eq!(net(&transfers), [Q::from_int(100), -share, -share, -share]);
}

#[test]
fn seven_pairs_also_admits_four_sequences() {
    let r = rules(SC);
    let ds = find_decompositions(
        &r,
        &tiles("1122334455667m"),
        TileKind::suited(Wan, 7),
        &[],
        &[],
    );
    assert!(ds
        .iter()
        .any(|d| matches!(d.pattern, HandPattern::SevenPairs { .. })));
    assert!(ds
        .iter()
        .any(|d| matches!(d.pattern, HandPattern::SetsAndPair { .. }) && d.sets.len() == 4));
}

#[test]
fn worked_nine_dots_discard_retains_three_waits_with_ten_outs() {
    let r = rules(SC);
    let mut hand = tiles("12345678m 234559p");
    let stock = TileCounts::from_tiles(hand.iter().copied());
    for idx in 0..hand.len() {
        let discarded = hand.remove(idx);
        let waits = winning_tiles(&r, &hand, &[], &[], Some(Tiao), None);
        if discarded == TileKind::suited(Tong, 9) {
            assert_eq!(waits, tiles("369m"));
            assert_eq!(waits.iter().map(|&k| 4 - stock.get(k)).sum::<u32>(), 10);
        } else {
            assert!(waits.is_empty(), "{discarded:?} leaves {waits:?}");
        }
        hand.insert(idx, discarded);
    }
}

#[test]
fn features_ignore_names_ids_and_clause_order() {
    for mut preset in mahjong_rules_presets::all_presets() {
        let original = preset.resolve(&[]).unwrap().features();
        let id = preset.id;
        preset.id = "renamed".into();
        preset.name = "同一规则".into();
        preset.rules.reverse();
        for rule in &mut preset.rules {
            rule.clauses.reverse();
        }
        assert_eq!(preset.resolve(&[]).unwrap().features(), original, "{id}");
    }
}

// Exercise real setup, turn and claim windows. Hands specify post-exchange faces,
// with the first three (same suit) sent from the preceding seat in Sichuan.
// Short hands are padded with unused inventory, in order, after pinning all draws.
struct Table {
    game: Game,
    access: SeatMap<SeatAccess>,
}

impl Table {
    fn new(r: ResolvedRuleset, hands: [&str; 4], draws: &str, east_missing: Suit) -> Self {
        let mut pool = expand_inventory(&r.setup.tile_inventory);
        let mut order = vec![None; pool.len()];
        let mut pin = |index: usize, k: TileKind| {
            let pos = pool
                .iter()
                .position(|t| t.1 == k)
                .unwrap_or_else(|| panic!("out of {k:?} at {index}"));
            assert!(order[index].replace(pool.remove(pos)).is_none());
        };
        let exchange = r.setup.exchange.is_some();
        for p in SEATS {
            let hand = tiles(hands[p.index()]);
            assert!(hand.len() <= 13 + usize::from(p == E));
            for (j, k) in hand.into_iter().enumerate() {
                let owner = if exchange && j < 3 {
                    p.prev(SeatCount::Four)
                } else {
                    p
                };
                let slot = match j {
                    0..=11 => 16 * (j / 4) + owner.index() * 4 + j % 4,
                    12 => 48 + owner.index(),
                    _ => 52,
                };
                pin(slot, k);
            }
        }
        for (j, k) in tiles(draws).into_iter().enumerate() {
            pin(53 + j, k);
        }
        if r.id.as_str() == WRC {
            pin(130, TileKind::Wind(Wind::West));
        } else if r.id.as_str() == "ningbo-xueliu-seven" {
            // The indicator comes from the tail of the 144-tile wall.
            pin(143, TileKind::Wind(Wind::East));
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
            seats: SEATS
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: false,
                })
                .to_vec(),
        };
        let mut table = Self::bind(Game::start_with_fixed_dice(config, ring, dice).unwrap().0);
        if exchange {
            for p in SEATS {
                let seat = table.seat(p);
                table.play(
                    p,
                    Action::Exchange([seat.hand[0].1, seat.hand[1].1, seat.hand[2].1]),
                );
            }
            for p in SEATS {
                table.play(
                    p,
                    Action::ChooseMissingSuit(if p == E { east_missing } else { Tiao }),
                );
            }
        }
        assert_eq!(table.game.snapshot().phase, Phase::Discard);
        table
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
    fn select(&mut self, p: SeatId, predicate: impl Fn(&Action) -> bool) {
        let action = self
            .decision(p)
            .legal_actions()
            .iter()
            .find(|a| predicate(a))
            .unwrap()
            .clone();
        self.play(p, action);
    }
    fn handle(&self, p: SeatId, k: TileKind) -> SeatTileId {
        self.seat(p).hand.iter().find(|t| t.2 == k).unwrap().1
    }
    fn discard(&mut self, p: SeatId, k: TileKind) {
        self.play(p, Action::Discard(self.handle(p, k)));
    }
    fn resolve(&mut self, winners: &[SeatId]) {
        assert!(matches!(
            self.game.snapshot().phase,
            Phase::DiscardClaims | Phase::RobKong
        ));
        let mut answered = 0;
        for key in self.pending() {
            let action = if winners.contains(&key.seat) {
                answered += 1;
                Action::Win
            } else {
                Action::Pass
            };
            self.play(key.seat, action);
        }
        assert_eq!(answered, winners.len());
    }
    fn discard_draw(&mut self, p: SeatId) {
        self.play(p, Action::Draw);
        self.play(p, Action::Discard(self.seat(p).drawn.unwrap()));
    }
    fn payments(&self) -> Vec<Transfer> {
        self.game
            .snapshot()
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(t) => Some(t),
                _ => None,
            })
            .collect()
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

const THREE: TileKind = TileKind::suited(Wan, 3);
const WEST_WAIT: &str = "456m 12m 23455p 678p";

#[test]
fn three_wan_win_preempts_pong_in_both_orders_or_pass_leaves_south_a_discard() {
    let mut original = Table::new(rules(SC), ["777m 3m", "336m", WEST_WAIT, "883m"], "", Tiao);
    original.discard(E, THREE);
    let before = original.game.snapshot();
    let south = before.seat_states[1].clone();
    assert_eq!(south.hand.iter().filter(|t| t.2 == THREE).count(), 2);
    let mut reverse = Table::bind(original.game.fork(BranchId(1)).unwrap().0);
    let mut pass = Table::bind(original.game.fork(BranchId(2)).unwrap().0);
    // A reference quote twice against the live rules leaves every balance untouched.
    let mut i = input(W, "456m 12m 23455p 678p 3m", ron(E));
    i.context.missing_suit = Some(Tiao);
    for _ in 0..2 {
        assert_eq!(
            original.game.ruleset().score_win(&i).unwrap().gold_beans,
            Q::from_int(100)
        );
        assert_eq!(original.game.snapshot(), before);
    }
    for (t, order) in [(&mut original, [S, W, N]), (&mut reverse, [N, W, S])] {
        for p in order {
            match p {
                S => t.select(S, |a| matches!(a, Action::Pong(Some(_)))),
                W => t.play(W, Action::Win),
                _ => t.play(N, Action::Pass),
            }
        }
        assert_eq!(t.winners(), [W]);
        assert_eq!(t.payments().len(), 1);
        assert_eq!(net(&t.payments()), [-100, 0, 100, 0].map(Q::from_int));
        assert_eq!(t.seat(S).hand, south.hand);
        assert!(t.seat(S).melds.is_empty());
        assert!(!t.seat(W).active);
        assert!(!t
            .game
            .snapshot()
            .events
            .iter()
            .any(|e| matches!(e.kind, EventKind::Violation(_))));
    }
    assert_eq!(
        original.game.snapshot().seat_states,
        reverse.game.snapshot().seat_states
    );
    pass.select(S, |a| matches!(a, Action::Pong(Some(_))));
    pass.resolve(&[]);
    let after = pass.game.snapshot();
    assert_eq!((after.turn, after.phase), (Some(S), Phase::Discard));
    assert_eq!(after.wall, before.wall);
    assert_eq!(pass.seat(S).melds[0].tiles, [THREE; 3]);
    assert_eq!(pass.seat(S).hand.len(), 11);
    assert_eq!(pass.seat(S).drawn, None);
    assert!(pass
        .decision(S)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Discard(_))));
    assert!(!pass.decision(S).legal_actions().contains(&Action::Draw));
    assert!(pass.payments().is_empty());
}

#[test]
fn riichi_ron_on_declaration_refunds_the_stick_before_payment() {
    let mut t = Table::new(
        rules(WRC),
        ["123456789p 45s 88s 3m", "123789s 456p 77m 45m", "", ""],
        "",
        Tiao,
    );
    t.play(E, Action::Riichi(t.handle(E, THREE)));
    assert_eq!(t.game.snapshot().deposit_pool, NativeAmount(1000));
    assert_eq!(t.seat(E).score, NativeScore(24000));
    t.resolve(&[S]);
    let paid = t.payments();
    assert_eq!(paid.len(), 3);
    assert_eq!(
        paid[0].reason,
        PaymentReason::Deposit(DeclarationKind::Riichi)
    );
    assert_eq!(
        paid[1].reason,
        PaymentReason::DepositRefund(DeclarationKind::Riichi)
    );
    // WRC §11.5.4: East's riichi does not interrupt South's pre-draw renho.
    // The stick is refunded before East pays the nondealer mangan.
    for (t, from, to, points, beans) in [
        (&paid[0], Seat(E), DepositPool, 1000, 100),
        (&paid[1], DepositPool, Seat(E), 1000, 100),
        (&paid[2], Seat(E), Seat(S), 8000, 800),
    ] {
        assert_eq!(
            (t.from, t.to, t.native, t.beans),
            (from, to, Q::from_int(points), Q::from_int(beans))
        );
    }
    assert_eq!(t.game.snapshot().deposit_pool, NativeAmount(0));
    assert_eq!(t.seat(E).score, NativeScore(17000));
    assert_eq!(t.seat(S).score, NativeScore(33000));
}

#[test]
fn own_discard_furiten_blocks_the_other_ron_wait_but_allows_tsumo() {
    let mut t = Table::new(
        rules(WRC),
        ["123789s 456p 77m 45m 3m", "", "", ""],
        "6m 12z 6m",
        Tiao,
    );
    t.discard(E, THREE);
    assert!(t.seat(E).restrictions.in_furiten);
    t.resolve(&[]);
    t.discard_draw(S);
    let d = t.decision(E);
    assert_eq!(d.offered.unwrap().kind, Some(TileKind::suited(Wan, 6)));
    assert!(!d.legal_actions().contains(&Action::Win));
    t.resolve(&[]);
    for p in [W, N] {
        t.discard_draw(p);
        t.resolve(&[]);
    }
    t.play(E, Action::Draw);
    t.play(E, Action::Win);
    assert_eq!(t.winners(), [E]);
}

fn offer_added_kong(t: &mut Table, face: TileKind, discard: TileKind) {
    t.discard(E, face);
    t.select(S, |a| matches!(a, Action::Pong(Some(_))));
    t.resolve(&[]);
    t.discard(S, discard);
    t.resolve(&[]);
    for p in [W, N, E] {
        t.discard_draw(p);
        t.resolve(&[]);
    }
    t.play(S, Action::Draw);
    t.select(S, |a| matches!(a, Action::Kong(Kong::Added(..))));
    assert_eq!(t.game.snapshot().phase, Phase::RobKong);
}

#[test]
fn guangdong_legal_actions_distinguish_ron_from_robbery() {
    let hands = ["3m", "33m 9s", "456m 666p 789s 55m 12m", ""];
    for (id, allowed) in [("guangdong-jipinghu", true), (TUI, false)] {
        let mut t = Table::new(rules(id), hands, "123s 3m", Tiao);
        t.discard(E, THREE);
        assert_eq!(
            t.decision(W).legal_actions().contains(&Action::Win),
            allowed
        );
    }
    let mut t = Table::new(rules(TUI), hands, "123s 3m", Tiao);
    offer_added_kong(&mut t, THREE, TileKind::suited(Tiao, 9));
    t.resolve(&[W]);
    assert_eq!(t.winners(), [W]);
    assert_eq!(t.seat(S).melds[0].kind, MeldKind::Pong);
}

fn double_ron_after_added_kong(r: ResolvedRuleset) -> Table {
    let mut t = Table::new(
        r,
        ["999p 9m", "996m 8p", WEST_WAIT, WEST_WAIT],
        "123s 93m",
        Tiao,
    );
    offer_added_kong(&mut t, TileKind::suited(Wan, 9), TileKind::suited(Tong, 8));
    t.resolve(&[]);
    assert_eq!(net(&t.payments()), [-100, 300, -100, -100].map(Q::from_int));
    t.discard(S, THREE);
    t.resolve(&[W, N]);
    assert_eq!(t.winners(), [W, N]);
    t
}

#[test]
fn equal_kong_shares_agree_with_the_fixed_native_conversion_rate() {
    let t = double_ron_after_added_kong(rules(SC));
    // Three native points split two ways must convert to 150 beans per winner.
    let credits: Vec<_> = t
        .payments()
        .into_iter()
        .filter(|p| p.reason == PaymentReason::KongTransfer)
        .map(|p| (p.to, t.game.ruleset().native_to_beans(p.native)))
        .collect();
    assert_eq!(credits, [W, N].map(|p| (Seat(p), Q::from_int(150))));
}

#[test]
fn linked_added_kong_splits_receipts_or_refunds_the_original_payers() {
    let changes: Vec<RuleChange> = sichuan::cancel_gang_changes();
    let cancel = sichuan::sichuan_xuezhan().resolve(&changes).unwrap();
    for (r, refund) in [(rules(SC), false), (cancel, true)] {
        let paid = double_ron_after_added_kong(r).payments();
        let transfers: Vec<_> = paid
            .iter()
            .filter(|p| p.reason == PaymentReason::KongTransfer)
            .collect();
        let refunds: Vec<_> = paid
            .iter()
            .filter(|p| p.reason == PaymentReason::KongRefund)
            .collect();
        if refund {
            assert!(transfers.is_empty());
            assert_eq!(refunds.len(), 3);
            assert_eq!(net(refunds), [100, -300, 100, 100].map(Q::from_int));
            assert_eq!(net(&paid), [0, -400, 200, 200].map(Q::from_int));
        } else {
            assert!(refunds.is_empty());
            assert_eq!(transfers.len(), 2);
            assert_eq!(net(transfers), [0, -300, 150, 150].map(Q::from_int));
            assert_eq!(net(&paid), [-100, -400, 250, 250].map(Q::from_int));
        }
    }
}

// South waits on 6/9m and West on 3/6p. The third hand can ron 3m,
// then complete again on the next 3m without changing any concealed tiles.
const SOUTH_READY: &str = "234p 456m 678p 22m 78m";
const WEST_READY: &str = "123p 456p 789m 66m 45p";
const NORTH_READY: &str = "456p 123789m 88p 45m";

#[test]
fn replay_each_worked_sichuan_win_and_rewind_to_the_previous_balances() {
    let plain = "12345678m 23455p 9s";
    for (hand, draws, expected) in [
        (plain, "9m", [1, -1, 0, 0]),
        (plain, "123s 9m", [6, -2, -2, -2]),
        ("111444m 222888p 5m 9s", "123s 5m", [9, -3, -3, -3]),
        ("12345678m 23455p 3m", "12s 9m", [4, -2, -2, 0]),
    ] {
        let retired = draws == "12s 9m";
        let north = if retired { NORTH_READY } else { "777p" };
        let mut t = Table::new(rules(SC), [hand, "111p", "999p", north], draws, Tiao);
        if retired {
            t.discard(E, THREE);
            t.resolve(&[N]);
            assert!(!t.seat(N).active);
        } else {
            t.discard(E, TileKind::suited(Tiao, 9));
            t.resolve(&[]);
        }
        if draws == "9m" {
            t.discard_draw(S);
        } else {
            for p in [S, W, N] {
                if t.seat(p).active {
                    t.discard_draw(p);
                    t.resolve(&[]);
                }
            }
            t.play(E, Action::Draw);
        }
        let before = t.game.snapshot();
        let posted = t.payments().len();
        if before.phase == Phase::DiscardClaims {
            t.resolve(&[E]);
        } else {
            t.play(E, Action::Win);
        }
        let after = t.game.snapshot();
        let delta = SEATS
            .map(|p| after.seat_states[p.index()].score.0 - before.seat_states[p.index()].score.0);
        assert_eq!(delta, expected);
        assert_eq!(
            net(&t.payments()[posted..]),
            expected.map(|n| Q::from_int(n * 100))
        );
        let record = t.game.full_record();
        assert_eq!(
            Game::replay(&record, before.cursor).unwrap().snapshot(),
            before
        );
        assert_eq!(
            Game::replay(&record, after.cursor).unwrap().snapshot(),
            after
        );
    }
}

fn first_win(id: &str, pig: bool) -> Table {
    let east = if pig {
        "123456789s 123s 1m 3m"
    } else {
        "123456789s 1234s 3m"
    };
    let mut t = Table::new(
        rules(id),
        [east, SOUTH_READY, WEST_READY, NORTH_READY],
        "9m 6p 3m",
        Wan,
    );
    t.discard(E, THREE);
    t.resolve(&[N]);
    assert_eq!(t.winners(), [N]);
    assert!(t.game.snapshot().wall.cursor.live_remaining > 0);
    t
}

fn third_win(t: &mut Table) {
    for p in [S, W] {
        t.play(p, Action::Draw);
        t.play(p, Action::Win);
    }
    assert_eq!(t.winners(), [N, S, W]);
    assert!(t.game.snapshot().wall.cursor.live_remaining > 0);
}

#[test]
fn first_win_stops_wrc_retires_xuezhan_or_keeps_both_xueliu_tables_playing() {
    let wrc = first_win(WRC, false);
    assert!(matches!(wrc.game.status(), GameStatus::Finished(_)));
    let mut sc = first_win(SC, false);
    assert_eq!(SEATS.map(|p| sc.seat(p).active), [true, true, true, false]);
    assert_eq!(sc.pending()[0].seat, S);
    third_win(&mut sc);
    assert!(matches!(sc.game.status(), GameStatus::Finished(_)));
    assert!(!sc
        .payments()
        .iter()
        .any(|t| matches!(t.reason, PaymentReason::ChaHuaZhu | PaymentReason::ChaJiao)));
    for id in ["sichuan-xueliu", "ningbo-xueliu-seven"] {
        let mut t = first_win(id, false);
        assert!(t.seat(N).active);
        let retained = t.seat(N).hand;
        third_win(&mut t);
        assert_eq!(t.pending()[0].seat, N);
        assert!(SEATS.iter().all(|&p| t.seat(p).active));
        t.play(N, Action::Draw);
        t.play(N, Action::Win);
        assert_eq!(t.winners(), [N, S, W, N]);
        assert_eq!(t.seat(N).hand, retained);
        assert_eq!(t.pending()[0].seat, E);
    }
}

#[test]
fn third_winner_triggers_eight_per_opponent_when_east_still_holds_missing_wan() {
    let mut t = first_win(SC, true);
    assert!(t.seat(E).hand.iter().any(|k| k.2.suit() == Some(Wan)));
    third_win(&mut t);
    assert!(matches!(t.game.status(), GameStatus::Finished(_)));
    let paid = t.payments();
    assert!(!paid.iter().any(|p| p.reason == PaymentReason::ChaJiao));
    let fines: Vec<_> = paid
        .iter()
        .filter(|p| p.reason == PaymentReason::ChaHuaZhu)
        .collect();
    assert_eq!(fines.len(), 3);
    // Sichuan practice settlement, item 6. The three winners are all payees.
    assert_eq!(net(fines), [-2400, 800, 800, 800].map(Q::from_int));
}

#[test]
fn wall_end_chajiao_charges_only_unready_north_and_skips_retired_east() {
    let mut t = Table::new(
        rules(SC),
        [
            "456p 123789m 88p 45m 9s",
            SOUTH_READY,
            WEST_READY,
            "13579m 11236799p",
        ],
        "3m",
        Tiao,
    );
    t.discard(E, TileKind::suited(Tiao, 9));
    t.resolve(&[]);
    t.discard_draw(S);
    t.resolve(&[E]);
    assert!(!t.seat(E).active);
    let before = t.payments().len();
    let remaining = t.game.snapshot().wall.cursor.live_remaining;
    assert_eq!(remaining, 54);
    for _ in 0..remaining {
        let seat = t.pending()[0].seat;
        assert_ne!(seat, E);
        t.discard_draw(seat);
        t.resolve(&[]);
    }
    assert!(matches!(t.game.status(), GameStatus::Finished(_)));
    assert_eq!(t.game.snapshot().wall.cursor.live_remaining, 0);
    let paid = t.payments();
    let settlement = &paid[before..];
    assert_eq!(settlement.len(), 2);
    assert!(settlement
        .iter()
        .all(|p| p.reason == PaymentReason::ChaJiao && p.native == Q::from_int(1)));
    assert_eq!(net(settlement), [0, 100, 100, -200].map(Q::from_int));
}
