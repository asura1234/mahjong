//! Synchronous one-hand game. Live bindings and projections are deliberately
//! separate from the authoritative state and the append-only command log.
use crate::{
    access::{self, SeatAccess, SessionBinding},
    adjudication::classify_action,
    arrangement,
    claims::Window,
    settlement::Ledger,
    view,
    wall::Wall,
};
use mahjong_rules_core::{expand_inventory, validate_wall_geometry, wuhan_neighbor};
use mahjong_types::{
    Action, ActionKind, ArrangementMode, BonusConfig, BranchId, ClaimSource, Command,
    ContinuationMode, Deal, DealOrder, DealSeedRecord, Decision, DecisionKey, DeclarationConfig,
    DeclarationKind, DeterministicRng, DiceRoll, Discard, Dragon, Draw, DrawCause, EditOrigin,
    EngineError, Event, EventId, EventKind, ExchangeDirection, FlowerRecord, GameConfig, GameId,
    GameResult, GameSource, GameStatus, HandId, HandLayout, IndicatorSpec, LayoutEdit, MeldId,
    MeldKind, NativeAmount, OfferedTile, OpeningFlowerPolicy, OwnFact, Phase, PhysicalTileId,
    ProjectionScope, PublicFact, Recovery, ResolvedRuleset, RevealedTile, Ruling, SeatCursor,
    SeatDelta, SeatId, SeatMap, SeatRestrictions, SeatScoringContext, SeatSnapshot, SeatTileId,
    SeatView, SettlementReason, ShuffleSeed, SortPlan, StartingSeat, TileCounts, TileInventorySpec,
    TileKind, TileRef, Transition, VisibleDiscard, VisibleEvent, VisibleLayout, VisibleMovement,
    VisibleSlot,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) type Tile = (PhysicalTileId, TileKind);
pub(crate) type ResultOf<T> = Result<T, EngineError>;
pub(crate) const HAND: HandId = HandId(1);
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Opening {
    Bonus,
    Exchange,
    Missing,
    Done,
}

/// A publicly exposed flower awaiting a declaration or its replacement.
#[derive(Clone, Copy)]
pub(crate) struct FlowerOffer {
    pub owner: SeatId,
    pub event: EventId,
    pub face: TileKind,
    pub opening: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Replacement {
    Choose(EventId),
    Candidates {
        actor: SeatId,
        kong: EventId,
        event: EventId,
        tiles: [Tile; 2],
    },
}

#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Kong chaining, interruption, obligation expiry and layout editing are independent facts"
)]
pub(crate) struct State {
    pub branch: BranchId,
    pub phase: Phase,
    pub turn: Option<SeatId>,
    pub opening: Opening,
    pub wall: Wall,
    pub segments: Option<Vec<usize>>,
    pub first_liang_dao: Option<SeatId>,
    pub seats: Vec<SeatSnapshot>,
    pub next_handle: Vec<u32>,
    pub window: Window,
    pub next_window: u32,
    pub next_meld: u16,
    pub next_decision: u64,
    pub next_obligation: u64,
    pub result: Option<GameResult>,
    pub ledger: Ledger,
    pub winners: BTreeSet<SeatId>,
    pub meld_tiles: BTreeMap<MeldId, Vec<Tile>>,
    pub river: BTreeSet<PhysicalTileId>,
    pub bonuses: Vec<Vec<Tile>>,
    pub win_area: Vec<Tile>,
    pub markers: Vec<Tile>,
    pub wildcards: Vec<TileKind>,
    pub last_draw: Option<(EventId, DrawCause)>,
    pub last_discard: Option<(EventId, Discard)>,
    pub linked: Option<EventId>,
    pub chained: bool,
    pub after_call: Option<MeldKind>,
    pub missed_value: SeatMap<NativeAmount>,
    pub passed_win: SeatMap<Vec<TileKind>>,
    pub double_riichi: BTreeSet<SeatId>,
    pub ippatsu: BTreeSet<SeatId>,
    pub interrupted: bool,
    pub public_indicators: Vec<TileKind>,
    pub flower_offer: Option<FlowerOffer>,
    pub deferred_seven: BTreeSet<SeatId>,
    opening_queue: VecDeque<(SeatId, SeatTileId)>,
    pub replacement: Option<Replacement>,
    pub passed_pong: SeatMap<Vec<TileKind>>,
    pub expired: bool,
    pub edited: bool,
    pub movement: Option<VisibleMovement>,
}

/// Trusted host handle. Only seat projections may cross the controller boundary.
pub struct Game {
    pub(crate) id: GameId,
    pub(crate) rules: ResolvedRuleset,
    pub(crate) dealer: SeatId,
    pub(crate) roster: Vec<StartingSeat>,
    pub(crate) sorting: SeatMap<SortPlan>,
    pub(crate) session: SessionBinding,
    pub(crate) rng: DeterministicRng,
    pub(crate) s: State,
    pub(crate) events: Vec<Event>,
    pub(crate) future: Vec<Event>,
    pub(crate) history: SeatMap<view::VisibleHistory>,
    pub(crate) cause: Option<DecisionKey>,
    pub(crate) source: GameSource,
}

impl std::fmt::Debug for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Game")
            .field("id", &self.id)
            .field("phase", &self.s.phase)
            .finish_non_exhaustive()
    }
}

