//! Independent verification fixtures, seeded simulations, and information-isolation tests.
// Both integration targets load this module by path because the engine is a dev-dependency.
#![cfg(test)]

use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::riichi::riichi_wrc_2025;
use mahjong_types::*;

pub(crate) const E: SeatId = SeatId::EAST;
pub(crate) const S: SeatId = SeatId::SOUTH;
pub(crate) const W: SeatId = SeatId::WEST;
pub(crate) const N: SeatId = SeatId::NORTH;

pub(crate) fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
pub(crate) fn p(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
pub(crate) fn t(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

pub(crate) fn waiting_on_five(suit: fn(u8) -> TileKind) -> Vec<TileKind> {
    let mut hand = vec![m(3), m(4), suit(2), suit(2)];
    hand.extend((1..=9).map(suit));
    hand
}

type Ring = Vec<(PhysicalTileId, TileKind)>;

// Deal in four-tile packets, then singles. Reserve requested copies before
// filling the remaining slots so hidden swaps can swap just two physical IDs.
pub(crate) fn ring(r: &ResolvedRuleset, hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Ring {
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

pub(crate) struct Table {
    pub(crate) game: Game,
    pub(crate) seats: SeatMap<SeatAccess>,
}

impl Table {
    pub(crate) fn bind(mut game: Game) -> Self {
        let seats = game.bind_seats();
        Self { game, seats }
    }
    pub(crate) fn start(
        mut ruleset: ResolvedRuleset,
        wall: Ring,
        starting_score: NativeScore,
    ) -> Self {
        let n = ruleset.seat_count();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let config = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: "visibility".into(),
            ruleset,
            dealer: E,
            seed: ShuffleSeed(71),
            sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score,
                    is_bot_placeholder: true,
                })
                .collect(),
        };
        Self::bind(Game::start_with_fixed_dice(config, wall, dice).unwrap().0)
    }
    pub(crate) fn access(&self, s: SeatId) -> &SeatAccess {
        self.seats.get(s).unwrap()
    }
    pub(crate) fn view(&self, s: SeatId) -> SeatView {
        self.game.view(self.access(s)).unwrap()
    }
    pub(crate) fn decisions(&self) -> Vec<Decision> {
        match self.game.status() {
            GameStatus::Waiting(keys) => keys
                .into_iter()
                .map(|k| self.game.decision(self.access(k.seat), k).unwrap())
                .collect(),
            GameStatus::Finished(_) => vec![],
        }
    }
    pub(crate) fn decision(&self, s: SeatId) -> Decision {
        self.decisions()
            .into_iter()
            .find(|d| d.key.seat == s)
            .unwrap()
    }
    pub(crate) fn submit(&mut self, s: SeatId, cmd: Command) -> Result<Transition, EngineError> {
        self.game.submit(self.seats.get(s).unwrap(), cmd)
    }
    pub(crate) fn play(&mut self, s: SeatId, a: Action) -> Transition {
        let d = self.decision(s);
        assert!(
            d.legal_actions().contains(&a),
            "{s}: {a:?} is not legal during {:?}; legal={:?}",
            d.view().phase,
            d.legal_actions()
        );
        let tr = self
            .submit(
                s,
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap();
        self.game.verify_tile_conservation().unwrap();
        self.game.verify_ledger_conservation().unwrap();
        tr
    }
    pub(crate) fn discard(&mut self, s: SeatId, k: TileKind) {
        self.play(s, Action::Discard(handle(&self.view(s).hand, k)));
    }
    pub(crate) fn pass(&mut self) {
        for d in self.decisions() {
            self.play(d.key.seat, Action::Pass);
        }
    }
    pub(crate) fn draw_and_discard(&mut self, s: SeatId, k: TileKind) {
        self.play(s, Action::Draw);
        self.discard(s, k);
    }
}

pub(crate) fn handle(hand: &[TileRef], k: TileKind) -> SeatTileId {
    hand.iter().find(|v| v.kind == k).unwrap().handle
}

/// Swap East's and South's first discards so only the first East is in
/// discard furiten when South offers 5m again. Both pools contain the same tiles.
pub(crate) fn furiten_pair(starting_score: NativeScore) -> (Decision, Decision) {
    let rules = riichi_wrc_2025().resolve(&[]).unwrap();
    let play = |east_discard, south_discard| {
        let mut east = waiting_on_five(p);
        east.push(east_discard);
        let draws = [t(2), t(3), t(4), t(5), m(5)];
        let wall = ring(&rules, [east, vec![south_discard], vec![], vec![]], &draws);
        let mut table = Table::start(rules.clone(), wall, starting_score);
        table.discard(E, east_discard);
        table.pass();
        // East's next draw clears any temporary furiten from passing on 5m.
        for (seat, tile) in [(S, south_discard), (W, t(3)), (N, t(4)), (E, t(5))] {
            table.draw_and_discard(seat, tile);
            table.pass();
        }
        table.draw_and_discard(S, m(5));
        table.decision(E)
    };
    (play(m(5), t(1)), play(t(1), m(5)))
}

// Cargo also builds this file as a standalone test library, without either
// integration target. Check the shared fixture's entry point in that build.
const _: fn(NativeScore) -> (Decision, Decision) = furiten_pair;
