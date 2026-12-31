//! Fixed deals adapted from hand_calculated_fixtures.rs.
use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const SC: &str = "sichuan-xuezhan";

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

    fn win_gain(&self, winner: SeatId) -> NativeAmount {
        self.game
            .snapshot()
            .events
            .into_iter()
            .find_map(|event| match event.kind {
                EventKind::Won { seat, score, .. } if seat == winner => Some(score.native_gain),
                _ => None,
            })
            .unwrap()
    }
}

#[test]
fn mixed_terminal_sequences_with_terminal_pair_pay_plain_ron() {
    let mut t = Table::new(
        rules(SC),
        ["999m 3p", "123m 789m 789p 11m 12p", "456s", "789s"],
        "",
        Tiao,
    );
    t.discard(E, TileKind::suited(Tong, 3));
    t.resolve(&[S]);
    assert_eq!(t.win_gain(S), NativeAmount(1));
}

#[test]
fn mixed_two_five_eight_pungs_pay_two() {
    let mut t = Table::new(
        rules(SC),
        ["999p 2m", "555m 888m 222p 555p 2m", "456s", "789s"],
        "",
        Tiao,
    );
    t.discard(E, TileKind::suited(Wan, 2));
    t.resolve(&[S]);
    assert_eq!(t.win_gain(S), NativeAmount(2));
}

#[test]
fn robbing_a_promotion_preserves_prior_concealed_kong_fees() {
    let mut t = Table::new(
        rules(SC),
        [
            "999p 3m",
            "336m 8p 777p 123456p",
            "456m 12m 23455p 678m",
            "123s",
        ],
        "123s 7p 3m",
        Tiao,
    );
    t.discard(E, TileKind::suited(Wan, 3));
    t.select(S, |a| matches!(a, Action::Pong(Some(_))));
    t.resolve(&[]);
    t.discard(S, TileKind::suited(Tong, 8));
    t.resolve(&[]);
    for p in [W, N, E] {
        t.discard_draw(p);
        t.resolve(&[]);
    }
    t.play(S, Action::Draw);
    t.select(S, |a| matches!(a, Action::Kong(Kong::Concealed(_))));
    assert_eq!(t.payments().len(), 3);
    t.select(S, |a| matches!(a, Action::Kong(Kong::Added(..))));
    t.resolve(&[W]);
    assert_eq!(t.win_gain(W), NativeAmount(2));
    let transferred: ExactRatio = t
        .payments()
        .iter()
        .filter(|p| p.reason == PaymentReason::KongTransfer)
        .map(|p| p.beans)
        .sum();
    assert_eq!(transferred, ExactRatio::ZERO);
}

#[test]
fn false_kong_on_discard_turn_costs_six_hundred_and_keeps_discard_due() {
    let mut t = Table::new(
        rules(SC),
        ["123456789m 23456p", "123s", "456s", "789s"],
        "",
        Tiao,
    );
    let key = t.decision(E).key;
    let action = Action::Kong(Kong::Unspecified);
    let east = t.access.get(E).unwrap();
    let ruling = t.game.classify(east, &key, &action).unwrap();
    assert!(matches!(ruling, Ruling::Punishable(_)), "{ruling:?}");
    t.game
        .submit(east, Command::Attempt { key, action })
        .unwrap();
    let paid: ExactRatio = t
        .payments()
        .iter()
        .filter(|t| t.from == Account::Seat(E))
        .map(|t| t.beans)
        .sum();
    assert_eq!(paid, ExactRatio::from_int(600));
    assert_eq!(t.game.snapshot().phase, Phase::Discard);
    assert_eq!(t.pending()[0].seat, E);
}

#[test]
fn false_pong_response_has_the_same_plan_in_rules_and_game() {
    let mut t = Table::new(
        rules(SC),
        ["999m 9p", "123456789m 2345p", "456s", "789s"],
        "",
        Tiao,
    );
    t.discard(E, TileKind::suited(Tong, 9));
    let key = t.decision(S).key;
    let actual = t
        .game
        .classify(t.access.get(S).unwrap(), &key, &Action::Pong(None))
        .unwrap();
    assert!(matches!(actual, Ruling::Punishable(_)));
    let declared =
        mahjong_rules_core::classify_attempt(t.game.ruleset(), ActionKind::Pong, |fact| {
            matches!(fact, Fact::DiscardResponse | Fact::MayClaim)
        });
    assert_eq!(declared, actual);
}

#[test]
fn dealer_completed_deal_pays_nine_per_opponent() {
    let mut t = Table::new(
        rules(SC),
        ["123456789m 23455p", "123s", "456s", "789s"],
        "",
        Tiao,
    );
    t.play(E, Action::Win);
    assert_eq!(t.win_gain(E), NativeAmount(27));
}

#[test]
fn nondealer_first_draw_before_any_call_pays_nine_per_opponent() {
    let mut t = Table::new(
        rules(SC),
        ["999p 9s", "12345678m 23455p", "456s", "789s"],
        "9m",
        Tiao,
    );
    t.discard(E, TileKind::suited(Tiao, 9));
    t.resolve(&[]);
    t.play(S, Action::Draw);
    t.play(S, Action::Win);
    assert_eq!(t.win_gain(S), NativeAmount(27));
}

#[test]
fn xueliu_second_self_draw_without_a_discard_does_not_repeat_di_hu() {
    let mut t = Table::new(
        rules("sichuan-xueliu"),
        ["999p 9s", "12345678m 23455p", "456s", "789s"],
        "9m 123s 9m",
        Tiao,
    );
    t.discard(E, TileKind::suited(Tiao, 9));
    t.resolve(&[]);
    t.play(S, Action::Draw);
    t.play(S, Action::Win);
    for p in [W, N, E] {
        t.discard_draw(p);
        t.resolve(&[]);
    }
    t.play(S, Action::Draw);
    t.play(S, Action::Win);

    let awards: Vec<_> = t
        .game
        .snapshot()
        .events
        .into_iter()
        .filter_map(|event| match event.kind {
            EventKind::Won { seat: S, score, .. } => Some((
                score.native_gain,
                score.patterns.iter().any(|a| a.pattern.as_str() == "di_hu"),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(awards, [(NativeAmount(27), true), (NativeAmount(6), false)]);
}
