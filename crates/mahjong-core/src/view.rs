//! Unified seat visibility projector (`SeatView`, `VisibleEvent`) and incremental `SeatCursor`.
//!
//! Used consistently across live play, replay, and saved-position restoration so hidden
//! information (opponent hands, wall order, seeds, internal `PhysicalTileId`s, pending replies,
//! private restrictions, and concealed kongs) can never leak into any seat observation.

use mahjong_types::{
    Action, ArrangementMode, ArrangementView, ClaimSource, Deal, EngineError, Event, EventId,
    EventKind, HandLayout, KongRecord, LayoutEdit, Meld, MeldKind, OfferedTile, OwnFact, Phase,
    PhysicalTileId, ProjectionScope, PublicFact, PublicSeat, ResolvedRuleset, RevealedTile,
    SeatCursor, SeatDelta, SeatId, SeatMap, SeatSnapshot, SeatTileId, SeatView, TileCounts,
    TileKind, TileRef, VisibleEvent, VisibleLayout, VisibleMeld, VisibleMovement, VisibleSlot,
    WinOrigin, WinSource,
};

/// Returns `true` if the ruleset explicitly exposes concealed-kong tile faces to opponents.
///
/// Defaults to `false` so concealed kongs hide their faces (`None`) from opponents unless
/// a ruleset explicitly enables disclosure.
pub(crate) fn ruleset_exposes_concealed_kong(ruleset: &ResolvedRuleset) -> bool {
    ruleset.actions.priority.concealed_kong_visible
}

/// Project one [`Meld`] into a [`VisibleMeld`] for `recipient`.
fn project_visible_meld(
    meld: &Meld,
    owner: SeatId,
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
) -> VisibleMeld {
    let hide_faces = meld.kind == MeldKind::ConcealedKong
        && owner != recipient
        && !ruleset_exposes_concealed_kong(ruleset);

    let tiles = if hide_faces {
        vec![None; meld.tiles.len()]
    } else {
        meld.tiles.iter().copied().map(Some).collect()
    };

    VisibleMeld {
        id: meld.id,
        kind: meld.kind,
        tiles,
        from: meld.from,
    }
}

/// Project a [`KongRecord`] into a [`VisibleMeld`] for `recipient`.
fn project_visible_kong(
    kong: &KongRecord,
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
) -> VisibleMeld {
    let hide_faces = kong.kind == MeldKind::ConcealedKong
        && kong.seat != recipient
        && !ruleset_exposes_concealed_kong(ruleset);

    let tiles = if hide_faces {
        vec![None; kong.tiles.len()]
    } else {
        kong.tiles.iter().map(|&(_, k)| Some(k)).collect()
    };

    VisibleMeld {
        id: kong.meld_id,
        kind: kong.kind,
        tiles,
        from: kong.from,
    }
}

fn project_deal(
    deal: &Deal,
    recipient: SeatId,
    tile_resolver: &mut impl FnMut(SeatId, PhysicalTileId) -> Option<SeatTileId>,
) -> Vec<VisibleEvent> {
    let mut out = Vec::with_capacity(deal.hands.len());
    if let Some(own_tiles) = deal.hands.get(recipient) {
        let mut refs = Vec::with_capacity(own_tiles.len());
        for &(phys, kind) in own_tiles {
            if let Some(handle) = tile_resolver(recipient, phys) {
                refs.push(TileRef { handle, kind });
            }
        }
        out.push(VisibleEvent::OwnDeal(refs));
    }
    for (seat, hand) in deal.hands.iter() {
        if seat != recipient {
            out.push(VisibleEvent::PublicDeal {
                seat,
                count: hand.len().to_le_bytes()[0],
            });
        }
    }
    out
}

