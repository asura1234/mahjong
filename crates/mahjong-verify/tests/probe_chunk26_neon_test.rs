use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use SeatId as S;

fn rules(id: &str) -> ResolvedRuleset {
    let preset = preset_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
    resolve_ruleset(&preset, &[]).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn config(ruleset: ResolvedRuleset) -> GameConfig {
    let n = ruleset.seat_count();
    GameConfig {
        id: GameId::new("probe-claims"),
        ruleset,
        dealer: S::EAST,
        seed: ShuffleSeed(341),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect(),
        dealer_streak: 0,
        honba: 0,
        sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
    }
}

struct Table {
    g: Game,
    b: SeatMap<SeatAccess>,
}

impl Table {
    fn new(mut g: Game) -> Self {
        let b = g.bind_seats();
        Self { g, b }
    }
    fn access(&self, s: S) -> &SeatAccess {
        self.b.get(s).unwrap()
    }
    fn keys(&self) -> Vec<DecisionKey> {
        match self.g.status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => vec![],
        }
    }
    fn decision(&self, s: S) -> Decision {
        let key = self.keys().into_iter().find(|k| k.seat == s).unwrap();
        self.g.decision(self.access(s), key).unwrap()
    }
    fn act(&mut self, s: S, a: Action) -> Transition {
        let d = self.decision(s);
        let t = self
            .g
            .submit(
                self.b.get(s).unwrap(),
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap();
        self.g.verify_tile_conservation().unwrap();
        self.g.verify_ledger_conservation().unwrap();
        t
    }
    fn pass_all(&mut self) {
        let seats: Vec<S> = self.keys().into_iter().map(|k| k.seat).collect();
        for s in seats {
            self.act(s, Action::Pass);
        }
    }
    fn discard(&mut self, s: S, tile: TileKind) {
        let d = self.decision(s);
        let h = d
            .view()
            .hand
            .iter()
            .find(|t| t.kind == tile)
            .unwrap_or_else(|| panic!("{s} missing {tile:?} in {:?}", d.view().hand))
            .handle;
        self.act(s, Action::Discard(h));
    }
    fn pong(&mut self, s: S) {
        let d = self.decision(s);
        let a = d
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(Some(_))))
            .unwrap_or_else(|| panic!("{s} cannot pong: {:?}", d.legal_actions()))
            .clone();
        self.act(s, a);
    }
}

