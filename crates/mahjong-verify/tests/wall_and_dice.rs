//! Wall positions and recipients are counted independently from the dealt game.
use mahjong_core::{
    wall::{Wall, WallSlotPosition},
    Game, ReplayJsonl,
};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const WRC: &str = "riichi-wrc-2025";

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

fn fixed_wall(id: &str) -> Wall {
    let r = config(id, 0).ruleset;
    Wall::build_with_fixed_dice(
        r.setup.wall_procedure,
        expand_inventory(&r.setup.tile_inventory),
        E,
        vec![DiceRoll::new(vec![4, 3])],
    )
    .unwrap()
}

#[test]
fn sichuan_four_plus_three_walks_west_south_east_north_then_west() {
    let mut wall = fixed_wall("sichuan-xuezhan");
    assert_eq!(wall.procedure().seat_stacks, [14, 13, 14, 13]);
    assert_eq!(wall.total_tile_count(), 108);
    assert_eq!(wall.break_index(), 2 * (14 + 13 + 3));
    assert_eq!(wall.dice_rolls(), [DiceRoll::new(vec![4, 3])]);
    let mut outside = vec![];
    for (seat, stacks) in [(W, 3..14), (S, 0..13), (E, 0..14), (N, 0..13), (W, 0..3)] {
        for stack_from_right in stacks {
            for is_upper in [true, false] {
                let pos = WallSlotPosition {
                    seat,
                    stack_from_right,
                    is_upper,
                };
                let left = wall.peek_remaining_count();
                assert_eq!(wall.next_head_position(), Some(pos), "{left} left");
                if left == 22 || left == 21 {
                    assert_eq!((seat, stack_from_right, is_upper), (N, 5, left == 22));
                }
                // A 杠 replacement at 22 must take the upper tile from the same end.
                let tile = if left == 22 {
                    wall.draw_replacement()
                } else {
                    wall.draw_head()
                }
                .unwrap();
                assert_eq!(tile.0, PhysicalTileId((60 + 108 - left) % 108));
                outside.push(tile.0);
                wall.verify_conservation(&outside).unwrap();
            }
        }
    }
    assert_eq!(outside.len(), 108);
    assert_eq!(wall.next_head_position(), None);
    assert_eq!(wall.draw_replacement(), None);
}

fn deal(t: &Transition) -> &Deal {
    let EventKind::HandStarted(deal) = &t.events[0].kind else {
        panic!("missing deal")
    };
    deal
}

