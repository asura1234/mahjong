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