fn m(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}
fn p(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn s(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}

fn fixed(mut c: GameConfig, hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Table {
    c.ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let mut stock = expand_inventory(&c.ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    let mut place = |idx: usize, k: TileKind| {
        let i = stock
            .iter()
            .position(|t| t.1 == k)
            .unwrap_or_else(|| panic!("extra {k:?}"));
        ring[idx] = Some(stock.remove(i));
    };
    for (seat, hand) in hands.iter().enumerate() {
        for (i, &k) in hand.iter().enumerate() {
            let idx = match i {
                0..=11 => (i / 4) * 16 + 4 * seat + i % 4,
                12 => 48 + seat,
                13 if seat == 0 => 52,
                _ => panic!(),
            };
            place(idx, k);
        }
    }
    for (i, &k) in draws.iter().enumerate() {
        place(53 + i, k);
    }
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(42), 0);
    rng.shuffle(&mut stock);
    let tiles = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let d = &c.ruleset.setup.wall_procedure.dice;
    let dice = vec![DiceRoll::new(vec![3; d.num_dice as usize]); d.rolls_per_hand as usize];
    Table::new(Game::start_with_fixed_dice(c, tiles, dice).unwrap().0)
}

#[test]
fn missed_win_pass_clears_after_pong_meld_and_discard() {
    // Guangdong jipinghu: missed-win pass blocks until the player draws, chi, pong, or kong.
    let c = config(rules("guangdong-jipinghu"));
    // West is waiting on 2m/5m and also holds a pair of 1p to Pong.
    // Hand: 3m 4m, 1p 1p, 2p 3p 4p, 5p 6p 7p, 1s 1s 1s (13 tiles)
    let west = vec![
        m(3),
        m(4),
        p(1),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        s(1),
        s(1),
        s(1),
    ];
    let mut t = fixed(c, [vec![m(5)], vec![p(1)], west, vec![m(5)]], &[s(9), s(9)]);

    // East discards 5m; West can win, but passes -> missed_win_pass becomes true.
    t.discard(S::EAST, m(5));
    assert!(t.decision(S::WEST).legal_actions().contains(&Action::Win));
    t.pass_all();

    // South draws and discards 1p; West claims Pong on 1p and discards 1s (taking West's turn).
    t.act(S::SOUTH, Action::Draw);
    t.discard(S::SOUTH, p(1));
    assert!(t.decision(S::WEST).view().own.missed_win_pass);
    t.act(S::EAST, Action::Pass);
    t.act(S::NORTH, Action::Pass);
    t.pong(S::WEST);
    // West now discards 1s, leaving 3m 4m, 2p 3p 4p, 5p 6p 7p, 1s 1s (still waiting on 2m/5m).
    t.discard(S::WEST, s(1));
    t.pass_all();

    // North draws and discards 5m. West has already taken a turn (Pong + Discard),
    // so missed_win_pass must be cleared and Action::Win must be legal.
    t.act(S::NORTH, Action::Draw);
    t.discard(S::NORTH, m(5));
    let west_dec = t.decision(S::WEST);
    assert!(
        !west_dec.view().own.missed_win_pass,
        "missed_win_pass remained true after West took a Pong + Discard turn"
    );
    assert!(
        west_dec.legal_actions().contains(&Action::Win),
        "West was blocked from winning after taking a Pong + Discard turn"
    );
}

#[test]
fn sichuan_passed_pong_survives_an_intervening_pong() {
    // Sichuan xuezhan: passed_pong blocks ponging the same tile until the player's next draw.
    let mut c = config(rules("sichuan-xuezhan"));
    c.ruleset.setup.exchange = None;
    c.ruleset.setup.require_missing_suit = true;
    // West holds pairs of 2m and 3m (plus tiao), chooses Tong as missing suit.
    // East, South, North choose Wan as missing suit so they must/can discard 2m, 3m, 2m.
    let west = vec![
        m(2),
        m(2),
        m(3),
        m(3),
        s(1),
        s(2),
        s(3),
        s(4),
        s(5),
        s(6),
        s(7),
        s(8),
        s(9),
    ];
    let mut t = fixed(
        c,
        [vec![m(2)], vec![m(3)], west, vec![m(2), m(4)]],
        &[s(9), s(9), m(7), m(8), s(5), s(6)],
    );
    t.act(S::EAST, Action::ChooseMissingSuit(Suit::Wan));
    t.act(S::SOUTH, Action::ChooseMissingSuit(Suit::Wan));
    t.act(S::WEST, Action::ChooseMissingSuit(Suit::Tong));
    t.act(S::NORTH, Action::ChooseMissingSuit(Suit::Wan));

    // East discards 2m; West can Pong 2m, but passes -> passed_pong records 2m.
    t.discard(S::EAST, m(2));
    assert!(t
        .decision(S::WEST)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Pong(Some(_)))));
    t.pass_all();

    // South draws and discards 3m; West claims Pong on 3m and discards 9s (taking West's turn).
    t.act(S::SOUTH, Action::Draw);
    t.discard(S::SOUTH, m(3));
    t.act(S::EAST, Action::Pass);
    t.act(S::NORTH, Action::Pass);
    t.pong(S::WEST);
    t.discard(S::WEST, s(9));
    t.pass_all();

    let r = t.g.full_record();
    let mut later = Table::new(Game::replay(&r, r.meta.resume_point).unwrap());
    later.act(S::NORTH, Action::Draw);
    later.discard(S::NORTH, m(4));
    later.pass_all();
    for (p, face) in [(S::EAST, m(7)), (S::SOUTH, m(8)), (S::WEST, s(5))] {
        later.act(p, Action::Draw);
        later.discard(p, face);
        later.pass_all();
    }
    later.act(S::NORTH, Action::Draw);
    later.discard(S::NORTH, m(2));
    assert!(later
        .decision(S::WEST)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Pong(Some(_)))));
    // A call is not a draw. The fourth 2m is still locked.
    t.act(S::NORTH, Action::Draw);
    t.discard(S::NORTH, m(2));
    assert!(!t
        .decision(S::WEST)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Pong(Some(_)))));
    assert!(t.g.snapshot().seat_states[S::WEST.index()]
        .melds
        .iter()
        .any(|m| m.kind == MeldKind::Pong));
}

