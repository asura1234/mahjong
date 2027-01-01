//! Replay executes recorded commands, checking their consequences byte-for-byte
//! at transition boundaries. Seeded deals verify the original shuffle. Fixed
//! imports use the recorded ring and dice without consulting a controller.
pub mod jsonl;
use crate::{
    access::SessionBinding,
    game::{Game, ResultOf, Tile, HAND, VERSION},
};
use mahjong_types::{
    BranchId, BranchMeta, Command, Deal, DecisionId, DrawWalkDirection, EditOrigin, EngineError,
    Event, EventId, EventKind, FullRecord, GameConfig, GameId, GameMeta, GameStatus,
    PendingWindowSnapshot, RecordView, ReplayPoint, SavedPosition, ShuffleSeed, Snapshot,
    StackReadOrder, Transition, WallProcedure, HISTORY_FORMAT_VERSION,
};

fn point(e: &Event) -> ReplayPoint {
    ReplayPoint {
        sequence: e.sequence,
        branch: e.branch,
        hand: e.hand,
    }
}
fn branches(events: &[Event]) -> Vec<BranchMeta> {
    let mut result = vec![BranchMeta {
        branch: BranchId(0),
        parent: None,
        fork_point: None,
    }];
    for e in events {
        if let EventKind::BranchStarted(parent) = e.kind {
            result.push(BranchMeta {
                branch: e.branch,
                parent: Some(parent.branch),
                fork_point: Some(parent),
            });
        }
    }
    result
}
fn original_ring(d: &Deal, w: &WallProcedure) -> ResultOf<Vec<Tile>> {
    let source = &d.wall.wall_order;
    let n = source.len() / 2;
    let start = d.wall.break_index / 2;
    if start >= n || !source.len().is_multiple_of(2) || !d.wall.break_index.is_multiple_of(2) {
        return Err(EngineError::InvalidRecord);
    }
    let mut ring = source.clone();
    for (i, stack) in source.as_chunks::<2>().0.iter().enumerate() {
        let slot = match w.draw_direction {
            DrawWalkDirection::Clockwise => (start + i) % n,
            DrawWalkDirection::CounterClockwise => (start + n - i) % n,
        };
        let lower = usize::from(w.stack_order == StackReadOrder::LowerThenUpper);
        ring[slot * 2] = stack[lower];
        ring[slot * 2 + 1] = stack[1 - lower];
    }
    Ok(ring)
}

