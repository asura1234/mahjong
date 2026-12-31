use mahjong_core::{Game, ReplayJsonl};
use mahjong_rules_core::RulesetExt;
use mahjong_rules_presets::{
    mcr_botzone_136, sichuan::xueliu_continuation_changes, sichuan_xuezhan,
};
use mahjong_types::*;

fn config(ruleset: ResolvedRuleset) -> GameConfig {
    let count = ruleset.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "projection".into(),
        ruleset,
        seats: count
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(0),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: count.seats().map(|seat| (seat, SortPlan::Manual)).collect(),
        seed: ShuffleSeed(71),
        dealer: SeatId::EAST,
    }
}

fn start(ruleset: ResolvedRuleset) -> Game {
    Game::start(config(ruleset)).unwrap().0
}

#[test]
fn registering_a_continuation_override_preserves_the_archived_game_rules() {
    let preset = sichuan_xuezhan();
    let original = preset.resolve(&[]).unwrap();
    let variant = preset.resolve(&xueliu_continuation_changes()).unwrap();
    assert_ne!(original.continuation, variant.continuation);
    let mut catalog = ArchiveCatalog::new();
    catalog.register(original.clone());
    let record = start(original.clone()).full_record();
    let mut line = Vec::new();
    ReplayJsonl::write_game(&mut line, &record, &catalog).unwrap();
    catalog.register(variant);
    let restored = ReplayJsonl::read_game(&mut line.as_slice(), &catalog)
        .unwrap()
        .unwrap();
    assert_eq!(restored.meta.ruleset.continuation, original.continuation);
    assert_eq!(restored, record);
}

#[test]
fn layout_only_omits_opponent_movements_from_ordered_history() {
    let mut game = start(mcr_botzone_136().resolve(&[]).unwrap());
    let access = game.bind_seats();
    let snapshot = game.snapshot();
    let west = &snapshot.seat_states[SeatId::WEST.index()];
    game.submit(
        access.get(SeatId::WEST).unwrap(),
        Command::Rearrange {
            hand: snapshot.hand,
            branch: snapshot.branch,
            revision: west.layout_revision,
            edit: LayoutEdit::Split {
                after: west.layout.rows[0][0],
            },
        },
    )
    .unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!()
    };
    let east = access.get(SeatId::EAST).unwrap();
    let key = keys[0].clone();
    let decision = game.decision(east, key.clone()).unwrap();
    let action = decision
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Discard(_)))
        .unwrap()
        .clone();
    game.submit(east, Command::Attempt { key, action }).unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!()
    };
    let key = keys.into_iter().find(|k| k.seat != SeatId::WEST).unwrap();
    let next = game.decision(access.get(key.seat).unwrap(), key).unwrap();
    let count_moves = |mode| {
        let input = next.policy_input(DiscardMode::OrderedBySeat, mode);
        let DiscardView::OrderedBySeat {
            history: Some(history),
            ..
        } = input.discards
        else {
            panic!()
        };
        history
            .iter()
            .filter(|e| {
                matches!(e, VisibleEvent::Arranged(m)
            if m.seat == SeatId::WEST && m.kind == MovementKind::Split)
            })
            .count()
    };
    assert_eq!(count_moves(ArrangementMode::WithMoves), 1);
    assert_eq!(count_moves(ArrangementMode::Hidden), 0);
    assert_eq!(count_moves(ArrangementMode::LayoutOnly), 0);
}

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
fn p(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}

struct Table(Game, SeatMap<mahjong_core::SeatAccess>);

impl Table {
    fn deal(hands: [Vec<TileKind>; 4]) -> Self {
        let mut rules = sichuan_xuezhan().resolve(&[]).unwrap();
        rules.setup.exchange = None;
        rules.setup.require_missing_suit = false;
        let spec = &mut rules.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let rolls =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let mut stock = mahjong_rules_core::expand_inventory(&rules.setup.tile_inventory);
        let mut slots = vec![None; stock.len()];
        for (seat, hand) in hands.into_iter().enumerate() {
            for (i, kind) in hand.into_iter().enumerate() {
                let slot = if i == 12 {
                    48 + seat
                } else {
                    16 * (i / 4) + 4 * seat + i % 4
                };
                let index = stock.iter().position(|t| t.1 == kind).unwrap();
                slots[slot] = Some(stock.remove(index));
            }
        }
        DeterministicRng::from_seed(ShuffleSeed(71), 0).shuffle(&mut stock);
        let ring = slots
            .into_iter()
            .map(|s| s.unwrap_or_else(|| stock.pop().unwrap()))
            .collect();
        let mut game = Game::start_with_fixed_dice(config(rules), ring, rolls)
            .unwrap()
            .0;
        let access = game.bind_seats();
        Self(game, access)
    }