#[test]
fn seeded_deal_dice_and_full_wall_survive_restore_and_jsonl() {
    for id in ["sichuan-xuezhan", "mcr-144", "singapore", WRC] {
        let cfg = config(id, 2077);
        let (g, t) = Game::start(cfg.clone()).unwrap();
        let (_, same) = Game::start(cfg.clone()).unwrap();
        let (_, different) = Game::start(config(id, 2078)).unwrap();
        let d = deal(&t);
        assert_eq!(d, deal(&same), "{id}");
        assert_ne!(d.hands, deal(&different).hands, "{id}");
        assert_ne!(d.wall.wall_order, deal(&different).wall.wall_order);
        let p = &cfg.ruleset.setup.wall_procedure;
        let mut rng = DeterministicRng::from_seed(cfg.seed, 1);
        let mut ring = expand_inventory(&cfg.ruleset.setup.tile_inventory);
        rng.shuffle(&mut ring);
        let rolls: Vec<_> = (0..p.dice.rolls_per_hand)
            .map(|_| DiceRoll::new((0..p.dice.num_dice).map(|_| rng.roll_die(6)).collect()))
            .collect();
        assert_eq!(d.wall.dice_rolls, rolls);
        let expected_break_index = {
            let clockwise = [0usize, 3, 2, 1];
            let first_sum = rolls[0].sum() as usize;
            let break_seat = (cfg.dealer.index() + first_sum - 1) % p.seat_stacks.len();
            let seat_start_stack: usize = clockwise
                .iter()
                .take_while(|&&s| s != break_seat)
                .map(|&s| usize::from(p.seat_stacks[s]))
                .sum();
            let skip_stacks: usize = match p.dice.break_policy {
                WallBreakPolicy::StandardDiceSum {
                    skip_rule: StackSkipRule::MinDie,
                    ..
                } => usize::from(*rolls.last().unwrap().dice().iter().min().unwrap()),
                WallBreakPolicy::StandardDiceSum {
                    skip_rule: StackSkipRule::Sum,
                    ..
                } => rolls.iter().map(|r| r.sum() as usize).sum(),
                other => panic!("unexpected break policy {other:?} for {id}"),
            };
            let total_stacks: usize = p.seat_stacks.iter().map(|&s| usize::from(s)).sum();
            ((seat_start_stack + skip_stacks) % total_stacks) * 2
        };
        if id == "mcr-144" {
            // Seed 2077 stream 1: first throw [5, 4] (sum 9 -> East), second throw [3, 6]
            // (combined skip 18 stacks = tile offset 36).
            assert_eq!(
                rolls,
                vec![DiceRoll::new(vec![5, 4]), DiceRoll::new(vec![3, 6])]
            );
            assert_eq!(expected_break_index, 36);
            assert_eq!(
                [ring[36].0, ring[37].0, ring[38].0, ring[39].0,],
                [
                    PhysicalTileId(7),
                    PhysicalTileId(62),
                    PhysicalTileId(30),
                    PhysicalTileId(58),
                ]
            );
        }
        assert_eq!(d.wall.break_index, expected_break_index, "{id}");
        ring.rotate_left(expected_break_index);
        assert_eq!(d.wall.wall_order, ring);
        for (seat, hand) in d.hands.iter() {
            // Three rounds of four, then one tile each and a final tile to East.
            let i = seat.index();
            let mut expected: Vec<_> = (0..3)
                .flat_map(|round| {
                    let start = round * 16 + i * 4;
                    ring[start..start + 4].iter().copied()
                })
                .collect();
            expected.push(ring[48 + i]);
            if seat == E {
                expected.push(ring[52]);
            }
            assert_eq!(hand, &expected);
        }
        let snap = g.snapshot();
        assert_eq!(snap.wall.dice_rolls, rolls);
        assert_eq!(snap.wall.wall_order, ring);
        assert_eq!(Game::restore(snap.clone()).unwrap().snapshot(), snap);
        let record = g.full_record();
        let mut buf = vec![];
        ReplayJsonl::write_events(&mut buf, &record.events).unwrap();
        let loaded = ReplayJsonl::read_local(&record.meta, buf.as_slice()).unwrap();
        assert_eq!(loaded, record);
        let replay = Game::replay(&loaded, loaded.meta.resume_point).unwrap();
        assert_eq!(replay.snapshot(), snap);
        replay.verify_tile_conservation().unwrap();
    }
}

