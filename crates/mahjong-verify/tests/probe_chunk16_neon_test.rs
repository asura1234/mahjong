use mahjong_core::{wall::Wall, Game};
use mahjong_rules_core::{expand_inventory, score_win, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;

fn config(id: &str) -> GameConfig {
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
        seed: ShuffleSeed(0),
    }
}

fn fixed_game(id: &str, slots: &[(usize, TileKind)]) -> (Game, Transition) {
    let cfg = config(id);
    let p = &cfg.ruleset.setup.wall_procedure;
    let mut pool = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    let mut order = vec![None; pool.len()];
    for &(idx, k) in slots {
        let i = pool
            .iter()
            .position(|t| t.1 == k)
            .unwrap_or_else(|| panic!("no remaining copy of {k:?} for slot {idx}"));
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
        .unwrap_or_else(|| {
            panic!(
                "no matching legal action for {seat:?}: {:?}",
                decision.legal_actions()
            )
        })
        .clone();
    g.submit(access, Command::Attempt { key, action }).unwrap()
}

#[test]
fn riichi_wrc_simultaneous_ron_uses_nearest_seat_head_bump() {
    // Deal 4-seat indices:
    // Seat 0 (E): 0..4, 16..20, 32..36, 48, 52 (drawn)
    // Seat 1 (S): 4..8, 20..24, 36..40, 49
    // Seat 2 (W): 8..12, 24..28, 40..44, 50
    let south_slots = [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49];
    let west_slots = [8, 9, 10, 11, 24, 25, 26, 27, 40, 41, 42, 43, 50];

    // Both South and West are tenpai on 3m with Tanyao + Pinfu:
    // South: 45m 234p 567p 234s 66s (waits on 3m/6m)
    // West:  45m 234p 567p 345s 88s (waits on 3m/6m)
    let south_hand = [
        TileKind::suited(Wan, 4),
        TileKind::suited(Wan, 5),
        TileKind::suited(Tong, 2),
        TileKind::suited(Tong, 3),
        TileKind::suited(Tong, 4),
        TileKind::suited(Tong, 5),
        TileKind::suited(Tong, 6),
        TileKind::suited(Tong, 7),
        TileKind::suited(Tiao, 2),
        TileKind::suited(Tiao, 3),
        TileKind::suited(Tiao, 4),
        TileKind::suited(Tiao, 6),
        TileKind::suited(Tiao, 6),
    ];
    let west_hand = [
        TileKind::suited(Wan, 4),
        TileKind::suited(Wan, 5),
        TileKind::suited(Tong, 2),
        TileKind::suited(Tong, 3),
        TileKind::suited(Tong, 4),
        TileKind::suited(Tong, 5),
        TileKind::suited(Tong, 6),
        TileKind::suited(Tong, 7),
        TileKind::suited(Tiao, 3),
        TileKind::suited(Tiao, 4),
        TileKind::suited(Tiao, 5),
        TileKind::suited(Tiao, 8),
        TileKind::suited(Tiao, 8),
    ];

    let mut slots = vec![(52, TileKind::suited(Wan, 3))];
    slots.extend(south_slots.into_iter().zip(south_hand));
    slots.extend(west_slots.into_iter().zip(west_hand));

    let (mut g, _) = fixed_game("riichi-wrc-2025", &slots);
    let east_drawn = g.snapshot().seat_states[0].drawn.unwrap();
    play(&mut g, E, |a| *a == Action::Discard(east_drawn));

    // Both South and West claim Ron on East's 3m; North passes.
    play(&mut g, S, |a| *a == Action::Win);
    play(&mut g, W, |a| *a == Action::Win);
    let resolved = play(&mut g, SeatId::NORTH, |a| *a == Action::Pass);

    let wins_event = resolved.events.iter().find_map(|e| match &e.kind {
        EventKind::ClaimsResolved(Resolution::Wins(seats)) => Some(seats.clone()),
        _ => None,
    });
    assert_eq!(
        wins_event,
        Some(vec![S]),
        "WRC 2025 specifies nearest ron (head bump), so only South should win"
    );
}

#[test]
fn riichi_wrc_forbids_immediate_same_tile_discard_after_chi() {
    // East discards 3m (slot 52). South holds 3m, 4m, 5m (slots 4, 5, 6) and calls Chi with 4m+5m.
    let slots = vec![
        (52, TileKind::suited(Wan, 3)),
        (4, TileKind::suited(Wan, 3)),
        (5, TileKind::suited(Wan, 4)),
        (6, TileKind::suited(Wan, 5)),
    ];
    let (mut g, _) = fixed_game("riichi-wrc-2025", &slots);
    let east_drawn = g.snapshot().seat_states[0].drawn.unwrap();
    play(&mut g, E, |a| *a == Action::Discard(east_drawn));

    // South calls Chi on East's 3m using 4m and 5m.
    let snap = g.snapshot();
    let h4 = snap.seat_states[1]
        .hand
        .iter()
        .find(|t| t.2 == TileKind::suited(Wan, 4))
        .unwrap()
        .1;
    let h5 = snap.seat_states[1]
        .hand
        .iter()
        .find(|t| t.2 == TileKind::suited(Wan, 5))
        .unwrap()
        .1;
    let h3 = snap.seat_states[1]
        .hand
        .iter()
        .find(|t| t.2 == TileKind::suited(Wan, 3))
        .unwrap()
        .1;

    play(
        &mut g,
        S,
        |a| matches!(a, Action::Chi(Some(pair)) if pair.contains(&h4) && pair.contains(&h5)),
    );
    play(&mut g, W, |a| *a == Action::Pass);
    play(&mut g, SeatId::NORTH, |a| *a == Action::Pass);

    let bindings = g.bind_seats();
    let access = bindings.get(S).unwrap();
    let GameStatus::Waiting(keys) = g.status() else {
        panic!("expected South discard turn after Chi")
    };
    let key = keys.into_iter().find(|k| k.seat == S).unwrap();
    let decision = g.decision(access, key).unwrap();

    assert!(
        !decision.legal_actions().contains(&Action::Discard(h3)),
        "WRC 2025 forbids immediate same-tile discard (kuikae) after Chi"
    );
}

#[test]
fn riichi_wrc_scores_standard_wrc_yaku_and_yakuman() {
    let wrc = preset_by_id("riichi-wrc-2025")
        .unwrap()
        .resolve(&[])
        .unwrap();

    // 1. Open Sanshoku Doukou (2m×3, 2p×3, 2s×3, 789m, 99p) — 2 han qualifying yaku in WRC 2025.
    let sanshoku_doukou = WinInput {
        hand: CompletedHand {
            concealed: vec![
                TileKind::suited(Wan, 2),
                TileKind::suited(Wan, 2),
                TileKind::suited(Wan, 2),
                TileKind::suited(Tong, 2),
                TileKind::suited(Tong, 2),
                TileKind::suited(Tong, 2),
                TileKind::suited(Wan, 7),
                TileKind::suited(Wan, 8),
                TileKind::suited(Tong, 9),
                TileKind::suited(Tong, 9),
            ],
            winning_tile: TileKind::suited(Wan, 9),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::Pong,
                tiles: vec![
                    TileKind::suited(Tiao, 2),
                    TileKind::suited(Tiao, 2),
                    TileKind::suited(Tiao, 2),
                ],
                claimed_tile: Some(TileKind::suited(Tiao, 2)),
                from: Some(E),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: E,
        },
        context: ScoringContext {
            winner: S,
            dealer: E,
            seat_wind: Wind::South,
            round_wind: Wind::East,
            starting_seat_count: SeatCount::Four,
            active_seats: vec![E, S, W, SeatId::NORTH],
            missing_suit: None,
            declared: vec![],
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
        },
    };
    let score = score_win(&wrc, &sanshoku_doukou)
        .expect("open Sanshoku Doukou must be a valid 2-han WRC yaku");
    assert!(
        score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "san_tong_ke" && p.fan == 2 && p.qualifying),
        "expected san_tong_ke (2 han), got {:?}",
        score.patterns
    );

    // 2. Open Chinroutou (1m×3, 9m×3, 1p×3, 9p×3, 1s×2) — 13-han Yakuman (32,000 nondealer ron).
    let chinroutou = WinInput {
        hand: CompletedHand {
            concealed: vec![
                TileKind::suited(Wan, 1),
                TileKind::suited(Wan, 1),
                TileKind::suited(Wan, 1),
                TileKind::suited(Wan, 9),
                TileKind::suited(Wan, 9),
                TileKind::suited(Wan, 9),
                TileKind::suited(Tong, 1),
                TileKind::suited(Tong, 1),
                TileKind::suited(Tong, 1),
                TileKind::suited(Tiao, 1),
            ],
            winning_tile: TileKind::suited(Tiao, 1),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::Pong,
                tiles: vec![
                    TileKind::suited(Tong, 9),
                    TileKind::suited(Tong, 9),
                    TileKind::suited(Tong, 9),
                ],
                claimed_tile: Some(TileKind::suited(Tong, 9)),
                from: Some(E),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: E,
        },
        context: ScoringContext {
            winner: S,
            dealer: E,
            seat_wind: Wind::South,
            round_wind: Wind::East,
            starting_seat_count: SeatCount::Four,
            active_seats: vec![E, S, W, SeatId::NORTH],
            missing_suit: None,
            declared: vec![],
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
        },
    };
    let yakuman = score_win(&wrc, &chinroutou).unwrap();
    assert_eq!(
        yakuman.native_gain,
        NativeAmount(32000),
        "open Chinroutou must score Yakuman (32,000), got {:?} with {:?}",
        yakuman.native_gain,
        yakuman.patterns
    );
}

