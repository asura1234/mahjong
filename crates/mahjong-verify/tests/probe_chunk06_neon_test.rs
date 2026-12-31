use std::io::Cursor;

use mahjong_core::{Game, ReplayJsonl};
use mahjong_rules_core::resolve_ruleset;
use mahjong_rules_presets::sichuan::{cancel_gang_changes, sichuan_xuezhan};
use mahjong_types::{
    Action, ArchiveCatalog, ArrangementMode, Command, DiscardMode, GameConfig, GameId, GameStatus,
    NativeScore, SeatId, SeatMap, ShuffleSeed, SortPlan, StartingSeat,
};

fn four_seats() -> Vec<StartingSeat> {
    [SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH]
        .into_iter()
        .enumerate()
        .map(|(i, seat)| StartingSeat {
            seat,
            id: format!("seat-{i}"),
            starting_score: NativeScore(1000),
            is_bot_placeholder: false,
        })
        .collect()
}

fn manual_sorting() -> SeatMap<SortPlan> {
    SeatMap::from_entries([
        (SeatId::EAST, SortPlan::Manual),
        (SeatId::SOUTH, SortPlan::Manual),
        (SeatId::WEST, SortPlan::Manual),
        (SeatId::NORTH, SortPlan::Manual),
    ])
}

#[test]
fn archive_catalog_preserves_distinct_overridden_rulesets_for_same_preset_id_and_version() {
    let preset = sichuan_xuezhan();
    let base_resolved = resolve_ruleset(&preset, &[]).expect("resolve base sichuan_xuezhan");
    let modified_resolved = resolve_ruleset(&preset, &cancel_gang_changes())
        .expect("resolve sichuan_xuezhan with cancel_gang_changes");
    assert_ne!(
        base_resolved, modified_resolved,
        "RuleChange override must produce a distinct ResolvedRuleset"
    );

    let mut catalog = ArchiveCatalog::new();
    let base_key = catalog.register(base_resolved.clone());
    let modified_key = catalog.register(modified_resolved.clone());

    assert_ne!(
        base_key, modified_key,
        "distinct ResolvedRulesets from the same base preset must not collide on the same ArchiveCatalog key"
    );
    assert_eq!(
        catalog.get(&base_key),
        Some(&base_resolved),
        "registering an overridden variant must not overwrite the base ResolvedRuleset in ArchiveCatalog"
    );
    assert_eq!(
        catalog.get(&modified_key),
        Some(&modified_resolved),
        "modified ResolvedRuleset must be retrievable by its key"
    );

    // Also demonstrate the concrete ReplayJsonl::write_game / read_game failure.
    let (game_base, _) = Game::start(GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new("probe-archive-base"),
        ruleset: base_resolved.clone(),
        seats: four_seats(),
        sorting: manual_sorting(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(7),
    })
    .expect("start base game");
    let record_base = game_base.full_record();

    let mut buf = Vec::new();
    ReplayJsonl::write_game(&mut buf, &record_base, &catalog).expect(
        "write_game should succeed for base_resolved after modified_resolved was registered",
    );
    let decoded = ReplayJsonl::read_game(&mut Cursor::new(&buf), &catalog)
        .expect("read_game should succeed")
        .expect("record present");
    assert_eq!(decoded.meta.ruleset, base_resolved);
}

