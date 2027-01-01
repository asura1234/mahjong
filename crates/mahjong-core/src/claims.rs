//! Replies are buffered until the entire window can commit in table order.
//! No score, hand or active-seat change is allowed between replies.
use crate::game::Replacement;
use crate::game::{Game, ResultOf, Tile, HAND};
use mahjong_types::{
    Action, BlockReason, ClaimSource, DecisionId, DecisionKey, DeclarationKind, DrawCause,
    EngineError, EventId, EventKind, Kong, KongCandidate, KongRecord, KongReplacementChoice, Meld,
    MeldId, MeldKind, MultiWinPolicy, ObligationId, PendingOffer, Phase, Recovery, Resolution,
    SeatId, SeatSnapshot, SeatTileId, SettlementReason, SettlementRule, TileInventorySpec,
    ViolationPlan, WinInput, WinSource, WindowId,
};

#[derive(Clone)]
pub(crate) struct Entry {
    pub key: DecisionKey,
    pub obligation: ObligationId,
    pub legal: Vec<Action>,
    pub mistakes: Vec<(Action, ViolationPlan)>,
    // A scoring win denied by a rule is distinct from a false win.
    pub blocked_win: Option<BlockReason>,
    pub reply: Option<(Action, bool)>,
}
#[derive(Default, Clone)]
pub(crate) struct Window {
    pub entries: Vec<Entry>,
    pub offer: Option<PendingOffer>,
    pub event: Option<EventId>,
    pub simultaneous: bool,
    pub before_edits: Option<(Vec<SeatSnapshot>, Vec<usize>)>,
    /// Pending replies already written to the host log, in durable order.
    pub durable_replies: Vec<SeatId>,
    concealed: Option<[SeatTileId; 3]>,
}
impl Window {
    /// Keep the host's prefix intact and order only unpublished replies by seat.
    pub(crate) fn pending_replies(&self) -> impl Iterator<Item = (&Entry, &Action, bool)> {
        let mut replies: Vec<_> = self
            .entries
            .iter()
            .filter_map(|e| {
                let (action, expired) = e.reply.as_ref()?;
                Some((e, action, *expired))
            })
            .collect();
        replies.sort_by_key(|(e, _, _)| {
            self.durable_replies
                .iter()
                .position(|&p| p == e.key.seat)
                .unwrap_or(usize::MAX)
        });
        replies.into_iter()
    }
}
impl Game {
    pub(crate) fn lookup(&self, key: &DecisionKey) -> ResultOf<&Entry> {
        if key.game != self.id || key.branch != self.s.branch || key.hand != HAND {
            return Err(EngineError::StaleDecision);
        }
        if let Some(e) = self.s.window.entries.iter().find(|e| e.key == *key) {
            return if e.reply.is_some() {
                Err(EngineError::DuplicateReply)
            } else {
                Ok(e)
            };
        }
        if self
            .events
            .iter()
            .rev()
            .any(|e| e.cause.as_ref() == Some(key))
        {
            return Err(EngineError::DuplicateReply);
        }
        Err(EngineError::StaleDecision)
    }
    fn issue(&mut self, p: SeatId, window: WindowId, obligation: ObligationId) -> ResultOf<()> {
        let key = DecisionKey {
            game: self.id.clone(),
            hand: HAND,
            branch: self.s.branch,
            seat: p,
            window,
            decision: DecisionId(self.s.next_decision),
        };
        self.s.next_decision += 1;
        let mut e = Entry {
            key,
            obligation,
            legal: vec![],
            mistakes: vec![],
            blocked_win: None,
            reply: None,
        };
        self.enumerate(&mut e);
        if e.legal.is_empty() {
            return Err(EngineError::NoProgress);
        }
        self.s.window.entries.push(e);
        Ok(())
    }
    pub(crate) fn open_window(
        &mut self,
        phase: Phase,
        turn: Option<SeatId>,
        players: Vec<SeatId>,
        offer: Option<PendingOffer>,
    ) -> ResultOf<()> {
        if players.is_empty() {
            return Err(EngineError::NoProgress);
        }
        let window = WindowId(self.s.next_window);
        self.s.next_window += 1;
        self.s.phase = phase;
        self.s.turn = turn;
        let event = offer.map(|o| self.emit(EventKind::ClaimOpened(o)));
        self.s.window = Window {
            simultaneous: phase == Phase::Setup || offer.is_some(),
            offer,
            event,
            ..Window::default()
        };
        for p in players {
            let ob = ObligationId(self.s.next_obligation);
            self.s.next_obligation += 1;
            self.issue(p, window, ob)?;
        }
        Ok(())
    }
    pub(crate) fn retry(&mut self, p: SeatId, ob: ObligationId) -> ResultOf<()> {
        let window = self.s.window.entries[0].key.window;
        self.s.window = Window::default();
        self.issue(p, window, ob)
    }
    pub(crate) fn offer(
        &mut self,
        from: SeatId,
        (tile, kind): Tile,
        source: ClaimSource,
        original_meld: Option<MeldId>,
    ) -> ResultOf<()> {
        let offer = PendingOffer {
            window: WindowId(self.s.next_window),
            tile,
            kind,
            source,
            from,
            original_meld,
        };
        let phase = if matches!(source, ClaimSource::AddedKong | ClaimSource::ConcealedKong) {
            Phase::RobKong
        } else {
            Phase::DiscardClaims
        };
        self.open_window(phase, None, self.ordered(from), Some(offer))
    }
    pub(crate) fn collect(
        &mut self,
        key: DecisionKey,
        action: Action,
        expired: bool,
    ) -> ResultOf<()> {
        let entries = &mut self.s.window.entries;
        entries
            .iter_mut()
            .find(|e| e.key == key)
            .ok_or(EngineError::StaleDecision)?
            .reply = Some((action, expired));
        if entries.iter().any(|e| e.reply.is_none()) {
            return Ok(());
        }
        let entries = std::mem::take(entries);
        let mut answers = Vec::new();
        let mut fines = Vec::new();
        for e in &entries {
            let (a, was_expired) = e.reply.as_ref().ok_or(EngineError::InvalidRecord)?;
            self.cause = Some(e.key.clone());
            self.emit(if *was_expired {
                EventKind::Expired(e.obligation)
            } else {
                EventKind::Attempted(a.clone())
            });
            if let Some((_, v)) = e.mistakes.iter().find(|(b, _)| a == b) {
                fines.push((e.key.clone(), e.obligation, v.clone()));
                answers.push((e.key.seat, Action::Pass));
            } else {
                answers.push((e.key.seat, a.clone()));
            }
        }
        self.cause = None;
        if self.s.flower_offer.is_some() {
            return self.finish_flower(answers[0].0, answers.remove(0).1);
        }
        if let Some(Replacement::Candidates { actor, .. }) = self.s.replacement {
            return self.resolve_candidates(actor, answers);
        }
        let Some(o) = self.s.window.offer else {
            return self.finish_setup(answers);
        };
        let mut wins = answers
            .iter()
            .filter(|(_, a)| *a == Action::Win)
            .map(|(p, _)| *p)
            .collect::<Vec<_>>();
        wins.truncate(match self.rules.actions.priority.multi_win {
            MultiWinPolicy::SingleClosest => 1,
            MultiWinPolicy::DoubleOnly => 2,
            MultiWinPolicy::MultiRonAllowed => usize::MAX,
        });
        let call = Self::priority_call(&answers);
        self.record_passes(&entries, &answers, o);
        let resolution = if !wins.is_empty() {
            Resolution::Wins(wins.clone())
        } else if let Some((i, m)) = call {
            Resolution::Meld(answers[i].0, m)
        } else {
            Resolution::Unclaimed
        };
        self.emit(EventKind::ClaimsResolved(resolution.clone()));
        self.resolve_discard(o, &resolution, &wins)?;
        let mut replacement = None;
        if !wins.is_empty() {
            let inputs = wins
                .iter()
                .map(|p| self.win_input(*p, false).ok_or(EngineError::InvalidRecord))
                .collect::<ResultOf<_>>()?;
            self.release_jing(o.from, o.tile);
            for &winner in &wins {
                self.acquire_jing(winner, (o.tile, o.kind), Some(o.from));
            }
            self.book_wins(inputs)?;
            self.keep_win_tile(&wins, (o.tile, o.kind));
        } else if let Some((i, m)) = call {
            self.cause = Some(entries[i].key.clone());
            replacement = self.apply_call(o, &answers[i], m)?;
        } else if self.s.phase == Phase::RobKong {
            let mut tiles = vec![(o.tile, o.kind)];
            let m = if let Some(hs) = self.s.window.concealed {
                for h in hs {
                    tiles.push(self.take(o.from, h)?);
                }
                MeldKind::ConcealedKong
            } else {
                MeldKind::AddedKong
            };
            replacement = Some((
                o.from,
                self.complete_kong(o.from, m, tiles, None, o.original_meld)?,
            ));
        }
        let mut end = false;
        for (offender_key, ob, v) in fines {
            let p = offender_key.seat;
            self.cause = Some(offender_key);
            end |= v.recovery == Recovery::EndHand;
            self.violation(p, ob, v, &wins)?;
        }
        self.cause = None;
        self.s.window = Window::default();
        if end {
            self.record_winners(&wins);
            return self.finish(SettlementReason::ViolationEndHand);
        }
        if !wins.is_empty() {
            return self.after_wins(o.from, &wins);
        }
        if let Some((p, id)) = replacement {
            return self.replace_kong(p, id);
        }
        if let Some((i, _)) = call {
            if let Action::Declare(d) = &answers[i].1 {
                self.cause = Some(entries[i].key.clone());
                self.s.edited = false;
                return self.discard(
                    answers[i].0,
                    d.discard.ok_or(EngineError::InvalidArgument)?,
                    Some(d.kind),
                );
            }
            return self.discard_due(answers[i].0);
        }
        self.next_turn(o.from)
    }