/// Project a single authoritative [`Event`] into zero or more [`VisibleEvent`]s for `recipient`,
/// respecting `arrangement_mode` for opponent `Arranged` events.
///
/// Note: `EventKind::HandStarted(Deal)` expands into `OwnDeal` for `recipient` plus one
/// `PublicDeal { seat, count }` for each other seat.
fn project_visible_events_for_event<F, M>(
    event: &Event,
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
    arrangement_mode: ArrangementMode,
    tile_resolver: &mut F,
    movement_resolver: &mut M,
) -> Vec<VisibleEvent>
where
    F: FnMut(SeatId, PhysicalTileId) -> Option<SeatTileId>,
    M: FnMut(SeatId, &LayoutEdit) -> Option<VisibleMovement>,
{
    match &event.kind {
        EventKind::HandStarted(deal) => project_deal(deal, recipient, tile_resolver),

        EventKind::BranchStarted(_) | EventKind::GameEnded(_) => Vec::new(),
        EventKind::PostWinFlipped(batch) => {
            vec![VisibleEvent::Public(PublicFact::PostWinFlipped {
                label: batch.label.clone(),
                tiles: batch.tiles.iter().map(|t| t.1).collect(),
            })]
        }

        EventKind::Attempted(action) => {
            let actor = event.cause.as_ref().map(|k| k.seat);
            if actor == Some(recipient) {
                if let Action::ChooseMissingSuit(suit) = action {
                    return vec![VisibleEvent::Private(OwnFact::MissingSuitChosen(*suit))];
                }
            }
            Vec::new()
        }

        EventKind::Expired(obligation_id) => {
            let actor = event.cause.as_ref().map(|k| k.seat);
            if actor == Some(recipient) {
                vec![VisibleEvent::Private(OwnFact::Expired(*obligation_id))]
            } else {
                Vec::new()
            }
        }

        EventKind::Violation(violation) => {
            if violation.offender == recipient {
                vec![VisibleEvent::Private(OwnFact::Violation(violation.clone()))]
            } else {
                Vec::new()
            }
        }

        EventKind::Arranged { seat, edit, .. } => {
            if *seat != recipient && !matches!(arrangement_mode, ArrangementMode::WithMoves) {
                return Vec::new();
            }
            match movement_resolver(*seat, edit) {
                Some(mv) => vec![VisibleEvent::Arranged(mv)],
                None => Vec::new(),
            }
        }

        EventKind::KongCompleted(kong) => {
            let meld = project_visible_kong(kong, recipient, ruleset);
            vec![VisibleEvent::Public(PublicFact::Melded {
                seat: kong.seat,
                meld,
            })]
        }

        EventKind::FlowerExposed(flower) => {
            vec![VisibleEvent::Public(PublicFact::FlowerExposed {
                seat: flower.seat,
                tile: flower.kind,
            })]
        }

        EventKind::Drawn(draw) => {
            if draw.seat == recipient {
                if let Some(handle) = tile_resolver(recipient, draw.tile) {
                    vec![VisibleEvent::OwnDraw(TileRef {
                        handle,
                        kind: draw.kind,
                    })]
                } else {
                    Vec::new()
                }
            } else {
                vec![VisibleEvent::OtherDraw {
                    seat: draw.seat,
                    revealed: if draw.revealed { Some(draw.kind) } else { None },
                }]
            }
        }

        EventKind::Discarded(discard) => {
            vec![VisibleEvent::Public(PublicFact::Discarded {
                seat: discard.seat,
                tile: discard.kind,
            })]
        }

        EventKind::ClaimOpened(offer) => {
            let hide_face = offer.source == ClaimSource::ConcealedKong
                && offer.from != recipient
                && !ruleset_exposes_concealed_kong(ruleset);
            vec![VisibleEvent::Offered(OfferedTile {
                source: offer.source,
                from: offer.from,
                kind: if hide_face { None } else { Some(offer.kind) },
            })]
        }

        EventKind::ClaimsResolved(resolution) => {
            vec![VisibleEvent::Public(PublicFact::ClaimsResolved(
                resolution.clone(),
            ))]
        }

        EventKind::Melded(meld) => {
            let Some(owner) = event.cause.as_ref().map(|key| key.seat) else {
                return Vec::new();
            };
            let visible_meld = project_visible_meld(meld, owner, recipient, ruleset);
            vec![VisibleEvent::Public(PublicFact::Melded {
                seat: owner,
                meld: visible_meld,
            })]
        }

        EventKind::Won {
            seat,
            source,
            score,
        } => {
            vec![VisibleEvent::Public(PublicFact::Won {
                seat: *seat,
                source: source.clone(),
                score: score.clone(),
            })]
        }

        EventKind::KongCandidates {
            seat, candidates, ..
        } => {
            vec![VisibleEvent::Public(PublicFact::KongCandidates {
                seat: *seat,
                candidates: candidates.map(|(_, tile)| tile),
            })]
        }
        EventKind::Paid(transfer) => {
            let mut public = transfer.clone();
            public.kong_event_id = None;
            vec![VisibleEvent::Public(PublicFact::Paid(public))]
        }

        EventKind::HandSettled(settlement) => {
            let mut public = settlement.clone();
            for transfer in &mut public.transfers {
                transfer.kong_event_id = None;
            }
            vec![VisibleEvent::Public(PublicFact::HandSettled(public))]
        }
    }
}

/// A seat history and its private mapping from authoritative causes to visible
/// positions. Unrecorded sibling branches and hidden events have no mapping.
#[derive(Default)]
pub(crate) struct VisibleHistory {
    pub(crate) events: Vec<VisibleEvent>,
    links: std::collections::BTreeMap<EventId, EventId>,
}

impl VisibleHistory {
    pub(crate) fn len(&self) -> usize {
        self.events.len()
    }

    pub(crate) fn push(&mut self, event: VisibleEvent) {
        self.events.push(event);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.events.truncate(len);
        self.links.retain(|_, pos| pos.0 <= len as u64);
    }

    pub(crate) fn append(
        &mut self,
        event: &Event,
        recipient: SeatId,
        ruleset: &ResolvedRuleset,
        seats: &[SeatSnapshot],
        movement: Option<VisibleMovement>,
    ) {
        let own = &seats[recipient.index()];
        let visible = project_visible_events_for_event(
            event,
            recipient,
            ruleset,
            ArrangementMode::WithMoves,
            &mut |_, id| own.hand.iter().find(|t| t.0 == id).map(|t| t.1),
            &mut |_, _| movement,
        );
        self.append_projected(event, visible);
        match &event.kind {
            EventKind::Discarded(d) => {
                // The declaration has already committed and populated the public
                // part of this seat. Never copy a later draw into this reveal.
                let seat = &seats[d.seat.index()];
                if seat.revealed.iter().any(|t| t.reason == "declared")
                    && !self.events.iter().any(|e| {
                        matches!(e, VisibleEvent::Public(
                        PublicFact::HandRevealed { seat: revealed_seat, .. }) if *revealed_seat == d.seat)
                    })
                {
                    self.push(VisibleEvent::Public(PublicFact::HandRevealed {
                        seat: d.seat,
                        tiles: public_reveals(&seat.revealed)
                            .into_iter()
                            .filter(|t| t.reason == "declared")
                            .map(|t| t.kind)
                            .collect(),
                    }));
                }
            }
            EventKind::Won {
                seat,
                source: WinSource::Other(WinOrigin::OpeningWin),
                score,
            } => {
                let tiles = opening_evidence(&seats[seat.index()], score);
                if !tiles.is_empty() {
                    self.push(VisibleEvent::Public(PublicFact::OpeningEvidence {
                        seat: *seat,
                        tiles,
                    }));
                }
            }
            EventKind::HandStarted(_)
            | EventKind::BranchStarted(_)
            | EventKind::Attempted(_)
            | EventKind::Expired(_)
            | EventKind::Violation(_)
            | EventKind::Arranged { .. }
            | EventKind::KongCompleted(_)
            | EventKind::KongCandidates { .. }
            | EventKind::FlowerExposed(_)
            | EventKind::PostWinFlipped(_)
            | EventKind::Drawn(_)
            | EventKind::ClaimOpened(_)
            | EventKind::ClaimsResolved(_)
            | EventKind::Melded(_)
            | EventKind::Won { .. }
            | EventKind::Paid(_)
            | EventKind::HandSettled(_)
            | EventKind::GameEnded(_) => {}
        }
    }