#[test]
fn pooled_policy_input_preserves_public_missing_suit() {
    use mahjong_types::Suit;

    let ruleset = resolve_ruleset(&sichuan_xuezhan(), &[]).expect("resolve sichuan_xuezhan");

    // Run two identical Sichuan games through exchange + missing-suit selection,
    // differing only in South's publicly revealed missing suit.
    let run_until_play = |south_missing: Suit| {
        let (mut game, mut transition) = Game::start(GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: GameId::new("probe-pooled-public-facts"),
            ruleset: ruleset.clone(),
            seats: four_seats(),
            sorting: manual_sorting(),
            dealer: SeatId::EAST,
            seed: ShuffleSeed(99),
        })
        .expect("start sichuan_xuezhan");
        let access = game.bind_seats();

        // Advance through simultaneous Exchange and ChooseMissingSuit windows.
        for _ in 0..4 {
            let keys = match &transition.status {
                GameStatus::Waiting(keys) => keys.clone(),
                other => panic!("unexpected status during opening: {other:?}"),
            };
            // Stop once we reach East's discard turn in Play phase.
            if keys.len() == 1 && keys[0].seat == SeatId::EAST {
                let d = game
                    .decision(access.get(SeatId::EAST).unwrap(), keys[0].clone())
                    .expect("east decision");
                if d.legal_actions()
                    .iter()
                    .any(|a| matches!(a, Action::Discard(_)))
                {
                    return d;
                }
            }
            for key in keys {
                let seat = key.seat;
                let d = game
                    .decision(access.get(seat).unwrap(), key.clone())
                    .expect("seat opening decision");
                let action = if seat == SeatId::SOUTH
                    && d.legal_actions()
                        .contains(&Action::ChooseMissingSuit(south_missing))
                {
                    Action::ChooseMissingSuit(south_missing)
                } else {
                    d.legal_actions()[0].clone()
                };
                transition = game
                    .submit(access.get(seat).unwrap(), Command::Attempt { key, action })
                    .expect("submit opening action");
            }
        }
        panic!("did not reach East play decision");
    };

    let d_wan = run_until_play(Suit::Wan);
    let d_tiao = run_until_play(Suit::Tiao);

    // Confirm SeatView.table exposes South's differing public missing_suit.
    assert_eq!(
        d_wan.view().table[SeatId::SOUTH.index()].missing_suit,
        Some(Suit::Wan)
    );
    assert_eq!(
        d_tiao.view().table[SeatId::SOUTH.index()].missing_suit,
        Some(Suit::Tiao)
    );

    // Project both into DiscardMode::Pooled PolicyInput.
    let p_wan = d_wan.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    let p_tiao = d_tiao.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);

    assert_ne!(
        p_wan, p_tiao,
        "DiscardMode::Pooled PolicyInput must reflect opponents' publicly revealed missing_suit in TableFacts"
    );
}