#[test]
fn inventory_geometry_replacement_end_and_exhaustion() {
    use ReplacementOrigin::*;
    use TileInventorySpec::*;
    for (id, spec, stacks, total, dice, throws, reserve, origin) in [
        (
            "guangdong-jipinghu",
            Standard136,
            vec![17; 4],
            136,
            2,
            1,
            0,
            WallTail,
        ),
        (
            "hong-kong-qingzhang",
            Standard144,
            vec![18; 4],
            144,
            3,
            1,
            0,
            WallTail,
        ),
        ("mcr-144", Standard144, vec![18; 4], 144, 2, 2, 0, WallTail),
        (WRC, Standard136, vec![17; 4], 136, 2, 1, 14, DeadWallTail),
        (
            "sanma-nuki",
            Sanma108,
            vec![18; 3],
            108,
            2,
            1,
            14,
            DeadWallTail,
        ),
        (
            "hubei-kawuxing",
            Kaxing84,
            vec![14; 3],
            84,
            2,
            1,
            0,
            WallTail,
        ),
        (
            "guangdong-100",
            Guangdong100,
            vec![13, 12, 13, 12],
            100,
            2,
            1,
            0,
            WallTail,
        ),
        (
            "singapore",
            Singapore148,
            vec![19, 18, 19, 18],
            148,
            3,
            1,
            15,
            WallTail,
        ),
        (
            "malaysia-3p",
            Malaysian3p84,
            vec![14; 3],
            84,
            2,
            1,
            0,
            WallTail,
        ),
        (
            "vietnam-160",
            Vietnamese160,
            vec![20; 4],
            160,
            2,
            1,
            0,
            WallTail,
        ),
    ] {
        let cfg = config(id, 31);
        let setup = &cfg.ruleset.setup;
        assert_eq!(setup.tile_inventory, spec, "{id}");
        let p = &setup.wall_procedure;
        assert_eq!(p.seat_stacks, stacks, "{id}");
        assert_eq!(p.replacement_origin, origin, "{id}");
        assert_eq!(
            (p.dice.num_dice, p.dice.sides, p.dice.rolls_per_hand),
            (dice, 6, throws),
            "{id}"
        );
        let mut wall = Wall::build(
            p.clone(),
            expand_inventory(&spec),
            E,
            &mut DeterministicRng::from_seed(cfg.seed, 1),
        )
        .unwrap();
        assert_eq!(wall.total_tile_count(), total);
        assert_eq!(wall.dead_wall_unconsumed_count(), reserve);
        let order = wall.snapshot().wall_order;
        let live = total - reserve;
        assert_eq!(wall.peek_remaining_count() as usize, live);
        let mut outside = vec![];
        for expected in [order[0], order[1]] {
            assert_eq!(wall.draw_head(), Some(expected));
            outside.push(expected.0);
        }
        let replacement = if origin == WallTail {
            order[live - 1]
        } else {
            order[total - 2]
        };
        assert_eq!(wall.draw_replacement(), Some(replacement), "{id}");
        outside.push(replacement.0);
        wall.verify_conservation(&outside).unwrap();
        for &expected in &order[2..live - 1] {
            assert_eq!(wall.draw_head(), Some(expected), "{id}");
            outside.push(expected.0);
        }
        assert_eq!(wall.draw_head(), None);
        assert_eq!(wall.draw_replacement(), None);
        assert_eq!(wall.dead_wall_unconsumed_count(), reserve);
        wall.verify_conservation(&outside).unwrap();
        Game::start(cfg)
            .unwrap()
            .0
            .verify_tile_conservation()
            .unwrap();
    }
}

#[test]
fn wrc_four_rinshan_shift_boundary_and_preserve_all_indicator_pairs() {
    let mut wall = fixed_wall(WRC);
    let order = wall.snapshot().wall_order;
    let mut outside = vec![];
    assert_eq!(wall.revealed_indicators(), [order[130]]);
    assert!(wall.revealed_ura_dora().is_empty());
    for (i, r) in [134, 135, 132, 133].into_iter().enumerate() {
        assert_eq!(wall.draw_replacement(), Some(order[r]));
        outside.push(order[r].0);
        assert_eq!(wall.reveal_next_kan_dora(), Some(order[128 - 2 * i]));
        assert_eq!(wall.cursor().dead_wall_start, 121 - i);
        assert_eq!(wall.remaining_physical_tiles(), order[..121 - i]);
        assert_eq!(wall.dead_wall_unconsumed_count(), 14);
        wall.verify_conservation(&outside).unwrap();
        let restored = Wall::restore(wall.procedure().clone(), wall.snapshot()).unwrap();
        assert_eq!(restored, wall);
    }
    assert_eq!(wall.draw_replacement(), None);
    assert_eq!(wall.reveal_next_kan_dora(), None);
    assert_eq!(
        wall.revealed_indicators(),
        [130, 128, 126, 124, 122].map(|i| order[i])
    );
    let ura = [131, 129, 127, 125, 123].map(|i| order[i]);
    assert_eq!(wall.reveal_ura_dora(), ura);
    assert_eq!(wall.reveal_ura_dora(), ura);
    wall.verify_conservation(&outside).unwrap();
}

