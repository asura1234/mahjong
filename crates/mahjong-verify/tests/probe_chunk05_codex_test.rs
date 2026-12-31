use mahjong_core::{wall::Wall, Game};
use mahjong_rules_core::expand_inventory;
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::riichi_wrc_2025;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

#[test]
fn open_kong_replacement_quote_charges_only_the_sichuan_supplier() {
    use mahjong_rules_core::{compute_win_transfers, ResolvedRulesetExt};
    let rules = mahjong_rules_presets::sichuan::sichuan_xuezhan()
        .resolve(&[])
        .unwrap();
    let kong = TileKind::suited(Wan, 9);
    let supplier = SeatId::NORTH;
    let input = WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 4, 5, 6]
                .map(|n| TileKind::suited(Wan, n))
                .into_iter()
                .chain([2, 3, 5, 5].map(|n| TileKind::suited(Tong, n)))
                .collect(),
            winning_tile: TileKind::suited(Tong, 4),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::OpenKong,
                tiles: vec![kong; 4],
                claimed_tile: Some(kong),
                from: Some(supplier),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(21),
            cause: DrawCause::KongReplacement(EventId(20)),
        },
        context: ScoringContext {
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: Some(supplier),
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
            winner: SeatId::EAST,
            dealer: SeatId::EAST,
            active_seats: SeatCount::Four.seats().collect(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::East,
            round_wind: Wind::East,
            missing_suit: Some(Tiao),
            declared: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: Some(EventId(20)),
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
        },
    };
    let score = rules.score_win(&input).unwrap();
    let transfers = compute_win_transfers(&rules, &input, &score);
    let payers: Vec<_> = transfers.iter().map(|t| t.from).collect();
    // One root doubles the base, then immediate replacement multiplies by four and adds one.
    assert_eq!(
        (payers, score.native_gain.0, score.gold_beans),
        (vec![Account::Seat(supplier)], 9, ExactRatio::from_int(900))
    );
}

fn ron_after_riichi(extra_turn: bool) -> WinScore {
    let ruleset = riichi_wrc_2025().resolve(&[]).unwrap();
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    let mut pin = |slot: usize, kind: TileKind| {
        let index = stock.iter().position(|t| t.1 == kind).unwrap();
        assert!(ring[slot].replace(stock.remove(index)).is_none());
    };
    // East waits on 3s or 6s with 123456m 789p 45s 88s. West indicators give no dora.
    let hand = [(Wan, "123456"), (Tong, "789"), (Tiao, "4588")];
    for (i, k) in hand
        .into_iter()
        .flat_map(|(suit, ranks)| ranks.bytes().map(move |c| TileKind::suited(suit, c - b'0')))
        .enumerate()
    {
        pin(16 * (i / 4) + i % 4, k);
    }
    pin(130, TileKind::Wind(Wind::West));
    pin(131, TileKind::Wind(Wind::West));
    let ron_slot = if extra_turn { 61 } else { 57 };
    for slot in 52..ron_slot {
        pin(slot, TileKind::suited(Tong, (slot - 51) as u8));
    }
    pin(ron_slot, TileKind::suited(Tiao, 3));
    let mut stock = stock.into_iter();
    let mut tiles: Vec<_> = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.next().unwrap()))
        .collect();
    let dice = vec![DiceRoll::new(vec![4, 3])];
    let dealer = SeatId::EAST;
    let offset = Wall::build_with_fixed_dice(
        ruleset.setup.wall_procedure.clone(),
        tiles.clone(),
        dealer,
        dice.clone(),
    )
    .unwrap()
    .break_index();
    tiles.rotate_right(offset);
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "ippatsu".into(),
        ruleset,
        dealer,
        sorting: SeatMap::new(),
        seed: ShuffleSeed(0),
        seats: SeatCount::Four
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: false,
            })
            .collect(),
    };
    let (mut game, _) = Game::start_with_fixed_dice(config, tiles, dice).unwrap();
    let access = game.bind_seats();
    for slot in 52..=ron_slot {
        let seat = SeatId(((slot - 52) % 4) as u8);
        let mut play = |p, action: Option<Action>| {
            let GameStatus::Waiting(keys) = game.status() else {
                panic!("ended early")
            };
            let key = keys.into_iter().find(|k| k.seat == p).unwrap();
            let binding = access.get(p).unwrap();
            let d = game.decision(binding, key.clone()).unwrap();
            let action = action.unwrap_or_else(|| {
                let drawn = d.view().drawn.unwrap();
                if slot == 56 {
                    Action::Riichi(drawn)
                } else {
                    Action::Discard(drawn)
                }
            });
            assert!(
                d.legal_actions().contains(&action),
                "slot {slot}, {action:?}"
            );
            game.submit(binding, Command::Attempt { key, action })
                .unwrap();
        };
        if slot > 52 {
            play(seat, Some(Action::Draw));
        }
        play(seat, None);
        for p in SeatCount::Four.seats().filter(|&p| p != seat) {
            let win = slot == ron_slot && p == dealer;
            play(p, Some(if win { Action::Win } else { Action::Pass }));
        }
    }
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
    game.full_record()
        .events
        .into_iter()
        .find_map(|e| match e.kind {
            EventKind::Won {
                seat: SeatId::EAST,
                score,
                source:
                    WinSource::Discard {
                        from: SeatId::SOUTH,
                        ..
                    },
            } => Some(score),
            _ => None,
        })
        .unwrap()
}

