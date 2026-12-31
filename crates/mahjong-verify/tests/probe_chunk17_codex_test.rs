//! Fixed-wall Guangdong examples from docs/product/rulesets.md:411–416.
//! Table helpers adapted from hand_calculated_fixtures.rs.
use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Account::Seat;
use ExactRatio as Q;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const TUI: &str = "guangdong-tuidaohu";
const JI: &str = "guangdong-jipinghu";
const HZ: &str = "guangdong-huizhou";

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
            if suffix == "d" {
                result.push(TileKind::Dragon(Dragon::ALL[rank as usize - 1]));
            } else if suffix == "f" {
                result.push(TileKind::Flower(Flower::STANDARD_EIGHT[rank as usize - 1]));
            } else if suffix == "z" {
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

struct Table {
    game: Game,
    access: SeatMap<SeatAccess>,
}

impl Table {
    fn new(id: &str, hands: [&str; 4], draws: &str, tail: &str) -> Self {
        let r = rules(id);
        let mut pool = expand_inventory(&r.setup.tile_inventory);
        let length = pool.len();
        let mut order = vec![None; pool.len()];
        let mut pin = |index: usize, k: TileKind| {
            let pos = pool
                .iter()
                .position(|t| t.1 == k)
                .unwrap_or_else(|| panic!("out of {k:?} at {index}"));
            assert!(order[index].replace(pool.remove(pos)).is_none());
        };
        for owner in SEATS {
            let hand = tiles(hands[owner.index()]);
            assert!(hand.len() <= 13 + usize::from(owner == E));
            for (j, k) in hand.into_iter().enumerate() {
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
        for (j, k) in tiles(tail).into_iter().enumerate() {
            pin(length - 1 - j, k);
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
        let table = Self::bind(Game::start_with_fixed_dice(config, ring, dice).unwrap().0);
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
    fn charges(&self, reason: PaymentReason) -> [Q; 4] {
        let mut paid = [Q::ZERO; 4];
        for t in self.payments().iter().filter(|t| t.reason == reason) {
            if let Seat(from) = t.from {
                paid[from.index()] += t.native;
            }
        }
        paid
    }
}

#[test]
fn jipinghu_last_discard_is_not_the_last_draw() {
    // The final three draws are South, West and North. East has passed no
    // winning tile since its last draw and can claim North's final discard.
    let mut t = Table::new(JI, ["456m 666p 789s 55m 12m 1z", "", "", ""], "", "3m 32z");
    t.discard(E, TileKind::Wind(Wind::East));
    t.resolve(&[]);
    for j in 1..=83 {
        t.discard_draw(SEATS[j % 4]);
        if j < 83 {
            t.resolve(&[]);
        }
    }
    assert_eq!(
        t.decision(E).offered.unwrap().kind,
        Some(TileKind::suited(Wan, 3))
    );
    t.resolve(&[E]);
    assert_eq!(
        t.charges(PaymentReason::DiscardWin),
        [0, 0, 0, 1].map(Q::from_int)
    );
}

#[test]
fn guangdong_four_white_and_one_red_doublings_include_substitutions() {
    // Four white dragons supply one triplet and complete the pair. No horse hits East.
    let mut white = Table::new(
        "guangdong-100",
        ["123p 456s 789s 1p 3333d", "", "", ""],
        "2346s",
        "",
    );
    assert!(!white
        .decision(E)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Kong(_))));
    white.play(E, Action::Win);
    assert_eq!(
        white.charges(PaymentReason::SelfDrawWin),
        [0, 2, 2, 2].map(Q::from_int)
    );

    let mut red = Table::new(
        "guangdong-hongzhong-wang",
        ["123p 456s 789s 11p 78m 1d", "", "", ""],
        "",
        "",
    );
    red.play(E, Action::Win);
    assert_eq!(
        red.charges(PaymentReason::SelfDrawWin),
        [0, 2, 2, 2].map(Q::from_int)
    );
}

#[test]
fn huizhou_resolved_flower_payment_includes_chicken_hands() {
    // The reference hand has a flower but no horse hits or other awards.
    let mut t = Table::new(
        HZ,
        ["456m 666p 789s 55m 12m 1f", "", "", ""],
        "",
        "3m 234678p",
    );
    t.play(E, Action::Win);
    assert_eq!(
        t.payments().iter().map(|t| t.native).sum::<Q>(),
        Q::from_int(6)
    );
    let r = t.game.ruleset();
    let exclusion = r
        .payments
        .settlement_rules
        .iter()
        .find_map(|rule| match rule {
            SettlementRule::FlowerBonus {
                exclude_chicken_hand,
                ..
            } => Some(*exclude_chicken_hand),
            _ => None,
        });
    assert_eq!(exclusion, Some(false));
}

#[test]
fn jipinghu_pass_blocks_only_the_offered_face() {
    for (draw, allowed) in [("3m", false), ("6m", true)] {
        let mut t = Table::new(JI, ["3m", "", "123789s 456p 77m 45m", ""], draw, "");
        t.discard(E, TileKind::suited(Wan, 3));
        assert!(t.decision(W).legal_actions().contains(&Action::Win));
        t.resolve(&[]);
        t.discard_draw(S);
        let decision = t.decision(W);
        assert_eq!(decision.offered.unwrap().kind, Some(tiles(draw)[0]));
        assert_eq!(
            decision.legal_actions().contains(&Action::Win),
            allowed,
            "{draw}"
        );
    }
}

#[test]
fn tuidaohu_dealer_opening_win_doubles_once() {
    let mut t = Table::new(TUI, ["456m 666p 789s 55m 123m", "", "", ""], "", "");
    t.play(E, Action::Win);
    assert_eq!(
        t.charges(PaymentReason::SelfDrawWin),
        [0, 2, 2, 2].map(Q::from_int)
    );
}

#[test]
fn jipinghu_chi_clears_the_passed_face() {
    let mut t = Table::new(JI, ["3m", "123789s 456m 77p 45m", "", ""], "3m", "");
    t.discard(E, TileKind::suited(Wan, 3));
    assert!(t.decision(S).legal_actions().contains(&Action::Win));
    t.select(S, |a| matches!(a, Action::Chi(Some(_))));
    t.resolve(&[]);
    t.discard(S, TileKind::suited(Wan, 6));
    t.resolve(&[]);
    t.discard_draw(W);
    assert!(t.decision(S).legal_actions().contains(&Action::Win));
}

fn direct_kong(id: &str) -> Table {
    let mut t = Table::new(id, ["9m", "999m 123p 456s 789p 1z", "", ""], "", "1z");
    t.discard(E, TileKind::suited(Wan, 9));
    t.select(S, |a| matches!(a, Action::Kong(Kong::Open(_))));
    t.resolve(&[]);
    assert_eq!(t.seat(S).melds[0].kind, MeldKind::OpenKong);
    t
}

#[test]
fn guangdong_direct_kong_charges_three_to_supplier() {
    let fees = [TUI, HZ].map(|id| direct_kong(id).charges(PaymentReason::Kong(MeldKind::OpenKong)));
    assert_eq!(fees, [[3, 0, 0, 0].map(Q::from_int); 2]);
}

#[test]
fn tuidaohu_direct_kong_immediate_win_charges_supplier_only() {
    let mut t = direct_kong(TUI);
    t.play(S, Action::Win);
    assert_eq!(
        t.charges(PaymentReason::SelfDrawWin),
        [3, 0, 0, 0].map(Q::from_int)
    );
}

#[test]
fn huizhou_horse_hit_doubles_concealed_kong_receipts() {
    // East draws East to win. Only the 1 of dots hits East in the next six tiles.
    let mut t = Table::new(
        HZ,
        ["9999m 123p 456s 789p 1z", "", "", ""],
        "",
        "1z 123467p",
    );
    t.select(E, |a| matches!(a, Action::Kong(Kong::Concealed(_))));
    t.play(E, Action::Win);
    let record = t.game.full_record();
    let restored = Game::replay(&record, record.meta.resume_point).unwrap();
    assert_eq!(restored.status(), t.game.status());
    assert_eq!(restored.snapshot().events, t.game.snapshot().events);
    assert_eq!(
        t.charges(PaymentReason::SelfDrawWin),
        [0, 2, 2, 2].map(Q::from_int)
    );
    assert_eq!(
        t.charges(PaymentReason::Kong(MeldKind::ConcealedKong)),
        [0, 4, 4, 4].map(Q::from_int)
    );
}

#[test]
fn huizhou_robbery_charges_each_opponent_for_the_winners_flower() {
    // West replaces Spring with 2m. None of the six horses hits West.
    let mut t = Table::new(
        HZ,
        ["3m", "33m 9s", "456m 666p 789s 55m 1m 1f", ""],
        "123s 3m",
        "2m 124568p",
    );
    t.discard(E, TileKind::suited(Wan, 3));
    t.select(S, |a| matches!(a, Action::Pong(Some(_))));
    t.resolve(&[]);
    t.discard(S, TileKind::suited(Tiao, 9));
    t.resolve(&[]);
    for p in [W, N, E] {
        t.discard_draw(p);
        t.resolve(&[]);
    }
    t.play(S, Action::Draw);
    t.select(S, |a| matches!(a, Action::Kong(Kong::Added(..))));
    t.resolve(&[W]);
    assert_eq!(
        t.payments().iter().map(|t| t.native).sum::<Q>(),
        Q::from_int(6)
    );
    assert_eq!(
        [
            t.charges(PaymentReason::DiscardWin),
            t.charges(PaymentReason::FlowerBonus)
        ],
        [[0, 3, 0, 0].map(Q::from_int), [1, 1, 0, 1].map(Q::from_int)]
    );
}

#[test]
fn jipinghu_passed_face_stays_blocked_when_robbing_before_next_draw() {
    // East pongs South's discard, skipping West's draw. West has neither
    // drawn nor called since declining the same 3m now offered as an added kong.
    let mut t = Table::new(
        JI,
        [
            "3m 99s 1z 456789p 2345s",
            "33m 9s 111p 456s 789m 4z",
            "456m 666p 789s 55m 12m",
            "222p 333p 111s 888s 2z",
        ],
        "3m",
        "",
    );
    t.discard(E, TileKind::suited(Wan, 3));
    assert!(t.decision(W).legal_actions().contains(&Action::Win));
    t.select(S, |a| matches!(a, Action::Pong(Some(_))));
    t.resolve(&[]);
    t.discard(S, TileKind::suited(Tiao, 9));
    t.select(E, |a| matches!(a, Action::Pong(Some(_))));
    t.resolve(&[]);
    t.discard(E, TileKind::Wind(Wind::East));
    t.resolve(&[]);
    t.play(S, Action::Draw);
    t.select(S, |a| matches!(a, Action::Kong(Kong::Added(..))));
    assert_eq!(t.game.snapshot().phase, Phase::RobKong);
    let decision = t.decision(W);
    assert_eq!(
        decision.offered.as_ref().unwrap().kind,
        Some(TileKind::suited(Wan, 3))
    );
    assert!(!decision.legal_actions().contains(&Action::Win));
}