    fn priority_call(answers: &[(SeatId, Action)]) -> Option<(usize, MeldKind)> {
        let declaration = answers.iter().enumerate().find_map(|(i, (_, a))| {
            if let Action::Declare(d) = a {
                return Some((
                    i,
                    if d.kind == DeclarationKind::ChiTing {
                        MeldKind::Chi
                    } else {
                        MeldKind::Pong
                    },
                ));
            }
            None
        });

        if declaration.is_some() {
            return declaration;
        }
        let mut chi = None;
        for (i, (_, action)) in answers.iter().enumerate() {
            if matches!(action, Action::Kong(Kong::Open(_))) {
                return Some((i, MeldKind::OpenKong));
            }
            if matches!(action, Action::Pong(Some(_))) {
                return Some((i, MeldKind::Pong));
            }
            if matches!(action, Action::Chi(Some(_))) && chi.is_none() {
                chi = Some((i, MeldKind::Chi));
            }
        }
        chi
    }

    fn record_passes(&mut self, entries: &[Entry], answers: &[(SeatId, Action)], o: PendingOffer) {
        for (e, (p, a)) in entries.iter().zip(answers) {
            let shape_pass = self.rules.actions.priority.furiten_blocks_discard_win
                && !e.legal.contains(&Action::Win)
                && self
                    .waits(*p, None)
                    .iter()
                    .any(|k| k.base_kind() == o.kind.base_kind());
            if (e.legal.contains(&Action::Win) || shape_pass) && *a != Action::Win {
                let priority = &self.rules.actions.priority;
                let graded = self.rules.setup.require_missing_suit
                    || self.rules.setup.tile_inventory == TileInventorySpec::Kaxing84;
                if priority.missed_win_pass_blocks_until_next_turn
                    || priority.furiten_blocks_discard_win
                    || graded
                {
                    if self
                        .rules
                        .payments
                        .settlement_rules
                        .iter()
                        .any(|r| matches!(r, SettlementRule::JiPingHuCap { .. }))
                    {
                        let mut faces = self.s.passed_win.remove(*p).unwrap_or_default();
                        faces.push(o.kind.base_kind());
                        self.s.passed_win.insert(*p, faces);
                    }
                    if graded {
                        if let Some(score) =
                            self.win_input(*p, false).and_then(|i| self.score(&i).ok())
                        {
                            self.s.missed_value.insert(*p, score.native_gain);
                        }
                    }
                    self.seat_mut(*p).restrictions.missed_win_pass = true;
                }
            }
            if *a == Action::Pass && e.legal.iter().any(|v| matches!(v, Action::Pong(_))) {
                let mut passed = self.s.passed_pong.remove(*p).unwrap_or_default();
                passed.push(o.kind.base_kind());
                self.s.passed_pong.insert(*p, passed);
            }
        }
    }

