//! Replay executes recorded commands, checking their consequences byte-for-byte
//! at transition boundaries. No controller, clock or new shuffle participates.
pub mod jsonl;
use crate::{
    access::SessionBinding,
    game::{Game, ResultOf, Tile, HAND, VERSION},
};
use mahjong_types::*;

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
        for e in &self.s.window.entries {
            if let Some((action, expired)) = &e.reply {
                events.push(Event {
                    sequence: EventId(events.len() as u64 + 1),
                    branch: self.s.branch,
                    hand: HAND,
                    cause: Some(e.key.clone()),
                    kind: if *expired {
                        EventKind::Expired(e.obligation)
                    } else {
                        EventKind::Attempted(action.clone())
                    },
                });
            }
        }
        events
    }
    pub fn full_record(&self) -> FullRecord {
        let mut events = self.checkpoint_events();
        let resume_point = point(events.last().unwrap());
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
        let cursor = point(events.last().unwrap());
        let window = &self.s.window;
        let pending_window = self.s.result.is_none().then(|| PendingWindowSnapshot {
            offer: window.offer,
            pending_keys: window
                .entries
                .iter()
                .filter(|e| e.reply.is_none())
                .map(|e| (e.key.clone(), e.obligation))
                .collect(),
            submitted_replies: window
                .entries
                .iter()
                .filter_map(|e| e.reply.as_ref().map(|(a, _)| (e.key.seat, a.clone())))
                .collect(),
        });
        Snapshot {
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
                source: GameSource::EngineTest,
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
        let g = Self::replay(&record, snapshot.cursor)?;
        if g.snapshot() != snapshot {
            return Err(EngineError::InvalidRecord);
        }
        Ok(g)
    }
    pub fn resume_from(start: &SavedPosition, id: GameId) -> ResultOf<Self> {
        if id == start.snapshot.game_id
            || start.at != start.snapshot.cursor
            || start.source.game_id != start.snapshot.game_id
            || start.snapshot.pending_window.is_none()
        {
            return Err(EngineError::InvalidArgument);
        }
        let mut g = Self::restore(start.snapshot.clone())?;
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
        Self::rebuild(record, at).map_err(|_| EngineError::InvalidRecord)
    }
    fn rebuild(record: &FullRecord, at: ReplayPoint) -> ResultOf<Self> {
        let meta = &record.meta;
        if meta.view != RecordView::Full
            || meta.engine_version != VERSION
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
        let end = usize::try_from(at.sequence.0).map_err(|_| EngineError::InvalidRecord)?;
        let events = record.events.get(..end).ok_or(EngineError::InvalidRecord)?;
        if events.last().map(point) != Some(at) {
            return Err(EngineError::InvalidRecord);
        }
        let Some(EventKind::HandStarted(deal)) = events.first().map(|e| &e.kind) else {
            return Err(EngineError::InvalidRecord);
        };
        let c = GameConfig {
            id: meta.game_id.clone(),
            ruleset: meta.ruleset.clone(),
            seats: meta.seats.clone(),
            sorting: meta.sorting.clone(),
            dealer: deal.dealer,
            seed: ShuffleSeed(0),
        };
        let (mut g, _) = Self::start_with_fixed_dice(
            c,
            original_ring(deal, &meta.ruleset.setup.wall_procedure)?,
            deal.wall.dice_rolls.clone(),
        )?;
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
                unreachable!()
            };
            if parent.sequence.0 == 0
                || parent.sequence.0 > i as u64
                || point(&events[parent.sequence.0 as usize - 1]) != parent
            {
                return Err(EngineError::InvalidRecord);
            }
            path.push((i, limit, branch, parent));
            branch = parent.branch;
            limit = parent.sequence.0 as usize;
        }
        if events.get(..g.events.len()) != Some(&g.events) || limit < g.events.len() {
            return Err(EngineError::InvalidRecord);
        }
        g.run_segment(&events[..limit])?;
        for (i, limit, branch, parent) in path.into_iter().rev() {
            g.events = events[..i].to_vec();
            g.branch_at(branch, parent)?;
            if g.events.last() != Some(&events[i]) {
                return Err(EngineError::InvalidRecord);
            }
            g.run_segment(&events[..limit])?;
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
    fn run_segment(&mut self, events: &[Event]) -> ResultOf<()> {
        let mut next = self.events.len();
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
                _ => return Err(EngineError::InvalidRecord),
            };
            let before = self.events.len();
            self.execute(p, cmd)?;
            let after = self.events.len();
            if after == before {
                next += 1;
                continue;
            }
            if events.get(before..after) != Some(&self.events[before..]) {
                return Err(EngineError::InvalidRecord);
            }
            next = after;
        }
        if self.checkpoint_events() != events {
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
        child.source = self.source;
        // Branch from the start of the batch. Preserve even a parent's
        // partially collected replies in its own private history.
        let parent = point(child.events.last().unwrap());
        child.events = child.checkpoint_events();
        child.events.extend_from_slice(&self.future);
        let start = child.events.len();
        child.branch_at(branch, parent)?;
        let t = child.transition(start);
        Ok((child, t))
    }
}
