use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;

fn config(id: &str) -> GameConfig {
    let ruleset = preset_by_id(id).unwrap().resolve(&[]).unwrap();
    GameConfig {
        id: "fixture".into(),
        dealer: E,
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
        seed: ShuffleSeed(9913571192837561),
        dealer_streak: 0,
        honba: 0,
        sorting: SeatMap::new(),
        ruleset,
    }
}

struct Table(Game, SeatMap<SeatAccess>);

impl Table {
    fn fixed(id: &str, hands: &[(SeatId, Vec<TileKind>)], positions: &[(usize, TileKind)]) -> Self {
        let mut c = config(id);
        let mut stock = expand_inventory(&c.ruleset.setup.tile_inventory);
        let mut slots = vec![None; stock.len()];
        let dice = &mut c.ruleset.setup.wall_procedure.dice;
        dice.break_policy = WallBreakPolicy::SequentialFromIndex;
        let rolls =
            vec![DiceRoll::new(vec![3; dice.num_dice as usize]); dice.rolls_per_hand as usize];
        let mut put = |slot: usize, k| {
            let i = stock.iter().position(|t| t.1 == k).unwrap();
            assert!(slots[slot].replace(stock.remove(i)).is_none());
        };
        for (p, hand) in hands {
            for (i, &kind) in hand.iter().enumerate() {
                let slot = if i < 12 || c.ruleset.setup.starting_hand_size == 16 {
                    i / 4 * 16 + 4 * p.index() + i % 4
                } else if i == 12 {
                    48 + p.index()
                } else {
                    52
                };
                put(slot, kind);
            }
        }
        for &(i, kind) in positions {
            put(i, kind);
        }
        stock.sort_by_key(|t| t.1.is_flower());
        let mut rest = stock.into_iter();
        let wall = slots
            .into_iter()
            .map(|t| t.unwrap_or_else(|| rest.next().unwrap()))
            .collect();
        let mut g = Game::start_with_fixed_dice(c, wall, rolls).unwrap().0;
        let access = g.bind_seats();
        Self(g, access)
    }
    fn decision(&self, p: SeatId) -> Decision {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!("hand ended")
        };
        let key = keys.into_iter().find(|k| k.seat == p).unwrap();
        self.0.decision(self.1.get(p).unwrap(), key).unwrap()
    }
    fn play(&mut self, p: SeatId, action: Action) {
        let d = self.decision(p);
        assert!(d.legal_actions().contains(&action), "missing {action:?}");
        self.0
            .submit(
                self.1.get(p).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }
    fn discard_first(&mut self) {
        let h = self.decision(E).view().hand[0].handle;
        self.play(E, Action::Discard(h));
    }
}

fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
fn dots(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}

#[test]
fn shanghai_public_indicator_distinguishes_dragons_with_same_wildcard() {
    let red = TileKind::Dragon(Dragon::Red);
    let green = TileKind::Dragon(Dragon::Green);
    let open = |a, b| {
        let t = Table::fixed("shanghai-baida", &[], &[(143, a), (65, b)]);
        assert_eq!(t.0.snapshot().wall.wall_order[143].1, a);
        let d = t.decision(E);
        assert_eq!(
            d.tree_search_input().scoring_context.wildcards,
            [TileKind::Wind(Wind::East)]
        );
        d.view().clone()
    };
    assert!(
        open(red, green) != open(green, red),
        "different public markers produced identical views"
    );
}

#[test]
fn hong_kong_seven_opening_flowers_can_win_before_first_draw() {
    let seven = Flower::STANDARD_EIGHT[..7]
        .iter()
        .copied()
        .map(TileKind::Flower)
        .collect();
    let mut t = Table::fixed(
        "hong-kong-qingzhang",
        &[(S, seven)],
        &[(80, TileKind::Flower(Flower::Chrysanthemum))],
    );
    assert_eq!(t.0.snapshot().seat_states[1].revealed.len(), 7);
    t.discard_first();
    for p in [S, W, N] {
        t.play(p, Action::Pass);
    }
    let d = t.decision(S);
    assert!(
        d.legal_actions().contains(&Action::FlowerWin),
        "before South draws: {:?}",
        d.legal_actions()
    );
}