impl Game {
    // An unfinished batch is private checkpoint data. Its canonical prefix can
    // be serialized without making the order of network replies authoritative.
    fn checkpoint_events(&self) -> Vec<Event> {
        let mut events = self.events.clone();
        for (e, action, expired) in self.s.window.pending_replies() {
            events.push(Event {
                sequence: EventId(events.len() as u64 + 1),
                branch: self.s.branch,
                hand: HAND,
                cause: Some(e.key.clone()),
                kind: if expired {
                    EventKind::Expired(e.obligation)
                } else {
                    EventKind::Attempted(action.clone())
                },
            });
        }
        events
    }
    fn checkpoint_point(events: &[Event]) -> ReplayPoint {
        #[expect(
            clippy::expect_used,
            reason = "Every checkpoint includes the mandatory HandStarted event"
        )]
        let last = events
            .last()
            .expect("a checkpoint must include HandStarted");
        point(last)
    }

    pub fn full_record(&self) -> FullRecord {
        let mut events = self.checkpoint_events();
        let resume_point = Self::checkpoint_point(&events);
        // Rewinding changes the active cursor only. Snapshots and saved
        // training positions, in contrast, intentionally omit the future.
        events.extend_from_slice(&self.future);
        FullRecord {
            meta: GameMeta {
                format_version: HISTORY_FORMAT_VERSION,
                engine_version: VERSION.into(),
                game_id: self.id.clone(),
                source: self.source,
                view: RecordView::Full,
                ruleset: self.rules.clone(),
                seats: self.roster.clone(),
                sorting: self.sorting.clone(),
                active_branch: self.s.branch,
                branches: branches(&events),
                resume_point,
                last_durable_sequence: EventId(events.len() as u64),
                status: self.status(),
            },
            events,
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        let events = self.checkpoint_events();
        let cursor = Self::checkpoint_point(&events);
        let window = &self.s.window;
        let pending_window = self.s.result.is_none().then(|| PendingWindowSnapshot {
            durable_replies: window.durable_replies.len(),
            offer: window.offer,
            pending_keys: window
                .entries
                .iter()
                .filter(|e| e.reply.is_none())
                .map(|e| (e.key.clone(), e.obligation))
                .collect(),
            submitted_replies: window
                .pending_replies()
                .map(|(e, action, _)| (e.key.seat, action.clone()))
                .collect(),
        });
        Snapshot {
            source: self.source,
            format_version: HISTORY_FORMAT_VERSION,
            engine_version: VERSION.into(),
            game_id: self.id.clone(),
            ruleset: self.rules.clone(),
            branch: self.s.branch,
            hand: HAND,
            phase: self.s.phase,
            dealer: self.dealer,
            turn: self.s.turn,
            starting_seats: self.roster.clone(),
            sorting: self.sorting.clone(),
            seat_states: self.s.seats.clone(),
            deposit_pool: self.s.ledger.pool,
            wall: self.s.wall.snapshot(),
            rng: self.rng.clone(),
            pending_window,
            cursor,
            next_event_id: cursor.sequence.0 + 1,
            next_decision_id: self.s.next_decision,
            next_obligation_id: self.s.next_obligation,
            next_window_id: self.s.next_window,
            next_meld_id: self.s.next_meld,
            events,
        }
    }
    pub fn restore(snapshot: Snapshot) -> ResultOf<Self> {
        let status = match &snapshot.pending_window {
            Some(w) => GameStatus::Waiting(w.pending_keys.iter().map(|(k, _)| k.clone()).collect()),
            None => match snapshot.events.last().map(|e| &e.kind) {
                Some(EventKind::GameEnded(result)) => GameStatus::Finished(result.clone()),
                _ => return Err(EngineError::InvalidRecord),
            },
        };
        let record = FullRecord {
            meta: GameMeta {
                format_version: snapshot.format_version,
                engine_version: snapshot.engine_version.clone(),
                game_id: snapshot.game_id.clone(),
                source: snapshot.source,
                view: RecordView::Full,
                ruleset: snapshot.ruleset.clone(),
                seats: snapshot.starting_seats.clone(),
                sorting: snapshot.sorting.clone(),
                active_branch: snapshot.branch,
                branches: branches(&snapshot.events),
                resume_point: snapshot.cursor,
                last_durable_sequence: snapshot.cursor.sequence,
                status,
            },
            events: snapshot.events.clone(),
        };
        let mut g = Self::replay(&record, snapshot.cursor)?;
        // FullRecord replay treats every reply as published. A private
        // snapshot can also include a suffix that the host has never seen.
        if let Some(window) = &snapshot.pending_window {
            g.s.window.durable_replies.truncate(window.durable_replies);
        }
        if g.snapshot() != snapshot {
            return Err(EngineError::InvalidRecord);
        }
        Ok(g)
    }
    /// Validate even the parts that will be discarded before making a
    /// reusable position. Ordinary restore keeps partial replies and siblings.
    fn training_start(start: &SavedPosition) -> ResultOf<Self> {
        let snap = &start.snapshot;
        if start.source.game_id != snap.game_id
            || snap
                .pending_window
                .as_ref()
                .is_none_or(|w| !w.submitted_replies.is_empty())
        {
            return Err(EngineError::InvalidArgument);
        }
        let game = Self::restore(snap.clone())?;
        let has_siblings = snap.events.iter().any(|e| {
            matches!(e.kind,
            EventKind::BranchStarted(parent) if parent.sequence.0 + 1 != e.sequence.0)
        });
        // A compacted fork still names its position in the original archive.
        if start.at != snap.cursor
            && (has_siblings
                || snap.branch == BranchId(0)
                || start.at.branch != snap.branch
                || start.at.hand != snap.hand
                || start.at.sequence <= snap.cursor.sequence)
        {
            return Err(EngineError::InvalidArgument);
        }
        if has_siblings {
            // Replay the verified commands again without copying the abandoned
            // suffixes. The engine assigns all linked IDs in compact order.
            Self::replay_path(&game.full_record(), snap.cursor, true)
        } else {
            Ok(game)
        }
    }

    pub fn resume_from(start: &SavedPosition, id: GameId) -> ResultOf<Self> {
        if id == start.snapshot.game_id {
            return Err(EngineError::InvalidArgument);
        }
        let mut g = Self::training_start(start)?;
        g.id = id.clone();
        // Rewrite routing addresses, including the replayable prefix. The
        // source identity stays in SavedPosition, never in a live key.
        for e in &mut g.events {
            if let Some(k) = &mut e.cause {
                k.game = id.clone();
            }
        }
        for e in &mut g.s.window.entries {
            e.key.game = id.clone();
        }
        Ok(g)
    }
    pub fn replay(record: &FullRecord, at: ReplayPoint) -> ResultOf<Self> {
        if record.meta.engine_version != VERSION {
            return Err(EngineError::IncompatibleEngine {
                recorded: record.meta.engine_version.clone(),
                expected: VERSION.into(),
            });
        }
        Self::rebuild(record, at).map_err(|_replay_error| EngineError::InvalidRecord)
    }
    fn rebuild(record: &FullRecord, at: ReplayPoint) -> ResultOf<Self> {
        let meta = &record.meta;
        if meta.view != RecordView::Full
            || meta.format_version != HISTORY_FORMAT_VERSION
            || record
                .events
                .iter()
                .enumerate()
                .any(|(i, e)| e.sequence.0 != i as u64 + 1 || e.hand != HAND)
            || meta.branches != branches(&record.events)
            || meta.last_durable_sequence.0 != record.events.len() as u64
        {
            return Err(EngineError::InvalidRecord);
        }
        // Every branch occupies one uninterrupted segment of the global log.
        // Replaying each tail validates siblings as well as any retained future.
        for (i, event) in record.events.iter().enumerate() {
            let next = record.events.get(i + 1);
            if next.is_none_or(|next| next.branch != event.branch) {
                if next.is_some_and(|e| !matches!(e.kind, EventKind::BranchStarted(_))) {
                    return Err(EngineError::InvalidRecord);
                }
                let tail = point(event);
                if tail != at && tail != meta.resume_point {
                    Self::replay_path(record, tail, false)?;
                }
            }
        }
        if at != meta.resume_point {
            Self::replay_path(record, meta.resume_point, false)?;
        }
        Self::replay_path(record, at, false)
    }

    fn replay_path(record: &FullRecord, at: ReplayPoint, compact: bool) -> ResultOf<Self> {
        let meta = &record.meta;
        let end = usize::try_from(at.sequence.0).map_err(|_overflow| EngineError::InvalidRecord)?;
        let events = record.events.get(..end).ok_or(EngineError::InvalidRecord)?;
        if events.last().map(point) != Some(at) {
            return Err(EngineError::InvalidRecord);
        }
        let Some(EventKind::HandStarted(deal)) = events.first().map(|e| &e.kind) else {
            return Err(EngineError::InvalidRecord);
        };
        let c = GameConfig {
            dealer_streak: deal.dealer_streak,
            honba: deal.honba,
            id: meta.game_id.clone(),
            ruleset: meta.ruleset.clone(),
            seats: meta.seats.clone(),
            sorting: meta.sorting.clone(),
            dealer: deal.dealer,
            seed: deal
                .deal_seed
                .as_ref()
                .map_or(ShuffleSeed(0), |seed| seed.seed),
        };
        let (mut g, _) = if deal.deal_seed.is_some() {
            Self::start(c)?
        } else {
            Self::start_with_fixed_dice(
                c,
                original_ring(deal, &meta.ruleset.setup.wall_procedure)?,
                deal.wall.dice_rolls.clone(),
            )?
        };
        g.source = meta.source;
        // Walk backwards through fork points, then verify the selected path
        // forwards. Sibling events retain their original global sequence IDs.
        let mut path = vec![];
        let mut limit = end;
        let mut branch = at.branch;
        while branch != BranchId(0) {
            let i = events[..limit]
                .iter()
                .rposition(|e| e.branch == branch && matches!(e.kind, EventKind::BranchStarted(_)))
                .ok_or(EngineError::InvalidRecord)?;
            let EventKind::BranchStarted(parent) = events[i].kind else {
                return Err(EngineError::InvalidRecord);
            };
            let parent_end = usize::try_from(parent.sequence.0)
                .map_err(|_overflow| EngineError::InvalidRecord)?;
            if parent_end == 0 || parent_end > i || point(&events[parent_end - 1]) != parent {
                return Err(EngineError::InvalidRecord);
            }
            path.push((i, limit, branch, parent));
            branch = parent.branch;
            limit = parent_end;
        }
        if events.get(..g.events.len()) != Some(&g.events) || limit < g.events.len() {
            return Err(EngineError::InvalidRecord);
        }
        g.run_segment(&events[..limit], 0)?;
        for (i, segment_end, segment_branch, parent) in path.into_iter().rev() {
            if g.events.len() as u64 != parent.sequence.0 && !compact {
                return Err(EngineError::InvalidRecord);
            }
            if compact {
                g.branch_at(
                    segment_branch,
                    point(g.events.last().ok_or(EngineError::InvalidRecord)?),
                )?;
            } else {
                g.events.extend_from_slice(&events[g.events.len()..i]);
                g.branch_at(segment_branch, parent)?;
                if g.events.last() != Some(&events[i]) {
                    return Err(EngineError::InvalidRecord);
                }
            }
            let omitted = (i + 1)
                .checked_sub(g.events.len())
                .ok_or(EngineError::InvalidRecord)?;
            g.run_segment(&events[..segment_end], omitted)?;
        }
        if at == meta.resume_point && (meta.active_branch != at.branch || g.status() != meta.status)
        {
            return Err(EngineError::InvalidRecord);
        }
        g.future = record.events[end..].to_vec();
        g.verify_tile_conservation()?;
        g.verify_ledger_conservation()?;
        Ok(g)
    }
    // A nonzero offset is used only when re-numbering commands that have
    // already passed exact replay on the full record.
    fn run_segment(&mut self, events: &[Event], omitted: usize) -> ResultOf<()> {
        let mut next = self.events.len() + omitted;
        while next < events.len() {
            let e = &events[next];
            let key = || e.cause.clone().ok_or(EngineError::InvalidRecord);
            let (p, cmd) = match &e.kind {
                EventKind::Attempted(a) => (
                    key()?.seat,
                    Command::Attempt {
                        key: key()?,
                        action: a.clone(),
                    },
                ),
                EventKind::Expired(ob) => (
                    key()?.seat,
                    Command::Expire {
                        key: key()?,
                        obligation: *ob,
                    },
                ),
                EventKind::Arranged {
                    seat,
                    edit,
                    revision,
                    origin: EditOrigin::Voluntary,
                } if self.rules.seat_count().contains(*seat) => (
                    *seat,
                    Command::Rearrange {
                        hand: HAND,
                        branch: self.s.branch,
                        revision: revision.checked_sub(1).ok_or(EngineError::InvalidRecord)?,
                        edit: *edit,
                    },
                ),
                EventKind::HandStarted(_)
                | EventKind::BranchStarted(_)
                | EventKind::Violation(_)
                | EventKind::Arranged { .. }
                | EventKind::KongCompleted(_)
                | EventKind::KongCandidates { .. }
                | EventKind::FlowerExposed(_)
                | EventKind::PostWinFlipped(_)
                | EventKind::Drawn(_)
                | EventKind::Discarded(_)
                | EventKind::ClaimOpened(_)
                | EventKind::ClaimsResolved(_)
                | EventKind::Melded(_)
                | EventKind::Won { .. }
                | EventKind::Paid(_)
                | EventKind::HandSettled(_)
                | EventKind::GameEnded(_) => return Err(EngineError::InvalidRecord),
            };
            let before = self.events.len();
            self.execute(p, cmd)?;
            let after = self.events.len();
            if after == before {
                self.s.window.durable_replies.push(p);
                next += 1;
                continue;
            }
            if omitted == 0 && events.get(before..after) != Some(&self.events[before..]) {
                return Err(EngineError::InvalidRecord);
            }
            next = after + omitted;
        }
        if next != events.len() || (omitted == 0 && self.checkpoint_events() != events) {
            return Err(EngineError::InvalidRecord);
        }
        Ok(())
    }
    fn branch_at(&mut self, branch: BranchId, parent: ReplayPoint) -> ResultOf<()> {
        if self.s.result.is_some() || self.events.iter().any(|e| e.branch == branch) {
            return Err(EngineError::InvalidArgument);
        }
        self.s.branch = branch;
        self.session = SessionBinding::fresh_runtime();
        self.s.window.durable_replies.clear();
        for e in &mut self.s.window.entries {
            e.key.branch = branch;
            e.key.decision = DecisionId(self.s.next_decision);
            self.s.next_decision += 1;
            e.reply = None;
        }
        self.emit(EventKind::BranchStarted(parent));
        Ok(())
    }
    pub fn fork(&self, branch: BranchId) -> ResultOf<(Self, Transition)> {
        let mut child = Self::restore(self.snapshot())?;
        // Branch from the start of the batch. Preserve even a parent's
        // partially collected replies in its own private history.
        let parent = point(child.events.last().ok_or(EngineError::InvalidRecord)?);
        let committed = child.events.len();
        child.events = child.checkpoint_events();
        child.events.extend_from_slice(&self.future);
        // A replayed log may end inside this batch even without a future.
        // Live replies beyond the host's durable boundary still need appending.
        let start = committed + self.s.window.durable_replies.len() + self.future.len();
        child.branch_at(branch, parent)?;
        let t = child.transition(start);
        Ok((child, t))
    }
}

