//! End-to-end information boundaries. Only the fixture builder sees the physical wall.
use mahjong_bots::{Bot, TreeSearchBot};
use mahjong_core::{
    input::{build_policy_input, check_pooled_ambiguity},
    Game, ReplayJsonl, SeatAccess,
};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::{
    hubei_hunan::hubei_kawuxing, riichi::riichi_wrc_2025, sichuan_xuezhan,
};
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;

// Include the bot manifest in the compilation dependency graph. Catch renamed
// dependencies (package = "mahjong-core") as well as direct workspace entries.
const _: () = {
    let manifest = include_bytes!("../../mahjong-bots/Cargo.toml");
    let forbidden = b"mahjong-core";
    let mut i = 0;
    while i + forbidden.len() <= manifest.len() {
        if manifest[i] == b'#' {
            while i < manifest.len() && manifest[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let mut j = 0;
        while j < forbidden.len() && manifest[i + j] == forbidden[j] {
            j += 1;
        }
        assert!(
            j < forbidden.len(),
            "bot crate must remain isolated from mahjong-core"
        );
        i += 1;
    }
};

fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
fn p(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn t(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

fn waiting_on_five(suit: fn(u8) -> TileKind) -> Vec<TileKind> {
    let mut hand = vec![m(3), m(4), suit(2), suit(2)];
    hand.extend((1..=9).map(suit));
    hand
}

fn rules() -> ResolvedRuleset {
    let mut r = sichuan_xuezhan().resolve(&[]).unwrap();
    // Start with the specified post-opening hands for the isolated turn fixtures.
    r.setup.exchange = None;
    r.setup.require_missing_suit = false;
    r
}

type Ring = Vec<(PhysicalTileId, TileKind)>;

// Deal in four-tile packets, then singles. Reserve requested copies before
// filling the remaining slots so hidden swaps can swap just two physical IDs.
fn ring(r: &ResolvedRuleset, hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Ring {
    let n = r.seat_count().as_usize();
    let mut stock = expand_inventory(&r.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    let mut reserve = |i: usize, k: TileKind| {
        let index = stock
            .iter()
            .position(|x| x.1 == k)
            .unwrap_or_else(|| panic!("missing {k:?}"));
        assert!(slots[i].replace(stock.remove(index)).is_none());
    };
    for (seat, hand) in hands.into_iter().enumerate() {
        for (j, k) in hand.into_iter().enumerate() {
            assert!(seat < n);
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
}

struct Table {
    game: Game,
    seats: SeatMap<SeatAccess>,
}

impl Table {
    fn bind(mut game: Game) -> Self {
        let seats = game.bind_seats();
        Self { game, seats }
    }
    fn start(mut ruleset: ResolvedRuleset, wall: Ring) -> Self {
        let n = ruleset.seat_count();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let config = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: "visibility".into(),
            ruleset,
            dealer: E,
            seed: ShuffleSeed(71),
            sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(0),
                    is_bot_placeholder: true,
                })
                .collect(),
        };
        Self::bind(Game::start_with_fixed_dice(config, wall, dice).unwrap().0)
    }
    fn deal(hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Self {
        let r = rules();
        let wall = ring(&r, hands, draws);
        Self::start(r, wall)
    }
    fn access(&self, s: SeatId) -> &SeatAccess {
        self.seats.get(s).unwrap()
    }
    fn view(&self, s: SeatId) -> SeatView {
        self.game.view(self.access(s)).unwrap()
    }
    fn verify_projections(&self) {
        let record = self.game.full_record();
        let mut lines = vec![];
        ReplayJsonl::write_events(&mut lines, &record.events).unwrap();
        let decoded = ReplayJsonl::read_local(&record.meta, lines.as_slice()).unwrap();
        for game in [
            Game::replay(&decoded, decoded.meta.resume_point).unwrap(),
            Game::restore(self.game.snapshot()).unwrap(),
        ] {
            let rebuilt = Table::bind(game);
            assert_eq!(self.game.status(), rebuilt.game.status());
            assert_eq!(self.decisions(), rebuilt.decisions());
            for s in self.seats.keys() {
                assert_eq!(self.view(s), rebuilt.view(s));
            }
        }
    }
    fn decisions(&self) -> Vec<Decision> {
        match self.game.status() {
            GameStatus::Waiting(keys) => keys
                .into_iter()
                .map(|k| self.game.decision(self.access(k.seat), k).unwrap())
                .collect(),
            GameStatus::Finished(_) => vec![],
        }
    }
    fn decision(&self, s: SeatId) -> Decision {
        self.decisions()
            .into_iter()
            .find(|d| d.key.seat == s)
            .unwrap()
    }
    fn submit(&mut self, s: SeatId, cmd: Command) -> Result<Transition, EngineError> {
        self.game.submit(self.seats.get(s).unwrap(), cmd)
    }
    fn play(&mut self, s: SeatId, a: Action) -> Transition {
        let d = self.decision(s);
        assert!(
            d.legal_actions().contains(&a),
            "{s}: {a:?} is not legal during {:?}",
            d.view().phase
        );
        let tr = self
            .submit(
                s,
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap();
        self.game.verify_tile_conservation().unwrap();
        self.game.verify_ledger_conservation().unwrap();
        tr
    }
    fn discard(&mut self, s: SeatId, k: TileKind) {
        self.play(s, Action::Discard(handle(&self.view(s).hand, k)));
    }
    fn pass(&mut self) {
        for d in self.decisions() {
            self.play(d.key.seat, Action::Pass);
        }
    }
    fn draw_and_discard(&mut self, s: SeatId, k: TileKind) {
        self.play(s, Action::Draw);
        self.discard(s, k);
    }
    fn pong(&self, s: SeatId) -> Action {
        self.decision(s)
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(Some(_))))
            .unwrap()
            .clone()
    }
}
fn handle(hand: &[TileRef], k: TileKind) -> SeatTileId {
    hand.iter().find(|v| v.kind == k).unwrap().handle
}
fn bytes(value: &impl serde::Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
fn policy(d: &Decision, mode: DiscardMode) -> PolicyInput {
    d.policy_input(mode, ArrangementMode::WithMoves)
}
fn assert_private_change_invisible(a: &Decision, b: &Decision) {
    for mode in [DiscardMode::OrderedBySeat, DiscardMode::Pooled] {
        assert_eq!(bytes(&policy(a, mode)), bytes(&policy(b, mode)));
    }
    assert_eq!(bytes(&a.tree_search_input()), bytes(&b.tree_search_input()));
    assert_eq!(a.legal_actions(), b.legal_actions());
    assert_eq!(a.view(), b.view());
}

fn hidden_count(r: ResolvedRuleset, target: TileKind) {
    let n = r.seat_count().as_usize();
    let wall = ring(
        &r,
        [vec![target, target], vec![], vec![target], vec![]],
        &[p(1), p(2), p(7), target],
    );
    let mut changed = wall.clone();
    changed.swap(8, 13 * n + 3); // West's first slot and the third future draw.
    let mut a = Table::start(r.clone(), wall);
    let mut b = Table::start(r, changed);
    for (table, count) in [(&mut a, 1), (&mut b, 0)] {
        assert_eq!(
            table
                .view(W)
                .hand
                .iter()
                .filter(|x| x.kind == target)
                .count(),
            count
        );
        table.discard(E, target);
        table.pass();
        table.draw_and_discard(S, p(1));
        let east = table.view(E);
        assert_eq!(east.hand.iter().filter(|v| v.kind == target).count(), 1);
        assert_eq!(east.table[E.index()].discards[0].tile, target);
        table.verify_projections();
    }
    let before = a.decision(E);
    let other = b.decision(E);
    assert_private_change_invisible(&before, &other);
    let bot = TreeSearchBot::new(a.game.ruleset().clone());
    assert_eq!(
        bot.choose(&before.tree_search_input()).unwrap(),
        bot.choose(&other.tree_search_input()).unwrap()
    );

    // Repeat hidden-swap invisibility across forked games and JSONL saved-position resumes.
    let fork_a = Table::bind(a.game.fork(BranchId(1)).unwrap().0);
    let fork_b = Table::bind(b.game.fork(BranchId(1)).unwrap().0);
    assert_private_change_invisible(&fork_a.decision(E), &fork_b.decision(E));

    let resume_through_jsonl = |g: &Game, label: &str| {
        let snap = g.snapshot();
        let saved = SavedPosition {
            source: RecordRef {
                game_id: snap.game_id.clone(),
                archive_path: None,
                run_id: None,
            },
            at: snap.cursor,
            snapshot: snap,
        };
        let mut line = vec![];
        ReplayJsonl::write_position(&mut line, &saved).unwrap();
        let decoded = ReplayJsonl::read_position(&mut line.as_slice())
            .unwrap()
            .unwrap();
        Table::bind(Game::resume_from(&decoded, label.into()).unwrap())
    };
    let resumed_a = resume_through_jsonl(&a.game, "resumed-hidden-swap");
    let resumed_b = resume_through_jsonl(&b.game, "resumed-hidden-swap");
    assert_private_change_invisible(&resumed_a.decision(E), &resumed_b.decision(E));
    for table in [&mut a, &mut b] {
        table.pass();
        table.play(W, Action::Draw);
    }
    let prefix = a.view(E).history;
    assert_eq!(prefix, b.view(E).history);
    a.discard(W, target);
    b.discard(W, p(7));
    for (table, face) in [(&a, target), (&b, p(7))] {
        let after = table.decision(E);
        assert!(after.view().history.starts_with(&prefix));
        assert_eq!(after.offered.unwrap().kind, Some(face));
        assert_eq!(after.view().table[W.index()].discards[0].tile, face);
        table.verify_projections();
    }
    for mode in [DiscardMode::OrderedBySeat, DiscardMode::Pooled] {
        assert_ne!(
            bytes(&policy(&a.decision(E), mode)),
            bytes(&policy(&b.decision(E), mode))
        );
    }
    assert_private_change_invisible(&before, &other);
}

#[test]
fn hidden_count_swap_four_seats() {
    hidden_count(rules(), m(3));
}

#[test]
fn hidden_count_swap_three_seats() {
    let mut r = hubei_kawuxing().resolve(&[]).unwrap();
    // The regional 84-tile inventory omits 万. Also exercise the exact 三万
    // regression with a three-player 108-tile wall of 18 stacks per side.
    hidden_count(r.clone(), t(3));
    r.setup.tile_inventory = TileInventorySpec::Standard108;
    r.setup.wall_procedure.seat_stacks = vec![18; 3];
    hidden_count(r, m(3));
}

fn claimed_discard() -> Decision {
    let mut g = Table::deal(
        [vec![p(1)], vec![m(3), m(3), p(5)], vec![m(3)], vec![]],
        &[p(2), p(4)],
    );
    g.discard(E, p(1));
    g.pass();
    g.draw_and_discard(S, p(2));
    g.pass();
    g.draw_and_discard(W, m(3));
    g.play(S, g.pong(S));
    g.pass();
    g.discard(S, p(5));
    g.verify_projections();
    g.decision(E)
}

#[test]
fn claimed_discard_is_historical_but_only_the_pong_owns_the_copies() {
    let d = claimed_discard();
    let v = d.view();
    assert!(v
        .history
        .contains(&VisibleEvent::Public(PublicFact::Discarded {
            seat: W,
            tile: m(3)
        })));
    let river = &v.table[W.index()].discards;
    assert_eq!(river.len(), 1);
    assert!(river[0].claimed);
    let meld = &v.table[S.index()].melds[0];
    assert_eq!((meld.kind, meld.from), (MeldKind::Pong, Some(W)));
    assert_eq!(meld.tiles, vec![Some(m(3)); 3]);
    let loose = v
        .table
        .iter()
        .flat_map(|s| &s.discards)
        .filter(|x| !x.claimed && x.tile == m(3))
        .count();
    assert_eq!(loose + meld.tiles.len(), 3);
}

#[test]
fn pooled_counts_do_not_duplicate_a_claimed_discard() {
    let input = policy(&claimed_discard(), DiscardMode::Pooled);
    let DiscardView::Pooled { counts, .. } = input.discards else {
        panic!()
    };
    let exposed = input.table.melds.get(S).unwrap()[0]
        .tiles
        .iter()
        .filter(|&&k| k == Some(m(3)))
        .count();
    assert_eq!(
        exposed + counts.get(m(3)) as usize,
        3,
        "West's claimed 三万 moved from the pile to South's 碰"
    );
}

fn rob_window(private: TileKind, other: TileKind) -> Table {
    let mut east = waiting_on_five(p);
    east.push(m(9));
    let mut g = Table::deal(
        [east, vec![m(5)], vec![m(5), m(5), m(5), m(8)], vec![]],
        &[t(1), t(2), t(3), t(4), private, other],
    );
    g.discard(E, m(9));
    g.pass();
    g.draw_and_discard(S, m(5));
    g.play(W, g.pong(W));
    g.pass();
    g.discard(W, m(8));
    g.pass();
    for (s, draw) in [(N, t(2)), (E, t(3)), (S, t(4))] {
        g.draw_and_discard(s, draw);
        g.pass();
    }
    g.play(W, Action::Draw);
    let west = g.decision(W);
    let drawn = west.view().drawn.unwrap();
    assert!(west
        .view()
        .hand
        .iter()
        .any(|v| v.handle == drawn && v.kind == private));
    let add = west
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Added(..))))
        .unwrap()
        .clone();
    let tr = g.play(W, add);
    assert!(tr.events.iter().all(|e| !matches!(
        e.kind,
        EventKind::Paid(_) | EventKind::KongCompleted(_) | EventKind::Drawn(_)
    )));
    assert_eq!(
        g.decision(E).offered,
        Some(OfferedTile {
            from: W,
            kind: Some(m(5)),
            source: ClaimSource::AddedKong
        })
    );
    g
}

#[test]
fn robbing_a_held_five_does_not_reveal_the_draw_or_complete_the_kong() {
    let mut g = rob_window(p(8), p(9));
    let other = rob_window(p(9), p(8));
    g.verify_projections();
    other.verify_projections();
    assert_private_change_invisible(&g.decision(E), &other.decision(E));
    let before = g.game.snapshot();
    assert_eq!(before.phase, Phase::RobKong);
    let pong = &before.seat_states[W.index()].melds;
    assert_eq!(pong[0].kind, MeldKind::Pong);
    g.play(E, Action::Win);
    g.pass();
    let after = g.game.snapshot();
    assert_eq!(after.wall, before.wall);
    assert_eq!(&after.seat_states[W.index()].melds, pong);
    assert!(after.events.iter().any(|e| matches!(
        e.kind,
        EventKind::Won {
            seat: E,
            source: WinSource::RobKong { from: W, .. },
            ..
        }
    )));
    assert!(!after.events.iter().any(|e| matches!(
        e.kind,
        EventKind::KongCompleted(_)
            | EventKind::Paid(Transfer {
                reason: PaymentReason::Kong(_),
                ..
            })
            | EventKind::Drawn(Draw {
                cause: DrawCause::KongReplacement(_),
                ..
            })
    )));
    g.verify_projections();
}

fn multi_window() -> Table {
    let mut g = Table::deal(
        [
            vec![m(5)],
            waiting_on_five(p),
            waiting_on_five(t),
            vec![m(5); 2],
        ],
        &[],
    );
    g.discard(E, m(5));
    g
}

#[test]
fn two_wins_share_one_physical_discard_and_losing_legal_pong_is_free() {
    let mut a = multi_window();
    let before = a.game.snapshot();
    let offer = before.pending_window.unwrap().offer.unwrap();
    let discard = before
        .events
        .iter()
        .find(|e| matches!(e.kind,EventKind::Discarded(Discard{tile,..}) if tile==offer.tile))
        .unwrap();
    let mut b = Table::bind(Game::restore(a.game.snapshot()).unwrap());
    let pong = a.pong(N);
    for (g, order) in [(&mut a, [S, W, N]), (&mut b, [N, W, S])] {
        for seat in order {
            g.play(seat, if seat == N { pong.clone() } else { Action::Win });
        }
    }
    let after = a.game.snapshot();
    assert_eq!(after, b.game.snapshot());
    a.verify_projections();
    let mut wins = vec![];
    let mut payments = vec![];
    for event in &after.events {
        match &event.kind {
            EventKind::Won { seat, source, .. } => {
                assert_eq!(
                    *source,
                    WinSource::Discard {
                        from: E,
                        discard: discard.sequence
                    }
                );
                wins.push(*seat);
            }
            EventKind::Paid(x) => {
                assert_eq!(x.from, Account::Seat(E));
                assert!(!matches!(x.reason, PaymentReason::Violation(_)));
                payments.push(x.to);
            }
            EventKind::Violation(_) => panic!("losing a legal pong is not punishable"),
            _ => {}
        }
    }
    assert_eq!(wins, [S, W]);
    assert_eq!(payments, [Account::Seat(S), Account::Seat(W)]);
    assert_eq!(
        after.seat_states[N.index()].hand,
        before.seat_states[N.index()].hand
    );
    assert!(after.seat_states[E.index()].discards[0].claimed);
}

#[test]
fn retry_repeats_exact_delta_and_fork_rejects_parent_cursor() {
    let mut g = Table::deal([vec![m(1)], vec![], vec![], vec![]], &[p(2)]);
    let first = g.game.visible_since(g.access(E), None).unwrap();
    g.discard(E, m(1));
    g.pass();
    g.draw_and_discard(S, p(2));
    let read = || {
        g.game
            .visible_since(g.access(E), Some(&first.next))
            .unwrap()
    };
    let delta = read();
    assert!(!delta.events.is_empty());
    let frozen = g.decision(E);
    assert_eq!(read(), delta);
    assert_eq!(g.decision(E), frozen);
    assert_eq!([first.events, delta.events].concat(), g.view(E).history);
    assert!(g
        .game
        .visible_since(g.access(E), Some(&delta.next))
        .unwrap()
        .events
        .is_empty());
    let child = Table::bind(g.game.fork(BranchId(1)).unwrap().0);
    assert_eq!(
        child.game.visible_since(child.access(E), Some(&delta.next)),
        Err(EngineError::InvalidCursor)
    );
    assert_eq!(child.decision(E).view(), frozen.view());
    assert_ne!(child.decision(E).key, frozen.key);
    child.verify_projections();
}

#[test]
fn retired_north_is_not_a_missing_fourth_seat() {
    let hubei = hubei_kawuxing().resolve(&[]).unwrap();
    let wall = ring(&hubei, Default::default(), &[]);
    let three = Table::start(hubei, wall);
    let sichuan = sichuan_xuezhan().resolve(&[]).unwrap();
    let exchange = [p(4), p(5), p(6)];
    let wall = ring(
        &sichuan,
        [
            vec![p(4), p(5), p(6), m(5)],
            exchange.to_vec(),
            exchange.to_vec(),
            waiting_on_five(p),
        ],
        &[],
    );
    let mut four = Table::start(sichuan, wall);
    for seat in [E, S, W, N] {
        let hand = four.view(seat).hand;
        four.play(seat, Action::Exchange(exchange.map(|k| handle(&hand, k))));
    }
    for seat in [E, S, W, N] {
        four.play(
            seat,
            Action::ChooseMissingSuit(if seat == E { Suit::Wan } else { Suit::Tiao }),
        );
    }
    four.discard(E, m(5));
    four.play(N, Action::Win);
    four.pass();
    for (g, count) in [(&three, SeatCount::Three), (&four, SeatCount::Four)] {
        g.verify_projections();
        let d = &g.decisions()[0];
        let input = policy(d, DiscardMode::OrderedBySeat);
        assert_eq!(input.rule_features.seat_count, count);
        assert_eq!(input.table.active_seats, [E, S, W]);
        assert_eq!(input.table.scores.len(), count.as_usize());
        assert_eq!(
            d.tree_search_input().scoring_context.active_seats,
            [E, S, W]
        );
        let v = g.view(E);
        assert_eq!(v.table.len(), count.as_usize());
        let retired = v.table.iter().find(|s| !s.active);
        if count == SeatCount::Four {
            let north = retired.unwrap();
            assert_eq!(north.seat, N);
            assert!(north.score.0 > 0);
            assert_eq!(input.table.scores.get(N), Some(&north.score));
            assert!(v
                .history
                .iter()
                .any(|e| matches!(e, VisibleEvent::Public(PublicFact::Won { seat: N, .. }))));
            assert!(v.history.iter().any(|e| matches!(
                e,
                VisibleEvent::Public(PublicFact::Paid(Transfer {
                    to: Account::Seat(N),
                    ..
                }))
            )));
        } else {
            assert!(retired.is_none());
            assert!(input.table.scores.get(N).is_none());
            assert!(v.others.get(N).is_none());
        }
    }
}

#[test]
fn self_draw_ends_sampling_and_does_not_carry_into_the_next_deal() {
    let mut r = rules();
    r.continuation.continuation = ContinuationMode::EndOnFirstWin;
    let wall = ring(
        &r,
        [vec![t(1)], waiting_on_five(p), vec![], vec![]],
        &[m(5)],
    );
    let mut g = Table::start(r, wall);
    g.discard(E, t(1));
    g.pass();
    g.play(S, Action::Draw);
    let last = g.decision(S);
    let draw = last.view().drawn.unwrap();
    assert!(last
        .view()
        .history
        .contains(&VisibleEvent::OwnDraw(TileRef {
            handle: draw,
            kind: m(5)
        })));
    let tr = g.play(S, Action::Win);
    assert!(matches!(tr.status, GameStatus::Finished(_)));
    assert!(g.game.snapshot().pending_window.is_none());
    assert!(g.game.decision(g.access(S), last.key).is_err());
    assert_eq!(g.view(S).phase, Phase::Settlement);
    assert!(g.view(S).history.contains(&VisibleEvent::OwnDraw(TileRef {
        handle: draw,
        kind: m(5)
    })));
    assert!(g.view(E).history.contains(&VisibleEvent::OtherDraw {
        seat: S,
        revealed: None
    }));
    g.verify_projections();
    let mut fresh = Table::deal(
        [vec![m(5), m(5), m(5), m(5), p(1)], vec![], vec![], vec![]],
        &[p(6)],
    );
    assert_eq!(fresh.game.view(g.access(S)), Err(EngineError::AccessDenied));
    fresh.discard(E, p(1));
    let input = fresh.decision(S).tree_search_input();
    assert_eq!(input.drawn, None);
    assert!(!input
        .hand
        .iter()
        .any(|v| v.handle == draw || v.kind == m(5)));
    assert!(!fresh
        .view(S)
        .history
        .iter()
        .any(|e| matches!(e, VisibleEvent::OwnDraw(_))));
    fresh.pass();
    fresh.play(S, Action::Draw);
    let input = fresh.decision(S).tree_search_input();
    assert!(input
        .hand
        .iter()
        .any(|v| Some(v.handle) == input.drawn && v.kind == p(6)));
}

fn access_denied(g: &mut Game, access: &SeatAccess, key: DecisionKey) {
    let before = g.snapshot();
    assert_eq!(
        g.decision(access, key.clone()),
        Err(EngineError::AccessDenied)
    );
    assert_eq!(
        g.classify(access, &key, &Action::Win),
        Err(EngineError::AccessDenied)
    );
    assert_eq!(
        g.submit(
            access,
            Command::Attempt {
                key,
                action: Action::Win
            }
        ),
        Err(EngineError::AccessDenied)
    );
    assert_eq!(before, g.snapshot());
}

#[test]
fn cross_seat_real_and_fabricated_keys_are_indistinguishable() {
    let mut g = multi_window();
    let real = g.decision(W).key;
    let fake = DecisionKey {
        decision: DecisionId(u64::MAX),
        ..real.clone()
    };
    for key in [real, fake] {
        access_denied(&mut g.game, g.seats.get(E).unwrap(), key);
    }
    g.play(W, Action::Win);
}

#[test]
fn bindings_are_scoped_to_the_live_instance() {
    let g = multi_window();
    let snap = g.game.snapshot();
    let position = SavedPosition {
        source: RecordRef {
            game_id: snap.game_id.clone(),
            archive_path: None,
            run_id: None,
        },
        at: snap.cursor,
        snapshot: snap.clone(),
    };
    for mut instance in [
        Game::restore(snap.clone()).unwrap(),
        Game::replay(&g.game.full_record(), snap.cursor).unwrap(),
        g.game.fork(BranchId(8)).unwrap().0,
        Game::resume_from(&position, "new-game".into()).unwrap(),
    ] {
        let old = g.access(W);
        assert_eq!(instance.view(old), Err(EngineError::AccessDenied));
        assert_eq!(
            instance.visible_since(old, None),
            Err(EngineError::AccessDenied)
        );
        let GameStatus::Waiting(keys) = instance.status() else {
            panic!()
        };
        let key = keys.into_iter().find(|k| k.seat == W).unwrap();
        access_denied(&mut instance, old, key.clone());
        let fresh = instance.bind_seats();
        assert_eq!(
            instance
                .decision(fresh.get(W).unwrap(), key)
                .unwrap()
                .view(),
            g.decision(W).view()
        );
    }
}

// East clears 条, three opponents discard their chosen 万, East draws 九筒.
fn river_position(rivers: [TileKind; 3]) -> Table {
    let mut hand: Vec<_> = (1..=8).map(m).collect();
    hand.extend([p(2), p(3), p(4), p(5), p(5), t(1)]);
    let mut r = rules();
    r.setup.require_missing_suit = true;
    let wall = ring(
        &r,
        [hand, vec![], vec![], vec![]],
        &[rivers[0], rivers[1], rivers[2], p(9)],
    );
    let mut g = Table::start(r, wall);
    for seat in [E, S, W, N] {
        g.play(
            seat,
            Action::ChooseMissingSuit(if seat == E { Suit::Tiao } else { Suit::Wan }),
        );
    }
    g.discard(E, t(1));
    g.pass();
    for (s, k) in [S, W, N].into_iter().zip(rivers) {
        g.draw_and_discard(s, k);
        g.pass();
    }
    g.play(E, Action::Draw);
    g
}

#[test]
fn worked_discard_ignores_three_visible_nine_wan() {
    let a = river_position([m(7); 3]);
    let b = river_position([m(9); 3]);
    for (g, count) in [(&a, 0), (&b, 3)] {
        assert_eq!(
            g.view(E)
                .table
                .iter()
                .skip(1)
                .flat_map(|s| &s.discards)
                .filter(|d| d.tile == m(9))
                .count(),
            count
        );
    }
    let bot = TreeSearchBot::new(a.game.ruleset().clone());
    let x = a.decision(E).tree_search_input();
    let y = b.decision(E).tree_search_input();
    assert_eq!(bytes(&x), bytes(&y));
    assert_eq!(x.own.missing_suit, Some(Suit::Tiao));
    assert!(x.melds.is_empty());
    let discard = Action::Discard(handle(&x.hand, p(9)));
    let ranked = bot.evaluate_actions(&x).unwrap();
    assert_eq!(ranked, bot.evaluate_actions(&y).unwrap());
    assert_eq!(ranked[0].action, discard);
    assert_eq!(ranked[0].waits, [m(3), m(6), m(9)]);
    assert_eq!(ranked[0].win_prob, ExactRatio::new(10, 94).unwrap());
    for input in [x, y] {
        assert_eq!(bot.choose(&input).unwrap(), discard);
    }
}

#[test]
fn pooled_policy_cannot_recover_discard_order_or_owners() {
    let a = river_position([m(6), m(7), m(9)]).decision(E);
    let b = river_position([m(9), m(6), m(7)]).decision(E);
    assert_ne!(
        policy(&a, DiscardMode::OrderedBySeat),
        policy(&b, DiscardMode::OrderedBySeat)
    );
    assert_eq!(
        bytes(&policy(&a, DiscardMode::Pooled)),
        bytes(&policy(&b, DiscardMode::Pooled))
    );
}

#[test]
fn pooled_ambiguity_covers_furiten_missed_win_and_incomplete_coverage() {
    let clear = SeatRestrictions::default();
    let empty = TileCounts::new();
    let counts = TileCounts::from_tiles([m(5)]);
    let complete = Coverage::Complete;
    assert!(!check_pooled_ambiguity(&empty, complete, &[m(5)], &clear));
    assert!(check_pooled_ambiguity(
        &empty,
        Coverage::Partial,
        &[m(5)],
        &clear
    ));
    assert!(check_pooled_ambiguity(&counts, complete, &[m(5)], &clear));
    assert!(!check_pooled_ambiguity(&counts, complete, &[p(5)], &clear));
    for own in [
        SeatRestrictions {
            in_furiten: true,
            ..Default::default()
        },
        SeatRestrictions {
            missed_win_pass: true,
            ..Default::default()
        },
    ] {
        assert!(check_pooled_ambiguity(&counts, complete, &[], &own));
    }
}

#[test]
fn pooled_policy_hides_active_furiten_restrictions_and_attempt_ordering() {
    let r = riichi_wrc_2025().resolve(&[]).unwrap();
    let mut base_hand = vec![m(3), m(4), p(2), p(2)];
    base_hand.extend((1..=9).map(p));
    let mut east_a = base_hand.clone();
    east_a.push(m(5));
    let mut east_b = base_hand;
    east_b.push(t(1));
    let draws = [t(2), t(3), t(4), t(5), m(5)];

    let wall_a = ring(&r, [east_a, vec![t(1)], vec![], vec![]], &draws);
    let wall_b = ring(&r, [east_b, vec![m(5)], vec![], vec![]], &draws);
    let mut a = Table::start(r.clone(), wall_a);
    let mut b = Table::start(r, wall_b);

    a.discard(E, m(5));
    a.pass();
    a.draw_and_discard(S, t(1));
    a.pass();

    b.discard(E, t(1));
    b.pass();
    b.draw_and_discard(S, m(5));
    b.pass();

    for g in [&mut a, &mut b] {
        g.draw_and_discard(W, t(3));
        g.pass();
        g.draw_and_discard(N, t(4));
        g.pass();
        g.draw_and_discard(E, t(5));
        g.pass();
        g.draw_and_discard(S, m(5));
    }

    let dec_a = a.decision(E);
    let dec_b = b.decision(E);
    assert!(dec_a.view().own.in_furiten);
    assert!(!dec_b.view().own.in_furiten);

    let direct_a = dec_a.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    let direct_b = dec_b.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    assert_eq!(direct_a.discards, direct_b.discards);
    assert_eq!(direct_a.own, direct_b.own);
    assert_eq!(direct_a.attempts, direct_b.attempts);
    assert_eq!(bytes(&direct_a), bytes(&direct_b));

    let guarded_a = build_policy_input(&dec_a, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    let guarded_b = build_policy_input(&dec_b, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    assert_eq!(guarded_a.discards, guarded_b.discards);
    assert_eq!(guarded_a.own, guarded_b.own);
    assert_eq!(guarded_a.attempts, guarded_b.attempts);
    assert_eq!(bytes(&guarded_a), bytes(&guarded_b));
}

#[test]
fn rearrangement_freezes_the_entire_window_and_only_later_exposes_layout() {
    let mut g = multi_window();
    let frozen = g.decisions();
    let before = g.game.snapshot();
    let revision = before.seat_states[W.index()].layout_revision;
    let tile = g.view(W).layout.rows[0][0];
    let foreign = g.view(E).layout.rows[0][0];
    let command = |revision, edit| Command::Rearrange {
        hand: before.hand,
        branch: before.branch,
        revision,
        edit,
    };
    let split = command(revision, LayoutEdit::Split { after: tile });
    let tr = g.submit(W, split.clone()).unwrap();
    assert_eq!(tr.events.len(), 1);
    assert_eq!(g.decisions(), frozen);
    assert_eq!(g.view(W).layout.rows.len(), 2);
    let after = g.game.snapshot();
    assert_eq!(after.wall, before.wall);
    assert_eq!(after.pending_window, before.pending_window);
    assert_eq!(g.submit(W, split), Err(EngineError::StaleDecision));
    for edit in [
        LayoutEdit::Move {
            tile,
            row: 2,
            gap: 0,
        },
        LayoutEdit::Move {
            tile,
            row: 0,
            gap: 0,
        },
        LayoutEdit::Move {
            tile: foreign,
            row: 0,
            gap: 0,
        },
    ] {
        assert_eq!(
            g.submit(W, command(revision + 1, edit)),
            Err(EngineError::InvalidArgument)
        );
        assert_eq!(g.game.snapshot(), after);
        assert_eq!(g.decisions(), frozen);
    }
    g.pass();
    let next = g.decision(S);
    let ordered = policy(&next, DiscardMode::OrderedBySeat);
    let pooled = policy(&next, DiscardMode::Pooled);
    let ArrangementView::WithMoves { layout, moves } = ordered.others.get(W).unwrap() else {
        panic!()
    };
    assert_eq!(layout.rows.len(), 2);
    assert!(moves
        .iter()
        .any(|x| x.kind == MovementKind::Split && x.seat == W));
    assert_eq!(
        pooled.others.get(W),
        Some(&ArrangementView::LayoutOnly(layout.clone()))
    );
    assert_eq!(
        pooled,
        next.policy_input(DiscardMode::Pooled, ArrangementMode::LayoutOnly)
    );
    let ordered_layout = next.policy_input(DiscardMode::OrderedBySeat, ArrangementMode::LayoutOnly);
    assert_eq!(
        ordered_layout.others.get(W),
        Some(&ArrangementView::LayoutOnly(layout.clone()))
    );
    let DiscardView::OrderedBySeat {
        piles,
        history: Some(events),
    } = &ordered_layout.discards
    else {
        panic!("expected ordered discard history for LayoutOnly");
    };
    assert!(!piles.get(E).unwrap().is_empty());
    assert!(
        !events
            .iter()
            .any(|ev| matches!(ev, VisibleEvent::Arranged(mv) if mv.seat == W)),
        "OrderedBySeat + LayoutOnly must not expose opponent movement events in history"
    );
    assert!(matches!(
        pooled.discards,
        DiscardView::Pooled {
            coverage: Coverage::Complete,
            ..
        }
    ));
}