#[test]
fn taiwan_seven_can_claim_another_seats_eighth_flower() {
    let seven = Flower::STANDARD_EIGHT[..7]
        .iter()
        .copied()
        .map(TileKind::Flower)
        .collect();
    let t = Table::fixed(
        "taiwan-16",
        &[
            (E, seven),
            (S, vec![TileKind::Flower(Flower::Chrysanthemum)]),
        ],
        &[],
    );
    let d = t.decision(E);
    assert_eq!(d.view().table[0].revealed.len(), 7);
    assert_eq!(d.view().table[1].revealed.len(), 1);
    assert!(
        d.legal_actions().contains(&Action::FlowerWin),
        "passed directly to {:?}",
        d.view().phase
    );
}

#[test]
fn dealer_opening_win_references_dealers_own_replacement() {
    let mut east = vec![TileKind::Flower(Flower::Spring)];
    east.extend([
        m(1),
        m(1),
        m(1),
        m(2),
        m(2),
        m(2),
        m(3),
        m(3),
        m(3),
        m(4),
        m(4),
        m(4),
        m(5),
    ]);
    let mut t = Table::fixed(
        "mcr-144",
        &[(E, east), (S, vec![TileKind::Flower(Flower::Summer)])],
        &[(143, m(5)), (142, dots(5))],
    );
    t.play(E, Action::Win);
    let history = t.0.view(t.1.get(E).unwrap()).unwrap().history;
    let draw = history
        .iter()
        .find_map(|ev| match ev {
            VisibleEvent::Public(PublicFact::Won {
                source: WinSource::SelfDraw { draw, .. },
                ..
            }) => Some(draw.0 as usize),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(history[draw - 1], VisibleEvent::OwnDraw(_)),
        "linked {:?}",
        history[draw - 1]
    );
}

#[test]
fn full_history_preserves_original_shuffle_seed() {
    let c = config("sichuan-xuezhan");
    let seed = c.seed.0;
    let g = Game::start(c).unwrap().0;
    let record = serde_json::to_string(&g.full_record()).unwrap();
    assert!(
        record.contains(&seed.to_string()),
        "seed {seed} missing from full history"
    );
}

fn waiting_on_five() -> Vec<TileKind> {
    let mut hand = vec![m(3), m(4)];
    hand.extend((1..=9).map(dots));
    hand.extend([dots(1), dots(1)]);
    hand
}

#[test]
fn hidden_opponent_move_does_not_change_ordered_policy_after_ron() {
    let run = |move_tile| {
        let mut t = Table::fixed(
            "ningbo-xueliu-seven",
            &[(E, vec![m(5)]), (S, waiting_on_five())],
            &[(143, TileKind::Wind(Wind::East))],
        );
        if move_tile {
            let snap = t.0.snapshot();
            let seat = &snap.seat_states[W.index()];
            t.0.submit(
                t.1.get(W).unwrap(),
                Command::Rearrange {
                    hand: snap.hand,
                    branch: snap.branch,
                    revision: seat.layout_revision,
                    edit: LayoutEdit::Move {
                        tile: seat.hand[0].1,
                        row: 0,
                        gap: 2,
                    },
                },
            )
            .unwrap();
        }
        t.discard_first();
        t.play(S, Action::Win);
        for p in [W, N] {
            t.play(p, Action::Pass);
        }
        let input = t
            .decision(S)
            .policy_input(DiscardMode::OrderedBySeat, ArrangementMode::Hidden);
        let DiscardView::OrderedBySeat {
            history: Some(events),
            ..
        } = &input.discards
        else {
            unreachable!()
        };
        assert!(!events
            .iter()
            .any(|ev| matches!(ev, VisibleEvent::Arranged(_))));
        let link = events
            .iter()
            .find_map(|ev| match ev {
                VisibleEvent::Public(PublicFact::Won {
                    source: WinSource::Discard { discard, .. },
                    ..
                }) => Some(*discard),
                _ => None,
            })
            .unwrap();
        (link, input)
    };
    let original = run(false);
    let moved = run(true);
    assert_eq!(
        original.0, moved.0,
        "hidden movement changed the winning discard link"
    );
    assert_eq!(original.1, moved.1);
}

#[test]
fn dazhong_accepted_baoting_collects_one_from_each_opponent() {
    let mut east = waiting_on_five();
    east.push(m(9));
    let mut t = Table::fixed("dazhong-jj", &[(E, east)], &[]);
    let d = t.decision(E);
    let declare = d
        .legal_actions()
        .iter()
        .find(|a| {
            matches!(a, Action::Declare(c)
        if c.kind == DeclarationKind::BaoTing && c.discard == d.view().drawn)
        })
        .unwrap()
        .clone();
    t.play(E, declare);
    for p in [S, W, N] {
        t.play(p, Action::Pass);
    }
    let snap = t.0.snapshot();
    assert!(snap.seat_states[0]
        .restrictions
        .declared
        .contains(&DeclarationKind::BaoTing));
    let scores: Vec<_> = snap.seat_states.iter().map(|p| p.score.0).collect();
    assert_eq!(scores, [25003, 24999, 24999, 24999]);
}

#[test]
fn hunan_opening_four_red_dragons_end_the_hand() {
    let t = Table::fixed(
        "hunan-hongzhong",
        &[(S, vec![TileKind::Dragon(Dragon::Red); 4])],
        &[(111, dots(1)), (110, dots(5))],
    );
    t.0.verify_tile_conservation().unwrap();
    t.0.verify_ledger_conservation().unwrap();
    let snap = t.0.snapshot();
    assert!(snap
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Won { seat: S, .. })));
    assert!(
        matches!(t.0.status(), GameStatus::Finished(_)),
        "phase after four red dragons: {:?}",
        snap.phase
    );
    assert_eq!(snap.wall.post_win_flips.len(), 2);
}

