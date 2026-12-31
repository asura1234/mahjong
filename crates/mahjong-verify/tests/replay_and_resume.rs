//! Replay the same live game through the public storage interfaces. All streams
//! are in memory, including game.json and the append-only events.jsonl.
use mahjong_core::{Game, ReplayJsonl, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::sichuan_xuezhan;
use mahjong_types::*;
use serde_json::Value;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
fn m(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}
fn t(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}
fn p(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn bytes(v: &(impl serde::Serialize + ?Sized)) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

struct Table {
    game: Game,
    access: SeatMap<SeatAccess>,
}

// Everyone sends 123条, so the same deals work through the full exchange
// and 定缺 phases. East can discard 五万, South can win, West can pong.
fn fixture(id: &str, change_hidden: bool) -> (Table, Transition) {
    let mut ruleset = sichuan_xuezhan().resolve(&[]).unwrap();
    let dice = &mut ruleset.setup.wall_procedure.dice;
    dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let rolls = vec![DiceRoll::new(vec![3; dice.num_dice as usize]); dice.rolls_per_hand as usize];
    let mut stock = expand_inventory(&ruleset.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    let mut place = |slot: usize, k: TileKind| {
        let index = stock.iter().position(|x| x.1 == k).unwrap();
        assert!(slots[slot].replace(stock.remove(index)).is_none());
    };
    for (seat, extra) in [
        (E, vec![m(5), m(6)]),
        (
            S,
            vec![m(3), m(4), t(4), t(5), t(6), t(7), t(8), t(9), t(5), t(5)],
        ),
        (W, vec![m(5), m(5), p(1), p(2), p(3)]),
        (N, vec![p(4)]),
    ] {
        for (i, k) in [t(1), t(2), t(3)].into_iter().chain(extra).enumerate() {
            let slot = if i == 12 {
                48 + seat.index()
            } else {
                16 * (i / 4) + 4 * seat.index() + i % 4
            };
            place(slot, k);
        }
    }
    place(53, p(7));
    place(54, p(8));
    DeterministicRng::from_seed(ShuffleSeed(829), 0).shuffle(&mut stock);
    let mut wall: Vec<_> = slots
        .into_iter()
        .map(|s| s.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    if change_hidden {
        wall.swap(15, 54); // North's concealed 四筒 <-> unseen 八筒
        wall.swap(53, 54); // change West's next private draw too
        for (id, _) in &mut wall {
            id.0 += 30000;
        }
    }
    let config = GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: id.into(),
        dealer: E,
        ruleset,
        seed: ShuffleSeed(if change_hidden { 987654321 } else { 123456789 }),
        seats: SEATS
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .to_vec(),
        sorting: SEATS.into_iter().map(|s| (s, SortPlan::Manual)).collect(),
    };
    let (game, deal) = Game::start_with_fixed_dice(config, wall, rolls).unwrap();
    (Table::bind(game), deal)
}

impl Table {
    fn bind(mut game: Game) -> Self {
        let access = game.bind_seats();
        Self { game, access }
    }
    fn token(&self, s: SeatId) -> &SeatAccess {
        self.access.get(s).unwrap()
    }
    fn view(&self, s: SeatId) -> SeatView {
        self.game.view(self.token(s)).unwrap()
    }
    fn keys(&self) -> Vec<DecisionKey> {
        match self.game.status() {
            GameStatus::Waiting(keys) => {
                assert!(!keys.is_empty());
                keys
            }
            GameStatus::Finished(_) => vec![],
        }
    }
    fn decision(&self, s: SeatId) -> Decision {
        let key = self.keys().into_iter().find(|k| k.seat == s).unwrap();
        self.game.decision(self.token(s), key).unwrap()
    }
    fn attempt(&mut self, s: SeatId, action: Action) -> Transition {
        let d = self.decision(s);
        assert!(
            d.attempts.contains(&action),
            "{s}: {action:?} outside {:?}",
            d.view().phase
        );
        if action != Action::Pong(None) {
            assert!(
                d.legal_actions().contains(&action),
                "{s}: illegal {action:?}"
            );
        }
        let tr = self
            .game
            .submit(
                self.access.get(s).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.game.verify_tile_conservation().unwrap();
        self.game.verify_ledger_conservation().unwrap();
        tr
    }
    fn result(&self) -> GameResult {
        let GameStatus::Finished(r) = self.game.status() else {
            panic!("hand did not finish")
        };
        r
    }
    fn pong(&self) -> Action {
        self.decision(W)
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(Some(_))))
            .unwrap()
            .clone()
    }
    // Use pending order so every private reply is also a prefix of the canonical
    // committed batch. The out-of-order snapshot test exercises the other case.
    fn next(&self, south_wins: bool) -> Option<(SeatId, Action)> {
        let seat = self.keys().first()?.seat;
        let d = self.decision(seat);
        let v = d.view();
        let handle = |kind| v.hand.iter().find(|x| x.kind == kind).unwrap().handle;
        let first_offer = v.table.iter().map(|x| x.discards.len()).sum::<usize>() == 1
            && d.offered
                .is_some_and(|o| o.from == E && o.kind == Some(m(5)));
        let action = match v.phase {
            Phase::Setup
                if d.legal_actions()
                    .iter()
                    .any(|a| matches!(a, Action::Exchange(_))) =>
            {
                Action::Exchange([handle(t(1)), handle(t(2)), handle(t(3))])
            }
            Phase::Setup => {
                Action::ChooseMissingSuit(if seat == E { Suit::Wan } else { Suit::Tong })
            }
            Phase::Discard if v.table.iter().all(|x| x.discards.is_empty()) => {
                if v.history
                    .iter()
                    .any(|e| matches!(e, VisibleEvent::Private(OwnFact::Violation(_))))
                {
                    Action::Discard(handle(m(5)))
                } else {
                    Action::Pong(None)
                }
            }
            Phase::DiscardClaims if first_offer && seat == S && south_wins => Action::Win,
            Phase::DiscardClaims if first_offer && seat == W => self.pong(),
            Phase::DiscardClaims | Phase::RobKong => Action::Pass,
            Phase::Draw => Action::Draw,
            Phase::Discard => d
                .legal_actions()
                .iter()
                .find(|a| matches!(a, Action::Discard(_)))
                .unwrap()
                .clone(),
            Phase::Settlement => panic!("action after settlement"),
        };
        Some((seat, action))
    }
    fn complete(&mut self, south_wins: bool) {
        for _ in 0..400 {
            let Some((s, a)) = self.next(south_wins) else {
                return;
            };
            self.attempt(s, a);
        }
        panic!("game stalled");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boundary {
    Exchange,
    MissingSuit,
    Discard,
    Penalty,
    Claims,
    Retired,
}
fn reach(g: &mut Table, target: Boundary) {
    for _ in 0..20 {
        let snap = g.game.snapshot();
        let w = snap.pending_window.as_ref().unwrap();
        let empty = w.submitted_replies.is_empty();
        let reached = match target {
            Boundary::Exchange => {
                snap.phase == Phase::Setup
                    && empty
                    && matches!(g.next(true), Some((_, Action::Exchange(_))))
            }
            Boundary::MissingSuit => {
                snap.phase == Phase::Setup
                    && empty
                    && matches!(g.next(true), Some((_, Action::ChooseMissingSuit(_))))
            }
            Boundary::Discard => snap.phase == Phase::Discard,
            Boundary::Penalty => matches!(
                snap.events.last().unwrap().kind,
                EventKind::Paid(Transfer {
                    reason: PaymentReason::Violation(_),
                    ..
                })
            ),
            Boundary::Claims => {
                snap.phase == Phase::DiscardClaims && empty && w.pending_keys.len() == 3
            }
            Boundary::Retired => snap.phase == Phase::Draw && !snap.seat_states[S.index()].active,
        };
        if reached {
            return;
        }
        let (s, a) = g.next(true).unwrap();
        g.attempt(s, a);
    }
    panic!("never reached {target:?}");
}

fn balances<'a>(payments: impl Iterator<Item = &'a Transfer>) -> [ExactRatio; 4] {
    let mut net = [ExactRatio::ZERO; 4];
    for x in payments {
        let (Account::Seat(from), Account::Seat(to)) = (x.from, x.to) else {
            panic!("unexpected deposit")
        };
        net[from.index()] -= x.beans;
        net[to.index()] += x.beans;
    }
    assert_eq!(net.iter().copied().sum::<ExactRatio>(), ExactRatio::ZERO);
    net
}

// Live transition payments form the independent ledger oracle. Replay reads
// the public transfer history, never all stored events from discarded branches.
struct Frame {
    at: ReplayPoint,
    evidence: Vec<u8>,
    balances: [ExactRatio; 4],
}
fn evidence(g: &Table) -> Vec<u8> {
    let views = SEATS.map(|s| g.view(s));
    let legal: Vec<_> = g
        .keys()
        .iter()
        .map(|k| g.decision(k.seat).legal_actions().to_vec())
        .collect();
    bytes(&(views, g.game.status(), legal))
}
fn capture(g: &Table, paid: &[Transfer]) -> Frame {
    Frame {
        at: g.game.snapshot().cursor,
        evidence: evidence(g),
        balances: balances(paid.iter()),
    }
}

fn append(lines: &mut Vec<u8>, paid: &mut Vec<Transfer>, tr: Transition) {
    ReplayJsonl::write_events(lines, &tr.events).unwrap();
    for event in tr.events {
        if let EventKind::Paid(x) = event.kind {
            paid.push(x)
        }
    }
}

#[test]
fn local_game_and_fork_replay_every_live_decision_and_exact_balance() {
    let (mut g, deal) = fixture("local", false);
    let mut lines = vec![];
    let mut paid = vec![];
    append(&mut lines, &mut paid, deal);
    let mut frames = vec![capture(&g, &paid)];
    let mut fork_at = None;
    // Complete the original hand with West taking the pong. Rewind to
    // before any response, retain the finished parent and let South win.
    for south_wins in [false, true] {
        if south_wins {
            let (at, payment_count) = fork_at.unwrap();
            let parent = g.game.full_record();
            let (child, branch) = Game::replay(&parent, at)
                .unwrap()
                .fork(BranchId(7))
                .unwrap();
            g = Table::bind(child);
            paid.truncate(payment_count);
            append(&mut lines, &mut paid, branch);
            frames.push(capture(&g, &paid));
        }
        for _ in 0..400 {
            let Some((s, a)) = g.next(south_wins) else {
                break;
            };
            let tr = g.attempt(s, a);
            append(&mut lines, &mut paid, tr);
            let frame = capture(&g, &paid);
            if fork_at.is_none() && g.view(E).phase == Phase::DiscardClaims {
                assert_eq!(
                    frame.balances,
                    [-600, 200, 200, 200].map(ExactRatio::from_int)
                );
                fork_at = Some((frame.at, paid.len()));
            }
            frames.push(frame);
        }
        let result = g.result();
        assert_eq!(
            SEATS.map(|s| *result.net_beans.get(s).unwrap()),
            balances(paid.iter())
        );
    }
    let original = g.game.full_record();
    let meta: GameMeta = serde_json::from_slice(&bytes(&original.meta)).unwrap();
    assert_eq!(meta.branches.len(), 2);
    assert_eq!(meta.branches[1].fork_point, Some(fork_at.unwrap().0));
    assert!(original
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Melded(_)) && e.branch == BranchId(0)));
    assert!(original
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Won { seat: S, .. }) && e.branch == BranchId(7)));
    let loaded = ReplayJsonl::read_local(&meta, lines.as_slice()).unwrap();
    assert_eq!(bytes(&loaded), bytes(&original));
    let mut written = vec![];
    ReplayJsonl::write_events(&mut written, &loaded.events).unwrap();
    assert_eq!(lines, written);
    for frame in frames {
        let at = frame.at;
        let replay = Table::bind(Game::replay(&loaded, at).unwrap());
        assert!(
            frame.evidence == evidence(&replay),
            "view, legal actions or status differ at {at:?}"
        );
        let snap = replay.game.snapshot();
        assert_eq!(snap.cursor, at);
        assert!(
            bytes(&snap.events) == bytes(&original.events[..at.sequence.0 as usize]),
            "events differ at {at:?}"
        );
        let view = replay.view(E);
        let actual = balances(view.history.iter().filter_map(|e| match e {
            VisibleEvent::Public(PublicFact::Paid(x)) => Some(x),
            _ => None,
        }));
        assert_eq!(frame.balances, actual, "ledger at {at:?}");
        replay.game.verify_ledger_conservation().unwrap();
    }
}