#[test]
fn uninterrupted_riichi_ron_awards_ippatsu_only_in_the_first_rotation() {
    let later = ron_after_riichi(true);
    let immediate = ron_after_riichi(false);
    let han = |score: &WinScore| {
        score
            .patterns
            .iter()
            .filter(|a| a.pattern.as_str() == "ippatsu")
            .map(|a| a.fan)
            .sum::<u32>()
    };
    assert_eq!(
        (han(&later), han(&immediate)),
        (0, 1),
        "later {later:?}, immediate {immediate:?}"
    );
    assert_eq!((later.native_gain.0, immediate.native_gain.0), (2900, 5800));
}

#[test]
fn changsha_ready_kong_offers_a_choice_before_consuming_a_tail_tile() {
    let ruleset = mahjong_rules_presets::hubei_hunan::changsha()
        .resolve(&[])
        .unwrap();
    let mut tiles = expand_inventory(&ruleset.setup.tile_inventory);
    // Removing 9999m leaves 123456m 23p 55s, waiting on 1p or 4p with a legal 5 pair.
    let hand = [9, 9, 9, 9, 1, 2, 3, 4, 5, 6]
        .map(|n| TileKind::suited(Wan, n))
        .into_iter()
        .chain([2, 3].map(|n| TileKind::suited(Tong, n)))
        .chain([TileKind::suited(Tiao, 5); 2]);
    let mut reserved = vec![];
    for (i, k) in hand.enumerate() {
        let slot = if i == 13 { 52 } else { 16 * (i / 4) + i % 4 };
        let idx = tiles
            .iter()
            .enumerate()
            .position(|(j, t)| t.1 == k && !reserved.contains(&j))
            .unwrap();
        tiles.swap(slot, idx);
        reserved.push(slot);
    }
    let dice = vec![DiceRoll::new(vec![4, 3])];
    let dealer = SeatId::EAST;
    let offset = Wall::build_with_fixed_dice(
        ruleset.setup.wall_procedure.clone(),
        tiles.clone(),
        dealer,
        dice.clone(),
    )
    .unwrap()
    .break_index();
    tiles.rotate_right(offset);
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "changsha".into(),
        ruleset,
        dealer,
        sorting: SeatMap::new(),
        seed: ShuffleSeed(0),
        seats: SeatCount::Four
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: false,
            })
            .collect(),
    };
    let (mut game, _) = Game::start_with_fixed_dice(config, tiles, dice).unwrap();
    let access = game.bind_seats();
    let GameStatus::Waiting(opening) = game.status() else {
        panic!()
    };
    for key in opening {
        game.submit(
            access.get(key.seat).unwrap(),
            Command::Attempt {
                key,
                action: Action::Pass,
            },
        )
        .unwrap();
    }
    let GameStatus::Waiting(keys) = game.status() else {
        panic!()
    };
    let binding = access.get(dealer).unwrap();
    let d = game.decision(binding, keys[0].clone()).unwrap();
    let choices: Vec<_> = d
        .legal_actions()
        .iter()
        .filter(|a| !matches!(a, Action::Discard(_) | Action::Arrange(_)))
        .cloned()
        .collect();
    let kong = choices
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .unwrap()
        .clone();
    let t = game
        .submit(
            binding,
            Command::Attempt {
                key: d.key,
                action: kong,
            },
        )
        .unwrap();
    let forced_draw = t.events.iter().any(|e| {
        matches!(
            e.kind,
            EventKind::Drawn(Draw {
                cause: DrawCause::KongReplacement(_),
                ..
            })
        )
    });
    assert!(
        choices.len() > 1 || !forced_draw,
        "only {choices:?} offered and ordinary replacement already drawn"
    );
}

