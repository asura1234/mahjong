use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;

fn p(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn s(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}
fn m(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}

struct Table(Game, SeatMap<SeatAccess>);

impl Table {
    // Fixed prefixes of 13-tile hands, plus explicitly numbered draw-order slots.
    fn new(id: &str, hands: &[&[TileKind]], extra: &[(usize, TileKind)]) -> Self {
        let ruleset = resolve_ruleset(&preset_by_id(id).unwrap(), &[]).unwrap();
        let n = ruleset.seat_count();
        let count = n.as_usize();
        assert_eq!(ruleset.setup.starting_hand_size, 13);
        let proc = &ruleset.setup.wall_procedure;
        let dice = vec![
            DiceRoll::new(vec![1; proc.dice.num_dice as usize]);
            proc.dice.rolls_per_hand as usize
        ];
        let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
        let wall = mahjong_core::wall::Wall::build_with_fixed_dice(
            proc.clone(),
            stock.clone(),
            E,
            dice.clone(),
        )
        .unwrap();
        let mut order = vec![None; stock.len()];
        let mut slots = extra.to_vec();
        for (seat, hand) in hands.iter().enumerate() {
            for (i, &face) in hand.iter().enumerate() {
                let pos = if i < 12 {
                    (i / 4 * count + seat) * 4 + i % 4
                } else if i == 12 {
                    12 * count + seat
                } else {
                    assert_eq!((seat, i), (0, 13));
                    13 * count
                };
                slots.push((pos, face));
            }
        }
        for (i, face) in slots {
            let j = stock.iter().position(|t| t.1 == face).unwrap();
            assert!(order[i].replace(stock.remove(j)).is_none());
        }
        let mut rest = stock.into_iter();
        let mut ring = order
            .into_iter()
            .map(|t| t.unwrap_or_else(|| rest.next().unwrap()))
            .collect::<Vec<_>>();
        ring.rotate_right(wall.break_index());
        let cfg = GameConfig {
            id: GameId::new(id),
            ruleset,
            dealer: E,
            seed: ShuffleSeed(0),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: format!("seat-{}", seat.0),
                    starting_score: NativeScore::ZERO,
                    is_bot_placeholder: false,
                })
                .collect(),
            dealer_streak: 0,
            honba: 0,
            sorting: n.seats().map(|seat| (seat, SortPlan::Automatic)).collect(),
        };
        let (mut game, _) = Game::start_with_fixed_dice(cfg, ring, dice).unwrap();
        let access = game.bind_seats();
        let mut table = Self(game, access);
        if table.decision(E).view().phase == Phase::Setup {
            table.pass();
        }
        table
    }

    fn keys(&self) -> Vec<DecisionKey> {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!("unexpected end")
        };
        keys
    }

    fn decision(&self, seat: SeatId) -> Decision {
        let key = self.keys().into_iter().find(|k| k.seat == seat).unwrap();
        self.0.decision(self.1.get(seat).unwrap(), key).unwrap()
    }

    fn act(&mut self, seat: SeatId, action: Action) {
        let d = self.decision(seat);
        assert!(d.legal_actions().contains(&action), "{action:?} absent");
        self.0
            .submit(
                self.1.get(seat).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }

    fn pass(&mut self) {
        for k in self.keys() {
            self.act(k.seat, Action::Pass);
        }
    }

    fn discard(&mut self, seat: SeatId, face: TileKind) {
        self.act(seat, Action::Discard(handle(&self.decision(seat), face)));
    }

    fn call(&mut self, seat: SeatId, pred: impl Fn(&Action) -> bool) {
        let d = self.decision(seat);
        self.act(
            seat,
            d.legal_actions().iter().find(|a| pred(a)).unwrap().clone(),
        );
        self.pass();
    }
}

fn handle(d: &Decision, face: TileKind) -> SeatTileId {
    d.view()
        .hand
        .iter()
        .find(|t| t.kind == face)
        .unwrap()
        .handle
}

fn is_pong(a: &Action) -> bool {
    matches!(a, Action::Pong(Some(_)))
}

#[test]
fn regional_concealed_kong_survives_rule_filter() {
    let t = Table::new("dazhong-jj", &[&[p(8); 4]], &[]);
    let d = t.decision(E);
    assert!(d.view().remaining > 0);
    assert!(
        d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Kong(Kong::Concealed(hs))
        if hs.contains(&handle(&d, p(8))))),
        "no concealed kong for four 8p"
    );
}

