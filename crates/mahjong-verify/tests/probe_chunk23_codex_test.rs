use mahjong_core::{Game, ReplayJsonl, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::hubei_hunan::hubei_kawuxing;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;

struct Table(Game, SeatMap<SeatAccess>);

impl Table {
    fn new(definition: Ruleset, east: &[u8], south: &[u8], plan: SortPlan) -> Self {
        let mut ruleset = definition.resolve(&[]).unwrap();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
        let mut slots = vec![None; stock.len()];
        for (seat, ranks, suit) in [(0, east, Suit::Tong), (1, south, Suit::Tiao)] {
            for (i, &rank) in ranks.iter().enumerate() {
                let index = match i {
                    0..=11 => (i / 4 * 3 + seat) * 4 + i % 4,
                    12 => 36 + seat,
                    13 => 39,
                    _ => unreachable!(),
                };
                let face = TileKind::suited(if i == 13 { Suit::Tiao } else { suit }, rank);
                let copy = stock.iter().position(|t| t.1 == face).unwrap();
                slots[index] = Some(stock.remove(copy));
            }
        }
        let ring = slots
            .into_iter()
            .map(|v| v.unwrap_or_else(|| stock.pop().unwrap()))
            .collect();
        let config = GameConfig {
            id: "projection".into(),
            dealer_streak: 0,
            honba: 0,
            dealer: E,
            seed: ShuffleSeed(1),
            sorting: [(E, plan)].into_iter().collect(),
            seats: ruleset
                .seat_count()
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(0),
                    is_bot_placeholder: true,
                })
                .collect(),
            ruleset,
        };
        let (mut g, _) = Game::start_with_fixed_dice(config, ring, dice).unwrap();
        let access = g.bind_seats();
        Table(g, access)
    }

    fn view(&self, p: SeatId) -> SeatView {
        self.0.view(self.1.get(p).unwrap()).unwrap()
    }

    fn play(&mut self, p: SeatId, choose: impl Fn(&Action) -> bool) {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!()
        };
        let key = keys.into_iter().find(|k| k.seat == p).unwrap();
        let seat = self.1.get(p).unwrap();
        let d = self.0.decision(seat, key.clone()).unwrap();
        let action = d
            .legal_actions()
            .iter()
            .find(|a| choose(a))
            .unwrap()
            .clone();
        self.0
            .submit(seat, Command::Attempt { key, action })
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }
}

#[test]
fn unrelated_rule_name_does_not_reveal_concealed_kong() {
    let mut definition = hubei_kawuxing();
    let payment = definition
        .rules
        .iter_mut()
        .find(|r| r.id.as_str() == "kong_payment")
        .unwrap();
    payment.id = RuleId::new("do_not_expose_concealed_kong_payment");
    let mut t = Table::new(definition, &[1, 1, 1, 1], &[], SortPlan::Manual);
    t.play(E, |a| matches!(a, Action::Kong(Kong::Concealed(_))));
    let observer = t.view(W);
    let kong = &observer.table[E.index()].melds[0];
    assert_eq!(kong.kind, MeldKind::ConcealedKong);
    assert!(t.view(E).table[E.index()].melds[0]
        .tiles
        .iter()
        .all(Option::is_some));
    assert_eq!(kong.tiles, vec![None; 4]);
    assert!(
        observer.history.iter().any(|v| matches!(v,
        VisibleEvent::Public(PublicFact::Melded { seat: E, meld }) if meld.tiles == vec![None; 4]))
    );
}

fn win_link(history: &[VisibleEvent]) -> EventId {
    history
        .iter()
        .find_map(|ev| match ev {
            VisibleEvent::Public(PublicFact::Won {
                seat: S,
                source: WinSource::Discard { discard, .. },
                ..
            }) => Some(*discard),
            _ => None,
        })
        .unwrap()
}