    fn resolve_discard(
        &mut self,
        o: PendingOffer,
        resolution: &Resolution,
        wins: &[SeatId],
    ) -> ResultOf<()> {
        if let ClaimSource::Declaration(kind) = o.source {
            let d = self.declaration(kind)?;
            if !wins.is_empty() && d.refund_deposit_on_ron {
                self.deposit(o.from, &d, true)?;
                self.seat_mut(o.from)
                    .restrictions
                    .declared
                    .retain(|v| *v != kind);
            } else {
                self.seat_mut(o.from).restrictions.riichi_locked = d.locks_hand && wins.is_empty();
                if kind == DeclarationKind::Riichi && wins.is_empty() {
                    self.s.ippatsu.insert(o.from);
                    if !self.s.interrupted && self.seat(o.from).discards.len() == 1 {
                        self.s.double_riichi.insert(o.from);
                    }
                }
                if kind == DeclarationKind::BaoTing && wins.is_empty() {
                    self.jj_declare(o.from)?;
                }
                if kind == DeclarationKind::LiangDao && wins.is_empty() {
                    self.s.first_liang_dao.get_or_insert(o.from);
                }
            }
        }
        if self.s.phase == Phase::DiscardClaims {
            if *resolution == Resolution::Unclaimed {
                self.s.river.insert(o.tile);
            } else {
                self.seat_mut(o.from)
                    .discards
                    .last_mut()
                    .ok_or(EngineError::InvalidRecord)?
                    .claimed = true;
            }
        }

        Ok(())
    }