fn archive(records: &[FullRecord]) -> (ArchiveCatalog, Vec<u8>) {
    let mut catalog = ArchiveCatalog::new();
    let mut data = vec![];
    for record in records {
        catalog.register(record.meta.ruleset.clone());
        ReplayJsonl::write_game(&mut data, record, &catalog).unwrap();
    }
    (catalog, data)
}

#[test]
fn archive_stream_keeps_games_separate_and_reports_clean_eof() {
    let records = [("first", false), ("second", true)].map(|(id, win)| {
        let (mut g, _) = fixture(id, false);
        g.complete(win);
        g.result();
        g.game.full_record()
    });
    let (catalog, data) = archive(&records);
    assert_eq!(catalog.rulesets.len(), 1);
    assert_eq!(data.iter().filter(|&&b| b == b'\n').count(), 2);
    let mut reader = data.as_slice();
    for original in records {
        let decoded = ReplayJsonl::read_game(&mut reader, &catalog)
            .unwrap()
            .unwrap();
        assert_eq!(bytes(&original), bytes(&decoded));
    }
    assert_eq!(ReplayJsonl::read_game(&mut reader, &catalog), Ok(None));
}

#[test]
fn seat_export_is_invariant_to_private_faces_wall_seed_and_physical_ids() {
    let export = |change| {
        let (mut g, _) = fixture("export", change);
        reach(&mut g, Boundary::Retired);
        g.attempt(W, Action::Draw);
        let full = g.game.full_record();
        let mut data = vec![];
        ReplayJsonl::write_seat(&mut data, &full, E).unwrap();
        let mut src = data.as_slice();
        let seat = ReplayJsonl::read_seat(&mut src).unwrap().unwrap();
        assert_eq!(ReplayJsonl::read_seat(&mut src), Ok(None));
        assert_eq!(seat.events, g.view(E).history);
        assert_eq!(seat.seat, E);
        assert!(seat.events.contains(&VisibleEvent::OtherDraw {
            seat: W,
            revealed: None
        }));
        assert!(!seat.events.iter().any(|v| matches!(
            v,
            VisibleEvent::OtherDraw {
                revealed: Some(_),
                ..
            } | VisibleEvent::OwnDraw(_)
        )));
        assert_eq!(
            seat.events
                .iter()
                .filter(|v| matches!(v, VisibleEvent::OwnDeal(_)))
                .count(),
            1
        );
        assert_eq!(
            seat.events
                .iter()
                .filter(|v| matches!(v, VisibleEvent::PublicDeal { count: 13, .. }))
                .count(),
            3
        );
        // Reject extra wire fields, including fields ignored by serde on read.
        let mut expected = serde_json::to_value(&seat).unwrap();
        expected["view"] = serde_json::to_value(RecordView::Seat(E)).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&data).unwrap(), expected);
        let json = std::str::from_utf8(&data).unwrap();
        for key in [
            "wall_order",
            "shuffle_seed",
            "ShuffleSeed",
            "seed",
            "physical_id",
            "PhysicalTileId",
            "physical_tile_id",
            "hands",
            "rng",
        ] {
            assert!(!json.contains(&format!("\"{key}\"")), "private field {key}");
        }
        assert_eq!(
            ReplayJsonl::read_game(&mut data.as_slice(), &ArchiveCatalog::new()),
            Err(HistoryError::WrongView)
        );
        assert_eq!(
            ReplayJsonl::read_local(&full.meta, data.as_slice()),
            Err(HistoryError::WrongView)
        );
        (data, g.view(N).hand, g.view(W).hand, g.game.snapshot().wall)
    };
    let (a, north, west, wall) = export(false);
    let (b, north2, west2, wall2) = export(true);
    assert_ne!(north, north2);
    assert_ne!(west, west2);
    assert_ne!(wall.wall_order, wall2.wall_order);
    assert_eq!(a, b);
}