#[test]
fn win_link_is_independent_of_private_opening_sort() {
    let links = [SortPlan::Manual, SortPlan::OpeningOnly].map(|plan| {
        let mut table = Table::new(
            hubei_kawuxing(),
            &[9, 1, 8, 2, 7, 3, 6, 4, 5, 1, 2, 3, 4, 9],
            &[1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 9],
            plan,
        );
        let drawn = table.view(E).drawn.unwrap();
        table.play(E, |a| *a == Action::Discard(drawn));
        table.play(S, |a| *a == Action::Win);
        table.play(W, |a| *a == Action::Pass);
        let record = table.0.full_record();
        let mut replay = Game::replay(&record, record.meta.resume_point).unwrap();
        let access = replay.bind_seats();
        let history = replay.view(access.get(W).unwrap()).unwrap().history;
        let live = table.view(W).history;
        assert_eq!(
            history
                .iter()
                .position(|e| matches!(e, VisibleEvent::Public(PublicFact::Discarded { .. }))),
            Some(win_link(&live).0 as usize - 1)
        );
        (win_link(&live), win_link(&history))
    });
    assert_eq!(links[0].0, links[1].0);
    assert_eq!(links[0].1, links[1].1);
    assert_eq!(links[0].1, links[0].0);
}

#[test]
fn liang_dao_seat_export_preserves_newly_visible_faces() {
    let cases = [5,6].map(|rank| {
        let mut t = Table::new(hubei_kawuxing(), &[1,1,1,2,2,2,3,3,3,4,4,4,rank,9], &[], SortPlan::Manual);
        let before = t.view(W).history;
        let drawn = t.view(E).drawn;
        t.play(E, |a| matches!(a, Action::Declare(d) if d.kind == DeclarationKind::LiangDao && d.discard == drawn));
        let shown = t.view(W).table[E.index()].revealed.clone();
        assert_eq!(shown.len(), 13);
        let mut bytes = Vec::new();
        ReplayJsonl::write_seat(&mut bytes, &t.0.full_record(), W).unwrap();
        let export = ReplayJsonl::read_seat(&mut bytes.as_slice()).unwrap().unwrap();
        assert!(export.events.starts_with(&before));
        assert_eq!(export.events.iter().filter_map(|e| match e {
            VisibleEvent::Public(PublicFact::HandRevealed { seat:E,tiles }) => Some(tiles.clone()),
            _ => None
        }).collect::<Vec<_>>(), [shown.iter().map(|t| t.kind).collect::<Vec<_>>()]);
        (before, shown, export.events)
    });
    assert_eq!(cases[0].0, cases[1].0);
    assert_ne!(cases[0].1, cases[1].1);
    assert!(
        cases[0].2 != cases[1].2,
        "different exposed hands produced identical seat histories"
    );
}

#[test]
fn guiyang_flip_is_visible_only_after_the_win() {
    let cases = [1, 2].map(|rank| {
        let mut ruleset = mahjong_rules_presets::regional_china::guiyang_shangji().resolve(&[]).unwrap();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice = vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
        let mut slots = vec![None; stock.len()];
        let mut reserve = |index: usize, face| {
            let copy = stock.iter().position(|t| t.1 == face).unwrap();
            slots[index] = Some(stock.remove(copy));
        };
        for (index, r) in [0,1,2,3,16,17,18,19,32,33,34,35,48,52].into_iter()
            .zip([1,1,1,2,2,2,3,3,3,4,4,4,5,5]) {
            reserve(index, TileKind::suited(Suit::Tong, r));
        }
        // Neither marker can change the score of a pure dots hand.
        let flip = TileKind::suited(Suit::Wan, rank);
        reserve(53, flip);
        let ring = slots.into_iter().map(|v| v.unwrap_or_else(|| stock.pop().unwrap())).collect();
        let config = GameConfig {
            id: "flip".into(),
            dealer_streak: 0, honba: 0, dealer: E,
            seed: ShuffleSeed(1),
            sorting: SeatMap::new(),
            seats: ruleset.seat_count().seats().map(|seat| StartingSeat {
                seat, id: seat.to_string(), starting_score: NativeScore(0), is_bot_placeholder: true,
            }).collect(),
            ruleset,
        };
        let (mut g, _) = Game::start_with_fixed_dice(config, ring, dice).unwrap();
        let access = g.bind_seats();
        let mut t = Table(g, access);
        let before = t.view(W);
        t.play(E, |a| *a == Action::Win);
        assert!(t.0.full_record().events.iter().any(|e| matches!(&e.kind,
            EventKind::PostWinFlipped(batch) if batch.tiles.len() == 1 && batch.tiles[0].1 == flip)));
        assert!(!before.history.iter().any(|e| matches!(e, VisibleEvent::Public(PublicFact::PostWinFlipped { .. }))));
        let after = t.view(W);
        assert_eq!(after.history.iter().filter_map(|e| match e {
            VisibleEvent::Public(PublicFact::PostWinFlipped { tiles, .. }) => Some(tiles.clone()),
            _ => None
        }).collect::<Vec<_>>(), [vec![flip]]);
        (before, after)
    });
    assert_eq!(cases[0].0, cases[1].0);
    assert!(
        cases[0].1.history != cases[1].1.history,
        "one and two of characters were flipped but produced identical settled seat histories"
    );
}