#[test]
fn rewound_game_cannot_replace_the_recorded_line_in_place() {
    let mut t = Table::fixed("riichi-wrc-2025", &[(E, vec![m(1), m(2)])], &[]);
    let at = t.0.snapshot().cursor;
    t.discard_first();
    let original = t.0.full_record();
    let mut g = Game::replay(&original, at).unwrap();
    let bindings = g.bind_seats();
    let mut rewound = Table(g, bindings);
    assert_eq!(rewound.0.full_record().events, original.events);
    let d = rewound.decision(E);
    let action = Action::Discard(d.view().hand[1].handle);
    assert!(d.legal_actions().contains(&action));
    let result = rewound.0.submit(
        rewound.1.get(E).unwrap(),
        Command::Attempt { key: d.key, action },
    );
    assert_eq!(result, Err(EngineError::InvalidCursor));
    let updated = rewound.0.full_record();
    assert!(
        updated.events.starts_with(&original.events),
        "accepted: {}, branch: {:?}, original: {:?}, current: {:?}",
        result.is_ok(),
        updated.meta.active_branch,
        original.events[1].kind,
        updated.events[1].kind
    );
}

#[test]
fn with_moves_includes_the_automatic_insertion_after_a_discard() {
    let mut c = config("riichi-wrc-2025");
    c.sorting.insert(S, SortPlan::Automatic);
    let mut g = Game::start(c).unwrap().0;
    let bindings = g.bind_seats();
    let mut t = Table(g, bindings);
    t.discard_first();
    for p in [S, W, N] {
        t.play(p, Action::Pass);
    }
    t.play(S, Action::Draw);
    let before = t.0.snapshot().events.len();
    let from = t.0.visible_since(t.1.get(W).unwrap(), None).unwrap().next;
    let d = t.decision(S);
    t.play(S, Action::Discard(d.view().hand[0].handle));
    let snap = t.0.snapshot();
    let moved = snap.events[before..]
        .iter()
        .find_map(|ev| match ev.kind {
            EventKind::Arranged {
                seat: S,
                origin: EditOrigin::Automatic,
                edit: LayoutEdit::Move { tile, gap, .. },
                ..
            } if Some(tile) == d.view().drawn => Some(gap),
            _ => None,
        })
        .expect("fixture must trigger a retained draw insertion");
    let delta = t.0.visible_since(t.1.get(W).unwrap(), Some(&from)).unwrap();
    assert!(
        delta
            .events
            .iter()
            .any(|ev| matches!(ev, VisibleEvent::Arranged(mv)
        if mv.seat == S && mv.to_slot == Some(moved))),
        "no public insertion into slot {moved}"
    );
}