#[test]
fn riichi_chi_forbids_both_swap_discards() {
    let mut t = Table::new(
        "riichi-wrc-2025",
        &[&[p(3)], &[p(3), p(4), p(5), p(6)]],
        &[],
    );
    t.discard(E, p(3));
    let d = t.decision(S);
    t.call(S, |a| {
        matches!(a, Action::Chi(Some(hs))
        if hs.contains(&handle(&d,p(4))) && hs.contains(&handle(&d,p(5))))
    });
    let d = t.decision(S);
    let swaps = [p(3), p(6)].map(|k| d.legal_actions().contains(&Action::Discard(handle(&d, k))));
    assert_eq!(swaps, [false, false], "same-tile and opposite-end swaps");
}

#[test]
fn sanma_cannot_extract_north_after_pong() {
    let north = TileKind::Wind(Wind::North);
    let mut t = Table::new("sanma-nuki", &[&[p(5)], &[p(5), p(5), north]], &[]);
    t.discard(E, p(5));
    t.call(S, is_pong);
    let d = t.decision(S);
    assert_eq!(d.view().drawn, None);
    assert!(!d
        .legal_actions()
        .contains(&Action::ExtractBonus(handle(&d, north))));
}

#[test]
fn harbin_closed_hand_cannot_lock_with_bao_ting() {
    let east = [
        m(1),
        m(2),
        m(3),
        p(1),
        p(2),
        p(3),
        s(1),
        s(2),
        s(3),
        p(9),
        p(9),
        p(9),
        m(5),
        s(8),
    ];
    let mut t = Table::new("harbin", &[&east], &[(111, p(6))]);
    let d = t.decision(E);
    let invalid = d.legal_actions().iter().find(|a| {
        matches!(a, Action::Declare(dec)
        if dec.kind == DeclarationKind::BaoTing && dec.discard == d.view().drawn)
    });
    if let Some(a) = invalid {
        t.act(E, a.clone());
        t.pass();
    }
    let view = t.0.view(t.1.get(E).unwrap()).unwrap();
    let revealed = view.table[E.index()]
        .revealed
        .iter()
        .any(|tile| tile.reason == "bao" && tile.kind == p(6));
    assert_eq!(
        (invalid.is_some(), view.own.riichi_locked, revealed),
        (false, false, false),
        "closed hand obtained a declaration, lock and private treasure"
    );
}

#[test]
fn malaysia_can_pong_with_one_fly() {
    let fly = TileKind::Joker(JokerSlot::General);
    let mut t = Table::new("malaysia-3p", &[&[p(9)], &[p(9), fly]], &[]);
    t.discard(E, p(9));
    let d = t.decision(S);
    assert!(
        d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Pong(Some(hs))
        if hs.contains(&handle(&d,p(9))) && hs.contains(&handle(&d,fly)))),
        "missing 9p + Fly pong"
    );
}

#[test]
fn hunan_passed_pong_stays_locked_until_draw() {
    let mut t = Table::new("hunan-zhuanzhuan", &[&[p(5)], &[p(5)], &[p(5), p(5)]], &[]);
    t.discard(E, p(5));
    assert!(t.decision(W).legal_actions().iter().any(is_pong));
    t.pass();
    t.act(S, Action::Draw);
    t.discard(S, p(5));
    assert!(
        !t.decision(W).legal_actions().iter().any(is_pong),
        "West can pong the second 5p"
    );
}

#[test]
fn jipinghu_pass_allows_a_different_winning_face() {
    let west = [
        m(1),
        m(2),
        m(3),
        s(1),
        s(2),
        s(3),
        s(7),
        s(8),
        s(9),
        p(4),
        p(5),
        m(9),
        m(9),
    ];
    let mut t = Table::new("guangdong-jipinghu", &[&[p(3)], &[p(6)], &west], &[]);
    t.discard(E, p(3));
    assert!(t.decision(W).legal_actions().contains(&Action::Win));
    t.pass();
    t.act(S, Action::Draw);
    t.discard(S, p(6));
    assert!(
        t.decision(W).legal_actions().contains(&Action::Win),
        "passing 3p barred ron on 6p"
    );
}

#[test]
fn riichi_false_own_kong_is_punishable() {
    let east = [
        m(1),
        m(2),
        m(3),
        p(1),
        p(2),
        p(3),
        s(1),
        s(2),
        s(3),
        p(9),
        p(9),
        p(9),
        m(5),
        s(8),
    ];
    let t = Table::new("riichi-wrc-2025", &[&east], &[]);
    let d = t.decision(E);
    let ruling =
        t.0.classify(
            t.1.get(E).unwrap(),
            &d.key,
            &Action::Kong(Kong::Unspecified),
        )
        .unwrap();
    assert!(
        matches!(ruling, Ruling::Punishable(_)),
        "false kong got {ruling:?}"
    );
    assert!(matches!(
        t.0.classify(t.1.get(E).unwrap(), &d.key, &Action::Chi(None))
            .unwrap(),
        Ruling::Punishable(_)
    ));
}