fn fixed_four(id: &str, slots: impl IntoIterator<Item = (usize, TileKind)>) -> Table {
    let mut ruleset = mahjong_rules_presets::preset_by_id(id)
        .unwrap()
        .resolve(&[])
        .unwrap();
    ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let mut pool = expand_inventory(&ruleset.setup.tile_inventory);
    let mut wall = vec![None; pool.len()];
    for (i, face) in slots {
        let j = pool.iter().position(|t| t.1 == face).unwrap();
        assert!(wall[i].replace(pool.remove(j)).is_none());
    }
    let mut rest = pool.into_iter();
    let ring = wall
        .into_iter()
        .map(|t| t.unwrap_or_else(|| rest.next().unwrap()))
        .collect();
    let cfg = GameConfig {
        id: id.into(),
        ruleset,
        dealer: E,
        seed: ShuffleSeed(0),
        dealer_streak: 0,
        honba: 0,
        sorting: SeatMap::new(),
        seats: SeatCount::Four
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(0),
                is_bot_placeholder: false,
            })
            .collect(),
    };
    let (mut game, _) =
        Game::start_with_fixed_dice(cfg, ring, vec![DiceRoll::new(vec![4, 3])]).unwrap();
    let access = game.bind_seats();
    Table(game, access)
}

fn pass_window(table: &mut Table) {
    let GameStatus::Waiting(keys) = table.0.status() else {
        panic!("expected replies")
    };
    for key in keys {
        table.play(key.seat, |a| *a == Action::Pass);
    }
}

#[test]
fn changsha_opening_reveals_only_the_qualifying_quad() {
    let wan = TileKind::suited(Suit::Wan, 3);
    let dots = |rank| TileKind::suited(Suit::Tong, rank);
    let bamboo = |rank| TileKind::suited(Suit::Tiao, rank);
    let hand = [
        wan,
        wan,
        wan,
        wan,
        dots(1),
        dots(2),
        dots(3),
        dots(4),
        dots(5),
        dots(6),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        bamboo(2),
    ];
    let south = (1..=9).map(dots).chain((1..=4).map(bamboo));
    let mut t = fixed_four(
        "changsha",
        [0, 1, 2, 3, 16, 17, 18, 19, 32, 33, 34, 35, 48, 52]
            .into_iter()
            .zip(hand)
            .chain(
                [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49]
                    .into_iter()
                    .zip(south),
            ),
    );
    assert!(t.view(S).table[0].revealed.is_empty());
    t.play(E, |a| *a == Action::OpeningWin);
    pass_window(&mut t);
    let view = t.view(S);
    assert_eq!(view.table[0].score, NativeScore(6));
    assert_eq!(
        view.table[0]
            .revealed
            .iter()
            .map(|x| x.kind)
            .collect::<Vec<_>>(),
        [wan; 4]
    );
    assert!(view
        .history
        .contains(&VisibleEvent::Public(PublicFact::OpeningEvidence {
            seat: E,
            tiles: vec![wan; 4]
        })));
    let mut restored = Game::restore(t.0.snapshot()).unwrap();
    let access = restored.bind_seats();
    assert_eq!(restored.view(access.get(S).unwrap()).unwrap(), view);
}