#[test]
fn sanma_north_triplet_in_north_round_does_not_supply_yaku() {
    // Open hand with North triplet + non-yaku sequences/pair in a North round.
    // Per rulesets.md: "Neither 北 mode supplies a yaku."
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                TileKind::suited(Tong, 1),
                TileKind::suited(Tong, 2),
                TileKind::suited(Tong, 3),
                TileKind::suited(Tong, 4),
                TileKind::suited(Tong, 5),
                TileKind::suited(Tong, 6),
                TileKind::suited(Tiao, 7),
                TileKind::suited(Tiao, 8),
                TileKind::suited(Tiao, 2),
                TileKind::suited(Tiao, 2),
            ],
            winning_tile: TileKind::suited(Tiao, 9),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::Pong,
                tiles: vec![
                    TileKind::Wind(Wind::North),
                    TileKind::Wind(Wind::North),
                    TileKind::Wind(Wind::North),
                ],
                claimed_tile: Some(TileKind::Wind(Wind::North)),
                from: Some(E),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(1),
            from: E,
        },
        context: ScoringContext {
            winner: S,
            dealer: E,
            seat_wind: Wind::South,
            round_wind: Wind::North,
            starting_seat_count: SeatCount::Three,
            active_seats: vec![E, S, W],
            missing_suit: None,
            declared: vec![],
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
        },
    };
    for id in ["sanma-kita", "sanma-nuki"] {
        let r = preset_by_id(id).unwrap().resolve(&[]).unwrap();
        assert_eq!(
            score_win(&r, &input),
            Err(ScoreError::IneligibleWin),
            "{id}"
        );
    }
}