#[test]
fn guangdong_jipinghu_missed_win_pass_allows_different_wait() {
    // docs/product/rulesets.md:411:
    // "On 漏胡 block the passed face only until the player draws, 吃, 碰 or 杠. A different wait can still win."
    let c = config(rules("guangdong-jipinghu"));
    let west = vec![
        m(3),
        m(4),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
        s(1),
        s(1),
    ];
    let mut t = fixed(c, [vec![m(2)], vec![m(5)], west, vec![]], &[s(9)]);

    // East discards 2m; West can win on 2m, but passes.
    t.discard(S::EAST, m(2));
    assert!(t.decision(S::WEST).legal_actions().contains(&Action::Win));
    t.pass_all();

    // South draws and discards 5m (a DIFFERENT wait face from 2m).
    t.act(S::SOUTH, Action::Draw);
    t.discard(S::SOUTH, m(5));
    let west_dec = t.decision(S::WEST);
    assert!(
        west_dec.legal_actions().contains(&Action::Win),
        "guangdong-jipinghu blocked West from winning on 5m after passing only 2m"
    );
}

#[test]
fn end_hand_violation_with_simultaneous_win_records_winner_before_settlement() {
    // Configure sichuan-xuezhan so false_win has Recovery::EndHand and ChaJiao does not pay retired winners.
    let mut r = rules("sichuan-xuezhan");
    r.setup.exchange = None;
    r.setup.require_missing_suit = true;
    for rule in &mut r.rules {
        for clause in &mut rule.clauses {
            if let Effect::Punish(plan) = &mut clause.effect {
                if plan.code == ViolationCode::from("false_win") {
                    plan.recovery = Recovery::EndHand;
                }
            }
        }
    }
    // Give West a ready hand waiting on 5m (no Tong), and East/South/North non-ready hands.
    let west = vec![
        m(3),
        m(4),
        s(1),
        s(2),
        s(3),
        s(4),
        s(5),
        s(6),
        s(7),
        s(8),
        s(9),
        m(1),
        m(1),
    ];
    let mut c = config(r);
    // Use 4-seat wall of 108 tiles; 53 dealt initially -> 55 draws remaining.
    // Put 5m at the very end of the draw stack (index 53 + 54 = 107) or keep 5m in East's hand
    // and discard other tiles until remaining == 0, then East discards 5m.
    c.ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let mut stock = expand_inventory(&c.ruleset.setup.tile_inventory);
    let last_draw_idx = stock.len() - 1;
    let mut ring = vec![None; stock.len()];
    let mut place = |idx: usize, k: TileKind| {
        let i = stock
            .iter()
            .position(|t| t.1 == k)
            .unwrap_or_else(|| panic!("extra {k:?}"));
        ring[idx] = Some(stock.remove(i));
    };
    // Place West's 13-tile ready hand.
    for (i, &k) in west.iter().enumerate() {
        let idx = if i < 12 {
            (i / 4) * 16 + 4 * 2 + i % 4
        } else {
            48 + 2
        };
        place(idx, k);
    }
    // Reserve one 5m for the final draw so whichever seat draws the last tile discards 5m.
    place(last_draw_idx, m(5));
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(7), 0);
    rng.shuffle(&mut stock);
    let tiles = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let d = &c.ruleset.setup.wall_procedure.dice;
    let dice = vec![DiceRoll::new(vec![3; d.num_dice as usize]); d.rolls_per_hand as usize];
    let mut t = Table::new(Game::start_with_fixed_dice(c, tiles, dice).unwrap().0);

    // West chooses Tong (not in hand); others choose Wan so they stay unready/non-winning.
    t.act(S::EAST, Action::ChooseMissingSuit(Suit::Wan));
    t.act(S::SOUTH, Action::ChooseMissingSuit(Suit::Wan));
    t.act(S::WEST, Action::ChooseMissingSuit(Suit::Tong));
    t.act(S::NORTH, Action::ChooseMissingSuit(Suit::Wan));

    // Play passively (always draw, discard drawn/legal tile, pass claims) until remaining == 0
    // and West can win on the final discard.
    let mut triggered = false;
    for _ in 0..400 {
        if matches!(t.g.status(), GameStatus::Finished(_)) {
            break;
        }
        let keys = t.keys();
        if keys.len() > 1 {
            // Simultaneous claim window: check if remaining == 0 and West can Win!
            if keys.iter().any(|k| k.seat == S::WEST) {
                let west_dec = t.decision(S::WEST);
                if west_dec.view().remaining == 0 && west_dec.legal_actions().contains(&Action::Win)
                {
                    // Find another responder who does NOT have Action::Win legal (so Action::Win is a false_win mistake).
                    let offender = keys
                        .iter()
                        .map(|k| k.seat)
                        .find(|&seat| {
                            seat != S::WEST
                                && !t.decision(seat).legal_actions().contains(&Action::Win)
                                && t.decision(seat).attempts.contains(&Action::Win)
                        })
                        .expect("expected another responder able to submit false_win");
                    for k in &keys {
                        let action = if k.seat == S::WEST || k.seat == offender {
                            Action::Win
                        } else {
                            Action::Pass
                        };
                        t.act(k.seat, action);
                    }
                    triggered = true;
                    break;
                }
            }
            t.pass_all();
        } else {
            let seat = keys[0].seat;
            let dec = t.decision(seat);
            let a = if dec.legal_actions().contains(&Action::Draw) {
                Action::Draw
            } else if seat == S::WEST {
                // Keep West's 13-tile ready hand intact by discarding the drawn tile.
                dec.view()
                    .drawn
                    .map(Action::Discard)
                    .filter(|a| dec.legal_actions().contains(a))
                    .unwrap_or_else(|| {
                        dec.legal_actions()
                            .iter()
                            .find(|a| matches!(a, Action::Discard(_)))
                            .unwrap()
                            .clone()
                    })
            } else {
                // For non-West seats, discard drawn tile if remaining == 0 (which is our 5m!),
                // otherwise avoid discarding 5m early.
                if dec.view().remaining == 0 {
                    dec.view()
                        .drawn
                        .map(Action::Discard)
                        .filter(|a| dec.legal_actions().contains(a))
                        .unwrap()
                } else {
                    dec.legal_actions()
                        .iter()
                        .find(|a| {
                            matches!(a, Action::Discard(h) if dec.view().hand.iter().find(|x| x.handle == *h).map(|x| x.kind) != Some(m(5)))
                        })
                        .or_else(|| dec.legal_actions().iter().find(|a| matches!(a, Action::Discard(_))))
                        .unwrap()
                        .clone()
                }
            };
            t.act(seat, a);
        }
    }
    assert!(
        triggered,
        "did not reach remaining==0 simultaneous win + false_win"
    );
    let record = t.g.full_record();
    let west_won = record
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Won { seat: S::WEST, .. }));
    assert!(west_won, "West should have been booked as a winner");
    let west_paid_chajiao = record.events.iter().any(|e| {
        matches!(
            &e.kind,
            EventKind::Paid(tr) if tr.to == Account::Seat(S::WEST) && tr.reason == PaymentReason::ChaJiao
        )
    });
    assert!(
        !west_paid_chajiao,
        "West already won the hand and must not ALSO receive ChaJiao from unready seats when Recovery::EndHand terminates the window"
    );
}

#[test]
fn hunan_zhuanzhuan_passed_pong_blocks_repeat_pong_before_next_turn() {
    // hunan-zhuanzhuan declares `call_limits` blocking Pong on `passed_pong_face`
    // (crates/mahjong-rules-presets/src/hubei_hunan.rs:503-514), with require_missing_suit == false.
    let c = config(rules("hunan-zhuanzhuan"));
    let west = vec![
        m(5),
        m(5),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        s(1),
        s(2),
        s(3),
        s(7),
        s(8),
    ];
    let mut t = fixed(c, [vec![m(5)], vec![m(5)], west, vec![]], &[s(9)]);

    // East discards 5m; West has Pong legal, chooses Pass.
    t.discard(S::EAST, m(5));
    assert!(t
        .decision(S::WEST)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Pong(Some(_)))));
    t.pass_all();

    // South draws and discards 5m before West's next turn.
    t.act(S::SOUTH, Action::Draw);
    t.discard(S::SOUTH, m(5));
    let west_dec = t.decision(S::WEST);
    assert!(
        !west_dec
            .legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Pong(Some(_)))),
        "hunan-zhuanzhuan allowed West to Pong 5m after passing 5m earlier in the same round"
    );
}