    fn append_projected(&mut self, event: &Event, mut visible: Vec<VisibleEvent>) {
        if visible.is_empty() {
            return;
        }
        for item in &mut visible {
            item.remap_links(|id| self.links.get(&id).copied());
        }
        if matches!(
            event.kind,
            EventKind::HandStarted(_)
                | EventKind::Drawn(_)
                | EventKind::Discarded(_)
                | EventKind::ClaimOpened(_)
                | EventKind::KongCompleted(_)
                | EventKind::FlowerExposed(_)
                | EventKind::KongCandidates { .. }
        ) {
            self.links
                .insert(event.sequence, EventId(self.len() as u64 + 1));
        }
        self.events.extend(visible);
    }
}

// 宝 is added privately by Game. A declaration is appended as one batch
// of faces in acquisition order. Only the layout may expose slot order.
fn public_reveals(revealed: &[RevealedTile]) -> Vec<RevealedTile> {
    let mut tiles: Vec<_> = revealed
        .iter()
        .filter(|t| t.reason != "bao")
        .cloned()
        .collect();
    for batch in tiles.chunk_by_mut(|a, b| a.reason == b.reason) {
        if batch[0].reason == "declared" {
            batch.sort_unstable_by_key(|t| t.kind);
        }
    }
    tiles
}

// Show one quad and/or two distinct sets. Overlapping proofs share physical
// copies. Absence awards are already identified in the public score.
fn opening_evidence(seat: &SeatSnapshot, score: &mahjong_types::WinScore) -> Vec<TileKind> {
    let awarded = |id: &str| score.patterns.iter().any(|a| a.pattern.as_str() == id);
    let counts = TileCounts::from_tiles(seat.hand.iter().map(|t| t.2.base_kind()));
    let quad = counts
        .iter()
        .find_map(|(kind, n)| (n == 4 && awarded("si_xi")).then_some(kind));
    let sets = if awarded("liu_liu_shun") {
        2 - usize::from(quad.is_some())
    } else {
        0
    };
    let triplets = counts
        .iter()
        .filter(|(kind, n)| *n >= 3 && Some(*kind) != quad)
        .map(|(kind, _)| (kind, 3))
        .take(sets);
    let mut tiles = Vec::new();
    for (face, n) in quad.into_iter().map(|kind| (kind, 4)).chain(triplets) {
        tiles.extend(
            seat.hand
                .iter()
                .map(|t| t.2)
                .filter(|k| k.base_kind() == face)
                .take(n),
        );
    }
    tiles
}

#[cfg(test)]
fn project_visible_history<F, M>(
    events: &[Event],
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
    arrangement_mode: ArrangementMode,
    tile_resolver: &mut F,
    movement_resolver: &mut M,
) -> Vec<VisibleEvent>
where
    F: FnMut(SeatId, PhysicalTileId) -> Option<SeatTileId>,
    M: FnMut(SeatId, &LayoutEdit) -> Option<VisibleMovement>,
{
    let mut history = VisibleHistory::default();
    for event in events {
        let projected = project_visible_events_for_event(
            event,
            recipient,
            ruleset,
            arrangement_mode,
            tile_resolver,
            movement_resolver,
        );
        history.append_projected(event, projected);
    }
    history.events
}

/// All authoritative inputs needed to project one [`SeatView`] for `recipient`.
pub(crate) struct SeatViewContext<'a> {
    pub recipient: SeatId,
    pub phase: Phase,
    pub dealer: SeatId,
    pub turn: Option<SeatId>,
    pub remaining: u16,
    pub seats: &'a [SeatSnapshot],
    pub ruleset: &'a ResolvedRuleset,
    pub arrangement_mode: ArrangementMode,
    /// `true` once opening missing-suit selections have been revealed publicly to all seats.
    pub missing_suits_public: bool,
    pub visible_history: Vec<VisibleEvent>,
    /// Optional explicit revealed opponent layouts (e.g. a declared open hand); falls back to masked slots.
    pub revealed_opponent_layouts: &'a SeatMap<VisibleLayout>,
    /// Optional opponent visible movements used only when `arrangement_mode == ArrangementMode::WithMoves`.
    pub opponent_moves: &'a SeatMap<Vec<VisibleMovement>>,
}