#[test]
fn invalid_history_is_never_a_new_deal() {
    let (mut g, _) = fixture("invalid", false);
    reach(&mut g, Boundary::Claims);
    let full = g.game.full_record();
    let (catalog, line) = archive(std::slice::from_ref(&full));
    for mut bad in [
        b"{broken}\n".as_slice(),
        &line[..line.len() - 1],
        &line[..line.len() / 2],
    ] {
        assert_eq!(
            ReplayJsonl::read_game(&mut bad, &catalog),
            Err(HistoryError::InvalidLine(1))
        );
    }
    assert_eq!(
        ReplayJsonl::read_game(&mut line.as_slice(), &ArchiveCatalog::new()),
        Err(HistoryError::MissingDefinition(ArchiveCatalog::key_for(
            &full.meta.ruleset
        )))
    );
    let mut value: Value = serde_json::from_slice(&line).unwrap();
    let future = HISTORY_FORMAT_VERSION + 1;
    value["format_version"] = future.into();
    let encode = |value: &Value| {
        let mut line = bytes(value);
        line.push(b'\n');
        line
    };
    assert_eq!(
        ReplayJsonl::read_game(&mut encode(&value).as_slice(), &catalog),
        Err(HistoryError::UnsupportedVersion(future))
    );
    value["format_version"] = HISTORY_FORMAT_VERSION.into();
    value["events"][1]["sequence"] = 1.into();
    assert_eq!(
        ReplayJsonl::read_game(&mut encode(&value).as_slice(), &catalog),
        Err(HistoryError::BrokenSequence)
    );
    let mut lines = vec![];
    ReplayJsonl::write_events(&mut lines, &full.events).unwrap();
    let mut meta = full.meta.clone();
    meta.format_version = future;
    assert_eq!(
        ReplayJsonl::read_local(&meta, lines.as_slice()),
        Err(HistoryError::UnsupportedVersion(future))
    );
    assert_eq!(
        ReplayJsonl::read_local(&full.meta, &lines[..lines.len() - 1]),
        Err(HistoryError::InvalidLine(full.meta.last_durable_sequence.0))
    );
    assert_eq!(
        ReplayJsonl::read_local(&full.meta, b"{bad}\n".as_slice()),
        Err(HistoryError::InvalidLine(1))
    );
    assert_eq!(
        ReplayJsonl::read_local(&full.meta, &[][..]),
        Err(HistoryError::BrokenSequence)
    );
    let mut broken = full.events;
    broken[1].sequence = broken[0].sequence;
    lines.clear();
    ReplayJsonl::write_events(&mut lines, &broken).unwrap();
    assert_eq!(
        ReplayJsonl::read_local(&full.meta, lines.as_slice()),
        Err(HistoryError::BrokenSequence)
    );
}