#[test]
fn sanma_nuki_forbids_extract_bonus_immediately_after_pong() {
    // 3-seat deal indices (108 tiles):
    // Seat 0 (E): 0..4, 12..16, 24..28, 36, 39 (drawn)
    // Seat 1 (S): 4..8, 16..20, 28..32, 37
    // East discards 5p (slot 39). South holds 5p, 5p, North (slots 4, 5, 6), calls Pong on 5p.
    let slots = vec![
        (39, TileKind::suited(Tong, 5)),
        (4, TileKind::suited(Tong, 5)),
        (5, TileKind::suited(Tong, 5)),
        (6, TileKind::Wind(Wind::North)),
    ];
    let (mut g, _) = fixed_game("sanma-nuki", &slots);
    let east_drawn = g.snapshot().seat_states[0].drawn.unwrap();
    play(&mut g, E, |a| *a == Action::Discard(east_drawn));

    play(&mut g, S, |a| matches!(a, Action::Pong(Some(_))));
    play(&mut g, W, |a| *a == Action::Pass);

    let bindings = g.bind_seats();
    let access = bindings.get(S).unwrap();
    let GameStatus::Waiting(keys) = g.status() else {
        panic!("expected South discard turn after Pong")
    };
    let key = keys.into_iter().find(|k| k.seat == S).unwrap();
    let decision = g.decision(access, key).unwrap();

    assert!(
        !decision
            .legal_actions()
            .iter()
            .any(|a| matches!(a, Action::ExtractBonus(_))),
        "sanma-nuki must not allow ExtractBonus on a post-call discard turn (after Pong): {:?}",
        decision.legal_actions()
    );
}