impl Game {
    pub fn start(config: GameConfig) -> ResultOf<(Self, Transition)> {
        Self::validate(&config)?;
        let mut rng = DeterministicRng::from_seed(config.seed, HAND.0.into());
        let wall = Wall::build(
            config.ruleset.setup.wall_procedure.clone(),
            expand_inventory(&config.ruleset.setup.tile_inventory),
            config.dealer,
            &mut rng,
        )?;
        Self::deal(config, wall, None, rng, true)
    }
    pub fn start_with_fixed_dice(
        config: GameConfig,
        ring_tiles: Vec<(PhysicalTileId, TileKind)>,
        mut dice_rolls: Vec<DiceRoll>,
    ) -> ResultOf<(Self, Transition)> {
        Self::validate(&config)?;
        let procedure = &config.ruleset.setup.wall_procedure;
        let d = &procedure.dice;
        let extra = if config.ruleset.id.as_str() == "hangzhou-flip"
            && dice_rolls.len() == usize::from(d.rolls_per_hand) + 1
        {
            dice_rolls.pop()
        } else {
            None
        };
        if extra
            .as_ref()
            .is_some_and(|roll| !matches!(roll.dice(), [1..=6]))
            || dice_rolls.len() != usize::from(d.rolls_per_hand)
            || dice_rolls.iter().any(|r| {
                r.dice().len() != usize::from(d.num_dice)
                    || r.dice().iter().any(|v| !(1..=d.sides).contains(v))
            })
            || TileCounts::from_tiles(ring_tiles.iter().map(|t| t.1))
                != TileCounts::from_tiles(
                    expand_inventory(&config.ruleset.setup.tile_inventory)
                        .into_iter()
                        .map(|t| t.1),
                )
        {
            return Err(EngineError::InvalidConfig);
        }
        let wall =
            Wall::build_with_fixed_dice(procedure.clone(), ring_tiles, config.dealer, dice_rolls)?;
        let rng = DeterministicRng::from_seed(config.seed, HAND.0.into());
        Self::deal(config, wall, extra, rng, false)
    }
    fn validate(config: &GameConfig) -> ResultOf<()> {
        let r = &config.ruleset;
        let n = r.seat_count();
        let w = &r.setup.wall_procedure;
        if !n.contains(config.dealer)
            || matches!(r.continuation.continuation,ContinuationMode::XueZhanDaoDi{stop_at_winners} if stop_at_winners==0 || stop_at_winners>=n.as_u8())
            || w.seat_stacks.len() != n.as_usize()
            || w.dice.rolls_per_hand > 0 && (w.dice.sides == 0 || w.dice.num_dice == 0)
            || w.dead_wall
                .dora_indicators
                .checked_add(w.dead_wall.kan_dora_indicators)
                .is_none()
            || config.seats.len() != n.as_usize()
            || !n.seats().all(|s| config.seats.iter().any(|p| p.seat == s))
            || config.sorting.keys().any(|s| !n.contains(s))
            || r.validate_reference_rate().is_err()
            || r.setup.starting_hand_size == 0
            || r.setup.exchange.is_some_and(|e| e.count != 3)
            || validate_wall_geometry(n, &r.setup.tile_inventory, w).is_err()
            || w.seat_stacks.contains(&0)
        {
            return Err(EngineError::InvalidConfig);
        }
        Ok(())
    }
    fn deal_hands(
        c: &GameConfig,
        wall: &mut Wall,
        segments: &mut Option<Vec<usize>>,
    ) -> ResultOf<SeatMap<Vec<Tile>>> {
        let mut deal_tile = |seat| {
            if let Some(left) = segments {
                wall.draw_segment(left, seat, false)
            } else {
                wall.draw_head()
            }
            .ok_or(EngineError::InvalidConfig)
        };
        let n = c.ruleset.seat_count();
        let mut hands: SeatMap<Vec<Tile>> = n.seats().map(|p| (p, vec![])).collect();
        let mut remaining = c.ruleset.setup.starting_hand_size;
        while remaining > 0 {
            let batch = remaining.min(4);
            let mut p = c.dealer;
            for _ in n.seats() {
                for _ in 0..batch {
                    hands
                        .get_mut(p)
                        .ok_or(EngineError::InvalidConfig)?
                        .push(deal_tile(p)?);
                }
                p = p.next(n);
            }
            remaining -= batch;
        }
        hands
            .get_mut(c.dealer)
            .ok_or(EngineError::InvalidConfig)?
            .push(deal_tile(c.dealer)?);

        Ok(hands)
    }