fn position_line(saved: &SavedPosition) -> Vec<u8> {
    let mut line = vec![];
    ReplayJsonl::write_position(&mut line, saved).unwrap();
    line
}

fn resume_at(boundary: Boundary) {
    let (mut original, _) = fixture("source", false);
    reach(&mut original, boundary);
    let snap = original.game.snapshot();
    let position = SavedPosition {
        source: RecordRef {
            run_id: Some("verification".into()),
            game_id: snap.game_id.clone(),
            archive_path: None,
        },
        at: snap.cursor,
        snapshot: snap.clone(),
    };
    let line = position_line(&position);
    let mut reader = line.as_slice();
    let saved = ReplayJsonl::read_position(&mut reader).unwrap().unwrap();
    assert_eq!(ReplayJsonl::read_position(&mut reader), Ok(None));
    assert_eq!(saved, position);
    assert_eq!(saved.snapshot.events.len(), saved.at.sequence.0 as usize);
    assert!(saved
        .snapshot
        .pending_window
        .as_ref()
        .unwrap()
        .submitted_replies
        .is_empty());
    assert!(matches!(
        Game::resume_from(&saved, snap.game_id.clone()),
        Err(EngineError::InvalidArgument)
    ));
    let new_id = GameId::new("continued");
    let game = Game::resume_from(&saved, new_id.clone()).unwrap();
    for s in SEATS {
        assert_eq!(game.view(original.token(s)), Err(EngineError::AccessDenied));
    }
    let mut resumed = Table::bind(game);
    let mut branch = Table::bind(Game::resume_from(&saved, "alternate".into()).unwrap());
    let fresh = resumed.game.snapshot();
    assert_eq!(snap.seat_states, fresh.seat_states);
    assert_eq!(snap.wall, fresh.wall);
    assert_eq!(snap.rng, fresh.rng);
    assert_eq!(snap.phase, fresh.phase);
    assert_eq!(snap.turn, fresh.turn);
    assert_eq!(snap.deposit_pool, fresh.deposit_pool);
    assert_eq!(snap.starting_seats, fresh.starting_seats);
    for s in SEATS {
        assert_eq!(bytes(&original.view(s)), bytes(&resumed.view(s)));
    }
    assert_eq!(original.keys().len(), resumed.keys().len());
    for key in original.keys() {
        let s = key.seat;
        let old = original.decision(s);
        let d = resumed.decision(s);
        assert_eq!(d.key.game, new_id);
        assert_ne!(key, d.key);
        assert_eq!(d.obligation, old.obligation);
        assert_eq!(d.offered, old.offered);
        assert_eq!(d.attempts, old.attempts);
        assert_eq!(d.legal_actions(), old.legal_actions());
        assert_eq!(d.view(), old.view());
        let action = d.legal_actions()[0].clone();
        assert_eq!(
            resumed.game.decision(resumed.token(s), key.clone()),
            Err(EngineError::StaleDecision)
        );
        assert_eq!(
            resumed.game.classify(resumed.token(s), &key, &action),
            Err(EngineError::StaleDecision)
        );
        assert_eq!(
            resumed.game.submit(
                resumed.access.get(s).unwrap(),
                Command::Attempt { key, action }
            ),
            Err(EngineError::StaleDecision)
        );
    }
    assert_eq!(resumed.game.snapshot(), fresh);
    let mut diverged = false;
    for _ in 0..400 {
        let Some((s, mut a)) = original.next(true) else {
            break;
        };
        // In the ordinary-discard case make the first move a clean discard.
        // The penalty checkpoint starts after the intentional wrong pong.
        if boundary == Boundary::Discard && a == Action::Pong(None) {
            let five = original
                .view(E)
                .hand
                .into_iter()
                .find(|x| x.kind == m(5))
                .unwrap();
            a = Action::Discard(five.handle);
        }
        if !diverged {
            let mut alternative = a.clone();
            if let Action::Discard(handle) = a {
                let d = branch.decision(s);
                let face = |h| d.view().hand.iter().find(|x| x.handle == h).unwrap().kind;
                alternative = d
                    .legal_actions()
                    .iter()
                    .find(|x| matches!(x,Action::Discard(h) if face(*h)!=face(handle)))
                    .unwrap()
                    .clone();
                diverged = true;
            }
            branch.attempt(s, alternative);
        }
        let expected = original.attempt(s, a.clone());
        let actual = resumed.attempt(s, a);
        // The routing GameId changes. All gameplay effects must be identical.
        assert!(
            expected
                .events
                .iter()
                .map(|e| &e.kind)
                .eq(actual.events.iter().map(|e| &e.kind)),
            "event drift from {boundary:?}"
        );
        assert_eq!(
            original.keys().iter().map(|k| k.seat).collect::<Vec<_>>(),
            resumed.keys().iter().map(|k| k.seat).collect::<Vec<_>>()
        );
    }
    assert!(diverged);
    assert_eq!(original.result(), resumed.result());
    assert_eq!(original.game.snapshot().wall, resumed.game.snapshot().wall);
    branch.complete(true);
    branch.result();
    let discards = |g: &Table| {
        g.game
            .snapshot()
            .events
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Discarded(d) => Some((d.seat, d.kind)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_ne!(discards(&original), discards(&branch));
    for g in [&resumed, &branch] {
        let record = g.game.full_record();
        let replay = Game::replay(&record, record.meta.resume_point).unwrap();
        assert_eq!(replay.snapshot(), g.game.snapshot());
    }
    assert_eq!(position_line(&saved), line);
    assert_eq!(Game::restore(saved.snapshot).unwrap().snapshot(), snap);
}

#[test]
fn resume_before_exchange() {
    resume_at(Boundary::Exchange)
}
#[test]
fn resume_before_missing_suit() {
    resume_at(Boundary::MissingSuit)
}
#[test]
fn resume_before_ordinary_discard() {
    resume_at(Boundary::Discard)
}
#[test]
fn resume_after_committed_wrong_pong() {
    resume_at(Boundary::Penalty)
}
#[test]
fn resume_before_any_claim_reply() {
    resume_at(Boundary::Claims)
}
#[test]
fn resume_after_a_sichuan_winner_retires() {
    resume_at(Boundary::Retired)
}

#[test]
fn restore_mid_window_keeps_an_out_of_order_private_pong() {
    let (mut live, _) = fixture("partial", false);
    reach(&mut live, Boundary::Claims);
    let south = live.decision(S);
    let west = live.decision(W);
    let pong = live.pong();
    let partial = live.attempt(W, pong.clone());
    assert!(partial.events.is_empty());
    assert_eq!(live.decision(S), south);
    let snap = live.game.snapshot();
    let window = snap.pending_window.as_ref().unwrap();
    assert_eq!(window.submitted_replies, [(W, pong)]);
    assert_eq!(
        window
            .pending_keys
            .iter()
            .map(|(k, _)| k.seat)
            .collect::<Vec<_>>(),
        [S, N]
    );
    let mut restored =
        Table::bind(Game::restore(serde_json::from_slice(&bytes(&snap)).unwrap()).unwrap());
    assert_eq!(restored.game.snapshot(), snap);
    assert_eq!(restored.decision(S), south);
    assert_eq!(
        restored.game.decision(restored.token(W), west.key),
        Err(EngineError::DuplicateReply)
    );
    assert_eq!(
        restored.attempt(N, Action::Pass),
        live.attempt(N, Action::Pass)
    );
    let resolved = live.attempt(S, Action::Pass);
    assert_eq!(restored.attempt(S, Action::Pass), resolved);
    assert!(resolved.events.iter().any(|e| matches!(
        e.kind,
        EventKind::ClaimsResolved(Resolution::Meld(W, MeldKind::Pong))
    )));
    assert_eq!(restored.game.snapshot(), live.game.snapshot());
    assert_eq!(restored.decision(W).view().phase, Phase::Discard);
}
