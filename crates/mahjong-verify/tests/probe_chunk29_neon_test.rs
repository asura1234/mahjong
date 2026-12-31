use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn d(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}

fn b(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

fn build_xueliu_game(hands: &[Vec<TileKind>], draws: &[TileKind]) -> (Game, SeatMap<SeatAccess>) {
    let ruleset = preset_by_id("sichuan-xueliu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let n = ruleset.seat_count();
    let count = n.as_u8() as usize;
    let wall = ruleset.setup.wall_procedure.clone();
    let dice = vec![
        DiceRoll::new(vec![3; wall.dice.num_dice as usize]);
        wall.dice.rolls_per_hand as usize
    ];
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let len = stock.len();
    let offset = Wall::build_with_fixed_dice(wall, stock.clone(), SeatId(0), dice.clone())
        .unwrap()
        .break_index();
    let mut slots = vec![None; len];
    let mut put = |pos: usize, face| {
        let i = stock.iter().position(|t| t.1 == face).unwrap();
        assert!(slots[pos].replace(stock.remove(i)).is_none());
    };
    for (p, hand) in hands.iter().enumerate() {
        for (i, &k) in hand.iter().enumerate() {
            let pos = match i {
                0..=11 => i / 4 * count * 4 + p * 4 + i % 4,
                12 => 12 * count + p,
                13 if p == 0 => 13 * count,
                _ => unreachable!(),
            };
            put(pos, k);
        }
    }
    for (i, &face) in draws.iter().enumerate() {
        put(13 * count + 1 + i, face);
    }
    DeterministicRng::from_seed(ShuffleSeed(42), 0).shuffle(&mut stock);
    let mut tiles: Vec<_> = slots
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    tiles.rotate_right(offset);
    let config = GameConfig {
        id: "probe-chunk29-neon".into(),
        ruleset,
        dealer: SeatId(0),
        seed: ShuffleSeed(42),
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
        sorting: n.seats().map(|p| (p, SortPlan::Manual)).collect(),
    };
    let mut game = Game::start_with_fixed_dice(config, tiles, dice).unwrap().0;
    let seats = game.bind_seats();
    (game, seats)
}

fn step_all(game: &mut Game, seats: &SeatMap<SeatAccess>, choose: impl Fn(&Decision) -> Action) {
    let keys = match game.status() {
        GameStatus::Waiting(keys) => keys,
        GameStatus::Finished(_) => vec![],
    };
    assert!(!keys.is_empty());
    for key in keys {
        let access = seats.get(key.seat).unwrap();
        let decision = game.decision(access, key.clone()).unwrap();
        let action = choose(&decision);
        assert!(
            decision.legal_actions().contains(&action),
            "{action:?} not legal for {key:?}: {:?}",
            decision.legal_actions()
        );
        game.submit(access, Command::Attempt { key, action })
            .unwrap();
    }
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
}

#[test]
fn xueliu_dealer_second_self_draw_does_not_repeat_heavenly_hand() {
    let pass = [d(1), d(2), d(3)];
    let base = vec![
        d(1),
        d(2),
        d(3),
        d(4),
        d(5),
        d(6),
        d(7),
        d(8),
        d(9),
        b(1),
        b(2),
        b(3),
    ];
    let mut east = base.clone();
    east.extend([b(5), b(5)]);
    let mut south = base.clone();
    south.push(b(6));
    let mut west = base.clone();
    west.push(b(7));
    let mut north = base.clone();
    north.push(b(8));

    let (mut game, seats) =
        build_xueliu_game(&[east, south, west, north], &[b(6), b(7), b(8), b(5)]);

    // Exchange 3 tiles (all seats pass d(1), d(2), d(3)).
    step_all(&mut game, &seats, |decision| {
        let hand = &decision.view().hand;
        let handles: Vec<_> = pass
            .iter()
            .map(|&k| hand.iter().find(|t| t.kind == k).unwrap().handle)
            .collect();
        decision
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Exchange(hs) if hs.iter().all(|h| handles.contains(h))))
            .unwrap()
            .clone()
    });
    // Choose missing suit Wan for all seats.
    step_all(&mut game, &seats, |_| Action::ChooseMissingSuit(Suit::Wan));

    // East wins on opening deal (Heavenly Hand / tian_hu) without discarding.
    step_all(&mut game, &seats, |_| Action::Win);

    // South, West, North each draw and self-draw win without discarding.
    for _ in 0..3 {
        step_all(&mut game, &seats, |_| Action::Draw);
        step_all(&mut game, &seats, |_| Action::Win);
    }

    // East's second turn: ordinary draw of b(5) and self-draw win.
    step_all(&mut game, &seats, |_| Action::Draw);
    step_all(&mut game, &seats, |_| Action::Win);

    let east_wins: Vec<_> = game
        .full_record()
        .events
        .into_iter()
        .filter_map(|event| match event.kind {
            EventKind::Won {
                seat: SeatId(0),
                source: WinSource::SelfDraw { .. },
                score,
            } => Some((
                score.native_gain.0,
                score
                    .patterns
                    .iter()
                    .any(|p| p.pattern.as_str() == "tian_hu"),
            )),
            _ => None,
        })
        .collect();

    // East's opening deal scores Heavenly Hand (3 * (8 + 1) = 27),
    // but East's second-round ordinary draw is a plain self-draw (3 * (1 + 1) = 6).
    assert_eq!(east_wins, vec![(27, true), (6, false)]);
}
