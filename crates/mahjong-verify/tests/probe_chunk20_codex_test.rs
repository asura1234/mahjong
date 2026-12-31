// Fixed physical wall driver adapted from all_rulesets_matrix.rs.
use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, resolve_ruleset, score_win};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
fn rules(id: &str) -> ResolvedRuleset {
    let preset = preset_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
    resolve_ruleset(&preset, &[]).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn config(r: &ResolvedRuleset, seed: u64) -> GameConfig {
    let n = r.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("{}-{seed}", r.id)),
        ruleset: r.clone(),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("player-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    }
}

fn conserved(game: &Game) {
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
}
const EAST: SeatId = SeatId::EAST;
fn dots(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
struct Table {
    game: Game,
    access: SeatMap<mahjong_core::SeatAccess>,
}

impl Table {
    // Place an East hand prefix plus any extra draw-order positions on a real
    // wall. Take each physical copy once and undo the break before importing.
    fn fixed(id: &str, east: &[TileKind], extra: &[(usize, TileKind)]) -> Self {
        let r = rules(id);
        let n = r.seat_count().as_usize();
        let size = usize::from(r.setup.starting_hand_size);
        assert!(east.len() <= size + 1);
        let procedure = &r.setup.wall_procedure;
        let dice = vec![
            DiceRoll::new(vec![1; procedure.dice.num_dice as usize]);
            procedure.dice.rolls_per_hand as usize
        ];
        let mut inventory = expand_inventory(&r.setup.tile_inventory);
        let wall = mahjong_core::wall::Wall::build_with_fixed_dice(
            procedure.clone(),
            inventory.clone(),
            EAST,
            dice.clone(),
        )
        .unwrap();
        let mut order = vec![None; inventory.len()];
        let dealer_tiles = east.iter().enumerate().map(|(i, &k)| {
            let pos = if i == size {
                n * size
            } else {
                (i / 4) * 4 * n + i % 4
            };
            (pos, k)
        });
        for (pos, kind) in dealer_tiles.chain(extra.iter().copied()) {
            let idx = inventory
                .iter()
                .position(|t| t.1 == kind)
                .expect("tile available");
            assert!(order[pos].replace(inventory.remove(idx)).is_none());
        }
        let mut remaining = inventory.into_iter();
        let mut ring = order
            .into_iter()
            .map(|t| t.unwrap_or_else(|| remaining.next().unwrap()))
            .collect::<Vec<_>>();
        ring.rotate_right(wall.break_index());
        let (mut game, _) = Game::start_with_fixed_dice(config(&r, 0), ring, dice).unwrap();
        conserved(&game);
        let access = game.bind_seats();
        Self { game, access }
    }

    fn pass_window(&mut self) {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("expected window")
        };
        for k in keys {
            self.act(k.seat, Action::Pass);
        }
    }
    fn decision(&self, seat: SeatId) -> Decision {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("already finished")
        };
        let key = keys.into_iter().find(|k| k.seat == seat).expect("seat due");
        self.game
            .decision(self.access.get(seat).unwrap(), key)
            .unwrap()
    }

    fn act(&mut self, seat: SeatId, action: Action) -> Transition {
        let d = self.decision(seat);
        assert!(
            d.legal_actions().contains(&action),
            "{action:?} absent from {:?}",
            d.legal_actions()
        );
        let t = self
            .game
            .submit(
                self.access.get(seat).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        conserved(&self.game);
        t
    }
}

const FLY: TileKind = TileKind::Joker(JokerSlot::General);
const SOUTH: SeatId = SeatId::SOUTH;

// East holds 123 123 456 78 55 of dots. No 9 is held, so South can legally
// have all four copies when promoting a pong. In Malaysia a cat makes 5 fan.
fn dots_wait(r: &ResolvedRuleset) -> WinInput {
    let three = r.seat_count() == SeatCount::Three;
    WinInput {
        hand: CompletedHand {
            concealed: [1, 2, 3, 1, 2, 3, 4, 5, 6, 7, 8, 5, 5].map(dots).to_vec(),
            winning_tile: dots(9),
            melds: vec![],
            flowers: vec![],
            animals: if three { vec![Animal::Cat] } else { vec![] },
        },
        source: WinSource::Discard {
            discard: EventId(50),
            from: SOUTH,
        },
        context: ScoringContext {
            dealer_streak: 0,
            honba: 0,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            winner: EAST,
            dealer: EAST,
            active_seats: r.seat_count().seats().collect(),
            starting_seat_count: r.seat_count(),
            seat_wind: Wind::East,
            round_wind: Wind::East,
            missing_suit: None,
            declared: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: r
                .setup
                .wildcards
                .iter()
                .flat_map(|w| w.wildcards.clone())
                .collect(),
            post_win_flips: vec![],
        },
    }
}

#[test]
fn asian_rules_discarded_fly_cannot_substitute_for_nine_dots() {
    let r = rules("malaysia-3p");
    let mut i = dots_wait(&r);
    assert_eq!(score_win(&r, &i).unwrap().native_gain, NativeAmount(300));
    i.hand.winning_tile = FLY;
    let outcome = score_win(&r, &i);
    assert!(outcome.is_err(), "{outcome:?}");
}

#[test]
fn asian_rules_vietnam_each_extra_flower_group_has_one_seat_match() {
    let r = rules("vietnam-160");
    let mut i = dots_wait(&r);
    for seat in SeatCount::Four.seats() {
        i.context.winner = seat;
        i.context.seat_wind = Wind::ALL[seat.index()];
        i.source = WinSource::Discard {
            discard: EventId(50),
            from: seat.next(SeatCount::Four),
        };
        for slot in 0..8 {
            i.hand.flowers = vec![TileKind::Flower(Flower::Extra(slot))];
            let expected = if slot as usize % 4 == seat.index() {
                8
            } else {
                4
            };
            assert_eq!(
                score_win(&r, &i).unwrap().native_gain,
                NativeAmount(expected)
            );
        }
    }
}

#[test]
fn asian_rules_vietnam_supplier_covers_all_four_shares_at_four_remaining() {
    let r = rules("vietnam-160");
    let hand = dots_wait(&r).hand.concealed;
    // Deal 53. Place all 17 mandatory bonuses at the start of the live wall.
    // The 86th ordinary draw (West) then leaves exactly four drawable tiles.
    let mut extra: Vec<_> = r
        .setup
        .bonuses
        .iter()
        .filter(|b| b.auto_replace)
        .flat_map(|b| b.bonus_tiles.iter().copied())
        .enumerate()
        .map(|(i, t)| (53 + i, t))
        .collect();
    extra.push((53 + 85, dots(9)));
    let mut t = Table::fixed("vietnam-160", &hand, &extra);
    let mut won = false;
    for _ in 0..400 {
        let GameStatus::Waiting(keys) = t.game.status() else {
            break;
        };
        for k in keys {
            let d = t.decision(k.seat);
            let a = if d.legal_actions().contains(&Action::Draw) {
                Action::Draw
            } else if d.legal_actions().contains(&Action::Pass) {
                if k.seat == EAST && t.game.snapshot().wall.cursor.live_remaining == 4 {
                    won = true;
                    Action::Win
                } else {
                    Action::Pass
                }
            } else if let Some(a) = d
                .legal_actions()
                .iter()
                .find(|a| matches!(a, Action::ExposeFlower(_)))
            {
                a.clone()
            } else {
                Action::Discard(d.view().drawn.unwrap())
            };
            t.act(k.seat, a);
        }
    }
    assert!(won);
    let GameStatus::Finished(result) = t.game.status() else {
        panic!()
    };
    let scores: Vec<_> = result.final_scores.iter().map(|(_, s)| s.0).collect();
    assert_eq!(scores, [4, 0, -4, 0]);
}

#[test]
fn asian_rules_malaysian_fly_pairs_keep_the_pure_dots_award() {
    let r = rules("malaysia-3p");
    let mut i = dots_wait(&r);
    i.hand.concealed = [1, 1, 2, 2, 4, 4, 5, 5, 7, 7, 8, 8, 9].map(dots).to_vec();
    i.source = WinSource::SelfDraw {
        draw: EventId(50),
        cause: DrawCause::Ordinary,
    };
    // Pure dots (3) + seven pairs (1) + cat (1) makes a 100-point share.
    assert_eq!(score_win(&r, &i).unwrap().native_gain, NativeAmount(400));
    i.hand.winning_tile = FLY;
    assert_eq!(
        score_win(&r, &i).map(|s| s.native_gain),
        Ok(NativeAmount(400))
    );
}

#[test]
fn asian_rules_singapore_win_quote_excludes_paid_animal_pair() {
    let r = rules("singapore");
    let mut i = dots_wait(&r);
    i.hand.animals = vec![Animal::Cat, Animal::Rat];
    let mut east = i.hand.concealed.clone();
    let before_win = east.pop().unwrap();
    east.extend(i.hand.animals.iter().copied().map(TileKind::Animal));
    let mut t = Table::fixed(
        "singapore",
        &east,
        &[(132, before_win), (131, i.hand.winning_tile)],
    );
    t.act(EAST, Action::Win);
    let snap = t.game.snapshot();
    let (source, posted) = snap
        .events
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::Won {
                seat: EAST,
                source,
                score,
            } => Some((source.clone(), score.native_gain)),
            _ => None,
        })
        .unwrap();
    // Two animals and self-draw make three fan. Each of three opponents owes
    // eight for the win, in addition to one already paid for the pair.
    assert_eq!(posted, NativeAmount(24));
    let GameStatus::Finished(result) = t.game.status() else {
        panic!()
    };
    assert_eq!(result.final_scores.get(EAST), Some(&NativeScore(27)));
    i.source = source;
    assert_eq!(score_win(&r, &i).unwrap().native_gain, posted);
}

