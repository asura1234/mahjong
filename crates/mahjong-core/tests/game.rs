//! End-to-end tests. The core deliberately has no production dependency on
//! presets. Import their definitions here to exercise the actual rule data.

use mahjong_core::{Game, ReplayJsonl, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::{
    all_presets, asian_variants, hubei_hunan, mcr_hk_tw, regional_china, riichi, sichuan,
};
use mahjong_types::*;
use std::io::Cursor;
use SeatId as S;

fn config(preset: Ruleset) -> GameConfig {
    let ruleset = preset.resolve(&[]).unwrap();
    let n = ruleset.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "test".into(),
        ruleset,
        dealer: S::EAST,
        seed: ShuffleSeed(341),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
    }
}
struct Table {
    g: Game,
    b: SeatMap<SeatAccess>,
}
impl Table {
    fn new(mut g: Game) -> Self {
        let b = g.bind_seats();
        Self { g, b }
    }
    fn access(&self, s: S) -> &SeatAccess {
        self.b.get(s).unwrap()
    }
    fn keys(&self) -> Vec<DecisionKey> {
        match self.g.status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => vec![],
        }
    }
    fn decision(&self, s: S) -> Decision {
        let key = self.keys().into_iter().find(|k| k.seat == s).unwrap();
        self.g.decision(self.access(s), key).unwrap()
    }
    fn act(&mut self, s: S, a: Action) -> Transition {
        let d = self.decision(s);
        assert!(
            d.attempts.contains(&a),
            "{s} {a:?} outside attempts, legal {:?}",
            d.legal_actions()
        );
        let t = self
            .g
            .submit(
                self.b.get(s).unwrap(),
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap();
        self.check();
        t
    }
    fn first(&mut self, s: S, pick: impl Fn(&Action) -> bool) -> Transition {
        let d = self.decision(s);
        let a = d
            .legal_actions()
            .iter()
            .find(|a| pick(a))
            .unwrap_or_else(|| panic!("missing action for {s} {:?}", d.legal_actions()))
            .clone();
        self.act(s, a)
    }
    fn pass(&mut self) {
        for k in self.keys() {
            self.act(k.seat, Action::Pass);
        }
    }
    fn check(&self) {
        self.g.verify_tile_conservation().unwrap();
        self.g.verify_ledger_conservation().unwrap();
    }
    fn discard(&mut self, s: S, k: TileKind) {
        let h = self
            .decision(s)
            .view()
            .hand
            .iter()
            .find(|t| t.kind == k)
            .unwrap()
            .handle;
        self.act(s, Action::Discard(h));
    }
    fn play(&mut self) {
        for _ in 0..1200 {
            if let GameStatus::Finished(_) = self.g.status() {
                self.check();
                return;
            }
            let key = self.keys()[0].clone();
            let d = self.decision(key.seat);
            let a = d
                .legal_actions()
                .iter()
                .find(|a| matches!(a, Action::Discard(_) | Action::Pass | Action::Draw))
                .unwrap_or_else(|| d.legal_actions().first().unwrap())
                .clone();
            self.act(key.seat, a);
        }
        panic!("game stalled")
    }
}
#[test]
fn complete_games() {
    for preset in [
        sichuan::sichuan_xuezhan(),
        sichuan::sichuan_xueliu(),
        hubei_hunan::hubei_kawuxing(),
        riichi::riichi_wrc_2025(),
        mcr_hk_tw::mcr_144(),
        mcr_hk_tw::taiwan_16(),
    ] {
        let mut c = config(preset);
        for plan in c.sorting.values_mut() {
            *plan = SortPlan::Automatic;
        }
        let mut t = Table::new(Game::start(c).unwrap().0);
        t.check();
        let n = t.g.ruleset().setup.starting_hand_size;
        for p in &t.g.snapshot().seat_states {
            assert_eq!(
                p.hand.len(),
                usize::from(n) + usize::from(p.seat == S::EAST)
            );
        }
        t.play();
        let r = t.g.full_record();
        let g = Game::replay(&r, r.meta.resume_point).unwrap();
        assert_eq!(t.g.snapshot(), g.snapshot());
    }
}