#[test]
fn pooled_policy_input_hides_jipinghu_win_when_prior_pass_discard_was_claimed() {
    use mahjong_rules_core::{expand_inventory, RulesetExt};
    use mahjong_rules_presets::preset_by_id;
    use mahjong_types::{
        DeterministicRng, DiceRoll, PhysicalTileId, Suit, TileKind, WallBreakPolicy,
    };

    let m = |r| TileKind::suited(Suit::Wan, r);
    let p = |r| TileKind::suited(Suit::Tong, r);
    let t = |r| TileKind::suited(Suit::Tiao, r);

    let mut rules = preset_by_id("guangdong-jipinghu")
        .expect("guangdong-jipinghu preset")
        .resolve(&[])
        .expect("resolve guangdong-jipinghu");
    rules.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;

    let build_wall =
        |hands: [Vec<TileKind>; 4], draws: &[TileKind]| -> Vec<(PhysicalTileId, TileKind)> {
            let n = 4usize;
            let mut stock = expand_inventory(&rules.setup.tile_inventory);
            let mut slots = vec![None; stock.len()];
            let mut reserve = |i: usize, k: TileKind| {
                let idx = stock
                    .iter()
                    .position(|x| x.1 == k)
                    .unwrap_or_else(|| panic!("missing {k:?}"));
                assert!(slots[i].replace(stock.remove(idx)).is_none());
            };
            for (seat, hand) in hands.into_iter().enumerate() {
                for (j, k) in hand.into_iter().enumerate() {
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
        };

    let start = |hands: [Vec<TileKind>; 4], draws: &[TileKind]| {
        let wall = build_wall(hands, draws);
        let spec = &rules.setup.wall_procedure.dice;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let (mut game, _) = Game::start_with_fixed_dice(
            GameConfig {
                dealer_streak: 0,
                honba: 0,
                id: GameId::new("probe-jipinghu-claimed-pass"),
                ruleset: rules.clone(),
                seats: four_seats(),
                sorting: manual_sorting(),
                dealer: SeatId::EAST,
                seed: ShuffleSeed(71),
            },
            wall,
            dice,
        )
        .expect("start guangdong-jipinghu");
        let access = game.bind_seats();
        (game, access)
    };

    let decision_for = |game: &Game, access: &SeatMap<mahjong_core::SeatAccess>, seat: SeatId| {
        let keys = match game.status() {
            GameStatus::Waiting(keys) => keys,
            other => panic!("expected Waiting, got {other:?}"),
        };
        let key = keys
            .into_iter()
            .find(|k| k.seat == seat)
            .unwrap_or_else(|| panic!("no decision for {seat:?}"));
        game.decision(access.get(seat).unwrap(), key).unwrap()
    };

    let play = |game: &mut Game,
                access: &SeatMap<mahjong_core::SeatAccess>,
                seat: SeatId,
                action: Action| {
        let d = decision_for(game, access, seat);
        assert!(
            d.legal_actions().contains(&action),
            "{seat:?}: {action:?} not in {:?}",
            d.legal_actions()
        );
        game.submit(
            access.get(seat).unwrap(),
            Command::Attempt { key: d.key, action },
        )
        .unwrap();
    };

    let discard_tile = |game: &mut Game,
                        access: &SeatMap<mahjong_core::SeatAccess>,
                        seat: SeatId,
                        tile: TileKind| {
        let v = game.view(access.get(seat).unwrap()).unwrap();
        let handle = v
            .hand
            .iter()
            .find(|t| t.kind == tile)
            .unwrap_or_else(|| panic!("{seat:?} does not hold {tile:?}"))
            .handle;
        play(game, access, seat, Action::Discard(handle));
    };

    let pass_all = |game: &mut Game, access: &SeatMap<mahjong_core::SeatAccess>| {
        if let GameStatus::Waiting(keys) = game.status() {
            for key in keys {
                let d = game.decision(access.get(key.seat).unwrap(), key).unwrap();
                if d.legal_actions().contains(&Action::Pass) {
                    game.submit(
                        access.get(d.key.seat).unwrap(),
                        Command::Attempt {
                            key: d.key,
                            action: Action::Pass,
                        },
                    )
                    .unwrap();
                }
            }
        }
    };

    // South's tenpai hand waiting on 5m: 123m 123p 123s 46m 99p
    let south_tenpai = vec![
        m(1),
        m(2),
        m(3),
        p(1),
        p(2),
        p(3),
        t(1),
        t(2),
        t(3),
        m(4),
        m(6),
        p(9),
        p(9),
    ];
    // South's non-tenpai hand in Game B before drawing 6m and discarding 6s:
    let south_pre_tenpai = vec![
        m(1),
        m(2),
        m(3),
        p(1),
        p(2),
        p(3),
        t(1),
        t(2),
        t(3),
        m(4),
        t(6),
        p(9),
        p(9),
    ];

    // Game A: West discards 5m AFTER South's last turn; South passes (passed_win = [5m]),
    // North pongs 5m from West (moving 5m out of unclaimed discards into North's melds),
    // North discards 4s, East draws and discards 5m.
    let (mut game_a, access_a) = start(
        [
            vec![p(4), m(5)],
            south_tenpai.clone(),
            vec![m(5)],
            vec![m(5), m(5), t(4)],
        ],
        &[p(5), p(6), p(7), p(8), t(6), t(5), t(7)],
    );
    discard_tile(&mut game_a, &access_a, SeatId::EAST, p(4));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::SOUTH, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::SOUTH, p(5));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::WEST, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::WEST, p(6));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::NORTH, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::NORTH, p(7));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::EAST, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::EAST, p(8));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::SOUTH, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::SOUTH, t(6));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::WEST, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::WEST, m(5));
    // Claim window on West's 5m: South can win and passes; North pongs 5m.
    {
        let south_claim = decision_for(&game_a, &access_a, SeatId::SOUTH);
        assert!(
            south_claim.legal_actions().contains(&Action::Win),
            "South must be able to win on West's 5m in Game A"
        );
        let north_claim = decision_for(&game_a, &access_a, SeatId::NORTH);
        let north_pong = north_claim
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(_)))
            .expect("North must be able to pong West's 5m")
            .clone();
        play(&mut game_a, &access_a, SeatId::SOUTH, Action::Pass);
        play(&mut game_a, &access_a, SeatId::NORTH, north_pong);
        pass_all(&mut game_a, &access_a);
    }
    discard_tile(&mut game_a, &access_a, SeatId::NORTH, t(4));
    pass_all(&mut game_a, &access_a);
    play(&mut game_a, &access_a, SeatId::EAST, Action::Draw);
    discard_tile(&mut game_a, &access_a, SeatId::EAST, m(5));
    let dec_a = decision_for(&game_a, &access_a, SeatId::SOUTH);

    // Game B: West discards 5m BEFORE South's turn (when South is not yet tenpai),
    // North pongs 5m from West, then South draws 6m & discards 6s to reach the identical
    // tenpai hand, and East discards 5m with the exact same pooled discards and melds.
    let (mut game_b, access_b) = start(
        [
            vec![p(4), m(5)],
            south_pre_tenpai,
            vec![m(5)],
            vec![m(5), m(5), t(4), p(6)],
        ],
        &[p(5), t(5), p(7), m(6), p(8), t(7), t(8)],
    );
    discard_tile(&mut game_b, &access_b, SeatId::EAST, p(4));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::SOUTH, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::SOUTH, p(5));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::WEST, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::WEST, m(5));
    // Claim window on West's 5m: South is not tenpai; North pongs 5m.
    {
        let north_claim = decision_for(&game_b, &access_b, SeatId::NORTH);
        let north_pong = north_claim
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(_)))
            .expect("North must be able to pong West's 5m in Game B")
            .clone();
        play(&mut game_b, &access_b, SeatId::NORTH, north_pong);
        pass_all(&mut game_b, &access_b);
    }
    discard_tile(&mut game_b, &access_b, SeatId::NORTH, t(4));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::EAST, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::EAST, p(7));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::SOUTH, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::SOUTH, t(6));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::WEST, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::WEST, p(8));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::NORTH, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::NORTH, p(6));
    pass_all(&mut game_b, &access_b);
    play(&mut game_b, &access_b, SeatId::EAST, Action::Draw);
    discard_tile(&mut game_b, &access_b, SeatId::EAST, m(5));
    let dec_b = decision_for(&game_b, &access_b, SeatId::SOUTH);

    assert!(dec_a.view().own.missed_win_pass);
    assert!(!dec_b.view().own.missed_win_pass);
    assert!(!dec_a.legal_actions().contains(&Action::Win));
    assert!(dec_b.legal_actions().contains(&Action::Win));

    let pooled_a = dec_a.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    let pooled_b = dec_b.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);

    assert_eq!(pooled_a.discards, pooled_b.discards);
    assert_eq!(pooled_a.table, pooled_b.table);
    assert_eq!(pooled_a.own, pooled_b.own);
    assert_eq!(pooled_a.offered, pooled_b.offered);
    assert_eq!(
        pooled_a.attempts.contains(&Action::Win),
        pooled_b.attempts.contains(&Action::Win),
        "DiscardMode::Pooled leaked whether North's claimed 5m Pong occurred before or after South's last turn via Action::Win in PolicyInput.attempts"
    );
}