    fn deal(
        c: GameConfig,
        mut wall: Wall,
        post_deal: Option<DiceRoll>,
        mut rng: DeterministicRng,
        generated: bool,
    ) -> ResultOf<(Self, Transition)> {
        let mut initial = wall.snapshot();
        let mut segments =
            (wall.procedure().deal_order == DealOrder::PrivateReverseSegments).then(|| {
                wall.procedure()
                    .seat_stacks
                    .iter()
                    .map(|&n| usize::from(n) * 2)
                    .collect::<Vec<_>>()
            });
        let n = c.ruleset.seat_count();
        let hands = Self::deal_hands(&c, &mut wall, &mut segments)?;
        if c.ruleset.id.as_str() == "hangzhou-flip" {
            let die = post_deal.unwrap_or_else(|| DiceRoll::new(vec![rng.roll_die(6)]));
            initial.dice_rolls.push(die.clone());
            wall.record_post_deal_die(die);
        }
        let starting_scores: SeatMap<_> =
            c.seats.iter().map(|p| (p.seat, p.starting_score)).collect();
        let deal = Deal {
            dealer_streak: c.dealer_streak,
            honba: c.honba,
            deal_seed: generated.then_some(DealSeedRecord {
                seed: c.seed,
                generator_version: "xoshiro256ss-splitmix64-v1".into(),
                stream_tag: HAND.0.into(),
            }),
            hand: HAND,
            dealer: c.dealer,
            wall: initial,
            hands,
            starting_scores,
        };
        let seats = n
            .seats()
            .map(|seat| {
                Ok(SeatSnapshot {
                    seat,
                    score: *deal
                        .starting_scores
                        .get(seat)
                        .ok_or(EngineError::InvalidConfig)?,
                    active: true,
                    hand: vec![],
                    drawn: None,
                    layout: HandLayout::default(),
                    layout_revision: 0,
                    melds: vec![],
                    discards: vec![],
                    revealed: vec![],
                    restrictions: SeatRestrictions::default(),
                })
            })
            .collect::<ResultOf<_>>()?;
        let mut g = Self {
            id: c.id,
            rules: c.ruleset,
            dealer: c.dealer,
            roster: c.seats,
            sorting: c.sorting,
            session: SessionBinding::fresh_runtime(),
            // After opening dice, keep a stable independent stream
            // for continuation, identical for fixed and shuffled wall imports.
            rng: DeterministicRng::from_seed(ShuffleSeed(wall.break_index() as u64), 2),
            s: State {
                branch: BranchId(0),
                phase: Phase::Setup,
                turn: None,
                opening: Opening::Bonus,
                wall,
                segments,
                first_liang_dao: None,
                seats,
                next_handle: n.seats().map(|p| u32::from(p.0) << 24).collect(),
                window: Window::default(),
                next_window: 1,
                next_meld: 1,
                next_decision: 1,
                next_obligation: 1,
                result: None,
                ledger: Ledger::new(n),
                winners: BTreeSet::new(),
                meld_tiles: BTreeMap::new(),
                river: BTreeSet::new(),
                bonuses: vec![vec![]; n.as_usize()],
                win_area: vec![],
                markers: vec![],
                wildcards: vec![],
                last_draw: Some((EventId(1), DrawCause::Ordinary)),
                last_discard: None,
                linked: None,
                chained: false,
                after_call: None,
                missed_value: SeatMap::new(),
                passed_win: SeatMap::new(),
                double_riichi: BTreeSet::new(),
                ippatsu: BTreeSet::new(),
                interrupted: false,
                public_indicators: vec![],
                flower_offer: None,
                deferred_seven: BTreeSet::new(),
                opening_queue: VecDeque::new(),
                replacement: None,
                passed_pong: SeatMap::new(),
                expired: false,
                edited: false,
                movement: None,
            },
            events: vec![],
            future: vec![],
            history: n
                .seats()
                .map(|p| (p, view::VisibleHistory::default()))
                .collect(),
            cause: None,
            source: GameSource::EngineTest,
        };
        for (p, tiles) in deal.hands.iter() {
            if p != g.dealer && tiles.iter().filter(|t| t.1.is_flower()).count() == 7 {
                g.s.deferred_seven.insert(p);
            }
            for &tile in tiles {
                g.add_tile(p, tile, p == g.dealer);
            }
        }
        g.emit(EventKind::HandStarted(deal));
        if g.rules.id.as_str() == "fuzhou" {
            g.opening_flowers()?;
            g.indicators()?;
        } else {
            g.indicators()?;
            g.opening_flowers()?;
        }
        if g.s.result.is_none() && g.s.flower_offer.is_none() {
            g.finish_opening()?;
        }
        g.verify_tile_conservation()?;
        let t = g.transition(0);
        Ok((g, t))
    }
    fn indicators(&mut self) -> ResultOf<()> {
        for w in &self.rules.setup.wildcards {
            self.s.wildcards.extend(&w.wildcards);
        }
        let mut specs = self.rules.setup.wall_procedure.indicators.clone();
        for w in &self.rules.setup.wildcards {
            if let Some(i) = &w.dynamic_indicator {
                if !specs.contains(i) {
                    specs.push(i.clone());
                }
            }
        }
        for spec in specs {
            match spec {
                IndicatorSpec::None | IndicatorSpec::Dora => (),
                IndicatorSpec::FixedWildcard(k) => self.s.wildcards.push(k),
                IndicatorSpec::WildcardNextRank { .. } | IndicatorSpec::PiAndLaiZi => {
                    let marker = self.opening_marker()?;
                    self.s.public_indicators.push(marker);
                    let id = self.rules.id.as_str();
                    let copies = self
                        .rules
                        .setup
                        .wildcards
                        .iter()
                        .find(|w| w.dynamic_indicator.as_ref() == Some(&spec))
                        .and_then(|w| w.max_per_hand);
                    if matches!(copies, Some(3 | 7)) {
                        self.s.wildcards.push(marker);
                    }
                    if copies != Some(3) {
                        let next = match spec {
                            IndicatorSpec::PiAndLaiZi => wuhan_neighbor(marker, true),
                            _ if id == "wuhan-kaikoufan" => wuhan_neighbor(marker, true),
                            IndicatorSpec::WildcardNextRank {
                                flower_fallback: Some(fallback),
                            } if marker.is_flower() || matches!(marker, TileKind::Dragon(_)) => {
                                Some(fallback)
                            }
                            IndicatorSpec::None
                            | IndicatorSpec::Dora
                            | IndicatorSpec::WildcardNextRank { .. }
                            | IndicatorSpec::FixedWildcard(_) => regional_successor(marker),
                        };
                        self.s.wildcards.extend(next);
                    }
                }
            }
        }
        self.s.wildcards.sort();
        self.s.wildcards.dedup();
        Ok(())
    }
    fn opening_marker(&mut self) -> ResultOf<TileKind> {
        let tile = match self.rules.id.as_str() {
            "nanchang" => self.s.wall.reserved(1),
            "hangzhou-flip" => {
                let die = self
                    .s
                    .wall
                    .dice_rolls()
                    .last()
                    .ok_or(EngineError::InvalidConfig)?
                    .sum();
                self.s.wall.protect_stack(usize::from(die))
            }
            "shanghai-baida" => self.s.wall.reserved(0),
            "fuzhou" | "ningbo-three" | "ningbo-seven" | "ningbo-xueliu-seven" => {
                while let Some(tile) = self.s.wall.reserved(0) {
                    if !self.bonus(tile.1).is_some_and(|b| b.auto_replace) {
                        break;
                    }
                    self.s
                        .wall
                        .advance_tail_marker(false)
                        .ok_or(EngineError::InvalidConfig)?;
                    self.expose_bonus(self.dealer, tile)?;
                }
                self.s.wall.reserved(0)
            }
            _ => {
                let tile = self.s.wall.draw_head().ok_or(EngineError::InvalidConfig)?;
                self.s.markers.push(tile);
                Some(tile)
            }
        };
        Ok(tile.ok_or(EngineError::InvalidConfig)?.1)
    }
    pub fn ruleset(&self) -> &ResolvedRuleset {
        &self.rules
    }
    pub fn status(&self) -> GameStatus {
        if let Some(result) = &self.s.result {
            return GameStatus::Finished(result.clone());
        }
        GameStatus::Waiting(
            self.s
                .window
                .entries
                .iter()
                .filter(|e| e.reply.is_none())
                .map(|e| e.key.clone())
                .collect(),
        )
    }
    pub(crate) fn transition(&self, from: usize) -> Transition {
        Transition {
            events: self.events[from..].to_vec(),
            status: self.status(),
        }
    }
    pub(crate) fn seat(&self, p: SeatId) -> &SeatSnapshot {
        &self.s.seats[p.index()]
    }
    pub(crate) fn seat_mut(&mut self, p: SeatId) -> &mut SeatSnapshot {
        &mut self.s.seats[p.index()]
    }
    pub(crate) fn active(&self) -> Vec<SeatId> {
        self.s
            .seats
            .iter()
            .filter(|p| p.active)
            .map(|p| p.seat)
            .collect()
    }
    pub(crate) fn ordered(&self, from: SeatId) -> Vec<SeatId> {
        let mut seats = self.active();
        seats.retain(|p| *p != from);
        seats.sort_by_key(|p| p.offset_from(from, self.rules.seat_count()));
        seats
    }
    pub(crate) fn remaining(&self) -> u16 {
        self.s.wall.peek_remaining_count()
    }
    pub(crate) fn emit(&mut self, kind: EventKind) -> EventId {
        let sequence = EventId(self.events.len() as u64 + 1);
        let event = Event {
            sequence,
            hand: HAND,
            branch: self.s.branch,
            cause: self.cause.clone(),
            kind,
        };
        let movement = self.s.movement.take();
        for (p, history) in self.history.iter_mut() {
            history.append(&event, p, &self.rules, &self.s.seats, movement);
        }
        self.events.push(event);
        sequence
    }
    pub fn bind_seats(&mut self) -> SeatMap<SeatAccess> {
        self.session = SessionBinding::fresh_runtime();
        access::bind_seats_helper(self.session, self.rules.seat_count().seats())
    }
    pub fn view(&self, access: &SeatAccess) -> ResultOf<SeatView> {
        let p = access.verify_session(self.session)?;
        self.projection(p, false)
    }
    fn projection(&self, p: SeatId, frozen: bool) -> ResultOf<SeatView> {
        let mut history = self
            .history
            .get(p)
            .ok_or(EngineError::InvalidRecord)?
            .events
            .clone();
        let mut seats = &self.s.seats;
        if frozen {
            if let Some((previous, lengths)) = &self.s.window.before_edits {
                history.truncate(lengths[p.index()]);
                seats = previous;
            }
        }
        let mut moves: SeatMap<Vec<_>> = self
            .rules
            .seat_count()
            .seats()
            .map(|s| (s, vec![]))
            .collect();
        for ev in &history {
            if let VisibleEvent::Arranged(m) = ev {
                moves
                    .get_mut(m.seat)
                    .ok_or(EngineError::InvalidRecord)?
                    .push(*m);
            }
        }
        let mut revealed = SeatMap::new();
        for seat in seats {
            if self
                .rules
                .actions
                .declarations
                .iter()
                .any(|d| d.exposes_hand && seat.restrictions.declared.contains(&d.kind))
            {
                revealed.insert(
                    seat.seat,
                    VisibleLayout {
                        rows: seat
                            .layout
                            .rows
                            .iter()
                            .map(|row| {
                                row.iter()
                                    .map(|h| VisibleSlot {
                                        revealed: seat
                                            .hand
                                            .iter()
                                            .find(|t| t.1 == *h && Some(*h) != seat.drawn)
                                            .map(|t| t.2),
                                    })
                                    .collect()
                            })
                            .collect(),
                    },
                );
            }
        }
        let mut view = view::project_seat_view(view::SeatViewContext {
            recipient: p,
            phase: self.s.phase,
            dealer: self.dealer,
            turn: self.s.turn,
            remaining: self.remaining(),
            seats,
            ruleset: &self.rules,
            arrangement_mode: ArrangementMode::WithMoves,
            missing_suits_public: self.s.opening == Opening::Done,
            visible_history: history,
            revealed_opponent_layouts: &revealed,
            opponent_moves: &moves,
        });
        view.public_indicator_faces
            .clone_from(&self.s.public_indicators);
        view.public_indicator_faces
            .extend(self.s.wall.revealed_indicators().iter().map(|t| t.1));
        // 宝 belongs to the wall. Add it only to the recipient's projection
        // after the ready discard has survived the response window.
        if self.rules.id.as_str() == "harbin"
            && view.own.riichi_locked
            && view.own.declared.iter().any(|k| {
                matches!(
                    k,
                    DeclarationKind::ChiTing | DeclarationKind::PongTing | DeclarationKind::BaoTing
                )
            })
        {
            if let Some((_, kind)) = self.s.wall.reserved(0) {
                view.table[p.index()].revealed.push(RevealedTile {
                    kind,
                    reason: "bao".into(),
                });
            }
        }
        Ok(view)
    }
    pub fn visible_since(
        &self,
        access: &SeatAccess,
        after: Option<&SeatCursor>,
    ) -> ResultOf<SeatDelta> {
        let seat = access.verify_session(self.session)?;
        view::validate_and_slice_cursor(
            &self
                .history
                .get(seat)
                .ok_or(EngineError::InvalidRecord)?
                .events,
            ProjectionScope {
                session_nonce: self.session.nonce(),
                hand: HAND,
                branch: self.s.branch,
                seat,
            },
            after,
        )
    }
    pub fn decision(&self, access: &SeatAccess, key: DecisionKey) -> ResultOf<Decision> {
        access.verify(self.session, key.seat)?;
        let e = self.lookup(&key)?;
        let p = key.seat;
        let offered = self.s.window.offer.map(|o| OfferedTile {
            source: o.source,
            from: o.from,
            kind: (o.source != ClaimSource::ConcealedKong
                || view::ruleset_exposes_concealed_kong(&self.rules))
            .then_some(o.kind),
        });
        let c = self.context(p);
        let mut attempts = e.legal.clone();
        attempts.extend(e.mistakes.iter().map(|(a, _)| a.clone()));
        Ok(Decision::new(
            key,
            e.obligation,
            offered,
            attempts,
            e.legal.clone(),
            self.projection(p, true)?,
            self.rules.features(),
            self.seat(p).melds.clone(),
            SeatScoringContext {
                seat: p,
                dealer: self.dealer,
                active_seats: c.active_seats,
                seat_wind: c.seat_wind,
                round_wind: c.round_wind,
                is_last_wall_tile: c.is_last_wall_tile,
                dora_indicators: c.dora_indicators,
                wildcards: c.wildcards,
                flowers: self.flowers(p),
            },
        ))
    }
    pub fn classify(
        &self,
        access: &SeatAccess,
        key: &DecisionKey,
        action: &Action,
    ) -> ResultOf<Ruling> {
        access.verify(self.session, key.seat)?;
        classify_action(self, self.lookup(key)?, action)
    }
    pub fn submit(&mut self, access: &SeatAccess, command: Command) -> ResultOf<Transition> {
        let p = match &command {
            Command::Rearrange { .. } => access.verify_session(self.session)?,
            Command::Attempt { key, .. } | Command::Expire { key, .. } => {
                access.verify(self.session, key.seat)?;
                key.seat
            }
        };
        if !self.future.is_empty() {
            return Err(EngineError::InvalidCursor);
        }
        self.execute(p, command)
    }
    pub(crate) fn execute(&mut self, p: SeatId, command: Command) -> ResultOf<Transition> {
        let start = self.events.len();
        let lengths: Vec<_> = self
            .history
            .values()
            .map(view::VisibleHistory::len)
            .collect();
        let old = self.s.clone();
        let result = self.process(p, command).and_then(|()| {
            // Bound forced work independently of the controller. A full wall
            // of bonus draws and all simultaneous seat payments fit this bound.
            let budget = 64 + self.s.wall.total_tile_count() * 8;
            if self.events.len() - start > budget
                || self.s.result.is_none() && self.s.window.entries.is_empty()
            {
                return Err(EngineError::NoProgress);
            }
            Ok(())
        });
        self.cause = None;
        if let Err(err) = result {
            self.s = old;
            self.events.truncate(start);
            for (id, h) in self.history.iter_mut() {
                h.truncate(lengths[id.index()]);
            }
            return Err(err);
        }
        self.future.clear();
        Ok(self.transition(start))
    }
    fn process(&mut self, p: SeatId, command: Command) -> ResultOf<()> {
        let (key, a, expired) = match command {
            Command::Rearrange {
                hand,
                branch,
                revision,
                edit,
            } => {
                if branch != self.s.branch
                    || hand != HAND
                    || revision != self.seat(p).layout_revision
                {
                    return Err(EngineError::StaleDecision);
                }
                if self.s.result.is_some()
                    || !self.seat(p).active
                    || self.s.phase == Phase::Discard && self.s.turn == Some(p)
                {
                    return Err(EngineError::InvalidArgument);
                }
                if self.s.window.before_edits.is_none() {
                    self.s.window.before_edits = Some((
                        self.s.seats.clone(),
                        self.history
                            .values()
                            .map(view::VisibleHistory::len)
                            .collect(),
                    ));
                }
                return self.edit(p, edit, EditOrigin::Voluntary);
            }
            Command::Attempt { key, action } => (key, action, false),
            Command::Expire { key, obligation } => {
                if self.lookup(&key)?.obligation != obligation {
                    return Err(EngineError::StaleDecision);
                }
                let a = match self.s.phase {
                    Phase::Discard if self.s.expired => return Err(EngineError::DuplicateReply),
                    Phase::Discard => Action::EndTurn,
                    Phase::DiscardClaims | Phase::RobKong | Phase::Setup => Action::Pass,
                    Phase::Draw | Phase::Settlement => return Err(EngineError::InvalidArgument),
                };
                (key, a, true)
            }
        };
        let entry = self.lookup(&key)?;
        let obligation = entry.obligation;
        let mut ruling = classify_action(self, entry, &a)?;
        if expired && a == Action::EndTurn {
            if let Some(plan) = self.expiry_plan(p) {
                ruling = Ruling::Punishable(plan);
            }
        }
        if let Ruling::Impossible(reason) = ruling {
            return Err(EngineError::Impossible(reason));
        }
        if self.s.window.simultaneous {
            return self.collect(key, a, expired);
        }
        self.cause = Some(key);
        self.emit(if expired {
            EventKind::Expired(obligation)
        } else {
            EventKind::Attempted(a.clone())
        });
        if let Ruling::Punishable(plan) = ruling {
            if a == Action::EndTurn {
                self.s.expired = true;
            }
            let end = plan.recovery == Recovery::EndHand;
            self.violation(p, obligation, plan, &[])?;
            if end {
                return self.finish(SettlementReason::ViolationEndHand);
            }
            return self.retry(p, obligation);
        }
        match a {
            Action::Arrange(edit) => {
                self.edit(p, edit, EditOrigin::Voluntary)?;
                self.s.edited = true;
                if let Some(n) = &mut self.seat_mut(p).restrictions.arrange_edits_remaining {
                    *n = n.saturating_sub(1);
                }
                self.retry(p, obligation)
            }
            Action::ChooseKongReplacement(choice) => self.choose_replacement(p, choice),
            Action::Draw => self.draw(p, DrawCause::Ordinary),
            Action::Pass => self.next_turn(p),
            Action::Discard(h) => self.discard(p, h, None),
            Action::Riichi(h) => self.discard(p, h, Some(DeclarationKind::Riichi)),
            Action::Declare(d) => self.discard(
                p,
                d.discard.ok_or(EngineError::InvalidArgument)?,
                Some(d.kind),
            ),
            Action::ExposeFlower(h) | Action::ExtractBonus(h) => {
                let id = self.expose(p, h)?;
                if matches!(a, Action::ExposeFlower(_)) && self.flower_window(p, id, false)? {
                    return Ok(());
                }
                if matches!(a, Action::ExtractBonus(_)) {
                    self.interrupt(p);
                }
                self.draw(
                    p,
                    if matches!(a, Action::ExtractBonus(_)) {
                        DrawCause::OtherReplacement(id)
                    } else {
                        DrawCause::FlowerReplacement(id)
                    },
                )
            }
            Action::Kong(k) => self.kong(p, k),
            Action::Win | Action::FlowerWin => self.self_win(p, a == Action::FlowerWin),
            Action::Exchange(_)
            | Action::ChooseMissingSuit(_)
            | Action::Chi(_)
            | Action::Pong(_)
            | Action::WinKongCandidate(_)
            | Action::OpeningWin
            | Action::EndTurn => Err(EngineError::InvalidArgument),
        }
    }