#[test]
fn asian_rules_four_fly_requires_four_dealt_copies() {
    // A different bonus replacement must not disqualify four genuinely dealt Fly.
    let dealt = Table::fixed(
        "malaysia-3p",
        &[FLY, FLY, FLY, FLY, TileKind::Flower(Flower::Spring)],
        &[(83, dots(9))],
    );
    assert!(dealt
        .decision(EAST)
        .legal_actions()
        .contains(&Action::OpeningWin));
    let table = Table::fixed(
        "malaysia-3p",
        &[FLY, FLY, FLY, TileKind::Flower(Flower::Spring)],
        &[(83, FLY)],
    );
    let snap = table.game.snapshot();
    let EventKind::HandStarted(deal) = &snap.events[0].kind else {
        panic!()
    };
    assert_eq!(
        deal.hands
            .get(EAST)
            .unwrap()
            .iter()
            .filter(|t| t.1 == FLY)
            .count(),
        3
    );
    let d = table.decision(EAST);
    assert_eq!(d.view().hand.iter().filter(|t| t.kind == FLY).count(), 4);
    assert!(
        !d.legal_actions().contains(&Action::OpeningWin),
        "{:?}",
        d.legal_actions()
    );
}

#[test]
fn asian_rules_held_fly_can_complete_pong_and_chi_calls() {
    let mut t = Table::fixed(
        "malaysia-3p",
        &[dots(9), dots(7), dots(7), dots(7), dots(7)],
        &[(4, FLY), (5, dots(9)), (6, dots(8))],
    );
    t.pass_window();
    let h = t
        .decision(EAST)
        .view()
        .hand
        .iter()
        .find(|x| x.kind == dots(9))
        .unwrap()
        .handle;
    t.act(EAST, Action::Discard(h));
    let d = t.decision(SOUTH);
    let fly = d.view().hand.iter().find(|x| x.kind == FLY).unwrap().handle;
    let pong = d
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Pong(Some(hs)) if hs.contains(&fly)));
    let chi = d
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Chi(Some(hs)) if hs.contains(&fly)));
    assert_eq!((pong, chi), (true, true), "{:?}", d.legal_actions());
}

#[test]
fn asian_rules_vietnam_mandatory_bonus_precedes_optional_joker() {
    let wild = TileKind::Joker(JokerSlot::Specific(0));
    let dai_hoa = TileKind::Joker(JokerSlot::Specific(7));
    let mut t = Table::fixed("vietnam-160", &[], &[(4, wild), (53, dai_hoa)]);
    let h = t.decision(EAST).view().drawn.unwrap();
    t.act(EAST, Action::Discard(h));
    t.pass_window();
    t.act(SOUTH, Action::Draw);
    let d = t.decision(SOUTH);
    let get = |kind| {
        d.view()
            .hand
            .iter()
            .find(|x| x.kind == kind)
            .unwrap()
            .handle
    };
    assert!(d
        .legal_actions()
        .contains(&Action::ExposeFlower(get(dai_hoa))));
    assert!(
        !d.legal_actions().contains(&Action::ExtractBonus(get(wild))),
        "{:?}",
        d.legal_actions()
    );
}