#[test]
fn wrc_wall_snapshot_retains_already_revealed_ura() {
    let mut wall = fixed_wall(WRC);
    let ura = wall.reveal_ura_dora();
    assert_eq!(ura, [wall.snapshot().wall_order[131]]);
    let restored = Wall::restore(wall.procedure().clone(), wall.snapshot()).unwrap();
    restored.verify_conservation(&[]).unwrap();
    assert_eq!(restored.revealed_ura_dora(), ura);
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

#[test]
fn east_and_south_receive_different_tiles_on_pass_and_chain_openings() {
    let plum = TileKind::Flower(Flower::Plum);
    let five = TileKind::suited(Tong, 5);
    let nine = TileKind::suited(Tiao, 9);
    for (id, recipients, policy) in [
        (
            "hong-kong-qingzhang",
            [E, S, E],
            OpeningFlowerPolicy::RoundRobinFromDealer,
        ),
        ("mcr-144", [E, E, S], OpeningFlowerPolicy::DealerAllThenNext),
    ] {
        let (g, t) = fixed_game(
            id,
            &[
                (0, TileKind::Flower(Flower::Spring)),
                (4, TileKind::Flower(Flower::Summer)),
                (143, plum),
                (142, five),
                (141, nine),
            ],
        );
        assert_eq!(
            g.ruleset().setup.wall_procedure.opening_flower_policy,
            policy
        );
        let draws: Vec<_> = t
            .events
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Drawn(d) => {
                    assert!(matches!(d.cause, DrawCause::FlowerReplacement(_)));
                    Some((d.seat, d.kind, d.tile))
                }
                _ => None,
            })
            .collect();
        let tail = &deal(&t).wall.wall_order;
        assert_eq!(
            draws,
            [
                (recipients[0], plum, tail[143].0),
                (recipients[1], five, tail[142].0),
                (recipients[2], nine, tail[141].0)
            ]
        );
        let snap = g.snapshot();
        assert_eq!(snap.wall.cursor.tail, 141);
        assert!(snap.seat_states[0].revealed.iter().any(|t| t.kind == plum));
        for (p, k) in [(recipients[1], five), (recipients[2], nine)] {
            assert!(snap.seat_states[p.index()].hand.iter().any(|t| t.2 == k));
        }
        g.verify_tile_conservation().unwrap();
    }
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

#[test]
fn sanma_nuki_uses_r1_and_shifts_one_live_tile_without_kan_dora() {
    let north = TileKind::Wind(Wind::North);
    let (mut g, t) = fixed_game("sanma-nuki", &[(0, north)]);
    let before = g.snapshot().wall;
    let r1 = deal(&t).wall.wall_order[106];
    let taken = play(&mut g, E, |a| matches!(a, Action::ExtractBonus(_)));
    let after = g.snapshot().wall;
    assert_eq!(after.revealed_indicators, before.revealed_indicators);
    assert_eq!(after.cursor.dead_wall_start, 93);
    assert_eq!(
        after.cursor.live_remaining,
        before.cursor.live_remaining - 1
    );
    assert_eq!(after.cursor.replacements_drawn, 1);
    assert!(taken
        .events
        .iter()
        .any(|e| matches!(&e.kind,EventKind::FlowerExposed(f)
        if f.kind==north && f.role==BonusRole::NukiDora)));
    assert!(taken
        .events
        .iter()
        .any(|e| matches!(&e.kind,EventKind::Drawn(d)
        if (d.tile,d.kind)==r1 && matches!(d.cause,DrawCause::OtherReplacement(_)))));
}

