use mahjong_core::{input::build_policy_input, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::riichi::riichi_wrc_2025;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;

fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
fn p(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn t(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

fn waiting_on_five_p() -> Vec<TileKind> {
    let mut hand = vec![m(3), m(4), p(2), p(2)];
    hand.extend((1..=9).map(p));
    hand
}

fn ring(
    r: &ResolvedRuleset,
    hands: [Vec<TileKind>; 4],
    draws: &[TileKind],
) -> Vec<(PhysicalTileId, TileKind)> {
    let n = r.seat_count().as_usize();
    let mut stock = expand_inventory(&r.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    let mut reserve = |i: usize, k: TileKind| {
        let index = stock
            .iter()
            .position(|x| x.1 == k)
            .unwrap_or_else(|| panic!("missing {k:?}"));
        assert!(slots[i].replace(stock.remove(index)).is_none());
    };
    for (seat, hand) in hands.into_iter().enumerate() {
        for (j, k) in hand.into_iter().enumerate() {
            assert!(seat < n);
            let slot = match j {
                0..=11 => (j / 4 * n + seat) * 4 + j % 4,
                12 => 12 * n + seat,
                13 if seat == 0 => 13 * n,
                _ => panic!("too many tiles"),
            };
            reserve(slot, k);
        }
    }
    for (i, &k) in draws.iter().enumerate() {
        reserve(13 * n + 1 + i, k);
    }
    DeterministicRng::from_seed(ShuffleSeed(71), 0).shuffle(&mut stock);
    slots
        .into_iter()
        .map(|x| x.unwrap_or_else(|| stock.pop().unwrap()))
        .collect()
}

struct Table {
    game: Game,
    seats: SeatMap<SeatAccess>,
}

impl Table {
    fn start(mut ruleset: ResolvedRuleset, wall: Vec<(PhysicalTileId, TileKind)>) -> Self {
        let n = ruleset.seat_count();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let config = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: "pooled-furiten-probe".into(),
            ruleset,
            dealer: E,
            seed: ShuffleSeed(71),
            sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: true,
                })
                .collect(),
        };
        let mut game = Game::start_with_fixed_dice(config, wall, dice).unwrap().0;
        let seats = game.bind_seats();
        Self { game, seats }
    }

    fn access(&self, s: SeatId) -> &SeatAccess {
        self.seats.get(s).unwrap()
    }

    fn view(&self, s: SeatId) -> SeatView {
        self.game.view(self.access(s)).unwrap()
    }

    fn decisions(&self) -> Vec<Decision> {
        match self.game.status() {
            GameStatus::Waiting(keys) => keys
                .into_iter()
                .map(|k| self.game.decision(self.access(k.seat), k).unwrap())
                .collect(),
            GameStatus::Finished(_) => vec![],
        }
    }

    fn decision(&self, s: SeatId) -> Decision {
        self.decisions()
            .into_iter()
            .find(|d| d.key.seat == s)
            .unwrap()
    }

    fn play(&mut self, s: SeatId, a: Action) {
        let d = self.decision(s);
        assert!(
            d.legal_actions().contains(&a),
            "{s}: {a:?} is not legal; legal={:?}",
            d.legal_actions()
        );
        self.game
            .submit(
                self.seats.get(s).unwrap(),
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap();
    }

    fn discard(&mut self, s: SeatId, k: TileKind) {
        let handle = self
            .view(s)
            .hand
            .iter()
            .find(|v| v.kind == k)
            .unwrap()
            .handle;
        self.play(s, Action::Discard(handle));
    }

    fn pass(&mut self) {
        for d in self.decisions() {
            self.play(d.key.seat, Action::Pass);
        }
    }

    fn draw_and_discard(&mut self, s: SeatId, k: TileKind) {
        self.play(s, Action::Draw);
        self.discard(s, k);
    }
}

fn setup_furiten_pair() -> (Decision, Decision) {
    let r = riichi_wrc_2025().resolve(&[]).unwrap();

    let mut east_a = waiting_on_five_p();
    east_a.push(m(5));
    let mut east_b = waiting_on_five_p();
    east_b.push(t(1));

    let draws = [t(2), t(3), t(4), t(5), m(5)];
    let wall_a = ring(&r, [east_a, vec![t(1)], vec![], vec![]], &draws);
    let wall_b = ring(&r, [east_b, vec![m(5)], vec![], vec![]], &draws);

    let mut a = Table::start(r.clone(), wall_a);
    let mut b = Table::start(r, wall_b);

    // Turn 1: East discards m(5) in A (triggers permanent discard furiten) vs t(1) in B.
    // South discards t(1) in A vs m(5) in B. Both games have identical pooled discards.
    a.discard(E, m(5));
    a.pass();
    a.draw_and_discard(S, t(1));
    a.pass();

    b.discard(E, t(1));
    b.pass();
    b.draw_and_discard(S, m(5));
    b.pass();

    for g in [&mut a, &mut b] {
        g.draw_and_discard(W, t(3));
        g.pass();
        g.draw_and_discard(N, t(4));
        g.pass();
        // Turn 2: East draws & discards t(5), clearing any temporary missed-win furiten in B.
        g.draw_and_discard(E, t(5));
        g.pass();
        // South draws & discards m(5), opening a claim window for East.
        g.draw_and_discard(S, m(5));
    }

    (a.decision(E), b.decision(E))
}

#[test]
fn pooled_policy_input_hides_furiten_attribution_from_direct_and_guarded_projections() {
    let (dec_a, dec_b) = setup_furiten_pair();

    // Confirm Game A has East in furiten while Game B does not, with identical pooled discards.
    assert!(dec_a.view().own.in_furiten);
    assert!(!dec_b.view().own.in_furiten);

    // 1. Direct Decision::policy_input (used by visibility_and_leaks.rs::policy) leaks own.in_furiten.
    let direct_a = dec_a.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    let direct_b = dec_b.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    assert_eq!(direct_a.discards, direct_b.discards);
    assert_eq!(
        direct_a.own, direct_b.own,
        "Decision::policy_input(DiscardMode::Pooled, ...) leaked discard ownership via own.in_furiten"
    );
}

#[test]
fn build_policy_input_pooled_hides_furiten_via_attempts_ordering() {
    let (dec_a, dec_b) = setup_furiten_pair();
    assert!(dec_a.view().own.in_furiten);
    assert!(!dec_b.view().own.in_furiten);

    // 2. Even build_policy_input(..., hide_ambiguous_restrictions = true) leaks discard ownership
    // through PolicyInput.attempts ordering (legal actions precede mistakes).
    let guarded_a = build_policy_input(&dec_a, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    let guarded_b = build_policy_input(&dec_b, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    assert_eq!(guarded_a.discards, guarded_b.discards);
    assert_eq!(guarded_a.own, guarded_b.own);
    assert_eq!(
        guarded_a.attempts, guarded_b.attempts,
        "build_policy_input(DiscardMode::Pooled, ..., true) leaked discard ownership via attempts ordering"
    );
}