#[test]
fn hk_replacing_seventh_flower_waives_its_win() {
    let flowers = Flower::STANDARD_EIGHT.map(TileKind::Flower);
    let mut t = Table::new(
        "hong-kong-qingzhang",
        &[&[p(9)], &flowers[..6]],
        &[(53, flowers[6]), (88, flowers[7])],
    );
    t.discard(E, p(9));
    t.pass();
    t.act(S, Action::Draw);
    let d = t.decision(S);
    let before = d.legal_actions().contains(&Action::FlowerWin);
    t.act(S, Action::ExposeFlower(handle(&d, flowers[6])));
    let next = t.decision(S);
    assert!(!next.view().hand.iter().any(|x| x.kind.is_flower()));
    assert_eq!(
        (before, next.legal_actions().contains(&Action::FlowerWin)),
        (true, false),
        "flower win before and after replacing the seventh flower"
    );
}

#[test]
fn hk_dealt_seven_can_win_instead_of_first_draw() {
    let flowers = Flower::STANDARD_EIGHT.map(TileKind::Flower);
    let mut t = Table::new(
        "hong-kong-qingzhang",
        &[&[p(9)], &flowers[..7]],
        &[(88, flowers[7])],
    );
    t.discard(E, p(9));
    t.pass();
    let d = t.decision(S);
    assert!(d.legal_actions().contains(&Action::Draw));
    assert!(
        d.legal_actions().contains(&Action::FlowerWin),
        "first draw options {:?}",
        d.legal_actions()
    );
}

#[test]
fn shenyang_bao_ting_permits_wait_preserving_kong() {
    let east = TileKind::Wind(Wind::East);
    let south = [
        m(2),
        m(2),
        east,
        east,
        east,
        p(1),
        p(2),
        p(3),
        s(7),
        s(8),
        s(9),
        p(9),
        m(8),
    ];
    let mut t = Table::new("shenyang", &[&[m(2)], &south], &[(56, east)]);
    t.discard(E, m(2));
    t.call(S, is_pong);
    let d = t.decision(S);
    let a = d
        .legal_actions()
        .iter()
        .find(|a| {
            matches!(a, Action::Declare(dec)
        if dec.kind == DeclarationKind::BaoTing && dec.discard == Some(handle(&d,m(8))))
        })
        .unwrap();
    t.act(S, a.clone());
    t.pass();
    for seat in [W, SeatId::NORTH, E] {
        t.act(seat, Action::Draw);
        t.act(
            seat,
            Action::Discard(t.decision(seat).view().drawn.unwrap()),
        );
        t.pass();
    }
    t.act(S, Action::Draw);
    let d = t.decision(S);
    assert!(d.view().own.riichi_locked);
    assert_eq!(d.view().hand.iter().filter(|x| x.kind == east).count(), 4);
    assert!(
        d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Kong(Kong::Concealed(_)))),
        "upgrading East triplet leaves the same single 9p wait"
    );
}

#[test]
fn wuhan_fifth_last_draw_still_requires_discard() {
    // Keep all four forced red dragons in the protected reserve.
    let red = TileKind::Dragon(Dragon::Red);
    let mut t = Table::new(
        "wuhan-hongzhong-gang",
        &[],
        &[(126, red), (127, red), (128, red), (129, red)],
    );
    for _ in 0..80 {
        let seat = t.keys()[0].seat;
        let d = t.decision(seat);
        if d.view().remaining == 4 {
            assert!(
                d.legal_actions()
                    .iter()
                    .any(|a| matches!(a, Action::Discard(_))),
                "four draws still to come, options {:?}",
                d.legal_actions()
            );
            return;
        }
        t.act(seat, Action::Discard(d.view().drawn.unwrap()));
        t.pass();
        t.act(t.keys()[0].seat, Action::Draw);
    }
    panic!("never reached the final circuit");
}