    fn waiting(&self) -> Vec<DecisionKey> {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!()
        };
        keys
    }

    fn decision(&self, s: SeatId) -> Decision {
        let key = self.waiting().into_iter().find(|k| k.seat == s).unwrap();
        self.0.decision(self.1.get(s).unwrap(), key).unwrap()
    }

    fn play(&mut self, s: SeatId, action: Action) {
        let d = self.decision(s);
        assert!(d.legal_actions().contains(&action));
        self.0
            .submit(
                self.1.get(s).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }

    fn discard(&mut self, s: SeatId, kind: TileKind) {
        if self.decision(s).view().phase == Phase::Draw {
            self.play(s, Action::Draw);
        }
        let d = self.decision(s);
        let handle = d
            .view()
            .hand
            .iter()
            .find(|t| t.kind == kind)
            .unwrap()
            .handle;
        self.play(s, Action::Discard(handle));
    }

    fn pass(&mut self) {
        for k in self.waiting() {
            self.play(k.seat, Action::Pass);
        }
    }
}

fn first_offer(split: bool) -> Table {
    let mut south = vec![m(3), m(4), p(2), p(2)];
    south.extend((1..=9).map(p));
    let mut table = Table::deal([vec![m(5)], south, vec![], vec![]]);
    if split {
        let snap = table.0.snapshot();
        let north = &snap.seat_states[N.index()];
        table
            .0
            .submit(
                table.1.get(N).unwrap(),
                Command::Rearrange {
                    hand: snap.hand,
                    branch: snap.branch,
                    revision: north.layout_revision,
                    edit: LayoutEdit::Split {
                        after: north.layout.rows[0][0],
                    },
                },
            )
            .unwrap();
    }
    table.discard(E, m(5));
    table
}

#[test]
fn pooled_first_discard_stays_separate_while_offered() {
    let mut t = first_offer(false);
    let input = t
        .decision(S)
        .policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    assert_eq!(input.offered.unwrap().kind, Some(m(5)));
    let DiscardView::Pooled { counts, .. } = input.discards else {
        panic!()
    };
    t.pass();
    let after = t
        .decision(S)
        .policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    let DiscardView::Pooled {
        counts: settled, ..
    } = after.discards
    else {
        panic!()
    };
    assert_eq!(settled.get(m(5)), 1);
    assert_eq!(counts.total(), 0);
}

#[test]
fn hidden_arrangements_keep_win_links_in_the_filtered_history() {
    for split in [false, true] {
        let mut t = first_offer(split);
        t.play(S, Action::Win);
        t.pass();
        let input = t
            .decision(W)
            .policy_input(DiscardMode::OrderedBySeat, ArrangementMode::Hidden);
        let DiscardView::OrderedBySeat {
            history: Some(history),
            ..
        } = input.discards
        else {
            panic!()
        };
        let index = history
            .iter()
            .position(|v| {
                matches!(v, VisibleEvent::Public(
            PublicFact::Discarded { seat: E, tile }) if *tile == m(5))
            })
            .unwrap();
        let linked = history
            .iter()
            .find_map(|v| match v {
                VisibleEvent::Public(PublicFact::Won {
                    seat: S,
                    source: WinSource::Discard { discard, .. },
                    ..
                }) => Some(*discard),
                _ => None,
            })
            .unwrap();
        assert_eq!(linked, EventId(index as u64 + 1), "North split: {split}");
    }
}

fn after_two_pongs(south_first: bool) -> Decision {
    let mut t = Table::deal([
        vec![m(1), p(1)],
        vec![m(1), m(1), p(2), p(3)],
        vec![m(2), p(4)],
        vec![m(2), m(2), p(5)],
    ]);
    let first = if south_first { m(1) } else { p(1) };
    let second = if south_first { p(1) } else { m(1) };
    for (seat, tile) in [
        (E, first),
        (S, p(2)),
        (W, m(2)),
        (N, p(5)),
        (E, second),
        (S, p(3)),
        (W, p(4)),
    ] {
        t.discard(seat, tile);
        if tile == m(1) || tile == m(2) {
            let claimant = if seat == E { S } else { N };
            let d = t.decision(claimant);
            let pong = d
                .legal_actions()
                .iter()
                .find(|a| matches!(a, Action::Pong(Some(_))))
                .unwrap();
            t.play(claimant, pong.clone());
        }
        t.pass();
    }
    t.decision(N)
}

