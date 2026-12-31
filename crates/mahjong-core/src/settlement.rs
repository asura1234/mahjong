//! Every payment, reversal and deposit is an append-only, two-account transfer.
use crate::{
    claims::Window,
    game::{Game, ResultOf, Tile},
};
use mahjong_rules_core::{compute_win_transfers, score_win};
use mahjong_types::*;
use std::collections::{BTreeMap, BTreeSet};
use Account::{DepositPool, Seat};

#[derive(Clone)]
pub(crate) struct Ledger {
    pub pool: NativeAmount,
    native: SeatMap<ExactRatio>,
    beans: SeatMap<ExactRatio>,
    pool_beans: ExactRatio,
    paid: Vec<Transfer>,
    jing: BTreeMap<SeatId, Vec<(PhysicalTileId, i128, Option<SeatId>)>>,
    // Only undisposed receipts are refundable.
    receipts: BTreeMap<EventId, Vec<Transfer>>,
}
impl Ledger {
    pub(crate) fn new(n: SeatCount) -> Self {
        Self {
            pool: NativeAmount::ZERO,
            native: n.seats().map(|p| (p, ExactRatio::ZERO)).collect(),
            beans: n.seats().map(|p| (p, ExactRatio::ZERO)).collect(),
            pool_beans: ExactRatio::ZERO,
            paid: vec![],
            jing: BTreeMap::new(),
            receipts: BTreeMap::new(),
        }
    }
}
impl Game {
    fn post(&mut self, t: Transfer) -> ResultOf<()> {
        if t.from == t.to || t.native.is_negative() || t.beans.is_negative() {
            return Err(EngineError::InvalidConfig);
        }
        let ledger = &mut self.s.ledger;
        let mut pool = ExactRatio::from(ledger.pool);
        for (account, credit) in [(t.from, false), (t.to, true)] {
            let (points, beans) = match account {
                Seat(p) => (
                    ledger.native.get_mut(p).ok_or(EngineError::InvalidConfig)?,
                    ledger.beans.get_mut(p).ok_or(EngineError::InvalidConfig)?,
                ),
                DepositPool => (&mut pool, &mut ledger.pool_beans),
            };
            let apply = |balance: ExactRatio, value| {
                if credit {
                    balance.checked_add(value)
                } else {
                    balance.checked_sub(value)
                }
                .map_err(|_| EngineError::InvalidConfig)
            };
            *points = apply(*points, t.native)?;
            *beans = apply(*beans, t.beans)?;
        }
        if pool.is_negative() || pool.den() != 1 {
            return Err(EngineError::InvalidConfig);
        }
        ledger.pool = NativeAmount(pool.num());
        // NativeScore is an integer display. Distribute whole points by largest
        // remainder in seat order, always recomputing from exact cumulative deltas.
        let mut fractions = Vec::new();
        let mut left = -pool.num();
        for player in &self.roster {
            let p = player.seat;
            let delta = *ledger.native.get(p).ok_or(EngineError::InvalidConfig)?;
            let floor = delta.num().div_euclid(delta.den());
            left = left.checked_sub(floor).ok_or(EngineError::InvalidConfig)?;
            self.s.seats[p.index()].score.0 = player
                .starting_score
                .0
                .checked_add(floor)
                .ok_or(EngineError::InvalidConfig)?;
            if delta.den() != 1 {
                let part = ExactRatio::new(delta.num().rem_euclid(delta.den()), delta.den())
                    .map_err(|_| EngineError::InvalidConfig)?;
                fractions.push((std::cmp::Reverse(part), p));
            }
        }
        fractions.sort();
        for (_, p) in fractions.into_iter().take(left as usize) {
            let points = &mut self.s.seats[p.index()].score.0;
            *points = points.checked_add(1).ok_or(EngineError::InvalidConfig)?;
        }
        self.s.ledger.paid.push(t.clone());
        self.emit(EventKind::Paid(t));
        Ok(())
    }
    fn pay(
        &mut self,
        from: Account,
        to: Account,
        native: NativeAmount,
        reason: PaymentReason,
    ) -> ResultOf<()> {
        if native.is_zero() {
            return Ok(());
        }
        let beans = self
            .rules
            .reference_rate
            .checked_mul(ExactRatio::from_int(native.0))
            .map_err(|_| EngineError::InvalidConfig)?;
        self.post(Transfer {
            from,
            to,
            native: native.into(),
            beans,
            reason,
        })
    }
    fn split(
        &mut self,
        from: Account,
        to: &[Account],
        native: ExactRatio,
        beans: ExactRatio,
        reason: PaymentReason,
    ) -> ResultOf<()> {
        if to.is_empty() {
            return Ok(());
        }
        let n = to.len() as i128;
        let share = beans
            .checked_div(ExactRatio::from_int(n))
            .map_err(|_| EngineError::InvalidConfig)?;
        let points = native
            .checked_div(ExactRatio::from_int(n))
            .map_err(|_| EngineError::InvalidConfig)?;
        for &recipient in to {
            self.post(Transfer {
                from,
                to: recipient,
                native: points,
                beans: share,
                reason: reason.clone(),
            })?;
        }
        Ok(())
    }
    pub(crate) fn violation(
        &mut self,
        p: SeatId,
        obligation: ObligationId,
        plan: ViolationPlan,
        wins: &[SeatId],
    ) -> ResultOf<()> {
        self.emit(EventKind::Violation(Violation {
            offender: p,
            plan: plan.clone(),
            obligation,
        }));
        let from = match plan.penalty.payer {
            Payer::Actor => Seat(p),
            Payer::Seat(s) => Seat(s),
            Payer::DepositPool => DepositPool,
        };
        let to = match plan.penalty.recipients {
            Recipients::OtherStartingSeats => self
                .rules
                .seat_count()
                .seats()
                .filter(|s| *s != p)
                .map(Seat)
                .collect(),
            Recipients::OtherActiveSeats => self
                .active()
                .into_iter()
                .filter(|s| *s != p)
                .map(Seat)
                .collect(),
            Recipients::Winners => wins.iter().copied().map(Seat).collect(),
            Recipients::Seat(s) => vec![Seat(s)],
            Recipients::DepositPool => vec![DepositPool],
        };
        let count = to.len() as i128;
        let (native, beans) = match plan.penalty.amount {
            AmountFormula::EachBeans(b) | AmountFormula::TotalBeans(b) => {
                let b = if matches!(plan.penalty.amount, AmountFormula::EachBeans(_)) {
                    b.checked_mul(ExactRatio::from_int(count))
                        .map_err(|_| EngineError::InvalidConfig)?
                } else {
                    b
                };
                let points = b
                    .checked_div(self.rules.reference_rate)
                    .map_err(|_| EngineError::InvalidConfig)?;
                (points, b)
            }
            AmountFormula::EachNative(n) | AmountFormula::TotalNative(n) => {
                let n = if matches!(plan.penalty.amount, AmountFormula::EachNative(_)) {
                    NativeAmount(n.0.checked_mul(count).ok_or(EngineError::InvalidConfig)?)
                } else {
                    n
                };
                (n.into(), self.rules.native_to_beans(n))
            }
        };
        self.split(
            from,
            &to,
            native,
            beans,
            PaymentReason::Violation(plan.code),
        )
    }
    pub(crate) fn deposit(
        &mut self,
        p: SeatId,
        d: &DeclarationConfig,
        refund: bool,
    ) -> ResultOf<()> {
        if refund {
            self.pay(
                DepositPool,
                Seat(p),
                d.deposit_native,
                PaymentReason::DepositRefund(d.kind),
            )
        } else {
            self.pay(
                Seat(p),
                DepositPool,
                d.deposit_native,
                PaymentReason::Deposit(d.kind),
            )
        }
    }
    pub(crate) fn pay_animal_pair(&mut self, p: SeatId, k: TileKind) -> ResultOf<()> {
        use Animal::*;
        let other = match k {
            TileKind::Animal(a) => match a {
                Cat => Rat,
                Rat => Cat,
                Rooster => Centipede,
                Centipede => Rooster,
            },
            _ => return Ok(()),
        };
        if !self.s.bonuses[p.index()]
            .iter()
            .any(|t| t.1 == TileKind::Animal(other))
        {
            return Ok(());
        }
        for rule in self.rules.payments.settlement_rules.clone() {
            if let SettlementRule::AnimalPairBonus { native_per_pair } = rule {
                for q in self.ordered(p) {
                    self.pay(
                        Seat(q),
                        Seat(p),
                        native_per_pair,
                        PaymentReason::AnimalPairBonus,
                    )?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn pay_flower_kong(&mut self, p: SeatId, k: TileKind) -> ResultOf<()> {
        if self.rules.id.as_str() != "nanjing" {
            return Ok(());
        }
        let bonuses = &self.s.bonuses[p.index()];
        let complete = match k {
            TileKind::Dragon(_) => bonuses.iter().filter(|t| t.1 == k).count() == 4,
            TileKind::Flower(f) => Flower::STANDARD_EIGHT
                .as_chunks::<4>()
                .0
                .iter()
                .any(|group| {
                    group.contains(&f)
                        && group
                            .iter()
                            .all(|&v| bonuses.iter().any(|t| t.1 == TileKind::Flower(v)))
                }),
            _ => false,
        };
        if complete {
            for q in self.ordered(p) {
                self.pay(
                    Seat(q),
                    Seat(p),
                    NativeAmount(6),
                    PaymentReason::FlowerBonus,
                )?;
            }
        }
        Ok(())
    }
    pub(crate) fn gold_win_input(&self, p: SeatId) -> Option<WinInput> {
        let marker = self.s.wall.reserved(0)?;
        Some(WinInput {
            hand: self.completed(p, marker.1, None),
            source: WinSource::Other(WinOrigin::OpeningWin),
            context: self.context(p),
        })
    }
    pub(crate) fn pay_opening(&mut self, p: SeatId) -> ResultOf<()> {
        if self.rules.id.as_str() == "fuzhou" {
            let input = self.gold_win_input(p).ok_or(EngineError::InvalidRecord)?;
            self.book_wins(vec![input])?;
            return self.after_wins(p, &[p]);
        }
        if !self
            .rules
            .payments
            .settlement_rules
            .iter()
            .any(|r| matches!(r, SettlementRule::OpeningHandBonus { .. }))
        {
            let &(_, h, k) = self.seat(p).hand.last().ok_or(EngineError::InvalidRecord)?;
            let input = WinInput {
                hand: self.completed(p, k, Some(h)),
                source: WinSource::Other(WinOrigin::OpeningWin),
                context: self.context(p),
            };
            self.book_wins(vec![input])?;
            let tile = self.take(p, h)?;
            self.keep_win_tile(&[p], tile);
            return self.after_wins(p, &[p]);
        }
        let mut shares = vec![];
        let types = self.opening_types(p).into_iter().filter(|b| *b).count() as i128;
        let changsha = self
            .rules
            .scoring
            .patterns
            .iter()
            .any(|a| a.pattern.as_str() == "jiang_jiang_hu");
        for rule in self.rules.payments.settlement_rules.clone() {
            if let SettlementRule::OpeningHandBonus {
                native_per_opponent,
            } = rule
            {
                for q in self.ordered(p) {
                    let n = if changsha {
                        NativeAmount(
                            types
                                * (native_per_opponent.0
                                    + i128::from(p == self.dealer || q == self.dealer)),
                        )
                    } else {
                        native_per_opponent
                    };
                    shares.push((q, n));
                }
            }
        }
        let native_gain = NativeAmount(shares.iter().map(|(_, n)| n.0).sum());
        let patterns = if changsha {
            ["si_xi", "ban_ban_hu", "que_yi_se", "liu_liu_shun"]
                .into_iter()
                .zip(self.opening_types(p))
                .filter(|(_, ok)| *ok)
                .map(|(id, _)| PatternAward {
                    pattern: id.into(),
                    fan: 0,
                    points: 1,
                    qualifying: true,
                })
                .collect()
        } else {
            vec![]
        };
        self.emit(EventKind::Won {
            seat: p,
            source: WinSource::Other(WinOrigin::OpeningWin),
            score: WinScore {
                patterns,
                native_gain,
                gold_beans: self.rules.native_to_beans(native_gain),
            },
        });
        for (q, n) in shares {
            self.pay(Seat(q), Seat(p), n, PaymentReason::OpeningHandBonus)?;
        }
        Ok(())
    }
    pub(crate) fn pay_kong(
        &mut self,
        p: SeatId,
        id: EventId,
        k: MeldKind,
        from: Option<SeatId>,
    ) -> ResultOf<()> {
        if !self
            .rules
            .payments
            .kong_rules
            .contains(&KongPaymentRule::PayImmediate)
        {
            return Ok(());
        }
        let begin = self.s.ledger.paid.len();
        let n = if matches!(k, MeldKind::OpenKong | MeldKind::ConcealedKong) {
            2
        } else {
            1
        };
        for q in self.ordered(p) {
            if k != MeldKind::OpenKong || from == Some(q) {
                self.pay(Seat(q), Seat(p), NativeAmount(n), PaymentReason::Kong(k))?;
            }
        }
        self.s
            .ledger
            .receipts
            .insert(id, self.s.ledger.paid[begin..].to_vec());
        Ok(())
    }
    fn reverse_kong(&mut self, id: EventId) -> ResultOf<()> {
        for t in self.s.ledger.receipts.remove(&id).unwrap_or_default() {
            self.post(Transfer {
                from: t.to,
                to: t.from,
                reason: PaymentReason::KongRefund,
                ..t
            })?;
        }
        Ok(())
    }
    fn adjust_kong(&mut self, id: EventId, wins: &[SeatId]) -> ResultOf<()> {
        let rules = &self.rules.payments;
        if rules
            .kong_rules
            .contains(&KongPaymentRule::CancelOnGangShangPao)
            || rules
                .settlement_rules
                .contains(&SettlementRule::CancelGangOnGangShangPao)
        {
            return self.reverse_kong(id);
        }
        if rules
            .kong_rules
            .contains(&KongPaymentRule::TransferToWinners)
            || rules
                .settlement_rules
                .contains(&SettlementRule::HuJiaoZhuanYi)
        {
            if let Some(receipts) = self.s.ledger.receipts.remove(&id) {
                if let Some(first) = receipts.first() {
                    let to = wins.iter().copied().map(Seat).collect::<Vec<_>>();
                    self.split(
                        first.to,
                        &to,
                        receipts.iter().map(|t| t.native).sum(),
                        receipts.iter().map(|t| t.beans).sum(),
                        PaymentReason::KongTransfer,
                    )?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn flowers(&self, p: SeatId) -> Vec<TileKind> {
        self.s.bonuses[p.index()]
            .iter()
            .filter(|t| !t.1.is_animal())
            .map(|t| t.1)
            .collect()
    }
    pub(crate) fn context(&self, p: SeatId) -> ScoringContext {
        let n = self.rules.seat_count();
        let link = if self.s.phase == Phase::RobKong
            && !self
                .rules
                .actions
                .priority
                .chained_kong_counts_as_gang_shang_pao
        {
            None
        } else {
            self.s.linked
        };
        ScoringContext {
            winner: p,
            dealer: self.dealer,
            active_seats: self.active(),
            starting_seat_count: n,
            seat_wind: Wind::ALL[p.offset_from(self.dealer, n) as usize],
            round_wind: Wind::East,
            missing_suit: self.seat(p).restrictions.missing_suit,
            declared: self.seat(p).restrictions.declared.clone(),
            is_last_wall_tile: self.remaining() == 0,
            is_last_discard: self.remaining() == 0 && self.s.phase == Phase::DiscardClaims,
            first_discard_after_kong: link.is_some()
                && matches!(self.s.phase, Phase::DiscardClaims | Phase::RobKong),
            chained_kong: self.s.chained,
            linked_kong_event: link,
            dora_indicators: self
                .s
                .wall
                .revealed_indicators()
                .iter()
                .map(|t| t.1)
                .collect(),
            ura_dora_indicators: vec![],
            wildcards: self.s.wildcards.clone(),
            post_win_flips: vec![],
        }
    }
    fn completed(&self, p: SeatId, k: TileKind, skip: Option<SeatTileId>) -> CompletedHand {
        let seat = self.seat(p);
        CompletedHand {
            concealed: seat
                .hand
                .iter()
                .filter(|t| Some(t.1) != skip)
                .map(|t| t.2)
                .collect(),
            winning_tile: k,
            melds: seat.melds.clone(),
            flowers: self.flowers(p),
            animals: self.s.bonuses[p.index()]
                .iter()
                .filter_map(|t| {
                    if let TileKind::Animal(a) = t.1 {
                        Some(a)
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
    pub(crate) fn win_input(&self, p: SeatId, flower: bool) -> Option<WinInput> {
        let (source, k, skip) = if let Some(o) = self.s.window.offer {
            let source = if self.s.phase == Phase::RobKong {
                WinSource::RobKong {
                    offer: self.s.window.event?,
                    from: o.from,
                }
            } else {
                WinSource::Discard {
                    discard: self.s.last_discard?.0,
                    from: o.from,
                }
            };
            (source, o.kind, None)
        } else {
            let h = self.seat(p).drawn?;
            let k = self.seat(p).hand.iter().find(|t| t.1 == h)?.2;
            let (draw, cause) = self.s.last_draw?;
            let source = if flower {
                WinSource::Other(WinOrigin::FlowerWin)
            } else {
                WinSource::SelfDraw { draw, cause }
            };
            (source, k, Some(h))
        };
        let mut hand = self.completed(p, k, skip);
        if flower && k.is_flower() {
            hand.flowers.push(k);
        }
        Some(WinInput {
            hand,
            source,
            context: self.context(p),
        })
    }
    pub(crate) fn book_wins(&mut self, inputs: Vec<WinInput>) -> ResultOf<()> {
        let mut flips = vec![];
        for spec in self.s.wall.procedure().post_win_flips.clone() {
            let tiles = self.s.wall.flip_post_win(&spec);
            if !tiles.is_empty() {
                flips.extend(tiles.iter().map(|t| t.1));
                self.emit(EventKind::PostWinFlipped(PostWinFlipRecord {
                    label: spec.label,
                    tiles,
                }));
            }
        }
        let winners = inputs.iter().map(|i| i.context.winner).collect::<Vec<_>>();
        let link = inputs
            .first()
            .filter(|i| i.context.first_discard_after_kong)
            .and_then(|i| i.context.linked_kong_event);
        let mut scoring = self.rules.clone();
        // Animal pairs have already been credited when the second tile appeared.
        scoring
            .payments
            .settlement_rules
            .retain(|r| !matches!(r, SettlementRule::AnimalPairBonus { .. }));
        for mut input in inputs {
            let p = input.context.winner;
            if input
                .context
                .declared
                .iter()
                .any(|d| matches!(d, DeclarationKind::Riichi | DeclarationKind::DoubleRiichi))
            {
                input.context.ura_dora_indicators =
                    self.s.wall.reveal_ura_dora().iter().map(|t| t.1).collect();
            }
            input.context.post_win_flips = flips.clone();
            let mut score =
                score_win(&scoring, &input).map_err(|_| EngineError::InvalidArgument)?;
            let mut transfers = compute_win_transfers(&scoring, &input, &score);
            if scoring.setup.require_missing_suit
                && matches!(
                    input.source,
                    WinSource::SelfDraw {
                        cause: DrawCause::KongReplacement(_),
                        ..
                    }
                )
            {
                if let Some(t) = self
                    .s
                    .linked
                    .and_then(|id| self.s.ledger.receipts.get(&id))
                    .and_then(|v| v.first())
                    .filter(|t| t.reason == PaymentReason::Kong(MeldKind::OpenKong))
                {
                    transfers.retain(|x| x.from == t.from);
                    score.native_gain = tally(&transfers)?;
                    score.gold_beans = transfers.iter().map(|t| t.beans).sum();
                }
            }
            if score.native_gain != tally(&transfers)?
                || score.gold_beans != transfers.iter().map(|t| t.beans).sum()
                || transfers.iter().any(|t| t.to != Seat(p))
            {
                return Err(EngineError::InvalidRecord);
            }
            self.emit(EventKind::Won {
                seat: p,
                source: input.source,
                score,
            });
            for t in transfers {
                self.post(t)?;
            }
        }
        if let Some(id) = link {
            self.adjust_kong(id, &winners)?;
        }
        if let Some(&p) = winners.first() {
            self.pay(
                DepositPool,
                Seat(p),
                self.s.ledger.pool,
                PaymentReason::Win("deposits".into()),
            )?;
        }
        Ok(())
    }
    pub(crate) fn keep_win_tile(&mut self, winners: &[SeatId], tile: Tile) {
        self.s.win_area.push(tile);
        if matches!(
            self.rules.continuation.continuation,
            ContinuationMode::XueLiuChengHe {
                keep_win_area: true
            }
        ) {
            for &p in winners {
                self.seat_mut(p).revealed.push(RevealedTile {
                    kind: tile.1,
                    reason: "win".into(),
                });
            }
        }
    }
    pub(crate) fn self_win(&mut self, p: SeatId, flower: bool) -> ResultOf<()> {
        let input = self
            .win_input(p, flower)
            .ok_or(EngineError::InvalidArgument)?;
        self.book_wins(vec![input])?;
        let tile = self.take(p, self.seat(p).drawn.ok_or(EngineError::InvalidArgument)?)?;
        self.keep_win_tile(&[p], tile);
        self.after_wins(p, &[p])
    }
    pub(crate) fn after_wins(&mut self, from: SeatId, wins: &[SeatId]) -> ResultOf<()> {
        self.s.winners.extend(wins);
        match self.rules.continuation.continuation {
            ContinuationMode::EndOnFirstWin => return self.finish(SettlementReason::FirstWin),
            ContinuationMode::XueZhanDaoDi { stop_at_winners } => {
                for &p in wins {
                    self.seat_mut(p).active = false;
                }
                if self.s.winners.len() >= stop_at_winners as usize || self.active().len() <= 1 {
                    return self.finish(SettlementReason::TargetWinnersReached);
                }
            }
            ContinuationMode::XueLiuChengHe { .. } => (),
        }
        self.next_turn(from)
    }
    fn ready_value(&self, p: SeatId, max: bool, exclude: bool) -> Option<NativeAmount> {
        let mut c = self.context(p);
        c.active_seats = self.rules.seat_count().seats().collect();
        if exclude {
            c.is_last_wall_tile = false;
            c.is_last_discard = false;
            c.linked_kong_event = None;
            c.first_discard_after_kong = false;
            c.chained_kong = false;
        }
        let mut scores = self.waits(p, None).into_iter().filter_map(|t| {
            let input = WinInput {
                hand: self.completed(p, t, None),
                context: c.clone(),
                source: WinSource::Discard {
                    discard: EventId(0),
                    from: p.next(self.rules.seat_count()),
                },
            };
            score_win(&self.rules, &input).ok().map(|s| s.native_gain)
        });
        if max {
            scores.max()
        } else {
            scores.next()
        }
    }
    // Keep acquisition order so the claim crossing the threshold is priced
    // after discards have been removed, including when a pong becomes a kong.
    pub(crate) fn acquire_jing(&mut self, p: SeatId, tile: Tile, supplier: Option<SeatId>) {
        if self.rules.id.as_str() != "nanchang" {
            return;
        }
        if let Some((_, primary)) = self.s.wall.reserved(1) {
            let points = if tile.1 == primary {
                2
            } else if Some(tile.1) == crate::game::regional_successor(primary) {
                1
            } else {
                return;
            };
            self.s
                .ledger
                .jing
                .entry(p)
                .or_default()
                .push((tile.0, points, supplier));
        }
    }
    pub(crate) fn release_jing(&mut self, p: SeatId, tile: PhysicalTileId) {
        if let Some(owned) = self.s.ledger.jing.get_mut(&p) {
            owned.retain(|&(id, _, _)| id != tile);
        }
    }
    fn settle_jing(&mut self, threshold: i128, multiplier: ExactRatio) -> ResultOf<()> {
        for (p, owned) in std::mem::take(&mut self.s.ledger.jing) {
            let mut j = 0;
            let mut crossing = None;
            for (_, points, supplier) in owned {
                if j < threshold && j + points >= threshold {
                    crossing = supplier;
                }
                j += points;
            }
            // At five points the multiplier is two. Each additional retained
            // point raises that multiplier by one (5→10, 6→18, ...).
            let extra = if j >= threshold {
                let factor = multiplier
                    .checked_add(ExactRatio::from_int(j - threshold - 1))
                    .map_err(|_| EngineError::InvalidConfig)?;
                let bonus = factor
                    .checked_mul(ExactRatio::from_int(j))
                    .map_err(|_| EngineError::InvalidConfig)?;
                if bonus.den() != 1 {
                    return Err(EngineError::InvalidConfig);
                }
                bonus.num()
            } else {
                0
            };
            let opponents = self.ordered(p);
            for &q in &opponents {
                let bonus = match crossing {
                    Some(s) if q == s => extra * opponents.len() as i128,
                    Some(_) => 0,
                    None => extra,
                };
                self.pay(
                    Seat(q),
                    Seat(p),
                    NativeAmount(j + bonus),
                    PaymentReason::Other("jing".into()),
                )?;
            }
        }
        Ok(())
    }
    fn draw_checks(&mut self, reason: SettlementReason) -> ResultOf<()> {
        let exhausted = self.remaining() == 0 || reason == SettlementReason::WallExhausted;
        let third = reason == SettlementReason::TargetWinnersReached && self.s.winners.len() >= 3;
        let rules = self.rules.payments.settlement_rules.clone();
        let n = self.rules.seat_count();
        if reason == SettlementReason::WallExhausted && self.rules.id.as_str() == "hubei-kawuxing" {
            if let Some(p) = self.s.first_liang_dao {
                for q in self.ordered(p) {
                    self.pay(
                        Seat(p),
                        Seat(q),
                        NativeAmount(1),
                        PaymentReason::Other("liang_dao".into()),
                    )?;
                }
            }
        }
        let pigs =
            n.seats()
                .filter(|p| {
                    !self.s.winners.contains(p)
                        && self.seat(*p).restrictions.missing_suit.is_some_and(|s| {
                            self.seat(*p).hand.iter().any(|t| t.2.suit() == Some(s))
                        })
                })
                .collect::<BTreeSet<_>>();
        for rule in &rules {
            if let SettlementRule::ChongGuan {
                threshold,
                multiplier,
            } = rule
            {
                self.settle_jing(*threshold, *multiplier)?;
            }
            if let SettlementRule::ChaHuaZhu {
                trigger_on_third_winner,
                trigger_on_wall_exhausted,
                penalty_native,
                pay_to_non_huazhu_only,
            } = rule
            {
                if third && *trigger_on_third_winner || exhausted && *trigger_on_wall_exhausted {
                    for &p in &pigs {
                        for q in n
                            .seats()
                            .filter(|q| *q != p && (!pay_to_non_huazhu_only || !pigs.contains(q)))
                        {
                            self.pay(Seat(p), Seat(q), *penalty_native, PaymentReason::ChaHuaZhu)?;
                        }
                    }
                }
            }
        }
        if !exhausted {
            return Ok(());
        }
        let refund = self
            .rules
            .payments
            .kong_rules
            .contains(&KongPaymentRule::RefundIfUnready)
            || rules.contains(&SettlementRule::TuiGang {
                refund_unready_kongs: true,
            });
        let check = rules.iter().find_map(|r| {
            if let SettlementRule::ChaJiao {
                use_max_eligible_hand,
                exclude_circumstance_bonuses,
                pay_retired_winners,
            } = r
            {
                Some((
                    *use_max_eligible_hand,
                    *exclude_circumstance_bonuses,
                    *pay_retired_winners,
                ))
            } else {
                None
            }
        });
        if refund || check.is_some() {
            let (max, exclude, retired) = check.unwrap_or((true, true, false));
            let ready = n
                .seats()
                .filter(|p| (!self.s.winners.contains(p) || retired) && !pigs.contains(p))
                .filter_map(|p| self.ready_value(p, max, exclude).map(|v| (p, v)))
                .collect::<SeatMap<_>>();
            for p in n.seats() {
                if self.s.winners.contains(&p) || ready.contains_key(p) {
                    continue;
                }
                if check.is_some() && !pigs.contains(&p) {
                    for (q, &v) in ready.iter() {
                        self.pay(Seat(p), Seat(q), v, PaymentReason::ChaJiao)?;
                    }
                }
                if refund {
                    let ids = self
                        .s
                        .ledger
                        .receipts
                        .iter()
                        .filter(|(_, ts)| ts.first().is_some_and(|t| t.to == Seat(p)))
                        .map(|(id, _)| *id)
                        .collect::<Vec<_>>();
                    for id in ids {
                        self.reverse_kong(id)?;
                    }
                }
            }
        }
        if reason == SettlementReason::WallExhausted
            && self
                .rules
                .actions
                .declarations
                .iter()
                .any(|d| d.kind == DeclarationKind::Riichi)
        {
            let (ready, unready): (Vec<_>, Vec<_>) =
                n.seats().partition(|&p| !self.waits(p, None).is_empty());
            if !ready.is_empty() && !unready.is_empty() {
                let v = NativeAmount(
                    1000 * (n.as_u8() as i128 - 1) / (ready.len() * unready.len()) as i128,
                );
                for p in unready {
                    for &q in &ready {
                        self.pay(Seat(p), Seat(q), v, PaymentReason::Other("noten".into()))?;
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self, reason: SettlementReason) -> ResultOf<()> {
        self.draw_checks(reason)?;
        self.s.phase = Phase::Settlement;
        self.s.turn = None;
        self.s.window = Window::default();
        let final_scores: SeatMap<_> = self.s.seats.iter().map(|p| (p.seat, p.score)).collect();
        self.emit(EventKind::HandSettled(Settlement {
            reason,
            transfers: self.s.ledger.paid.clone(),
            final_hand_scores: final_scores.clone(),
        }));
        let result = GameResult {
            final_scores,
            net_beans: self.s.ledger.beans.clone(),
            hands_played: 1,
            abandoned: false,
        };
        self.s.result = Some(result.clone());
        self.emit(EventKind::GameEnded(result));
        self.verify_ledger_conservation()
    }
    pub fn verify_ledger_conservation(&self) -> ResultOf<()> {
        let delta = self.roster.iter().try_fold(self.s.ledger.pool.0, |sum, p| {
            sum.checked_add(self.seat(p.seat).score.0.checked_sub(p.starting_score.0)?)
        });
        let beans = self
            .s
            .ledger
            .beans
            .values()
            .try_fold(self.s.ledger.pool_beans, |a, b| a.checked_add(*b));
        let native = self
            .s
            .ledger
            .native
            .values()
            .try_fold(ExactRatio::from(self.s.ledger.pool), |a, b| {
                a.checked_add(*b)
            });
        if delta != Some(0) || native != Ok(ExactRatio::ZERO) || beans != Ok(ExactRatio::ZERO) {
            return Err(EngineError::InvalidRecord);
        }
        Ok(())
    }
}
fn tally(ts: &[Transfer]) -> ResultOf<NativeAmount> {
    let sum = ts
        .iter()
        .try_fold(ExactRatio::ZERO, |sum, t| sum.checked_add(t.native))
        .map_err(|_| EngineError::InvalidRecord)?;
    if sum.den() != 1 {
        return Err(EngineError::InvalidRecord);
    }
    Ok(NativeAmount(sum.num()))
}