#[test]
fn botzone_deal_is_independent_of_the_preset_id() {
    let base = config("mcr-botzone-136");
    let mut renamed = base.clone();
    renamed.ruleset.id = "botzone-alias".into();
    let deal = |c| {
        let g = Game::start(c).unwrap().0;
        let snap = g.snapshot();
        let first = snap.seat_states[0].hand[0].0;
        let EventKind::HandStarted(start) = &snap.events[0].kind else {
            unreachable!()
        };
        (first, start.wall.wall_order[33].0)
    };
    let (first, expected) = deal(base);
    assert_eq!(first, expected);
    let alias = deal(renamed);
    assert_eq!(alias.1, expected);
    assert_eq!(
        alias.0, expected,
        "same wall procedure and seed, different first tile"
    );
}

#[test]
fn wrc_temporary_furiten_ends_on_pong_before_next_draw() {
    let run = |first| {
        let green = TileKind::Dragon(Dragon::Green);
        let mut west = vec![m(3), m(4), green, green];
        west.extend((1..=9).map(dots));
        let mut t = Table::fixed(
            "riichi-wrc-2025",
            &[
                (E, vec![first]),
                (S, vec![green]),
                (W, west),
                (N, vec![m(4)]),
            ],
            &[],
        );
        t.discard_first();
        assert_eq!(
            t.decision(W).legal_actions().contains(&Action::Win),
            first == m(5)
        );
        for p in [S, W, N] {
            t.play(p, Action::Pass);
        }
        t.play(S, Action::Draw);
        t.play(S, Action::Discard(t.decision(S).view().hand[0].handle));
        let pong = t
            .decision(W)
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(Some(_))))
            .unwrap()
            .clone();
        t.play(W, pong);
        for p in [N, E] {
            t.play(p, Action::Pass);
        }
        t.play(W, Action::Discard(t.decision(W).view().hand[0].handle));
        for p in [N, E, S] {
            t.play(p, Action::Pass);
        }
        t.play(N, Action::Draw);
        t.play(N, Action::Discard(t.decision(N).view().hand[0].handle));
        let d = t.decision(W);
        assert!(!d.view().own.in_furiten);
        (
            d.view().own.missed_win_pass,
            d.legal_actions().contains(&Action::Win),
        )
    };
    assert_eq!(run(m(9)), (false, true));
    assert_eq!(
        run(m(5)),
        (false, true),
        "West called pong after declining ron"
    );
}

#[test]
fn hong_kong_seventh_flower_from_opening_replacement_gets_a_declaration_window() {
    let flowers = Flower::STANDARD_EIGHT.map(TileKind::Flower);
    let mut t = Table::fixed(
        "hong-kong-qingzhang",
        &[(S, flowers[..6].to_vec())],
        &[(138, flowers[6]), (80, flowers[7])],
    );
    let snap = t.0.snapshot();
    assert!(snap.events.iter().any(|e| matches!(
        &e.kind,
        EventKind::Drawn(d) if d.seat == S && d.kind == flowers[6]
            && matches!(d.cause, DrawCause::FlowerReplacement(_))
    )));
    if matches!(t.0.status(), GameStatus::Waiting(keys) if keys.iter().any(|k| k.seat == E)) {
        t.discard_first();
        for p in [S, W, N] {
            t.play(p, Action::Pass);
        }
    }
    let d = t.decision(S);
    assert_eq!(d.view().table[S.index()].revealed.len(), 7);
    assert!(
        d.legal_actions().contains(&Action::FlowerWin),
        "no declaration during opening or before South's first draw: {:?}",
        d.legal_actions()
    );
    t.play(S, Action::FlowerWin);
    assert!(matches!(t.0.status(), GameStatus::Finished(_)));
}