    fn apply_call(
        &mut self,
        o: PendingOffer,
        (p, a): &(SeatId, Action),
        m: MeldKind,
    ) -> ResultOf<Option<(SeatId, EventId)>> {
        self.interrupt(*p);
        self.clear_passes(*p, false);
        self.s.linked = None;
        self.s.last_draw = None;
        self.s.chained = false;
        let handles = match a {
            Action::Kong(Kong::Open(h)) => h.to_vec(),
            Action::Pong(Some(h)) | Action::Chi(Some(h)) => h.to_vec(),
            Action::Declare(d) => d.exposed_tiles.clone(),

            Action::Kong(
                Kong::Added(..) | Kong::Concealed(_) | Kong::SpecialSingle(_) | Kong::Unspecified,
            )
            | Action::Chi(None)
            | Action::Pong(None)
            | Action::Exchange(_)
            | Action::ChooseMissingSuit(_)
            | Action::Draw
            | Action::ExposeFlower(_)
            | Action::ExtractBonus(_)
            | Action::Discard(_)
            | Action::ChooseKongReplacement(_)
            | Action::WinKongCandidate(_)
            | Action::Win
            | Action::FlowerWin
            | Action::OpeningWin
            | Action::Pass
            | Action::Riichi(_)
            | Action::Arrange(_)
            | Action::EndTurn => return Err(EngineError::InvalidArgument),
        };
        let mut tiles = handles
            .into_iter()
            .map(|h| self.take(*p, h))
            .collect::<ResultOf<Vec<_>>>()?;
        self.acquire_jing(*p, (o.tile, o.kind), Some(o.from));
        tiles.push((o.tile, o.kind));
        if m == MeldKind::OpenKong {
            return Ok(Some((
                *p,
                self.complete_kong(*p, m, tiles, Some(o.from), None)?,
            )));
        }
        let id = self.meld_id();
        let meld = Meld {
            id,
            kind: m,
            tiles: tiles.iter().map(|t| t.1).collect(),
            claimed_tile: Some(o.kind),
            from: Some(o.from),
            concealed: false,
        };
        self.s.meld_tiles.insert(id, tiles);
        self.seat_mut(*p).melds.push(meld.clone());
        self.emit(EventKind::Melded(meld));
        self.jj_meld(*p, o.from, m, o.kind)?;
        self.s.after_call = Some(m);
        if self.rules.actions.priority.post_chi_same_tile_forbidden {
            self.seat_mut(*p).restrictions.post_chi_forbidden = Some(o.kind);
        }

        Ok(None)
    }
    fn meld_id(&mut self) -> MeldId {
        let id = MeldId(self.s.next_meld);
        self.s.next_meld += 1;
        id
    }
    pub(crate) fn kong(&mut self, p: SeatId, k: Kong) -> ResultOf<()> {
        let priority = self.rules.actions.priority.clone();
        let (kind, tiles, old) = match k {
            Kong::Added(id, h) => {
                let tile = self.take(p, h)?;
                self.seat_mut(p).drawn = None;
                if priority.allow_rob_added_kong {
                    return self.offer(p, tile, ClaimSource::AddedKong, Some(id));
                }
                (MeldKind::AddedKong, vec![tile], Some(id))
            }
            Kong::Concealed([a, b, c, d]) if priority.allow_rob_concealed_kong => {
                let tile = self.take(p, d)?;
                self.seat_mut(p).drawn = None;
                self.offer(p, tile, ClaimSource::ConcealedKong, None)?;
                self.s.window.concealed = Some([a, b, c]);
                return Ok(());
            }
            Kong::Concealed(hs) => (
                MeldKind::ConcealedKong,
                hs.into_iter()
                    .map(|h| self.take(p, h))
                    .collect::<ResultOf<_>>()?,
                None,
            ),
            Kong::SpecialSingle(h) => (MeldKind::SpecialSingleKong, vec![self.take(p, h)?], None),
            Kong::Unspecified | Kong::Open(_) => return Err(EngineError::InvalidArgument),
        };
        let id = self.complete_kong(p, kind, tiles, None, old)?;
        self.replace_kong(p, id)
    }
    fn replace_kong(&mut self, p: SeatId, kong: EventId) -> ResultOf<()> {
        if self.rules.actions.priority.allow_two_tile_kong_replacement
            && self.remaining() >= 2
            && !self.waits(p, None).is_empty()
        {
            self.s.replacement = Some(Replacement::Choose(kong));
            return self.open_window(Phase::Draw, Some(p), vec![p], None);
        }
        self.draw(p, DrawCause::KongReplacement(kong))
    }
    pub(crate) fn choose_replacement(
        &mut self,
        p: SeatId,
        choice: KongReplacementChoice,
    ) -> ResultOf<()> {
        let Some(Replacement::Choose(kong)) = self.s.replacement.take() else {
            return Err(EngineError::InvalidRecord);
        };
        if choice == KongReplacementChoice::Single {
            return self.draw(p, DrawCause::KongReplacement(kong));
        }
        let mut draw = || {
            self.s
                .wall
                .draw_replacement()
                .ok_or(EngineError::InvalidRecord)
        };
        let tiles = [draw()?, draw()?];
        let event = self.emit(EventKind::KongCandidates {
            seat: p,
            kong_event_id: kong,
            candidates: tiles,
        });
        // The public pair has one physical owner throughout both decision windows.
        self.s.win_area.extend(tiles);
        self.s.replacement = Some(Replacement::Candidates {
            actor: p,
            kong,
            event,
            tiles,
        });
        self.open_window(Phase::Draw, Some(p), vec![p], None)?;
        self.s.window.simultaneous = true;
        Ok(())
    }
    pub(crate) fn candidate_input(&self, p: SeatId, which: KongCandidate) -> Option<WinInput> {
        let Replacement::Candidates {
            actor,
            kong,
            event,
            tiles,
        } = self.s.replacement?
        else {
            return None;
        };
        let source = if p == actor {
            WinSource::SelfDraw {
                draw: event,
                cause: DrawCause::KongReplacement(kong),
            }
        } else {
            WinSource::Discard {
                discard: event,
                from: actor,
            }
        };
        let tile = tiles[usize::from(which == KongCandidate::Second)].1;
        Some(self.scoring_input(p, source, tile, None))
    }
    fn resolve_candidates(
        &mut self,
        actor: SeatId,
        answers: Vec<(SeatId, Action)>,
    ) -> ResultOf<()> {
        let mut inputs = vec![];
        for (p, action) in answers {
            if let Action::WinKongCandidate(which) = action {
                inputs.push(
                    self.candidate_input(p, which)
                        .ok_or(EngineError::InvalidRecord)?,
                );
            }
        }
        if inputs.is_empty() && self.s.phase == Phase::Draw {
            self.open_window(Phase::DiscardClaims, None, self.ordered(actor), None)?;
            self.s.window.simultaneous = true;
            return Ok(());
        }
        self.s.replacement = None;
        let wins = inputs.iter().map(|i| i.context.winner).collect::<Vec<_>>();
        if wins.is_empty() {
            self.seat_mut(actor).restrictions.riichi_locked = true;
            return self.next_turn(actor);
        }
        self.book_wins(inputs)?;
        self.after_wins(actor, &wins)
    }
    pub(crate) fn complete_kong(
        &mut self,
        p: SeatId,
        kind: MeldKind,
        mut tiles: Vec<Tile>,
        mut from: Option<SeatId>,
        old: Option<MeldId>,
    ) -> ResultOf<EventId> {
        self.interrupt(p);
        self.seat_mut(p).drawn = None;
        let id = if let Some(id) = old {
            let mut prev = self
                .s
                .meld_tiles
                .remove(&id)
                .ok_or(EngineError::InvalidRecord)?;
            prev.append(&mut tiles);
            tiles = prev;
            let seat = self.seat_mut(p);
            let idx = seat
                .melds
                .iter()
                .position(|m| m.id == id)
                .ok_or(EngineError::InvalidRecord)?;
            from = seat.melds.remove(idx).from;
            id
        } else {
            self.meld_id()
        };
        let meld = Meld {
            id,
            kind,
            tiles: tiles.iter().map(|t| t.1).collect(),
            claimed_tile: from.map(|_| tiles[if kind == MeldKind::OpenKong { 3 } else { 2 }].1),
            from,
            concealed: kind == MeldKind::ConcealedKong,
        };
        self.seat_mut(p).melds.push(meld);
        self.s.meld_tiles.insert(id, tiles.clone());
        let event = self.emit(EventKind::KongCompleted(KongRecord {
            seat: p,
            meld_id: id,
            kind,
            tiles,
            from,
        }));
        self.s.chained = self.s.linked.is_some();
        self.s.linked = Some(event);
        self.s.wall.reveal_next_kan_dora();
        self.pay_kong(p, event, kind, from)?;
        Ok(event)
    }
}

#[cfg(test)]
pub(crate) fn test_game(preset: mahjong_types::Ruleset) -> Game {
    use mahjong_rules_core::RulesetExt;
    use mahjong_types::{GameConfig, NativeScore, ShuffleSeed, SortPlan, StartingSeat};
    let ruleset = preset.resolve(&[]).unwrap();
    let seats = ruleset.seat_count();
    Game::start(GameConfig {
        id: "window".into(),
        ruleset,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(23),
        dealer_streak: 0,
        honba: 0,
        seats: seats
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: seats.seats().map(|p| (p, SortPlan::Manual)).collect(),
    })
    .unwrap()
    .0
}