#[test]
fn explicit_impossible_pong_cannot_charge_fallback_fine() {
    let base = preset_by_id("riichi-wrc-2025").unwrap();
    let mut actions = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "actions.core")
        .unwrap()
        .clone();
    // Replace the own-turn penalty. The response penalty deliberately stays:
    // blindly looking up a fine by hook would pick it for the wrong phase.
    actions.clauses.retain(|c| {
        !(c.hook == Hook::Attempt(ActionKind::Pong)
            && c.when == Predicate::Fact(Fact::OwnDiscardTurn))
    });
    actions.clauses.push(Clause {
        hook: Hook::Attempt(ActionKind::Pong),
        when: Predicate::Fact(Fact::OwnDiscardTurn),
        effect: Effect::Impossible(BlockReason::WrongPhase),
    });
    let ruleset = resolve_ruleset(&base, &[RuleChange::Set(actions)]).unwrap();
    let n = ruleset.seat_count();
    let cfg = GameConfig {
        id: GameId::new("guarded-pong"),
        ruleset,
        dealer: E,
        seed: ShuffleSeed(3),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        dealer_streak: 0,
        honba: 0,
        sorting: n.seats().map(|seat| (seat, SortPlan::Automatic)).collect(),
    };
    let (mut game, _) = Game::start(cfg).unwrap();
    let access = game.bind_seats();
    let mut t = Table(game, access);
    let d = t.decision(E);
    let res = t.0.submit(
        t.1.get(E).unwrap(),
        Command::Attempt {
            key: d.key,
            action: Action::Pong(None),
        },
    );
    let paid = res.as_ref().map(|trans| {
        trans
            .events
            .iter()
            .filter_map(|ev| {
                if let EventKind::Paid(transfer) = &ev.kind {
                    Some(transfer.beans)
                } else {
                    None
                }
            })
            .sum::<ExactRatio>()
    });
    assert_eq!(paid, Err(&EngineError::Impossible(BlockReason::WrongPhase)));
}

#[test]
fn liang_dao_pass_expires_on_next_draw() {
    let east = [
        s(1),
        s(2),
        s(3),
        s(4),
        s(5),
        s(6),
        s(7),
        s(8),
        s(9),
        p(4),
        p(6),
        p(9),
        p(9),
        p(1),
    ];
    let mut t = Table::new(
        "hubei-kawuxing",
        &[&east],
        &[(40, p(5)), (41, p(2)), (42, p(3)), (43, p(5))],
    );
    let d = t.decision(E);
    let decl = d
        .legal_actions()
        .iter()
        .find(|a| {
            matches!(a, Action::Declare(dec)
        if dec.kind == DeclarationKind::LiangDao && dec.discard == d.view().drawn)
        })
        .unwrap();
    t.act(E, decl.clone());
    t.pass();
    for (i, seat) in [S, W, E, S].into_iter().enumerate() {
        t.act(seat, Action::Draw);
        t.act(
            seat,
            Action::Discard(t.decision(seat).view().drawn.unwrap()),
        );
        if i == 0 {
            assert!(t.decision(E).legal_actions().contains(&Action::Win));
        }
        if i < 3 {
            t.pass();
        }
    }
    let d = t.decision(E);
    let record = t.0.full_record();
    let mut replay = Game::replay(&record, record.meta.resume_point).unwrap();
    let bindings = replay.bind_seats();
    let restored = Table(replay, bindings).decision(E);
    assert_eq!(restored.legal_actions(), d.legal_actions());
    assert!(
        d.legal_actions().contains(&Action::Win),
        "second 5p still barred after East drew and discarded 3p"
    );
}

fn riichi_with_guarded_deadline(edit: impl FnOnce(&mut Rule)) -> Table {
    let base = preset_by_id("riichi-wrc-2025").unwrap();
    let mut rule = base
        .rules
        .iter()
        .find(|r| r.id.as_str() == "penalty.missed_discard")
        .unwrap()
        .clone();
    edit(&mut rule);
    let ruleset = resolve_ruleset(&base, &[RuleChange::Set(rule)]).unwrap();
    let n = ruleset.seat_count();
    let (mut game, _) = Game::start(GameConfig {
        id: GameId::new("guarded-deadline"),
        ruleset,
        dealer: E,
        seed: ShuffleSeed(3),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("seat-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        dealer_streak: 0,
        honba: 0,
        sorting: n.seats().map(|seat| (seat, SortPlan::Automatic)).collect(),
    })
    .unwrap();
    let access = game.bind_seats();
    Table(game, access)
}

#[test]
fn explicitly_unsupported_end_turn_cannot_charge_the_expiry_fine() {
    let mut t = riichi_with_guarded_deadline(|rule| {
        rule.clauses.push(Clause {
            hook: Hook::Attempt(ActionKind::EndTurn),
            when: Predicate::Fact(Fact::OwnDiscardTurn),
            effect: Effect::Impossible(BlockReason::UnsupportedAction),
        });
    });
    let d = t.decision(E);
    let result = t.0.submit(
        t.1.get(E).unwrap(),
        Command::Attempt {
            key: d.key,
            action: Action::EndTurn,
        },
    );
    assert_eq!(
        result.map(|transition| transition
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(payment) => Some(payment.beans),
                _ => None,
            })
            .sum::<ExactRatio>()),
        Err(EngineError::Impossible(BlockReason::UnsupportedAction))
    );
}