#[test]
fn sichuan_first_uninterrupted_nondealer_draw_prices_earthly_hand() {
    let ruleset = mahjong_rules_presets::sichuan::sichuan_xuezhan()
        .resolve(&[])
        .unwrap();
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    let mut pin = |slot, k| {
        let idx = stock.iter().position(|t| t.1 == k).unwrap();
        ring[slot] = Some(stock.remove(idx));
    };
    // East sends 123m to South. South returns 123s to West and waits on 14p.
    for i in 0..3 {
        pin(i, TileKind::suited(Wan, 1 + i as u8));
        for slot in [4, 8, 12] {
            pin(slot + i, TileKind::suited(Tiao, 1 + i as u8));
        }
    }
    for (j, k) in [4, 5, 6, 7, 8, 9]
        .map(|n| TileKind::suited(Wan, n))
        .into_iter()
        .chain([5, 5, 2, 3].map(|n| TileKind::suited(Tong, n)))
        .enumerate()
    {
        let i = j + 3;
        pin(
            if i == 12 {
                49
            } else {
                16 * (i / 4) + 4 + i % 4
            },
            k,
        );
    }
    pin(52, TileKind::suited(Tiao, 9));
    pin(53, TileKind::suited(Tong, 1));
    let mut stock = stock.into_iter();
    let mut tiles: Vec<_> = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.next().unwrap()))
        .collect();
    let dice = vec![DiceRoll::new(vec![4, 3])];
    let dealer = SeatId::EAST;
    let offset = Wall::build_with_fixed_dice(
        ruleset.setup.wall_procedure.clone(),
        tiles.clone(),
        dealer,
        dice.clone(),
    )
    .unwrap()
    .break_index();
    tiles.rotate_right(offset);
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "earthly-hand".into(),
        ruleset,
        dealer,
        sorting: SeatCount::Four
            .seats()
            .map(|s| (s, SortPlan::Manual))
            .collect(),
        seed: ShuffleSeed(0),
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
    let (mut game, _) = Game::start_with_fixed_dice(config, tiles, dice).unwrap();
    let access = game.bind_seats();
    let mut play = |p, f: fn(&Decision) -> Action| {
        let GameStatus::Waiting(keys) = game.status() else {
            panic!()
        };
        let key = keys.into_iter().find(|k| k.seat == p).unwrap();
        let binding = access.get(p).unwrap();
        let d = game.decision(binding, key.clone()).unwrap();
        let action = f(&d);
        assert!(d.legal_actions().contains(&action), "{action:?}");
        game.submit(binding, Command::Attempt { key, action })
            .unwrap()
    };
    for p in SeatCount::Four.seats() {
        play(p, |d| {
            let h = &d.view().hand;
            Action::Exchange([h[0].handle, h[1].handle, h[2].handle])
        });
    }
    for p in SeatCount::Four.seats() {
        play(p, |_| Action::ChooseMissingSuit(Tiao));
    }
    play(dealer, |d| Action::Discard(d.view().drawn.unwrap()));
    for p in SeatCount::Four.seats().skip(1) {
        play(p, |_| Action::Pass);
    }
    play(SeatId::SOUTH, |_| Action::Draw);
    let t = play(SeatId::SOUTH, |_| Action::Win);
    let score = t
        .events
        .into_iter()
        .find_map(|e| match e.kind {
            EventKind::Won {
                seat: SeatId::SOUTH,
                score,
                source:
                    WinSource::SelfDraw {
                        cause: DrawCause::Ordinary,
                        ..
                    },
            } => Some(score),
            _ => None,
        })
        .unwrap();
    // 地胡 is 8 plus 1 per active opponent, with no other multipliers.
    assert_eq!(
        (score.native_gain.0, score.gold_beans),
        (27, ExactRatio::from_int(2700)),
        "{score:?}"
    );
}

#[test]
fn dealer_ron_prices_the_starting_repeat_counter_for_each_table() {
    use mahjong_rules_core::ResolvedRulesetExt;
    use mahjong_rules_presets::{sanma_nuki, taiwan_16};

    let increase = |preset: Ruleset, taiwan: bool| {
        let rules = preset.resolve(&[]).unwrap();
        let mut concealed: Vec<_> = [1, 2, 3, 4, 5, 6]
            .map(|n| TileKind::suited(Tong, n))
            .into_iter()
            .chain([7, 8, 9, 4, 5, 8, 8].map(|n| TileKind::suited(Tiao, n)))
            .collect();
        if taiwan {
            concealed.extend([1, 2, 3].map(|n| TileKind::suited(Wan, n)));
        }
        let mut input = WinInput {
            hand: CompletedHand {
                concealed,
                winning_tile: TileKind::suited(Tiao, 3),
                melds: vec![],
                flowers: vec![],
                animals: vec![],
            },
            source: WinSource::Discard {
                discard: EventId(45),
                from: SeatId::SOUTH,
            },
            context: ScoringContext {
                winner: SeatId::EAST,
                dealer: SeatId::EAST,
                active_seats: rules.seat_count().seats().collect(),
                starting_seat_count: rules.seat_count(),
                seat_wind: Wind::East,
                round_wind: Wind::East,
                missing_suit: None,
                declared: vec![],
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
                wait_count: 2,
                nine_gates_true_wait: false,
                drawable_tiles_remaining: Some(30),
                dealer_streak: 0,
                honba: 0,
                dora_indicators: vec![],
                ura_dora_indicators: vec![],
                wildcards: vec![],
                post_win_flips: vec![],
            },
        };
        let base = rules.score_win(&input).unwrap().native_gain.0;
        if taiwan {
            input.context.dealer_streak = 1;
        } else {
            input.context.honba = 1;
        }
        rules.score_win(&input).unwrap().native_gain.0 - base
    };

    // A single honba adds 300/200 on ron. Taiwan adds two tai worth 10 each.
    assert_eq!(
        (
            increase(riichi_wrc_2025(), false),
            increase(sanma_nuki(), false),
            increase(taiwan_16(), true),
        ),
        (300, 200, 20)
    );
}