#[test]
fn robbing_souths_added_kong_preserves_the_pong_dora_and_live_wall() {
    let three = TileKind::suited(Wan, 3);
    let nine = TileKind::suited(Tiao, 9);
    // West can win on 3m with 45m 123456p 78977s. Passing East's first
    // discard expires on West's next draw, before South offers the fourth 3m.
    let mut slots = vec![(52, three), (4, three), (5, three), (6, nine), (56, three)];
    let west = [4, 5]
        .map(|n| TileKind::suited(Wan, n))
        .into_iter()
        .chain([1, 2, 3, 4, 5, 6].map(|n| TileKind::suited(Tong, n)))
        .chain([7, 8, 9, 7, 7].map(|n| TileKind::suited(Tiao, n)));
    slots.extend(
        [8, 9, 10, 11, 24, 25, 26, 27, 40, 41, 42, 43, 50]
            .into_iter()
            .zip(west),
    );
    let (mut g, _) = fixed_game(WRC, &slots);
    let discard = g.snapshot().seat_states[0].drawn.unwrap();
    play(&mut g, E, |a| *a == Action::Discard(discard));
    play(&mut g, S, |a| matches!(a, Action::Pong(Some(_))));
    respond(&mut g, None);
    let handle = g.snapshot().seat_states[1]
        .hand
        .iter()
        .find(|t| t.2 == nine)
        .unwrap()
        .1;
    play(&mut g, S, |a| *a == Action::Discard(handle));
    respond(&mut g, None);
    for p in [W, N, E] {
        play(&mut g, p, |a| *a == Action::Draw);
        let h = g.snapshot().seat_states[p.index()].drawn.unwrap();
        play(&mut g, p, |a| *a == Action::Discard(h));
        respond(&mut g, None);
    }
    play(&mut g, S, |a| *a == Action::Draw);
    let before = g.snapshot();
    play(&mut g, S, |a| matches!(a, Action::Kong(Kong::Added(..))));
    assert_eq!(g.snapshot().phase, Phase::RobKong);
    let (mut unrobbed, _) = g.fork(BranchId(1)).unwrap();
    respond(&mut unrobbed, None);
    let completed = unrobbed.snapshot();
    assert_eq!(
        completed.wall.cursor.live_remaining,
        before.wall.cursor.live_remaining - 1
    );
    assert_eq!(completed.wall.cursor.dead_wall_start, 121);
    assert_eq!(
        completed.wall.revealed_indicators,
        [130, 128].map(|i| before.wall.wall_order[i])
    );
    assert_eq!(completed.seat_states[1].melds[0].kind, MeldKind::AddedKong);
    assert!(completed.events.iter().any(|e| matches!(
        e.kind, EventKind::Drawn(d) if d.tile == before.wall.wall_order[134].0
            && matches!(d.cause, DrawCause::KongReplacement(_))
    )));
    respond(&mut g, Some((W, Action::Win)));
    let after = g.snapshot();
    assert_eq!(after.wall, before.wall);
    assert_eq!(after.seat_states[1].melds, before.seat_states[1].melds);
    assert_eq!(after.seat_states[1].melds[0].kind, MeldKind::Pong);
    assert!(after.events.iter().any(|e| matches!(
        e.kind,
        EventKind::Won {
            seat: W,
            source: WinSource::RobKong { from: S, .. },
            ..
        }
    )));
    assert!(!after
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::KongCompleted(_))));
}