fn m(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}
fn dots(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn bamboo(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}
fn plain() -> GameConfig {
    let mut c = config(sichuan::sichuan_xuezhan());
    c.ruleset.setup.require_missing_suit = false;
    c.ruleset.setup.exchange = None;
    c
}
// Construct a canonical deal by reserving requested copies before filling
// unspecified slots. Tail reserve and ordinary draws remain physical tiles.
fn fixed(mut c: GameConfig, hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Table {
    c.ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let mut stock = expand_inventory(&c.ruleset.setup.tile_inventory);
    let mut ring = vec![None; stock.len()];
    let mut place = |idx: usize, k: TileKind| {
        let i = stock
            .iter()
            .position(|t| t.1 == k)
            .unwrap_or_else(|| panic!("extra {k:?}"));
        ring[idx] = Some(stock.remove(i));
    };
    for (seat, hand) in hands.iter().enumerate() {
        for (i, &k) in hand.iter().enumerate() {
            let idx = match i {
                0..=11 => (i / 4) * 16 + 4 * seat + i % 4,
                12 => 48 + seat,
                13 if seat == 0 => 52,
                _ => panic!(),
            };
            place(idx, k);
        }
    }
    for (i, &k) in draws.iter().enumerate() {
        place(53 + i, k);
    }
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(42), 0);
    rng.shuffle(&mut stock);
    let tiles = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let d = &c.ruleset.setup.wall_procedure.dice;
    let dice = vec![DiceRoll::new(vec![3; d.num_dice as usize]); d.rolls_per_hand as usize];
    Table::new(Game::start_with_fixed_dice(c, tiles, dice).unwrap().0)
}
fn wait(a: fn(u8) -> TileKind) -> Vec<TileKind> {
    vec![
        m(3),
        m(4),
        a(1),
        a(2),
        a(3),
        a(4),
        a(5),
        a(6),
        a(7),
        a(8),
        a(9),
        a(1),
        a(1),
    ]
}
fn simultaneous(pong: bool) -> Table {
    let north = if pong {
        vec![m(5), m(5)]
    } else {
        vec![
            m(7),
            m(7),
            m(7),
            m(8),
            m(8),
            m(8),
            m(9),
            m(9),
            m(9),
            m(1),
            m(1),
            m(1),
            m(6),
        ]
    };
    let mut t = fixed(plain(), [vec![m(5)], wait(dots), wait(bamboo), north], &[]);
    t.discard(S::EAST, m(5));
    t
}
#[test]
fn priority_is_atomic_in_both_orders() {
    for pong in [true, false] {
        let mut a = simultaneous(pong);
        let mut b = Table::new(Game::restore(a.g.snapshot()).unwrap());
        let call = if pong {
            a.decision(S::NORTH)
                .legal_actions()
                .iter()
                .find(|x| matches!(x, Action::Pong(_)))
                .unwrap()
                .clone()
        } else {
            Action::Pong(None)
        };
        let before = a.decision(S::SOUTH);
        let pending = a.act(S::NORTH, call.clone());
        assert!(pending.events.is_empty());
        assert_eq!(before, a.decision(S::SOUTH));
        let mut a = Table::new(Game::restore(a.g.snapshot()).unwrap());
        a.act(S::WEST, Action::Win);
        let batch = a.act(S::SOUTH, Action::Win);
        b.act(S::SOUTH, Action::Win);
        b.act(S::WEST, Action::Win);
        assert_eq!(batch, b.act(S::NORTH, call));
        assert_eq!(a.g.snapshot(), b.g.snapshot());
        assert_eq!(
            batch
                .events
                .iter()
                .filter(|e| matches!(e.kind, EventKind::Won { .. }))
                .count(),
            2
        );
        assert_eq!(
            batch
                .events
                .iter()
                .filter(|e| matches!(e.kind, EventKind::Violation(_)))
                .count(),
            usize::from(!pong)
        );
        let snap = a.g.snapshot();
        assert!(snap.seat_states[0].discards[0].claimed);
        assert!(!snap.seat_states[1].active && !snap.seat_states[2].active);
        assert_eq!(a.keys()[0].seat, S::NORTH);
        assert_eq!(snap.seat_states.len(), 4);
        assert_eq!(snap.phase, Phase::Draw);
    }
}
#[test]
fn access_fines_expiry_arrangement_and_wrong_phase() {
    for preset in [sichuan::sichuan_xuezhan(), hubei_hunan::hubei_kawuxing()] {
        let mut c = config(preset);
        c.ruleset.setup.exchange = None;
        c.ruleset.setup.require_missing_suit = false;
        let mut t = Table::new(Game::start(c).unwrap().0);
        let e = S::EAST;
        let d = t.decision(e);
        let old = t.g.snapshot();
        for id in [d.key.decision, DecisionId(9999)] {
            let key = DecisionKey {
                decision: id,
                ..d.key.clone()
            };
            assert_eq!(
                t.g.decision(t.access(S::WEST), key.clone()),
                Err(EngineError::AccessDenied)
            );
            assert_eq!(
                t.g.classify(t.access(S::WEST), &key, &Action::Win),
                Err(EngineError::AccessDenied)
            );
            assert_eq!(
                t.g.submit(
                    t.b.get(S::WEST).unwrap(),
                    Command::Attempt {
                        key,
                        action: Action::Win
                    }
                ),
                Err(EngineError::AccessDenied)
            );
        }
        assert_eq!(old, t.g.snapshot());
        assert!(matches!(
            t.g.classify(t.access(e), &d.key, &Action::Chi(None)),
            Ok(Ruling::Impossible(_))
        ));
        for a in [Action::Pong(None), Action::Win] {
            let d = t.decision(e);
            assert!(matches!(
                t.g.classify(t.access(e), &d.key, &a),
                Ok(Ruling::Punishable(_))
            ));
            let result = t.act(e, a.clone());
            let fines = result
                .events
                .iter()
                .filter_map(|ev| {
                    if let EventKind::Paid(t) = &ev.kind {
                        Some(t.beans)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(
                fines.iter().copied().sum::<ExactRatio>(),
                ExactRatio::from_int(600)
            );
            assert_eq!(fines.len(), t.b.len() - 1);
            assert_eq!(
                t.g.submit(
                    t.b.get(e).unwrap(),
                    Command::Attempt {
                        key: d.key,
                        action: a
                    }
                ),
                Err(EngineError::DuplicateReply)
            );
            assert_eq!(d.obligation, t.decision(e).obligation);
        }
        let d = t.decision(e);
        let expiry = |key| Command::Expire {
            key,
            obligation: d.obligation,
        };
        t.g.submit(t.b.get(e).unwrap(), expiry(d.key.clone()))
            .unwrap();
        t.first(e, |a| matches!(a, Action::Arrange(_)));
        let now = t.decision(e);
        assert_eq!(d.obligation, now.obligation);
        assert_eq!(old.wall, t.g.snapshot().wall);
        assert_eq!(d.view().drawn, now.view().drawn);
        assert_eq!(
            t.g.submit(t.b.get(e).unwrap(), expiry(now.key)),
            Err(EngineError::DuplicateReply)
        );
        t.first(e, |a| matches!(a, Action::Discard(_)));
        t.pass();
        let key = t.keys()[0].clone();
        assert!(matches!(
            t.g.classify(t.access(key.seat), &key, &Action::Discard(SeatTileId(0))),
            Ok(Ruling::Impossible(BlockReason::WrongPhase))
        ));
        t.check();
    }
}

fn rob(draw: TileKind) -> Table {
    let mut t = fixed(
        plain(),
        [vec![m(5)], vec![m(5), m(5), m(5), m(8)], wait(dots), vec![]],
        &[bamboo(7), bamboo(8), bamboo(9), draw],
    );
    t.discard(S::EAST, m(5));
    t.first(S::SOUTH, |a| matches!(a, Action::Pong(Some(_))));
    t.pass();
    assert!(t.g.snapshot().seat_states[0].discards[0].claimed);
    t.discard(S::SOUTH, m(8));
    t.pass();
    for (s, rank) in [(S::WEST, 7), (S::NORTH, 8), (S::EAST, 9)] {
        t.act(s, Action::Draw);
        t.discard(s, bamboo(rank));
        t.pass();
    }
    t.act(S::SOUTH, Action::Draw);
    let before = t.g.snapshot();
    let tr = t.first(S::SOUTH, |a| matches!(a, Action::Kong(Kong::Added(..))));
    assert!(!tr.events.iter().any(|e| matches!(
        e.kind,
        EventKind::KongCompleted(_) | EventKind::Paid(_) | EventKind::Drawn(_)
    )));
    assert_eq!(t.g.snapshot().wall, before.wall);
    assert_eq!(t.g.snapshot().phase, Phase::RobKong);
    assert_eq!(t.decision(S::WEST).offered.unwrap().kind, Some(m(5)));
    assert_eq!(t.g.snapshot().seat_states[1].melds[0].kind, MeldKind::Pong);
    t
}
#[test]
fn deferred_promotion_does_not_leak_private_draw() {
    let mut a = rob(bamboo(2));
    let mut b = rob(bamboo(3));
    let view = a.decision(S::WEST);
    assert_eq!(view, b.decision(S::WEST));
    let before = a.g.snapshot().wall;
    a.act(S::WEST, Action::Win);
    a.pass();
    assert_eq!(before, a.g.snapshot().wall);
    assert_eq!(a.g.snapshot().seat_states[1].melds[0].kind, MeldKind::Pong);
    assert!(a.g.full_record().events.iter().any(|e| matches!(
        e.kind,
        EventKind::Won {
            source: WinSource::RobKong { .. },
            ..
        }
    )));
    assert!(!a.g.full_record().events.iter().any(|e| matches!(
        e.kind,
        EventKind::KongCompleted(_)
            | EventKind::Paid(Transfer {
                reason: PaymentReason::Kong(_),
                ..
            })
    )));
    b.pass();
    assert_eq!(
        b.g.snapshot().seat_states[1].melds[0].kind,
        MeldKind::AddedKong
    );
    assert_eq!(b.g.snapshot().wall.cursor.replacements_drawn, 1);
    assert_eq!(
        Game::restore(b.g.snapshot()).unwrap().snapshot(),
        b.g.snapshot()
    );
}
#[test]
fn red_five_choices_and_hidden_counts() {
    let c = config(riichi::riichi_red_five());
    let mut t = fixed(
        c,
        [
            vec![m(5)],
            vec![TileKind::red_five(Suit::Wan), m(5), m(5)],
            vec![],
            vec![],
        ],
        &[],
    );
    t.discard(S::EAST, m(5));
    let d = t.decision(S::SOUTH);
    let choices = d
        .legal_actions()
        .iter()
        .filter_map(|a| match a {
            Action::Pong(Some(h)) => Some(
                h.iter()
                    .filter(|id| {
                        d.view()
                            .hand
                            .iter()
                            .find(|t| t.handle == **id)
                            .unwrap()
                            .kind
                            .is_red()
                    })
                    .count(),
            ),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(choices, std::collections::BTreeSet::from([0, 1]));
    let east = vec![
        m(3),
        m(1),
        m(2),
        m(4),
        m(5),
        m(6),
        m(7),
        m(8),
        m(9),
        dots(2),
        dots(3),
        dots(5),
        dots(7),
        dots(8),
    ];
    let a = fixed(
        plain(),
        [east.clone(), vec![], vec![m(3)], vec![]],
        &[dots(7)],
    );
    let b = fixed(plain(), [east, vec![], vec![dots(7)], vec![]], &[m(3)]);
    assert_eq!(a.decision(S::EAST), b.decision(S::EAST));
}
#[test]
fn durable_history_positions_and_branches() {
    let mut t = simultaneous(true);
    let p = S::SOUTH;
    let before = t.decision(p);
    let snap = t.g.snapshot();
    let cursor = t.g.visible_since(t.access(p), None).unwrap().next;
    let delta = t.g.visible_since(t.access(p), Some(&cursor)).unwrap();
    assert_eq!(
        delta,
        t.g.visible_since(t.access(p), Some(&cursor)).unwrap()
    );
    let position = SavedPosition {
        source: RecordRef {
            run_id: None,
            game_id: snap.game_id.clone(),
            archive_path: None,
        },
        at: snap.cursor,
        snapshot: snap.clone(),
    };
    let mut data = vec![];
    ReplayJsonl::write_position(&mut data, &position).unwrap();
    let start = ReplayJsonl::read_position(&mut Cursor::new(data))
        .unwrap()
        .unwrap();
    assert_eq!(start, position);
    let resumed = Table::new(Game::resume_from(&start, "resumed".into()).unwrap());
    let restored = Table::new(Game::restore(snap.clone()).unwrap());
    let child = Table::new(t.g.fork(BranchId(8)).unwrap().0);
    assert_eq!(t.g.snapshot(), snap);
    for table in [&resumed, &child, &restored] {
        assert_eq!(table.g.view(t.access(p)), Err(EngineError::AccessDenied));
        assert_eq!(
            table.g.visible_since(table.access(p), Some(&cursor)),
            Err(EngineError::InvalidCursor)
        );
        assert_eq!(table.decision(p).view(), before.view());
        assert_eq!(table.decision(p).obligation, before.obligation);
        assert_eq!(table.decision(p).legal_actions(), before.legal_actions());
    }
    for table in [&resumed, &child] {
        assert_eq!(
            table.g.decision(table.access(p), before.key.clone()),
            Err(EngineError::StaleDecision)
        );
    }
    assert_eq!(
        child.g.full_record().meta.branches.last().unwrap().parent,
        Some(snap.branch)
    );
    t.pass();
    let parent = t.g.full_record();
    let rewound = Game::replay(&parent, snap.cursor).unwrap();
    let mut branched = Table::new(rewound.fork(BranchId(2)).unwrap().0);
    branched.act(p, Action::Win);
    branched.pass();
    let record = branched.g.full_record();
    assert!(record.events.starts_with(&parent.events));
    assert_eq!(
        Game::replay(&record, parent.meta.resume_point)
            .unwrap()
            .snapshot(),
        t.g.snapshot()
    );
    assert_eq!(
        Game::replay(&record, record.meta.resume_point)
            .unwrap()
            .snapshot(),
        branched.g.snapshot()
    );
    let mut out = Vec::new();
    ReplayJsonl::write_events(&mut out, &record.events).unwrap();
    let meta = serde_json::from_slice(&serde_json::to_vec(&record.meta).unwrap()).unwrap();
    assert_eq!(
        ReplayJsonl::read_local(&meta, Cursor::new(&out)).unwrap(),
        record
    );
    assert!(ReplayJsonl::read_local(&meta, Cursor::new(&out[..out.len() - 1])).is_err());
    let mut corrupt = record.events.clone();
    corrupt[1].sequence = EventId(6);
    out.clear();
    ReplayJsonl::write_events(&mut out, &corrupt).unwrap();
    assert_eq!(
        ReplayJsonl::read_local(&meta, Cursor::new(&out)),
        Err(HistoryError::BrokenSequence)
    );
    let mut catalog = ArchiveCatalog::new();
    catalog.register(meta.ruleset.clone());
    out.clear();
    ReplayJsonl::write_game(&mut out, &record, &catalog).unwrap();
    assert!(matches!(
        ReplayJsonl::read_game(&mut Cursor::new(&out), &ArchiveCatalog::new()),
        Err(HistoryError::MissingDefinition(_))
    ));
    let mut reader = Cursor::new(&out);
    assert_eq!(
        ReplayJsonl::read_game(&mut reader, &catalog).unwrap(),
        Some(record.clone())
    );
    assert_eq!(ReplayJsonl::read_game(&mut reader, &catalog).unwrap(), None);
    assert!(ReplayJsonl::read_game(&mut Cursor::new(b"bad\n"), &catalog).is_err());
    assert_eq!(
        ReplayJsonl::read_game(&mut Cursor::new(b"{\"format_version\":777}\n"), &catalog),
        Err(HistoryError::UnsupportedVersion(777))
    );
    out.clear();
    ReplayJsonl::write_seat(&mut out, &record, p).unwrap();
    let seat = ReplayJsonl::read_seat(&mut Cursor::new(&out))
        .unwrap()
        .unwrap();
    assert_eq!(
        seat.events,
        branched.g.view(branched.access(p)).unwrap().history
    );
    assert!(!String::from_utf8_lossy(&out).contains("wall_order"));
    assert_eq!(
        ReplayJsonl::read_game(&mut Cursor::new(&out), &catalog),
        Err(HistoryError::WrongView)
    );
    assert_eq!(
        ReplayJsonl::read_local(&meta, Cursor::new(&out)),
        Err(HistoryError::WrongView)
    );
}

#[test]
fn riichi_refund_and_lock() {
    let mut hand = wait(dots);
    hand.push(m(5));
    let other = vec![
        m(3),
        m(4),
        bamboo(2),
        bamboo(3),
        bamboo(4),
        bamboo(3),
        bamboo(4),
        bamboo(5),
        bamboo(4),
        bamboo(5),
        bamboo(6),
        bamboo(6),
        bamboo(6),
    ];
    let mut t = fixed(
        config(riichi::riichi_wrc_2025()),
        [hand, other, vec![], vec![]],
        &[m(9), m(9), m(9), m(9)],
    );
    let e = S::EAST;
    let id = t.decision(e).view().drawn.unwrap();
    t.act(e, Action::Riichi(id));
    let snap = t.g.snapshot();
    assert_eq!(snap.deposit_pool, NativeAmount(1000));
    let mut b = Table::new(Game::restore(snap).unwrap());
    t.act(S::SOUTH, Action::Win);
    t.pass();
    assert_eq!(t.g.snapshot().deposit_pool, NativeAmount::ZERO);
    assert!(t.g.full_record().events.iter().any(|e| matches!(
        e.kind,
        EventKind::Paid(Transfer {
            reason: PaymentReason::DepositRefund(DeclarationKind::Riichi),
            ..
        })
    )));
    b.pass();
    for s in [S::SOUTH, S::WEST, S::NORTH] {
        b.act(s, Action::Draw);
        b.discard(s, m(9));
        b.pass();
    }
    b.act(e, Action::Draw);
    let d = b.decision(e);
    assert!(d.view().own.riichi_locked);
    assert_eq!(
        d.legal_actions()
            .iter()
            .filter(|a| matches!(a, Action::Discard(_)))
            .collect::<Vec<_>>(),
        vec![&Action::Discard(d.view().drawn.unwrap())]
    );
}
#[test]
fn third_winner_before_exhaustion_and_repeated_wins() {
    let mut c = config(sichuan::sichuan_xuezhan());
    c.ruleset.setup.exchange = None;
    let third = vec![
        m(3),
        m(4),
        m(7),
        m(8),
        m(9),
        m(7),
        m(8),
        m(9),
        m(7),
        m(8),
        m(9),
        m(6),
        m(6),
    ];
    let mut t = fixed(c, [vec![m(5), m(5)], wait(dots), wait(bamboo), third], &[]);
    for (s, suit) in [
        (S::EAST, Suit::Wan),
        (S::SOUTH, Suit::Tiao),
        (S::WEST, Suit::Tong),
        (S::NORTH, Suit::Tong),
    ] {
        t.act(s, Action::ChooseMissingSuit(suit));
    }
    t.discard(S::EAST, m(5));
    for s in [S::SOUTH, S::WEST, S::NORTH] {
        t.act(s, Action::Win);
    }
    let snap = t.g.snapshot();
    assert!(snap.wall.cursor.live_remaining > 0);
    assert!(matches!(t.g.status(), GameStatus::Finished(_)));
    assert_eq!(
        snap.events
            .iter()
            .filter(|e| matches!(
                e.kind,
                EventKind::Paid(Transfer {
                    reason: PaymentReason::ChaHuaZhu,
                    ..
                })
            ))
            .count(),
        3
    );
    assert!(snap.events.iter().all(|e| !matches!(
        e.kind,
        EventKind::Paid(Transfer {
            reason: PaymentReason::ChaJiao,
            ..
        })
    )));
    let mut c = plain();
    c.ruleset.continuation.continuation = ContinuationMode::XueLiuChengHe {
        keep_win_area: true,
    };
    let mut t = fixed(c, [vec![m(5)], wait(dots), vec![], vec![]], &[m(5)]);
    t.discard(S::EAST, m(5));
    t.act(S::SOUTH, Action::Win);
    t.pass();
    t.act(S::SOUTH, Action::Draw);
    t.act(S::SOUTH, Action::Win);
    let snap = t.g.snapshot();
    assert!(snap.seat_states.iter().all(|s| s.active));
    assert_eq!(snap.seat_states[1].hand.len(), 13);
    assert_eq!(snap.seat_states[1].revealed.len(), 2);
    assert_eq!(t.keys()[0].seat, S::WEST);
    assert_eq!(Game::restore(snap.clone()).unwrap().snapshot(), snap);
}
#[test]
fn off_turn_layout_freezes_decisions_and_survives_restore() {
    let mut t = simultaneous(true);
    let p = S::SOUTH;
    let before = t.decision(p);
    let snap = t.g.snapshot();
    let revision = snap.seat_states[p.index()].layout_revision;
    let edit = before.view().layout.edits()[0];
    let cmd = Command::Rearrange {
        hand: snap.hand,
        branch: snap.branch,
        revision,
        edit,
    };
    t.g.submit(t.b.get(p).unwrap(), cmd.clone()).unwrap();
    assert_eq!(t.decision(p), before);
    assert_ne!(t.g.view(t.access(p)).unwrap().layout, before.view().layout);
    assert_eq!(
        t.g.submit(t.b.get(p).unwrap(), cmd),
        Err(EngineError::StaleDecision)
    );
    let restored = Table::new(Game::restore(t.g.snapshot()).unwrap());
    assert_eq!(restored.decision(p), before);
    let exp = Command::Expire {
        key: before.key.clone(),
        obligation: before.obligation,
    };
    t.g.submit(t.b.get(p).unwrap(), exp).unwrap();
    let mut restored = Table::new(Game::restore(t.g.snapshot()).unwrap());
    restored.pass();
    t.pass();
    assert_eq!(restored.g.snapshot(), t.g.snapshot());
}
#[test]
fn added_kong_split_keeps_fractional_native_and_replays_exactly() {
    let mut table = fixed(
        plain(),
        [vec![m(9)], vec![m(9), m(9), m(8)], wait(dots), wait(bamboo)],
        &[m(1), m(7), m(6), m(9), m(5)],
    );
    table.discard(S::EAST, m(9));
    table.first(S::SOUTH, |a| matches!(a, Action::Pong(Some(_))));
    table.pass();
    table.discard(S::SOUTH, m(8));
    table.pass();
    for p in [S::WEST, S::NORTH, S::EAST] {
        table.act(p, Action::Draw);
        let h = table.decision(p).view().drawn.unwrap();
        table.act(p, Action::Discard(h));
        table.pass();
    }
    table.act(S::SOUTH, Action::Draw);
    table.first(S::SOUTH, |a| matches!(a, Action::Kong(Kong::Added(..))));
    table.pass();
    table.discard(S::SOUTH, m(5));
    table.act(S::WEST, Action::Win);
    table.act(S::NORTH, Action::Win);
    table.pass();
    let snap = table.g.snapshot();
    let credits = snap
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Paid(t) if t.reason == PaymentReason::KongTransfer => {
                Some((t.to, t.native, t.beans))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        credits,
        [S::WEST, S::NORTH].map(|p| (
            Account::Seat(p),
            ExactRatio::new(3, 2).unwrap(),
            ExactRatio::from_int(150)
        ))
    );
    let restored = Game::restore(snap.clone()).unwrap();
    restored.verify_ledger_conservation().unwrap();
    assert_eq!(restored.snapshot(), snap);
}

#[test]
fn kong_payment_adjustments_and_replacement_cause() {
    for cancel in [false, true] {
        let mut c = plain();
        if cancel {
            c.ruleset.payments.settlement_rules.clear();
            c.ruleset.payments.kong_rules = vec![
                KongPaymentRule::PayImmediate,
                KongPaymentRule::CancelOnGangShangPao,
            ];
        }
        let mut t = fixed(
            c,
            [vec![m(9); 4], wait(dots), wait(bamboo), vec![]],
            &[m(5)],
        );
        t.first(S::EAST, |a| matches!(a, Action::Kong(Kong::Concealed(_))));
        t.act(S::EAST, Action::Pong(None));
        t.first(S::EAST, |a| matches!(a, Action::Arrange(_)));
        t.discard(S::EAST, m(5));
        t.act(S::SOUTH, Action::Win);
        t.act(S::WEST, Action::Win);
        t.pass();
        let events = t.g.full_record().events;
        let id = events
            .iter()
            .find(|e| matches!(e.kind, EventKind::KongCompleted(_)))
            .unwrap()
            .sequence;
        assert!(events.iter().any(|e|matches!(e.kind,EventKind::Drawn(Draw{cause:DrawCause::KongReplacement(k),..}) if k==id)));
        assert!(events.iter().any(
            |e| matches!(e.kind,EventKind::Discarded(Discard{linked_kong:Some(k),..}) if k==id)
        ));
        let amounts = events
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Paid(t)
                    if t.reason
                        == if cancel {
                            PaymentReason::KongRefund
                        } else {
                            PaymentReason::KongTransfer
                        } =>
                {
                    assert_eq!(t.native, ExactRatio::from_int(if cancel { 2 } else { 3 }));
                    assert_eq!(t.beans, t.native * ExactRatio::from_int(100));
                    Some(t.beans)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(amounts.len(), if cancel { 3 } else { 2 });
        assert_eq!(
            amounts.into_iter().sum::<ExactRatio>(),
            ExactRatio::from_int(600)
        );
    }
}

#[test]
fn post_deal_die_protects_only_the_selected_upper_tile() {
    let c = config(regional_china::hangzhou_flip());
    let ring = expand_inventory(&c.ruleset.setup.tile_inventory);
    let mut break_index = None;
    for die in 1..=6 {
        let dice = vec![DiceRoll::new(vec![4, 3]), DiceRoll::new(vec![die])];
        let t = Table::new(
            Game::start_with_fixed_dice(c.clone(), ring.clone(), dice.clone())
                .unwrap()
                .0,
        );
        let snap = t.g.snapshot();
        let EventKind::HandStarted(deal) = &snap.events[0].kind else {
            panic!()
        };
        assert_eq!(snap.wall.dice_rolls, dice);
        assert_eq!(
            *break_index.get_or_insert(snap.wall.break_index),
            snap.wall.break_index
        );
        let marker = deal.wall.wall_order[136 - usize::from(die) * 2];
        assert_eq!(
            t.decision(S::EAST)
                .tree_search_input()
                .scoring_context
                .wildcards,
            [marker.1]
        );
        let mut wall = mahjong_core::wall::Wall::restore(
            c.ruleset.setup.wall_procedure.clone(),
            snap.wall.clone(),
        )
        .unwrap();
        let remaining = deal.wall.wall_order[53..]
            .iter()
            .copied()
            .filter(|&v| v != marker)
            .collect::<Vec<_>>();
        assert_eq!(wall.remaining_physical_tiles(), remaining);
        assert_eq!(wall.draw_replacement(), remaining.last().copied());
        assert_eq!(Game::restore(snap.clone()).unwrap().snapshot(), snap);
        t.check();
    }
}

#[test]
fn other_preset_tables_reach_settlement() {
    for preset in all_presets() {
        let mut c = config(preset);
        for plan in c.sorting.values_mut() {
            *plan = SortPlan::Automatic;
        }
        let mut t = Table::new(Game::start(c).unwrap().0);
        t.check();
        t.play();
    }
}
#[test]
fn opening_pass_and_chain_and_flower_replacement() {
    for policy in [
        OpeningFlowerPolicy::RoundRobinFromDealer,
        OpeningFlowerPolicy::DealerAllThenNext,
    ] {
        let mut c = config(mcr_hk_tw::mcr_144());
        let w = &mut c.ruleset.setup.wall_procedure;
        w.opening_flower_policy = policy;
        w.replacement_origin = ReplacementOrigin::SameEndAsHead;
        use Flower::*;
        let f = TileKind::Flower;
        let mut east = vec![f(Spring)];
        east.extend(wait(dots));
        let mut south = wait(bamboo);
        south[0] = f(Summer);
        let west = vec![
            m(1),
            m(1),
            m(1),
            m(2),
            m(2),
            m(2),
            m(3),
            m(3),
            m(4),
            m(4),
            m(5),
            m(5),
            m(5),
        ];
        let north = vec![
            m(6),
            m(6),
            m(6),
            m(7),
            m(7),
            m(7),
            m(8),
            m(8),
            m(8),
            m(9),
            m(9),
            m(9),
            m(9),
        ];
        let mut t = fixed(
            c,
            [east, south, west, north],
            &[f(Autumn), dots(2), bamboo(2), f(Winter), bamboo(5)],
        );
        let seats =
            t.g.full_record()
                .events
                .iter()
                .filter_map(|e| match &e.kind {
                    EventKind::FlowerExposed(v) => Some(v.seat),
                    _ => None,
                })
                .collect::<Vec<_>>();
        assert_eq!(
            seats,
            if policy == OpeningFlowerPolicy::RoundRobinFromDealer {
                vec![S(0), S(1), S(0)]
            } else {
                vec![S(0), S(0), S(1)]
            }
        );
        t.first(S(0), |a| matches!(a, Action::Discard(_)));
        t.pass();
        t.act(S(1), Action::Draw);
        let d = t.decision(S(1));
        let h = d.view().drawn.unwrap();
        assert!(d.legal_actions().contains(&Action::Discard(h)));
        let tr = t.act(S(1), Action::ExposeFlower(h));
        assert!(tr.events.iter().any(|e| matches!(
            e.kind,
            EventKind::Drawn(Draw {
                cause: DrawCause::FlowerReplacement(_),
                ..
            })
        )));
        assert_eq!(
            Game::restore(t.g.snapshot()).unwrap().snapshot(),
            t.g.snapshot()
        );
    }
}

#[test]
fn immediate_bonuses_and_one_shared_post_win_flip() {
    let c = config(asian_variants::singapore());
    let animals = Animal::ALL.map(TileKind::Animal).to_vec();
    let t = fixed(c, [animals, vec![], vec![], vec![]], &[]);
    t.check();
    let payments =
        t.g.full_record()
            .events
            .into_iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    EventKind::Paid(Transfer {
                        to: Account::Seat(S::EAST),
                        reason: PaymentReason::AnimalPairBonus,
                        ..
                    })
                )
            })
            .count();
    assert_eq!(payments, 6);
    let mut t = fixed(
        config(hubei_hunan::changsha()),
        [vec![m(1); 4], vec![], vec![], vec![]],
        &[],
    );
    t.act(S::EAST, Action::OpeningWin);
    t.pass();
    assert_eq!(t.g.snapshot().phase, Phase::Discard);
    assert_eq!(t.g.snapshot().wall.post_win_flips.len(), 0);
    assert!(t.g.full_record().events.iter().any(|e| matches!(
        e.kind,
        EventKind::Paid(Transfer {
            reason: PaymentReason::OpeningHandBonus,
            ..
        })
    )));
    for preset in [
        regional_china::guiyang_shangji(),
        regional_china::guiyang_shangxiaji(),
    ] {
        let mut t = fixed(
            config(preset),
            [vec![m(5)], wait(dots), wait(bamboo), vec![]],
            &[m(4)],
        );
        t.discard(S::EAST, m(5));
        t.act(S::SOUTH, Action::Win);
        t.act(S::WEST, Action::Win);
        t.pass();
        let snap = t.g.snapshot();
        assert_eq!(snap.wall.post_win_flips.len(), 1);
        assert_eq!(
            snap.events
                .iter()
                .filter(|e| matches!(e.kind, EventKind::Won { .. }))
                .count(),
            2
        );
        assert_eq!(Game::restore(snap.clone()).unwrap().snapshot(), snap);
    }
}
#[test]
fn wall_exhaustion_refunds_only_undisposed_receipts_and_checks_ready_hands() {
    let mut c = plain();
    c.ruleset.setup.wall_procedure.dead_wall.reserved_tiles = 54;
    let mut hand = vec![m(9); 4];
    hand.extend([
        m(1),
        m(4),
        m(7),
        bamboo(1),
        bamboo(4),
        bamboo(7),
        dots(2),
        dots(4),
        dots(6),
        dots(8),
    ]);
    let mut t = fixed(c, [hand, wait(dots), vec![], vec![]], &[m(5)]);
    t.first(S::EAST, |a| matches!(a, Action::Kong(Kong::Concealed(_))));
    assert_eq!(t.g.snapshot().wall.cursor.live_remaining, 0);
    t.discard(S::EAST, m(5));
    let mut taken = Table::new(Game::restore(t.g.snapshot()).unwrap());
    taken.act(S::SOUTH, Action::Win);
    taken.pass();
    let settled = taken.g.snapshot();
    assert_eq!(settled.phase, Phase::Settlement);
    let mut transferred = ExactRatio::ZERO;
    for event in &settled.events {
        if let EventKind::Paid(t) = &event.kind {
            assert_ne!(t.reason, PaymentReason::KongRefund);
            if t.reason == PaymentReason::KongTransfer {
                assert_eq!(
                    (t.from, t.to),
                    (Account::Seat(S::EAST), Account::Seat(S::SOUTH))
                );
                transferred = transferred.checked_add(t.native).unwrap();
            }
        }
    }
    assert_eq!(transferred, ExactRatio::from_int(6));
    taken.check();
    t.pass();
    let snap = t.g.snapshot();
    assert_eq!(snap.phase, Phase::Settlement);
    let payments = snap
        .events
        .iter()
        .filter_map(|e| {
            if let EventKind::Paid(t) = &e.kind {
                Some(t)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        payments
            .iter()
            .filter(|t| t.reason == PaymentReason::KongRefund)
            .count(),
        3
    );
    assert!(payments.iter().any(|t| t.reason == PaymentReason::ChaJiao
        && t.from == Account::Seat(S::EAST)
        && t.to == Account::Seat(S::SOUTH)));
}
#[test]
fn missed_win_expiry_and_furiten_never_block_self_draw() {
    let mut c = plain();
    c.ruleset
        .actions
        .priority
        .missed_win_pass_blocks_until_next_turn = true;
    c.ruleset.actions.priority.furiten_blocks_discard_win = true;
    let mut t = fixed(
        c,
        [vec![m(5)], vec![m(5)], wait(dots), vec![]],
        &[m(8), m(5), m(2), bamboo(4), bamboo(5), m(2)],
    );
    t.discard(S::EAST, m(5));
    assert!(t.decision(S::WEST).legal_actions().contains(&Action::Win));
    t.pass();
    t.act(S::SOUTH, Action::Draw);
    t.discard(S::SOUTH, m(5));
    assert!(t.decision(S::WEST).view().own.missed_win_pass);
    assert!(!t.decision(S::WEST).legal_actions().contains(&Action::Win));
    t.pass();
    t.act(S::WEST, Action::Draw);
    assert!(!t.decision(S::WEST).view().own.missed_win_pass);
    assert!(t.decision(S::WEST).legal_actions().contains(&Action::Win));
    t.discard(S::WEST, m(5));
    assert!(t.g.view(t.access(S::WEST)).unwrap().own.in_furiten);
    t.pass();
    for (p, k) in [
        (S::NORTH, m(2)),
        (S::EAST, bamboo(4)),
        (S::SOUTH, bamboo(5)),
    ] {
        t.act(p, Action::Draw);
        t.discard(p, k);
        if p == S::NORTH {
            assert!(!t.decision(S::WEST).legal_actions().contains(&Action::Win));
        }
        t.pass();
    }
    t.act(S::WEST, Action::Draw);
    let west = t.decision(S::WEST);
    assert!(west.view().own.in_furiten);
    assert!(west.legal_actions().contains(&Action::Win));
}