#[test]
fn pooled_melds_do_not_encode_the_order_of_claimed_discards() {
    let project =
        |first| after_two_pongs(first).policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    let a = project(true);
    let mut b = project(false);
    let original_ids =
        |input: &PolicyInput| [S, N].map(|s| input.table.melds.get(s).unwrap()[0].id);
    let before = original_ids(&b);
    for seat in [S, N] {
        b.table.melds.get_mut(seat).unwrap()[0].id = a.table.melds.get(seat).unwrap()[0].id;
    }
    assert_eq!(a, b, "all permitted evidence must agree");
    assert_eq!(original_ids(&a), before);
}

#[test]
fn hand_only_meld_does_not_encode_an_opponents_prior_pong() {
    let a = after_two_pongs(true).tree_search_input();
    let mut b = after_two_pongs(false).tree_search_input();
    let before = b.melds[0].id;
    b.melds[0].id = a.melds[0].id;
    assert_eq!(a, b, "all other hand and decision facts must agree");
    assert_eq!(a.melds[0].id, before);
}

#[test]
fn projected_added_kong_reply_targets_the_original_pong() {
    let base = first_offer(false).decision(S);
    let mut view = base.view().clone();
    let melds: Vec<_> = [(MeldId(7), p(8)), (MeldId(3), m(2))]
        .into_iter()
        .map(|(id, tile)| Meld {
            id,
            kind: MeldKind::Pong,
            tiles: vec![tile; 3],
            from: Some(E),
            claimed_tile: Some(tile),
            concealed: false,
        })
        .collect();
    view.table[S.index()].melds = melds
        .iter()
        .map(|m| VisibleMeld {
            id: m.id,
            kind: m.kind,
            tiles: m.tiles.iter().copied().map(Some).collect(),
            from: m.from,
        })
        .collect();
    let original = Action::Kong(Kong::Added(MeldId(7), SeatTileId(20)));
    let d = Decision::new(
        base.key.clone(),
        base.obligation,
        None,
        vec![original.clone()],
        vec![original.clone()],
        view,
        base.rule_features().clone(),
        melds,
        base.tree_search_input().scoring_context,
    );
    let pooled = d.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    let tree = d.tree_search_input();
    assert_eq!(pooled.attempts, tree.legal);
    let Action::Kong(Kong::Added(local, _)) = tree.legal[0] else {
        panic!("expected a promotion")
    };
    assert_eq!(local, MeldId(1));
    assert_eq!(tree.melds[1].id, local);
    assert_eq!(tree.melds[1].tiles, [p(8); 3]);
    assert_eq!(pooled.table.melds.get(S).unwrap()[1].tiles, [Some(p(8)); 3]);
    assert_eq!(
        d.meld_projection().restore(tree.legal[0].clone()),
        Ok(original)
    );
    assert_eq!(
        d.meld_projection()
            .restore(Action::Kong(Kong::Added(MeldId(7), SeatTileId(20)))),
        Err(EngineError::InvalidArgument)
    );
}

#[test]
fn opening_deal_records_dealer_counters_and_full_record_round_trips_private_seed() {
    let mut cfg = config(sichuan_xuezhan().resolve(&[]).unwrap());
    cfg.dealer_streak = 2;
    cfg.honba = 3;
    let (game, _) = Game::start(cfg).unwrap();
    let mut record = game.full_record();
    let EventKind::HandStarted(deal) = &mut record.events[0].kind else {
        panic!("expected deal")
    };
    assert_eq!((deal.dealer_streak, deal.honba), (2, 3));
    let seed = DealSeedRecord {
        seed: ShuffleSeed(99),
        generator_version: "test-version".into(),
        stream_tag: 37,
    };
    deal.deal_seed = Some(seed.clone());
    let restored: FullRecord =
        serde_json::from_slice(&serde_json::to_vec(&record).unwrap()).unwrap();
    assert_eq!(restored.deal_seed(), Some(&seed));
}