#[test]
fn harbin_bao_stays_private_until_the_ready_discard_survives() {
    let dots = |rank| TileKind::suited(Suit::Tong, rank);
    let west = [dots(1), dots(2), dots(4)]
        .into_iter()
        .chain([1, 2, 3, 7, 8, 9].map(|r| TileKind::suited(Suit::Tiao, r)))
        .chain([TileKind::suited(Suit::Wan, 1); 3])
        .chain([dots(9)]);
    let mut t = fixed_four(
        "harbin",
        [(0, dots(3)), (111, dots(6))].into_iter().chain(
            [8, 9, 10, 11, 24, 25, 26, 27, 40, 41, 42, 43, 50]
                .into_iter()
                .zip(west),
        ),
    );
    let handle = |v: SeatView, k| v.hand.iter().find(|x| x.kind == k).unwrap().handle;
    let offered = handle(t.view(E), dots(3));
    t.play(E, |a| *a == Action::Discard(offered));
    let discard = handle(t.view(W), dots(4));
    t.play(W,|a| matches!(a, Action::Declare(d) if d.kind == DeclarationKind::ChiTing && d.discard == Some(discard)));
    pass_window(&mut t);
    let marker = |v: SeatView| {
        v.table
            .into_iter()
            .flat_map(|s| s.revealed)
            .filter(|r| r.reason == "bao")
            .map(|r| r.kind)
            .collect::<Vec<_>>()
    };
    assert!(marker(t.view(W)).is_empty());
    pass_window(&mut t);
    for p in SeatCount::Four.seats() {
        let v = t.view(p);
        assert!(v.public_indicator_faces.is_empty());
        assert_eq!(marker(v), if p == W { vec![dots(6)] } else { vec![] });
    }
    let GameStatus::Waiting(keys) = t.0.status() else {
        panic!("expected next turn")
    };
    for key in keys {
        let decision = t.0.decision(t.1.get(key.seat).unwrap(), key).unwrap();
        assert!(decision
            .tree_search_input()
            .scoring_context
            .wildcards
            .is_empty());
    }
    let mut restored = Game::restore(t.0.snapshot()).unwrap();
    let access = restored.bind_seats();
    for p in SeatCount::Four.seats() {
        assert_eq!(restored.view(access.get(p).unwrap()).unwrap(), t.view(p));
    }
}

#[test]
fn liang_dao_export_hides_private_deal_order() {
    let cases = [
        [1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 9],
        [5, 4, 4, 4, 3, 3, 3, 2, 2, 2, 1, 1, 1, 9],
    ]
    .map(|east| {
        let mut t = Table::new(hubei_kawuxing(), &east, &[], SortPlan::OpeningOnly);
        let before = t.view(W);
        let drawn = t.view(E).drawn;
        t.play(E, |a| {
            matches!(a, Action::Declare(d)
                if d.kind == DeclarationKind::LiangDao && d.discard == drawn)
        });
        let layout = t.view(W).others.get(E).unwrap().clone();
        let mut bytes = Vec::new();
        ReplayJsonl::write_seat(&mut bytes, &t.0.full_record(), W).unwrap();
        let export = ReplayJsonl::read_seat(&mut bytes.as_slice())
            .unwrap()
            .unwrap();
        let reveal = export
            .events
            .into_iter()
            .find_map(|event| match event {
                VisibleEvent::Public(PublicFact::HandRevealed { seat: E, tiles }) => Some(tiles),
                _ => None,
            })
            .unwrap();
        assert_eq!(reveal.len(), 13);
        (before, layout, reveal)
    });
    assert_eq!(cases[0].0, cases[1].0);
    assert_eq!(cases[0].1, cases[1].1);
    assert_eq!(
        cases[0].2, cases[1].2,
        "same visible layout, different private deal order"
    );
}