/// Build an owned, hidden-info-isolated [`SeatView`] for `ctx.recipient`.
pub(crate) fn project_seat_view(ctx: SeatViewContext<'_>) -> SeatView {
    let recipient = ctx.recipient;

    let mut own_hand = Vec::new();
    let mut own_drawn = None;
    let mut own_restrictions = Default::default();
    let mut own_layout = HandLayout::default();
    let mut others = SeatMap::new();
    let mut table = Vec::with_capacity(ctx.seats.len());

    for seat_snap in ctx.seats {
        if seat_snap.seat == recipient {
            own_hand = seat_snap
                .hand
                .iter()
                .map(|&(_, handle, kind)| TileRef { handle, kind })
                .collect();
            own_drawn = seat_snap.drawn;
            own_restrictions = seat_snap.restrictions.clone();
            own_layout = seat_snap.layout.clone();
        } else {
            let masked_layout = ctx
                .revealed_opponent_layouts
                .get(seat_snap.seat)
                .cloned()
                .unwrap_or_else(|| mask_layout(&seat_snap.layout));

            let arr_view = match ctx.arrangement_mode {
                ArrangementMode::Hidden => ArrangementView::Hidden,
                ArrangementMode::LayoutOnly => ArrangementView::LayoutOnly(masked_layout),
                ArrangementMode::WithMoves => ArrangementView::WithMoves {
                    layout: masked_layout,
                    moves: ctx
                        .opponent_moves
                        .get(seat_snap.seat)
                        .cloned()
                        .unwrap_or_default(),
                },
            };
            others.insert(seat_snap.seat, arr_view);
        }

        let visible_melds = seat_snap
            .melds
            .iter()
            .map(|m| project_visible_meld(m, seat_snap.seat, recipient, ctx.ruleset))
            .collect();

        let public_missing_suit = if seat_snap.seat == recipient || ctx.missing_suits_public {
            seat_snap.restrictions.missing_suit
        } else {
            None
        };

        table.push(PublicSeat {
            seat: seat_snap.seat,
            active: seat_snap.active,
            score: seat_snap.score,
            concealed_count: seat_snap.hand.len().to_le_bytes()[0],
            melds: visible_melds,
            discards: seat_snap.discards.clone(),
            revealed: public_reveals(&seat_snap.revealed),
            declared: seat_snap.restrictions.declared.clone(),
            missing_suit: public_missing_suit,
        });
    }

    // Pooled inputs omit history, but still need the sets already revealed
    // for opening awards. Do not add them to physical tile ownership zones.
    for event in &ctx.visible_history {
        if let VisibleEvent::Public(PublicFact::OpeningEvidence { seat, tiles }) = event {
            if let Some(owner) = table.iter_mut().find(|p| p.seat == *seat) {
                owner
                    .revealed
                    .extend(tiles.iter().map(|&kind| RevealedTile {
                        kind,
                        reason: "opening".into(),
                    }));
            }
        }
    }
    SeatView {
        public_indicator_faces: Vec::new(),
        seat: recipient,
        phase: ctx.phase,
        dealer: ctx.dealer,
        turn: ctx.turn,
        hand: own_hand,
        drawn: own_drawn,
        own: own_restrictions,
        layout: own_layout,
        others,
        table,
        remaining: ctx.remaining,
        history: if ctx.arrangement_mode == ArrangementMode::WithMoves {
            ctx.visible_history
        } else {
            mahjong_types::filter_movements(&ctx.visible_history, Some(recipient))
        },
    }
}

/// Mask an opponent's [`HandLayout`] into a [`VisibleLayout`] with all tile faces hidden (`None`)
/// and no private [`SeatTileId`] handles.
fn mask_layout(layout: &HandLayout) -> VisibleLayout {
    VisibleLayout {
        rows: layout
            .rows
            .iter()
            .map(|row| vec![VisibleSlot { revealed: None }; row.len()])
            .collect(),
    }
}