#[test]
fn restored_fork_appends_only_the_private_suffix_of_a_mixed_exchange() {
    use mahjong_types::SeatId;
    let mut game = crate::claims::test_game(mahjong_rules_presets::sichuan_xuezhan());
    let exchange = |game: &mut Game, seat: SeatId| {
        let entry = &game.s.window.entries[seat.index()];
        let command = Command::Attempt {
            key: entry.key.clone(),
            action: entry.legal[0].clone(),
        };
        assert!(game.execute(seat, command).unwrap().events.is_empty());
    };
    exchange(&mut game, SeatId::NORTH);
    let durable = game.full_record();
    let mut restarted = Game::replay(&durable, durable.meta.resume_point).unwrap();
    exchange(&mut restarted, SeatId::EAST);
    let mut snapshot = restarted.snapshot();
    let pending = snapshot.pending_window.as_ref().unwrap();
    assert_eq!(pending.durable_replies, 1);
    assert_eq!(pending.submitted_replies[0].0, SeatId::NORTH);

    let restored = Game::restore(snapshot.clone()).unwrap();
    let (child, fork) = restored.fork(BranchId(1)).unwrap();
    assert_eq!(fork.events.len(), 2);
    assert_eq!(fork.events[0].cause.as_ref().unwrap().seat, SeatId::EAST);
    assert!(matches!(fork.events[1].kind, EventKind::BranchStarted(_)));
    assert_eq!(
        [durable.events, fork.events].concat(),
        child.full_record().events
    );

    snapshot.pending_window.as_mut().unwrap().durable_replies = 3;
    assert!(matches!(
        Game::restore(snapshot),
        Err(EngineError::InvalidRecord)
    ));
}