#[test]
fn pooled_ji_ping_hu_hides_pass_timing_after_a_pong() {
    let mut rules = mahjong_rules_presets::preset_by_id("guangdong-jipinghu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let spec = &mut rules.setup.wall_procedure.dice;
    spec.break_policy = WallBreakPolicy::SequentialFromIndex;
    let rolls = vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
    let mut stock = mahjong_rules_core::expand_inventory(&rules.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    // South waits on 2m and 5m. Its draw is 7m in both histories.
    for (start, tiles) in [
        (0, vec![m(5), m(8)]),
        (4, vec![p(1), p(2), p(3), p(4)]),
        (8, vec![m(5), m(5), m(9), m(9)]),
        (12, vec![m(1), m(5)]),
        (20, vec![p(5), p(6), p(7), p(8)]),
        (36, vec![p(9), p(2), p(2), m(3)]),
        (49, vec![m(4)]),
        (53, vec![m(7)]),
        (55, vec![m(7)]),
    ] {
        for (index, kind) in tiles.into_iter().enumerate() {
            let pos = stock.iter().position(|t| t.1 == kind).unwrap();
            slots[start + index] = Some(stock.remove(pos));
        }
    }
    DeterministicRng::from_seed(ShuffleSeed(71), 0).shuffle(&mut stock);
    let wall: Vec<_> = slots
        .into_iter()
        .map(|s| s.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let project = |early: bool| {
        let mut game =
            Game::start_with_fixed_dice(config(rules.clone()), wall.clone(), rolls.clone())
                .unwrap()
                .0;
        let seats = game.bind_seats();
        let mut t = Table(game, seats);
        for face in if early { [m(5), m(8)] } else { [m(8), m(5)] } {
            t.discard(E, face);
            if face == m(5) {
                assert!(t.decision(S).legal_actions().contains(&Action::Win));
                let d = t.decision(W);
                let pong = d
                    .legal_actions()
                    .iter()
                    .find(|a| matches!(a, Action::Pong(Some(_))))
                    .unwrap();
                t.play(W, pong.clone());
                t.pass();
            } else {
                t.pass();
                t.discard(S, m(7));
                t.pass();
            }
            t.discard(W, m(9));
            t.pass();
            if face == if early { m(5) } else { m(8) } {
                t.discard(N, m(1));
                t.pass();
            }
        }
        t.discard(N, m(5));
        let d = t.decision(S);
        assert_eq!(d.view().own.missed_win_pass, !early);
        assert_eq!(d.legal_actions().contains(&Action::Win), early);
        d.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden)
    };
    let (mut a, mut b) = (project(true), project(false));
    let early = std::mem::take(&mut a.attempts);
    let late = std::mem::take(&mut b.attempts);
    assert_eq!(a, b, "all other projected evidence must match");
    assert_eq!(
        early, late,
        "attempts disclose whether West called before South drew"
    );
}

#[test]
fn pooled_ji_ping_hu_keeps_win_after_own_pong() {
    let mut rules = mahjong_rules_presets::preset_by_id("guangdong-jipinghu")
        .unwrap()
        .resolve(&[])
        .unwrap();
    let spec = &mut rules.setup.wall_procedure.dice;
    spec.break_policy = WallBreakPolicy::SequentialFromIndex;
    let rolls = vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
    let mut stock = mahjong_rules_core::expand_inventory(&rules.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    // South's own pong clears any pass. West holds the only remaining 5m.
    for (start, tiles) in [
        (0, vec![m(5)]),
        (4, vec![p(1), p(2), p(3), p(4)]),
        (8, vec![m(5)]),
        (20, vec![p(5), p(6), p(8), p(8)]),
        (36, vec![m(3), m(4), m(5), m(5)]),
        (49, vec![m(9)]),
    ] {
        for (index, kind) in tiles.into_iter().enumerate() {
            let pos = stock.iter().position(|t| t.1 == kind).unwrap();
            slots[start + index] = Some(stock.remove(pos));
        }
    }
    DeterministicRng::from_seed(ShuffleSeed(71), 0).shuffle(&mut stock);
    let wall = slots
        .into_iter()
        .map(|s| s.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let mut game = Game::start_with_fixed_dice(config(rules), wall, rolls)
        .unwrap()
        .0;
    let seats = game.bind_seats();
    let mut table = Table(game, seats);
    table.discard(E, m(5));
    let pong = table
        .decision(S)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Pong(Some(_))))
        .unwrap()
        .clone();
    table.play(S, pong);
    table.pass();
    table.discard(S, m(9));
    table.pass();
    table.discard(W, m(5));

    let decision = table.decision(S);
    assert!(decision.legal_actions().contains(&Action::Win));
    assert_eq!(
        decision.pooled_discard_counts(),
        TileCounts::from_tiles([m(9)])
    );
    let pooled = decision.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden);
    assert_eq!(pooled.table.melds.get(S).unwrap()[0].kind, MeldKind::Pong);
    assert!(
        pooled.attempts.contains(&Action::Win),
        "{:?}",
        pooled.attempts
    );
}