#[test]
fn last_flower_cannot_take_a_protected_indicator() {
    // Ningbo-three has 8 mandatory flowers and a protected tail indicator at slot 143.
    // Seven opening flowers consume replacement slots 142..136 (tail -> 136).
    // Placing the eighth flower at slot 135 makes it the final live draw (live_remaining == 0).
    let mut slots: Vec<_> = [0, 1, 2, 4, 5, 8, 9, 135]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    slots.push((143, TileKind::suited(Tong, 4)));
    let (mut g, t) = fixed_game("ningbo-three", &slots);
    let indicator = deal(&t).wall.wall_order[143];
    let last_flower = deal(&t).wall.wall_order[135];
    assert_eq!(last_flower.1, TileKind::Flower(Flower::Chrysanthemum));
    let bindings = g.bind_seats();
    assert_eq!(
        g.view(bindings.get(E).unwrap())
            .unwrap()
            .public_indicator_faces,
        vec![indicator.1]
    );
    assert_eq!(g.snapshot().wall.cursor.tail, 136);
    assert_eq!(
        (
            g.snapshot().wall.cursor.dead_wall_start,
            g.snapshot().wall.cursor.dead_wall_end,
        ),
        (143, 144)
    );

    for index in 53..=135 {
        let snap = g.snapshot();
        let p = snap.turn.unwrap();
        let h = snap.seat_states[p.index()].drawn.unwrap();
        play(&mut g, p, |a| *a == Action::Discard(h));
        respond(&mut g, None);
        let draw = play(&mut g, p.next(SeatCount::Four), |a| *a == Action::Draw);
        assert!(draw.events.iter().any(
            |e| matches!(e.kind, EventKind::Drawn(d) if d.tile == deal(&t).wall.wall_order[index].0)
        ));
    }

    let snap = g.snapshot();
    let p = snap.turn.unwrap();
    assert_eq!(snap.wall.cursor.live_remaining, 0);
    assert_eq!(
        (
            snap.wall.cursor.dead_wall_start,
            snap.wall.cursor.dead_wall_end,
        ),
        (143, 144)
    );
    let flower_handle = snap.seat_states[p.index()]
        .hand
        .iter()
        .find(|t| t.0 == last_flower.0)
        .unwrap()
        .1;
    let end = play(&mut g, p, |a| *a == Action::ExposeFlower(flower_handle));
    assert!(matches!(end.status, GameStatus::Finished(_)));
    assert!(end.events.iter().any(|e| matches!(
        &e.kind,
        EventKind::HandSettled(s) if s.reason == SettlementReason::WallExhausted
    )));
    let after = g.snapshot();
    let bindings = g.bind_seats();
    assert_eq!(
        g.view(bindings.get(E).unwrap())
            .unwrap()
            .public_indicator_faces,
        vec![indicator.1]
    );
    assert_eq!(
        (
            after.wall.cursor.dead_wall_start,
            after.wall.cursor.dead_wall_end,
        ),
        (143, 144)
    );
    assert_eq!(after.wall.cursor.tail, snap.wall.cursor.tail);
    assert!(!end
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Drawn(_))));
    g.verify_tile_conservation().unwrap();
}

#[test]
fn final_mcr_flower_can_be_discarded_without_reusing_a_tile() {
    // Seven opening flowers take slots 143..137. The only remaining flower
    // sits at 136, immediately before the retreating tail.
    let slots: Vec<_> = [0, 1, 2, 4, 5, 8, 9, 136]
        .into_iter()
        .zip(Flower::STANDARD_EIGHT.map(TileKind::Flower))
        .collect();
    let (mut g, t) = fixed_game("mcr-144", &slots);
    let last = deal(&t).wall.wall_order[136];
    assert_eq!(g.snapshot().wall.cursor.tail, 137);
    for index in 53..=136 {
        let snap = g.snapshot();
        let p = snap.turn.unwrap();
        let h = snap.seat_states[p.index()].drawn.unwrap();
        play(&mut g, p, |a| *a == Action::Discard(h));
        respond(&mut g, None);
        let draw = play(&mut g, p.next(SeatCount::Four), |a| *a == Action::Draw);
        assert!(draw.events.iter().any(
            |e| matches!(e.kind, EventKind::Drawn(d) if d.tile==deal(&t).wall.wall_order[index].0)
        ));
    }
    let snap = g.snapshot();
    let p = snap.turn.unwrap();
    assert_eq!(snap.wall.cursor.live_remaining, 0);
    let h = snap.seat_states[p.index()]
        .hand
        .iter()
        .find(|t| t.0 == last.0)
        .unwrap()
        .1;
    let access = g.bind_seats();
    let GameStatus::Waiting(keys) = g.status() else {
        panic!("expected last discard")
    };
    let d = g.decision(access.get(p).unwrap(), keys[0].clone()).unwrap();
    assert!(!d.legal_actions().contains(&Action::ExposeFlower(h)));
    let end = play(&mut g, p, |a| *a == Action::Discard(h));
    assert!(matches!(end.status, GameStatus::Finished(_)));
    assert_eq!(g.snapshot().wall, snap.wall);
    assert!(!end
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Drawn(_) | EventKind::ClaimOpened(_))));
}