/// Validate `after` against `scope` and `history.len()`, returning the incremental [`SeatDelta`].
///
/// Rejects any mismatched `session_nonce`, `hand`, `branch`, `seat`, or out-of-bounds offset with
/// `Err(EngineError::InvalidCursor)`.
pub(crate) fn validate_and_slice_cursor(
    history: &[VisibleEvent],
    scope: ProjectionScope,
    after: Option<&SeatCursor>,
) -> Result<SeatDelta, EngineError> {
    let start_offset = match after {
        None => 0,
        Some(cursor) => {
            if cursor.scope() != scope || cursor.offset() > history.len() {
                return Err(EngineError::InvalidCursor);
            }
            cursor.offset()
        }
    };

    Ok(SeatDelta {
        events: history[start_offset..].to_vec(),
        next: SeatCursor::new(scope, history.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::{
        ActionRules, BranchId, ClaimPriorityConfig, ClaimTimingConfig, ContinuationMode, Discard,
        Draw, DrawCause, EditOrigin, EndRules, ExactRatio, HandId, MeldId, MovementKind,
        NativeAmount, NativeScore, PaymentRules, ReferenceWinSpec, Rule, RuleId, RulesetId,
        RulesetVersion, ScoringRules, SeatCount, SeatRestrictions, SelfDrawPaymentRule, SetupRules,
        Suit, TileInventorySpec, VisibleDiscard, WallCursor, WallProcedure, WallStateSnapshot,
        WinRules, WinScore,
    };

    fn dummy_ruleset() -> ResolvedRuleset {
        ResolvedRuleset {
            id: RulesetId::new("test"),
            version: RulesetVersion::new("1.0"),
            rules: Vec::new(),
            setup: SetupRules {
                seat_count: SeatCount::Four,
                starting_hand_size: 13,
                tile_inventory: TileInventorySpec::Standard108,
                wall_procedure: WallProcedure::sichuan_practice(),
                exchange: None,
                require_missing_suit: true,
                bonuses: Vec::new(),
                wildcards: Vec::new(),
            },
            actions: ActionRules {
                supported_actions: Vec::new(),
                declarations: Vec::new(),
                priority: ClaimPriorityConfig::default(),
                timing: ClaimTimingConfig::default(),
            },
            winning: WinRules {
                accepted_shapes: Vec::new(),
                min_score_points: 0,
                min_score_excludes_bonus: false,
                require_qualifying_pattern: false,
                allow_opening_win: false,
                allow_flower_win: false,
            },
            scoring: ScoringRules {
                patterns: Vec::new(),
                max_fan: None,
                max_native: None,
                base_points: 1,
            },
            payments: PaymentRules {
                self_draw: SelfDrawPaymentRule::AllActiveEqual,
                kong_rules: Vec::new(),
                settlement_rules: Vec::new(),
                reference_win: ReferenceWinSpec {
                    description: "ref".into(),
                    reference_native_gain: NativeAmount(1),
                    target_beans: ExactRatio::from_int(100),
                },
            },
            continuation: EndRules {
                continuation: ContinuationMode::EndOnFirstWin,
            },
            reference_rate: ExactRatio::from_int(100),
            provisional: true,
            edition_note: String::new(),
        }
    }

    #[test]
    fn hidden_info_isolation_for_draws_kongs_and_arrangements() {
        let ruleset = dummy_ruleset();
        let mut deal_hands = SeatMap::new();
        deal_hands.insert(
            SeatId::EAST,
            vec![(PhysicalTileId(0), TileKind::suited(Suit::Wan, 1))],
        );
        deal_hands.insert(
            SeatId::WEST,
            vec![(PhysicalTileId(1), TileKind::suited(Suit::Tong, 9))],
        );

        let events = vec![
            Event {
                sequence: EventId(1),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: EventKind::HandStarted(Deal {
                    dealer_streak: 0,
                    honba: 0,
                    deal_seed: None,
                    hand: HandId(1),
                    dealer: SeatId::EAST,
                    wall: WallStateSnapshot {
                        wall_order: Vec::new(),
                        dice_rolls: Vec::new(),
                        break_index: 0,
                        protected_slot: None,
                        cursor: WallCursor {
                            head: 0,
                            tail: 0,
                            dead_wall_start: 0,
                            dead_wall_end: 0,
                            live_remaining: 0,
                            replacements_drawn: 0,
                        },
                        revealed_indicators: Vec::new(),
                        revealed_ura_dora: Vec::new(),
                        post_win_flips: Vec::new(),
                    },
                    hands: deal_hands,
                    starting_scores: SeatMap::new(),
                }),
            },
            // West draws a concealed tile (revealed = false).
            Event {
                sequence: EventId(2),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: EventKind::Drawn(Draw {
                    seat: SeatId::WEST,
                    tile: PhysicalTileId(2),
                    kind: TileKind::suited(Suit::Tiao, 7),
                    cause: DrawCause::Ordinary,
                    revealed: false,
                }),
            },
            // West declares a concealed kong.
            Event {
                sequence: EventId(3),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: EventKind::KongCompleted(KongRecord {
                    seat: SeatId::WEST,
                    meld_id: MeldId(1),
                    kind: MeldKind::ConcealedKong,
                    tiles: vec![
                        (PhysicalTileId(10), TileKind::suited(Suit::Tiao, 7)),
                        (PhysicalTileId(11), TileKind::suited(Suit::Tiao, 7)),
                        (PhysicalTileId(12), TileKind::suited(Suit::Tiao, 7)),
                        (PhysicalTileId(13), TileKind::suited(Suit::Tiao, 7)),
                    ],
                    from: None,
                }),
            },
            // West rearranges tiles.
            Event {
                sequence: EventId(4),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: EventKind::Arranged {
                    seat: SeatId::WEST,
                    edit: LayoutEdit::Merge,
                    revision: 1,
                    origin: EditOrigin::Automatic,
                },
            },
        ];

        check_private_projection(&events, &ruleset);

        // Project for East with ArrangementMode::Hidden.
        let east_hist = project_visible_history(
            &events,
            SeatId::EAST,
            &ruleset,
            ArrangementMode::Hidden,
            &mut |_, phys| Some(SeatTileId(phys.0 as u32 + 100)),
            &mut |seat, _| {
                Some(VisibleMovement {
                    seat,
                    kind: MovementKind::Merge,
                    from_row: Some(1),
                    from_slot: Some(0),
                    to_row: Some(0),
                    to_slot: Some(1),
                })
            },
        );

        // East sees: OwnDeal (1m), PublicDeal (West, 1), OtherDraw (West, revealed: None),
        // Melded (West ConcealedKong with 4x None). West's Arranged event is omitted!
        assert_eq!(east_hist.len(), 4);
        assert!(
            matches!(&east_hist[0], VisibleEvent::OwnDeal(t) if t.len() == 1 && t[0].kind == TileKind::suited(Suit::Wan, 1))
        );
        assert_eq!(
            east_hist[1],
            VisibleEvent::PublicDeal {
                seat: SeatId::WEST,
                count: 1
            }
        );
        assert_eq!(
            east_hist[2],
            VisibleEvent::OtherDraw {
                seat: SeatId::WEST,
                revealed: None
            }
        );
        match &east_hist[3] {
            VisibleEvent::Public(PublicFact::Melded { seat, meld }) => {
                assert_eq!(*seat, SeatId::WEST);
                assert_eq!(meld.kind, MeldKind::ConcealedKong);
                assert_eq!(meld.tiles, vec![None, None, None, None]);
            }
            other => panic!("expected concealed kong meld, got {other:?}"),
        }

        // West sees its OWN concealed kong faces and its own draw!
        let west_hist = project_visible_history(
            &events,
            SeatId::WEST,
            &ruleset,
            ArrangementMode::Hidden,
            &mut |_, phys| Some(SeatTileId(phys.0 as u32 + 200)),
            &mut |seat, _| {
                Some(VisibleMovement {
                    seat,
                    kind: MovementKind::Merge,
                    from_row: Some(1),
                    from_slot: Some(0),
                    to_row: Some(0),
                    to_slot: Some(1),
                })
            },
        );
        assert!(matches!(
            &west_hist[2],
            VisibleEvent::OwnDraw(t) if t.kind == TileKind::suited(Suit::Tiao, 7)
        ));
        match &west_hist[3] {
            VisibleEvent::Public(PublicFact::Melded { meld, .. }) => {
                assert_eq!(meld.tiles, vec![Some(TileKind::suited(Suit::Tiao, 7)); 4]);
            }
            other => panic!("expected own concealed kong with faces, got {other:?}"),
        }
    }

    #[test]
    fn visible_since_concatenation_equals_history_and_rejects_mismatched_cursor() {
        let history = vec![
            VisibleEvent::PublicDeal {
                seat: SeatId::SOUTH,
                count: 13,
            },
            VisibleEvent::OtherDraw {
                seat: SeatId::SOUTH,
                revealed: None,
            },
            VisibleEvent::Public(PublicFact::Discarded {
                seat: SeatId::SOUTH,
                tile: TileKind::suited(Suit::Wan, 5),
            }),
        ];

        let scope = ProjectionScope {
            session_nonce: 7,
            hand: HandId(1),
            branch: BranchId(0),
            seat: SeatId::EAST,
        };

        // Read prefix [0..1]
        let d1 = validate_and_slice_cursor(&history[..1], scope, None).unwrap();
        assert_eq!(d1.events.len(), 1);
        assert_eq!(d1.next.offset(), 1);

        // Repeating same read at frozen boundary returns identical delta.
        let d1_repeat = validate_and_slice_cursor(&history[..1], scope, None).unwrap();
        assert_eq!(d1, d1_repeat);

        // Read remainder [1..3]
        let d2 = validate_and_slice_cursor(&history, scope, Some(&d1.next)).unwrap();
        assert_eq!(d2.events.len(), 2);
        assert_eq!(d2.next.offset(), 3);

        // Concatenated deltas == full history.
        let mut combined = d1.events;
        combined.extend(d2.events);
        assert_eq!(combined, history);

        // Mismatched session_nonce, hand, branch, seat, or out-of-bounds offset -> InvalidCursor.
        let bad_session = SeatCursor::new(
            ProjectionScope {
                session_nonce: 8,
                ..scope
            },
            1,
        );
        let bad_hand = SeatCursor::new(
            ProjectionScope {
                hand: HandId(2),
                ..scope
            },
            1,
        );
        let bad_branch = SeatCursor::new(
            ProjectionScope {
                branch: BranchId(1),
                ..scope
            },
            1,
        );
        let bad_seat = SeatCursor::new(
            ProjectionScope {
                seat: SeatId::WEST,
                ..scope
            },
            1,
        );
        let bad_offset = SeatCursor::new(scope, 4);

        for bad in [bad_session, bad_hand, bad_branch, bad_seat, bad_offset] {
            assert_eq!(
                validate_and_slice_cursor(&history, scope, Some(&bad)),
                Err(EngineError::InvalidCursor)
            );
        }
    }

    #[test]
    fn public_reveals_sort_only_the_declared_hand_and_omit_bao() {
        let tile = |rank, reason: &str| RevealedTile {
            kind: wan(rank),
            reason: reason.into(),
        };
        let public = public_reveals(&[
            tile(9, "win"),
            tile(7, "win"),
            tile(8, "declared"),
            tile(2, "declared"),
            tile(2, "declared"),
            tile(3, "bao"),
        ]);
        assert_eq!(
            public,
            [
                tile(9, "win"),
                tile(7, "win"),
                tile(2, "declared"),
                tile(2, "declared"),
                tile(8, "declared"),
            ]
        );
    }

    #[test]
    fn project_seat_view_preserves_claimed_discards_and_masks_opponent_restrictions() {
        let ruleset = dummy_ruleset();
        let east_snap = SeatSnapshot {
            seat: SeatId::EAST,
            active: true,
            score: NativeScore(1000),
            hand: vec![(
                PhysicalTileId(0),
                SeatTileId(1),
                TileKind::suited(Suit::Wan, 1),
            )],
            drawn: Some(SeatTileId(1)),
            layout: HandLayout {
                rows: vec![vec![SeatTileId(1)]],
            },
            layout_revision: 0,
            melds: Vec::new(),
            discards: vec![VisibleDiscard {
                tile: TileKind::suited(Suit::Tong, 3),
                claimed: true,
                riichi_declaration: false,
            }],
            revealed: Vec::new(),
            restrictions: SeatRestrictions {
                missing_suit: Some(Suit::Tiao),
                in_furiten: true,
                ..Default::default()
            },
        };
        let west_snap = SeatSnapshot {
            seat: SeatId::WEST,
            active: true,
            score: NativeScore(1000),
            hand: vec![(
                PhysicalTileId(1),
                SeatTileId(2),
                TileKind::suited(Suit::Tong, 9),
            )],
            drawn: None,
            layout: HandLayout {
                rows: vec![vec![SeatTileId(2)]],
            },
            layout_revision: 0,
            melds: Vec::new(),
            discards: Vec::new(),
            revealed: Vec::new(),
            restrictions: SeatRestrictions {
                missing_suit: Some(Suit::Wan),
                missed_win_pass: true,
                ..Default::default()
            },
        };

        let view = project_seat_view(SeatViewContext {
            recipient: SeatId::EAST,
            phase: Phase::Discard,
            dealer: SeatId::EAST,
            turn: Some(SeatId::EAST),
            remaining: 50,
            seats: &[east_snap, west_snap],
            ruleset: &ruleset,
            arrangement_mode: ArrangementMode::LayoutOnly,
            missing_suits_public: false,
            visible_history: Vec::new(),
            revealed_opponent_layouts: &SeatMap::new(),
            opponent_moves: &SeatMap::new(),
        });

        assert_eq!(view.own.missing_suit, Some(Suit::Tiao));
        assert!(view.own.in_furiten);
        // West's private missing_suit is hidden until missing_suits_public = true.
        let west_public = view.table.iter().find(|s| s.seat == SeatId::WEST).unwrap();
        assert_eq!(west_public.missing_suit, None);
        assert_eq!(west_public.concealed_count, 1);

        // West's layout is masked with revealed: None.
        assert_eq!(
            view.others.get(SeatId::WEST),
            Some(&ArrangementView::LayoutOnly(VisibleLayout {
                rows: vec![vec![VisibleSlot { revealed: None }]]
            }))
        );

        // East's claimed discard stays in river with claimed = true.
        let east_public = view.table.iter().find(|s| s.seat == SeatId::EAST).unwrap();
        assert_eq!(east_public.discards.len(), 1);
        assert!(east_public.discards[0].claimed);
    }

    fn check_private_projection(events: &[Event], ruleset: &ResolvedRuleset) {
        use mahjong_types::{Account, DealSeedRecord, PaymentReason, ShuffleSeed, Transfer};
        let project = |event: &Event| {
            project_visible_events_for_event(
                event,
                SeatId::EAST,
                ruleset,
                ArrangementMode::WithMoves,
                &mut |_, _| None,
                &mut |_, _| None,
            )
        };
        let before = project(&events[0]);
        let mut seeded = events[0].clone();
        let EventKind::HandStarted(deal) = &mut seeded.kind else {
            panic!("expected deal")
        };
        deal.deal_seed = Some(DealSeedRecord {
            seed: ShuffleSeed(99),
            generator_version: "test-version".into(),
            stream_tag: 37,
        });
        assert_eq!(before, project(&seeded));
        let mut paid = events[0].clone();
        let mut receipt = Transfer {
            from: Account::Seat(SeatId::EAST),
            to: Account::Seat(SeatId::SOUTH),
            reason: PaymentReason::KongRefund,
            native: ExactRatio::ONE,
            beans: ExactRatio::from_int(100),
            kong_event_id: Some(EventId(41)),
        };
        paid.kind = EventKind::Paid(receipt.clone());
        receipt.kong_event_id = None;
        assert_eq!(
            project(&paid),
            [VisibleEvent::Public(PublicFact::Paid(receipt))]
        );
    }
    fn wan(rank: u8) -> TileKind {
        TileKind::suited(Suit::Wan, rank)
    }

    #[test]
    fn won_source_event_ids_do_not_leak_hidden_opponent_events() {
        let ruleset = dummy_ruleset();

        let make_history = |insert_hidden_opponent_events: bool| {
            let mut events = Vec::new();
            let mut seq = 1u64;

            events.push(Event {
                sequence: EventId(seq),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: mahjong_types::EventKind::Drawn(Draw {
                    seat: SeatId::SOUTH,
                    tile: PhysicalTileId(1),
                    kind: wan(5),
                    cause: DrawCause::Ordinary,
                    revealed: false,
                }),
            });
            seq += 1;

            if insert_hidden_opponent_events {
                // Hidden opponent arrangement (omitted under ArrangementMode::Hidden)
                // and hidden opponent attempt.
                events.push(Event {
                    sequence: EventId(seq),
                    hand: HandId(1),
                    branch: BranchId(0),
                    cause: None,
                    kind: mahjong_types::EventKind::Arranged {
                        seat: SeatId::WEST,
                        edit: LayoutEdit::Merge,
                        revision: 1,
                        origin: EditOrigin::Voluntary,
                    },
                });
                seq += 1;

                events.push(Event {
                    sequence: EventId(seq),
                    hand: HandId(1),
                    branch: BranchId(0),
                    cause: None,
                    kind: mahjong_types::EventKind::Attempted(Action::Pass),
                });
                seq += 1;
            }

            let discard_seq = EventId(seq);
            events.push(Event {
                sequence: discard_seq,
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: mahjong_types::EventKind::Discarded(Discard {
                    seat: SeatId::SOUTH,
                    tile: PhysicalTileId(1),
                    kind: wan(5),
                    from_row: 0,
                    from_slot: 0,
                    is_tsumogiri: true,
                    linked_kong: None,
                }),
            });
            seq += 1;

            events.push(Event {
                sequence: EventId(seq),
                hand: HandId(1),
                branch: BranchId(0),
                cause: None,
                kind: mahjong_types::EventKind::Won {
                    seat: SeatId::NORTH,
                    source: WinSource::Discard {
                        discard: discard_seq,
                        from: SeatId::SOUTH,
                    },
                    score: WinScore {
                        patterns: Vec::new(),
                        native_gain: NativeAmount(1),
                        gold_beans: ExactRatio::from_int(100),
                    },
                },
            });

            project_visible_history(
                &events,
                SeatId::EAST,
                &ruleset,
                ArrangementMode::Hidden,
                &mut |_, phys| Some(SeatTileId(phys.0 as u32 + 1)),
                &mut |seat, _| {
                    Some(VisibleMovement {
                        seat,
                        kind: MovementKind::Merge,
                        from_row: Some(1),
                        from_slot: Some(0),
                        to_row: Some(0),
                        to_slot: Some(1),
                    })
                },
            )
        };

        let without_hidden = make_history(false);
        let with_hidden = make_history(true);

        // East's projected history must be invariant to hidden opponent events.
        assert_eq!(without_hidden, with_hidden);
        assert!(matches!(
            with_hidden.last(),
            Some(VisibleEvent::Public(PublicFact::Won {
                source: WinSource::Discard {
                    discard: EventId(2),
                    ..
                },
                ..
            }))
        ));
    }

    #[test]
    fn causeless_melded_concealed_kong_does_not_attribute_to_east_or_expose_faces() {
        let ruleset = dummy_ruleset();
        let event = Event {
            sequence: EventId(10),
            hand: HandId(1),
            branch: BranchId(0),
            cause: None,
            kind: mahjong_types::EventKind::Melded(Meld {
                id: MeldId(1),
                kind: MeldKind::ConcealedKong,
                tiles: vec![wan(9); 4],
                claimed_tile: None,
                from: None,
                concealed: true,
            }),
        };

        let visible = project_visible_events_for_event(
            &event,
            SeatId::EAST,
            &ruleset,
            ArrangementMode::Hidden,
            &mut |_, _| None,
            &mut |_, _| None,
        );

        assert!(visible.is_empty());
    }

    #[test]
    fn negated_expose_concealed_kong_rule_id_does_not_expose_faces() {
        let mut ruleset = dummy_ruleset();
        ruleset.rules.push(Rule {
            id: RuleId::new("no_expose_concealed_kong"),
            clauses: Vec::new(),
        });

        assert!(!ruleset_exposes_concealed_kong(&ruleset));
        ruleset.actions.priority.concealed_kong_visible = true;
        assert!(ruleset_exposes_concealed_kong(&ruleset));
    }

    #[test]
    fn project_seat_view_strips_opponent_arranged_events_when_moves_hidden() {
        let ruleset = dummy_ruleset();
        let east_snap = SeatSnapshot {
            seat: SeatId::EAST,
            active: true,
            score: NativeScore(0),
            hand: vec![(PhysicalTileId(0), SeatTileId(1), wan(1))],
            drawn: None,
            layout: HandLayout {
                rows: vec![vec![SeatTileId(1)]],
            },
            layout_revision: 0,
            melds: Vec::new(),
            discards: Vec::new(),
            revealed: Vec::new(),
            restrictions: SeatRestrictions::default(),
        };
        let west_snap = SeatSnapshot {
            seat: SeatId::WEST,
            active: true,
            score: NativeScore(0),
            hand: vec![(PhysicalTileId(1), SeatTileId(2), wan(2))],
            drawn: None,
            layout: HandLayout {
                rows: vec![vec![SeatTileId(2)]],
            },
            layout_revision: 0,
            melds: Vec::new(),
            discards: Vec::new(),
            revealed: Vec::new(),
            restrictions: SeatRestrictions::default(),
        };

        let opp_move = VisibleMovement {
            seat: SeatId::WEST,
            kind: MovementKind::Merge,
            from_row: Some(1),
            from_slot: Some(0),
            to_row: Some(0),
            to_slot: Some(1),
        };

        let seats = [east_snap, west_snap];
        for mode in [ArrangementMode::Hidden, ArrangementMode::LayoutOnly] {
            let view = project_seat_view(SeatViewContext {
                recipient: SeatId::EAST,
                phase: Phase::Discard,
                dealer: SeatId::EAST,
                turn: Some(SeatId::EAST),
                remaining: 50,
                seats: &seats,
                ruleset: &ruleset,
                arrangement_mode: mode,
                missing_suits_public: false,
                visible_history: vec![VisibleEvent::Arranged(opp_move)],
                revealed_opponent_layouts: &SeatMap::new(),
                opponent_moves: &SeatMap::new(),
            });

            assert!(
        !view
            .history
            .iter()
            .any(|ev| matches!(ev, VisibleEvent::Arranged(mv) if mv.seat != SeatId::EAST)),
        "opponent Arranged event leaked into SeatView.history under ArrangementMode::Hidden"
    );
        }
    }

    #[test]
    fn public_tail_pair_and_win_references_survive_movement_filtering() {
        let seat = SeatId::WEST;
        let event = |id, kind| Event {
            sequence: EventId(id),
            hand: HandId(1),
            branch: BranchId(0),
            cause: None,
            kind,
        };
        let events = [
            event(
                100,
                EventKind::Arranged {
                    seat,
                    edit: LayoutEdit::Merge,
                    revision: 1,
                    origin: EditOrigin::Voluntary,
                },
            ),
            event(
                103,
                EventKind::KongCompleted(KongRecord {
                    seat,
                    meld_id: MeldId(3),
                    kind: MeldKind::ConcealedKong,
                    tiles: (10..14).map(|i| (PhysicalTileId(i), wan(6))).collect(),
                    from: None,
                }),
            ),
            event(
                105,
                EventKind::KongCandidates {
                    seat,
                    kong_event_id: EventId(103),
                    candidates: [(PhysicalTileId(57), wan(8)), (PhysicalTileId(53), wan(2))],
                },
            ),
            event(
                108,
                EventKind::Won {
                    seat,
                    source: WinSource::SelfDraw {
                        draw: EventId(105),
                        cause: DrawCause::KongReplacement(EventId(103)),
                    },
                    score: WinScore {
                        patterns: vec![],
                        native_gain: NativeAmount(1),
                        gold_beans: ExactRatio::ONE,
                    },
                },
            ),
        ];
        let history = project_visible_history(
            &events,
            SeatId::EAST,
            &dummy_ruleset(),
            ArrangementMode::WithMoves,
            &mut |_, _| None,
            &mut |seat, _| {
                Some(VisibleMovement {
                    seat,
                    kind: MovementKind::Merge,
                    from_row: Some(1),
                    from_slot: Some(0),
                    to_row: Some(0),
                    to_slot: Some(1),
                })
            },
        );
        assert_eq!(history.len(), 4);
        let filtered = mahjong_types::filter_movements(&history, Some(SeatId::EAST));
        assert_eq!(filtered.len(), 3);
        assert_eq!(
            filtered[1],
            VisibleEvent::Public(PublicFact::KongCandidates {
                seat,
                candidates: [wan(8), wan(2)]
            })
        );
        assert!(matches!(
            filtered[2],
            VisibleEvent::Public(PublicFact::Won {
                source: WinSource::SelfDraw {
                    draw: EventId(2),
                    cause: DrawCause::KongReplacement(EventId(1))
                },
                ..
            })
        ));
    }
}