    pub(crate) fn add_tile(&mut self, p: SeatId, (id, k): Tile, drawn: bool) {
        self.acquire_jing(p, (id, k), None);
        self.s.next_handle[p.index()] += 1;
        let h = SeatTileId(self.s.next_handle[p.index()]);
        let seat = self.seat_mut(p);
        seat.hand.push((id, h, k));
        if let Some(row) = seat.layout.rows.last_mut() {
            row.push(h);
        } else {
            seat.layout.rows.push(vec![h]);
        }
        seat.layout_revision += 1;
        if drawn {
            seat.drawn = Some(h);
        }
    }
    pub(crate) fn take(&mut self, p: SeatId, h: SeatTileId) -> ResultOf<Tile> {
        let seat = self.seat_mut(p);
        let pos = seat
            .hand
            .iter()
            .position(|t| t.1 == h)
            .ok_or(EngineError::InvalidArgument)?;
        let (id, _, k) = seat.hand.remove(pos);
        for row in &mut seat.layout.rows {
            row.retain(|v| *v != h);
        }
        seat.layout.rows.retain(|r| !r.is_empty());
        seat.layout_revision += 1;
        if seat.drawn == Some(h) {
            seat.drawn = None;
        }
        Ok((id, k))
    }
    fn edit(&mut self, p: SeatId, edit: LayoutEdit, origin: EditOrigin) -> ResultOf<()> {
        let seat = self.seat_mut(p);
        let handles = seat.hand.iter().map(|t| t.1).collect::<Vec<_>>();
        let movement = arrangement::describe_visible_movement(p, &seat.layout, &edit);
        arrangement::apply_edit(&mut seat.layout, &edit, &handles)?;
        seat.layout_revision += 1;
        let revision = seat.layout_revision;
        if origin == EditOrigin::Voluntary || self.s.phase != Phase::Setup {
            self.s.movement = movement;
        }
        self.emit(EventKind::Arranged {
            seat: p,
            edit,
            revision,
            origin,
        });
        Ok(())
    }
    pub(crate) fn sort_hand_automatic(
        &mut self,
        p: SeatId,
        retained: Option<SeatTileId>,
    ) -> ResultOf<()> {
        let plan = self.sorting.get(p).copied().unwrap_or(SortPlan::Manual);
        if plan == SortPlan::Manual {
            return Ok(());
        }
        let seat = self.seat(p);
        let refs = seat
            .hand
            .iter()
            .map(|&(_, handle, kind)| TileRef { handle, kind })
            .collect::<Vec<_>>();
        if let Some(h) = retained {
            if plan != SortPlan::OpeningOnly && !self.s.edited {
                if let Some(edit) =
                    arrangement::insert_retained_draw(&mut seat.layout.clone(), &refs, h)
                {
                    self.edit(p, edit, EditOrigin::Automatic)?;
                }
            }
        } else {
            let target = arrangement::sort_opening(&refs);
            if seat.layout.rows.len() > 1 {
                self.edit(p, LayoutEdit::Merge, EditOrigin::Automatic)?;
            }
            for (i, tile) in target.rows.into_iter().flatten().enumerate() {
                if self.seat(p).layout.rows[0][i] != tile {
                    self.edit(
                        p,
                        LayoutEdit::Move {
                            tile,
                            row: 0,
                            gap: arrangement::layout_index(i),
                        },
                        EditOrigin::Automatic,
                    )?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn bonus(&self, t: TileKind) -> Option<&BonusConfig> {
        self.rules
            .setup
            .bonuses
            .iter()
            .find(|b| b.bonus_tiles.contains(&t))
    }
    fn expose(&mut self, p: SeatId, h: SeatTileId) -> ResultOf<EventId> {
        let tile = self.take(p, h)?;
        self.expose_bonus(p, tile)
    }
    fn expose_bonus(&mut self, p: SeatId, (tile, kind): Tile) -> ResultOf<EventId> {
        let role = self
            .bonus(kind)
            .ok_or(EngineError::InvalidArgument)?
            .role
            .clone();
        let id = self.emit(EventKind::FlowerExposed(FlowerRecord {
            seat: p,
            tile,
            kind,
            role,
        }));
        self.s.bonuses[p.index()].push((tile, kind));
        self.seat_mut(p).revealed.push(RevealedTile {
            kind,
            reason: "bonus".into(),
        });
        self.pay_animal_pair(p, kind)?;
        self.pay_flower_kong(p, kind)?;
        Ok(id)
    }
    fn opening_flowers(&mut self) -> ResultOf<()> {
        let policy = self.s.wall.procedure().opening_flower_policy;
        if policy == OpeningFlowerPolicy::None {
            return Ok(());
        }
        let order = std::iter::once(self.dealer)
            .chain(self.ordered(self.dealer))
            .collect::<Vec<_>>();
        loop {
            if self.s.opening_queue.is_empty() {
                for &p in &order {
                    let batch = self
                        .seat(p)
                        .hand
                        .iter()
                        .filter(|t| self.bonus(t.2).is_some_and(|b| b.auto_replace))
                        .map(|t| (p, t.1))
                        .collect::<Vec<_>>();
                    self.s.opening_queue.extend(batch);
                    if policy == OpeningFlowerPolicy::DealerAllThenNext
                        && !self.s.opening_queue.is_empty()
                    {
                        break;
                    }
                }
            }
            let Some((p, h)) = self.s.opening_queue.pop_front() else {
                return Ok(());
            };
            let event = self.expose(p, h)?;
            if self.flower_window(p, event, true)? || !self.opening_replacement(p, event)? {
                return Ok(());
            }
        }
    }
    fn opening_replacement(&mut self, p: SeatId, event: EventId) -> ResultOf<bool> {
        let drawn = self.draw_one(p, DrawCause::FlowerReplacement(event))?;
        if p != self.dealer {
            self.seat_mut(p).drawn = None;
        }
        Ok(drawn)
    }
    fn flower_window(&mut self, owner: SeatId, event: EventId, opening: bool) -> ResultOf<bool> {
        if !self.rules.winning.allow_flower_win {
            return Ok(false);
        }
        let face = self.s.bonuses[owner.index()]
            .last()
            .ok_or(EngineError::InvalidRecord)?
            .1;
        self.s.flower_offer = Some(FlowerOffer {
            owner,
            event,
            face,
            opening,
        });
        let mut players = self.ordered(owner);
        if opening || self.seat_count_flower_min() == Some(8) {
            players.insert(0, owner);
        }
        if let Some(p) = players.into_iter().find(|&p| self.can_flower_win(p)) {
            if p == owner && self.seat_count_flower_min() == Some(8) {
                self.self_win(p, true)?;
            } else {
                let phase = if opening {
                    Phase::Setup
                } else {
                    Phase::DiscardClaims
                };
                self.open_window(phase, Some(p), vec![p], None)?;
                self.s.window.simultaneous = true;
            }
            return Ok(true);
        }
        self.s.flower_offer = None;
        Ok(false)
    }
    pub(crate) fn seat_count_flower_min(&self) -> Option<u8> {
        self.rules
            .setup
            .bonuses
            .iter()
            .find_map(|b| b.flower_win_min)
    }
    pub(crate) fn finish_flower(&mut self, p: SeatId, a: Action) -> ResultOf<()> {
        if a == Action::FlowerWin {
            return self.self_win(p, true);
        }
        let offer = self
            .s
            .flower_offer
            .take()
            .ok_or(EngineError::InvalidRecord)?;
        self.s.window = Window::default();
        if !offer.opening {
            return self.draw(offer.owner, DrawCause::FlowerReplacement(offer.event));
        }
        if self.opening_replacement(offer.owner, offer.event)? {
            self.opening_flowers()?;
            if self.s.result.is_none() && self.s.flower_offer.is_none() {
                self.finish_opening()?;
            }
        }
        Ok(())
    }
    fn finish_opening(&mut self) -> ResultOf<()> {
        for p in std::iter::once(self.dealer).chain(self.ordered(self.dealer)) {
            if self.terminal_reds(p)? {
                return Ok(());
            }
            // The dealer has an opening turn and must choose the order of
            // forced extractions there. Other seats have no turn before the
            // first claim window, so resolve their replacements here.
            if p != self.dealer
                && self
                    .rules
                    .actions
                    .supported_actions
                    .contains(&ActionKind::SpecialKong)
            {
                while let Some(h) = self
                    .seat(p)
                    .hand
                    .iter()
                    .find(|t| self.forced_special(t.2))
                    .map(|t| t.1)
                {
                    let tile = self.take(p, h)?;
                    let id =
                        self.complete_kong(p, MeldKind::SpecialSingleKong, vec![tile], None, None)?;
                    if !self.draw_one(p, DrawCause::KongReplacement(id))? {
                        return Ok(());
                    }
                    self.seat_mut(p).drawn = None;
                    self.s.linked = None;
                    self.s.chained = false;
                }
            }
            self.sort_hand_automatic(p, None)?;
        }
        self.advance_setup()
    }
    pub(crate) fn interrupt(&mut self, p: SeatId) {
        self.s.ippatsu.clear();
        self.s.interrupted = true;
        self.s.deferred_seven.remove(&p);
    }
    pub(crate) fn clear_passes(&mut self, p: SeatId, draw: bool) {
        if draw {
            self.s.passed_pong.remove(p);
        }
        if !draw
            && (self.rules.setup.require_missing_suit
                || self.rules.setup.tile_inventory == TileInventorySpec::Kaxing84)
        {
            return;
        }
        self.s.missed_value.remove(p);
        self.s.passed_win.remove(p);
        let r = &mut self.seat_mut(p).restrictions;
        if !r
            .declared
            .iter()
            .any(|d| matches!(d, DeclarationKind::Riichi | DeclarationKind::DoubleRiichi))
        {
            r.missed_win_pass = false;
        }
    }
    pub(crate) fn advance_setup(&mut self) -> ResultOf<()> {
        loop {
            let step = self.s.opening;
            self.s.opening = match step {
                Opening::Bonus => Opening::Exchange,
                Opening::Exchange => Opening::Missing,
                Opening::Missing => Opening::Done,
                Opening::Done => break,
            };
            if match step {
                Opening::Bonus => self.rules.winning.allow_opening_win && !self.red_opening(),
                Opening::Exchange => self.rules.setup.exchange.is_some(),
                Opening::Missing => self.rules.setup.require_missing_suit,
                _ => false,
            } {
                self.s.opening = step;
                return self.open_window(Phase::Setup, None, self.active(), None);
            }
        }
        self.discard_due(self.dealer)
    }
    pub(crate) fn finish_setup(&mut self, answers: Vec<(SeatId, Action)>) -> ResultOf<()> {
        match self.s.opening {
            Opening::Bonus => {
                let mut answers = answers;
                if self.rules.id.as_str() == "fuzhou" {
                    answers
                        .sort_by_key(|(p, _)| p.offset_from(self.dealer, self.rules.seat_count()));
                }
                for (p, a) in answers {
                    if a == Action::OpeningWin {
                        self.pay_opening(p)?;
                        if self.s.result.is_some() || self.s.phase != Phase::Setup {
                            return Ok(());
                        }
                    }
                }
                self.s.opening = Opening::Exchange;
            }
            Opening::Exchange => {
                let spec = self
                    .rules
                    .setup
                    .exchange
                    .ok_or(EngineError::InvalidConfig)?;
                let n = self.rules.seat_count();
                let distance = match spec.direction_rule {
                    ExchangeDirection::CounterClockwise => 1,
                    ExchangeDirection::Clockwise => n.as_u8() - 1,
                    ExchangeDirection::Across => n.as_u8() / 2,
                    ExchangeDirection::DiceDetermined => {
                        1 + u8::try_from(
                            self.s.wall.dice_rolls().first().map_or(0, |r| r.sum())
                                % u16::from(n.as_u8() - 1),
                        )
                        .map_err(|_overflow| EngineError::InvalidConfig)?
                    }
                };
                let mut moved = vec![];
                for (p, a) in answers {
                    let Action::Exchange(hs) = a else {
                        return Err(EngineError::InvalidArgument);
                    };
                    let tiles = hs
                        .into_iter()
                        .map(|h| self.take(p, h))
                        .collect::<ResultOf<Vec<_>>>()?;
                    self.history
                        .get_mut(p)
                        .ok_or(EngineError::InvalidRecord)?
                        .push(VisibleEvent::Private(OwnFact::ExchangeSent(
                            tiles.iter().map(|t| t.1).collect(),
                        )));
                    moved.push((SeatId((p.0 + distance) % n.as_u8()), tiles));
                }
                for (p, tiles) in moved {
                    self.history
                        .get_mut(p)
                        .ok_or(EngineError::InvalidRecord)?
                        .push(VisibleEvent::Private(OwnFact::ExchangeReceived(
                            tiles.iter().map(|t| t.1).collect(),
                        )));
                    for tile in tiles {
                        self.add_tile(p, tile, false);
                    }
                    if p == self.dealer && self.seat(p).drawn.is_none() {
                        self.seat_mut(p).drawn = self.seat(p).hand.last().map(|t| t.1);
                    }
                    self.sort_hand_automatic(p, None)?;
                }
                self.s.opening = Opening::Missing;
            }
            Opening::Missing => {
                let mut all = SeatMap::new();
                for (p, a) in answers {
                    let Action::ChooseMissingSuit(s) = a else {
                        return Err(EngineError::InvalidArgument);
                    };
                    self.seat_mut(p).restrictions.missing_suit = Some(s);
                    all.insert(p, s);
                }
                for h in self.history.values_mut() {
                    h.push(VisibleEvent::Public(PublicFact::MissingSuitsRevealed(
                        all.clone(),
                    )));
                }
                self.s.opening = Opening::Done;
            }
            _ => return Err(EngineError::InvalidArgument),
        }
        self.advance_setup()
    }
    pub(crate) fn next_turn(&mut self, from: SeatId) -> ResultOf<()> {
        self.s.linked = None;
        self.s.chained = false;
        self.s.last_draw = None;
        self.s.after_call = None;
        if self.remaining() == 0 {
            return self.finish(SettlementReason::WallExhausted);
        }
        let p = *self.ordered(from).first().ok_or(EngineError::NoProgress)?;
        if self
            .s
            .segments
            .as_ref()
            .is_some_and(|left| left[p.index()] == 0)
        {
            return self.finish(SettlementReason::WallExhausted);
        }
        self.open_window(Phase::Draw, Some(p), vec![p], None)
    }
    pub(crate) fn can_replace(&self, p: SeatId) -> bool {
        if let Some(left) = &self.s.segments {
            return left[p.index()] > 0;
        }
        self.s.wall.clone().draw_replacement().is_some()
    }
    fn draw_one(&mut self, p: SeatId, cause: DrawCause) -> ResultOf<bool> {
        let tile = if let Some(left) = &mut self.s.segments {
            self.s
                .wall
                .draw_segment(left, p, cause != DrawCause::Ordinary)
        } else if cause == DrawCause::Ordinary {
            self.s.wall.draw_head()
        } else if self.s.phase == Phase::Setup && self.rules.id.as_str() == "fuzhou" {
            self.s.wall.advance_tail_marker(true)
        } else {
            self.s.wall.draw_replacement()
        };
        let Some((tile, kind)) = tile else {
            self.finish(SettlementReason::WallExhausted)?;
            return Ok(false);
        };
        self.add_tile(p, (tile, kind), true);
        let id = self.emit(EventKind::Drawn(Draw {
            seat: p,
            tile,
            kind,
            cause,
            revealed: false,
        }));
        if self.s.phase != Phase::Setup || p == self.dealer {
            self.s.last_draw = Some((id, cause));
        }
        Ok(true)
    }
    pub(crate) fn draw(&mut self, p: SeatId, cause: DrawCause) -> ResultOf<()> {
        self.s.after_call = None;
        if !matches!(cause, DrawCause::KongReplacement(_)) {
            self.s.linked = None;
            self.s.chained = false;
        }
        self.s.deferred_seven.remove(&p);
        self.clear_passes(p, true);
        if !self.draw_one(p, cause)? {
            return Ok(());
        }
        if self.terminal_reds(p)? {
            return Ok(());
        }
        if self.seat_count_flower_min() == Some(8) && self.can_flower_win(p) {
            return self.self_win(p, true);
        }
        self.discard_due(p)
    }
    pub(crate) fn discard_due(&mut self, p: SeatId) -> ResultOf<()> {
        self.s.edited = false;
        self.s.expired = false;
        let policy = self.sorting.get(p) == Some(&SortPlan::PolicyWithFallback);
        let allowance = policy.then_some(u8::from(self.seat(p).drawn.is_some()));
        self.seat_mut(p).restrictions.arrange_edits_remaining = allowance;
        self.open_window(Phase::Discard, Some(p), vec![p], None)
    }
    pub(crate) fn discard(
        &mut self,
        p: SeatId,
        h: SeatTileId,
        decl: Option<DeclarationKind>,
    ) -> ResultOf<()> {
        let (row, slot) = self
            .seat(p)
            .layout
            .find_tile(h)
            .ok_or(EngineError::InvalidArgument)?;
        self.s.ippatsu.remove(&p);
        let drawn = self.seat(p).drawn;
        let (tile, kind) = self.take(p, h)?;
        self.reverse_chi(p, kind)?;
        self.release_jing(p, tile);
        let seat = self.seat_mut(p);
        seat.drawn = None;
        seat.restrictions.post_chi_forbidden = None;
        seat.discards.push(VisibleDiscard {
            tile: kind,
            claimed: false,
            riichi_declaration: decl == Some(DeclarationKind::Riichi),
        });
        if let Some(d) = decl {
            let config = self.declaration(d)?;
            self.seat_mut(p).restrictions.declared.push(d);
            if config.exposes_hand {
                let declarer = self.seat_mut(p);
                declarer
                    .revealed
                    .extend(declarer.hand.iter().map(|t| RevealedTile {
                        kind: t.2,
                        reason: "declared".into(),
                    }));
            }
            for history in self.history.values_mut() {
                history.push(VisibleEvent::Public(PublicFact::Declared {
                    seat: p,
                    kind: d,
                }));
            }
            self.deposit(p, &config, false)?;
        }
        let discard = Discard {
            seat: p,
            tile,
            kind,
            from_row: arrangement::layout_index(row),
            from_slot: arrangement::layout_index(slot),
            is_tsumogiri: drawn == Some(h),
            linked_kong: self.s.linked,
        };
        let id = self.emit(EventKind::Discarded(discard));
        self.s.last_discard = Some((id, discard));
        if let Some(draw) = drawn.filter(|v| *v != h) {
            self.sort_hand_automatic(p, Some(draw))?;
        }
        self.refresh_furiten(p);
        if self.bonus(kind).is_some_and(|b| b.auto_replace) {
            self.s.river.insert(tile);
            return self.next_turn(p);
        }
        self.offer(
            p,
            (tile, kind),
            decl.map_or(ClaimSource::Discard, ClaimSource::Declaration),
            None,
        )
    }
    pub(crate) fn declaration(&self, kind: DeclarationKind) -> ResultOf<DeclarationConfig> {
        self.rules
            .actions
            .declarations
            .iter()
            .find(|d| d.kind == kind)
            .cloned()
            .ok_or(EngineError::InvalidArgument)
    }
    pub fn verify_tile_conservation(&self) -> ResultOf<()> {
        let mut ids = Vec::new();
        for seat in &self.s.seats {
            arrangement::validate_layout(
                &seat.layout,
                &seat.hand.iter().map(|t| t.1).collect::<Vec<_>>(),
            )?;
            ids.extend(seat.hand.iter().map(|t| t.0));
            for meld in &seat.melds {
                let physical = self
                    .s
                    .meld_tiles
                    .get(&meld.id)
                    .ok_or(EngineError::InvalidRecord)?;
                if !physical.iter().map(|t| t.1).eq(meld.tiles.iter().copied()) {
                    return Err(EngineError::InvalidRecord);
                }
                ids.extend(physical.iter().map(|t| t.0));
            }
        }
        ids.extend(&self.s.river);
        ids.extend(
            self.s
                .bonuses
                .iter()
                .flatten()
                .chain(&self.s.win_area)
                .chain(&self.s.markers)
                .map(|t| t.0),
        );
        if let Some(o) = self.s.window.offer {
            ids.push(o.tile);
        }
        self.s.wall.verify_conservation(&ids)
    }
}

// Regional dragon order is 中发白. Japanese dora use the separate 白发中 cycle.
pub(crate) fn regional_successor(k: TileKind) -> Option<TileKind> {
    match k {
        TileKind::Dragon(Dragon::Red) => Some(TileKind::Dragon(Dragon::Green)),
        TileKind::Dragon(Dragon::Green) => Some(TileKind::Dragon(Dragon::White)),
        TileKind::Dragon(Dragon::White) => Some(TileKind::Dragon(Dragon::Red)),
        TileKind::Suited { .. }
        | TileKind::Wind(_)
        | TileKind::Flower(_)
        | TileKind::Animal(_)
        | TileKind::Joker(_) => k.next_in_cycle(),
    }
}