#[test]
fn dealer_expiry_applies_the_dealer_guarded_penalty() {
    let mut t = riichi_with_guarded_deadline(|rule| {
        rule.clauses[0].when = Predicate::All(vec![
            Predicate::Fact(Fact::OwnDiscardTurn),
            Predicate::Fact(Fact::IsDealer),
        ]);
    });
    let d = t.decision(E);
    let result = t.0.submit(
        t.1.get(E).unwrap(),
        Command::Expire {
            key: d.key,
            obligation: d.obligation,
        },
    );
    assert_eq!(
        result.map(|transition| transition
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(payment) => Some(payment.beans),
                _ => None,
            })
            .sum::<ExactRatio>()),
        Ok(ExactRatio::from_int(600))
    );
    assert_eq!(t.decision(E).obligation, d.obligation);
}

#[test]
fn jipinghu_passed_face_restriction_rejects_ron_without_a_fine() {
    let west = [
        m(1),
        m(2),
        m(3),
        s(1),
        s(2),
        s(3),
        s(7),
        s(8),
        s(9),
        p(4),
        p(5),
        m(9),
        m(9),
    ];
    let mut t = Table::new("guangdong-jipinghu", &[&[p(3)], &[p(3)], &west], &[]);
    t.discard(E, p(3));
    assert!(t.decision(W).legal_actions().contains(&Action::Win));
    t.pass();
    t.act(S, Action::Draw);
    t.discard(S, p(3));
    for k in t.keys().into_iter().filter(|k| k.seat != W) {
        t.act(k.seat, Action::Pass);
    }
    let d = t.decision(W);
    assert!(d.view().own.missed_win_pass);
    assert!(!d.legal_actions().contains(&Action::Win));
    let result = t.0.submit(
        t.1.get(W).unwrap(),
        Command::Attempt {
            key: d.key,
            action: Action::Win,
        },
    );
    let paid = result.map(|transition| {
        transition
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(payment) => Some(payment.beans),
                _ => None,
            })
            .sum::<ExactRatio>()
    });
    assert_eq!(
        paid,
        Err(EngineError::Impossible(BlockReason::RestrictedBy(
            "missed_win".into()
        )))
    );
}

#[test]
fn dealer_expiry_honors_an_available_self_draw_win() {
    let guarded = riichi_with_guarded_deadline(|rule| {
        rule.clauses[0].when = Predicate::All(vec![
            Predicate::Fact(Fact::OwnDiscardTurn),
            Predicate::Fact(Fact::IsDealer),
            Predicate::Fact(Fact::CanSelfDrawWin),
        ]);
    });
    // Reuse the fixed WRC deal under the guarded deadline.
    let east = [
        m(1),
        m(2),
        m(3),
        p(1),
        p(2),
        p(3),
        s(1),
        s(2),
        s(3),
        p(9),
        p(9),
        p(9),
        m(5),
        m(5),
    ];
    let snap = Table::new("riichi-wrc-2025", &[&east], &[]).0.snapshot();
    let cfg = GameConfig {
        id: snap.game_id,
        ruleset: guarded.0.ruleset().clone(),
        seats: snap.starting_seats,
        sorting: snap.sorting,
        dealer: E,
        dealer_streak: 0,
        honba: 0,
        seed: ShuffleSeed(0),
    };
    let mut ring = snap.wall.wall_order;
    ring.rotate_right(snap.wall.break_index);
    let (mut game, _) = Game::start_with_fixed_dice(cfg, ring, snap.wall.dice_rolls).unwrap();
    let access = game.bind_seats();
    let mut t = Table(game, access);
    let d = t.decision(E);
    assert!(d.legal_actions().contains(&Action::Win));
    assert!(d
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Discard(_))));
    let result = t.0.submit(
        t.1.get(E).unwrap(),
        Command::Expire {
            key: d.key,
            obligation: d.obligation,
        },
    );
    assert_eq!(
        result.map(|transition| transition
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(payment) => Some(payment.beans),
                _ => None,
            })
            .sum::<ExactRatio>()),
        Ok(ExactRatio::from_int(600))
    );
    assert_eq!(t.decision(E).obligation, d.obligation);
}
