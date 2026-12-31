//! Unified seat visibility projector (`SeatView`, `VisibleEvent`) and incremental `SeatCursor`.
//!
//! Used consistently across live play, replay, and saved-position restoration so hidden
//! information (opponent hands, wall order, seeds, internal `PhysicalTileId`s, pending replies,
//! private restrictions, and concealed kongs) can never leak into any seat observation.

use mahjong_types::{
    Action, ArrangementMode, ArrangementView, ClaimSource, EngineError, Event, EventKind,
    HandLayout, KongRecord, LayoutEdit, Meld, MeldKind, OfferedTile, OwnFact, Phase,
    PhysicalTileId, ProjectionScope, PublicFact, PublicSeat, ResolvedRuleset, SeatCursor,
    SeatDelta, SeatId, SeatMap, SeatSnapshot, SeatTileId, SeatView, TileRef, VisibleEvent,
    VisibleLayout, VisibleMeld, VisibleMovement, VisibleSlot,
};

/// Returns `true` if the ruleset explicitly exposes concealed-kong tile faces to opponents.
///
/// Defaults to `false` so concealed kongs hide their faces (`None`) from opponents unless
/// a ruleset explicitly enables disclosure.
pub fn ruleset_exposes_concealed_kong(ruleset: &ResolvedRuleset) -> bool {
    ruleset
        .rules
        .iter()
        .any(|r| r.id.as_str().contains("expose_concealed_kong"))
}

/// Project one [`Meld`] into a [`VisibleMeld`] for `recipient`.
pub fn project_visible_meld(
    meld: &Meld,
    owner: SeatId,
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
) -> VisibleMeld {
    let hide_faces = meld.kind == MeldKind::ConcealedKong
        && meld.concealed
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
pub fn project_visible_kong(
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

/// Project a single authoritative [`Event`] into its primary [`VisibleEvent`] for `recipient`,
/// or `None` if the event is hidden from `recipient`.
///
/// `tile_resolver` maps `(recipient, PhysicalTileId)` to the recipient's opaque [`SeatTileId`].
/// `movement_resolver` maps `(seat, &LayoutEdit)` to an opponent-safe [`VisibleMovement`]
/// (or `None` when opponent movements are hidden).
pub fn project_visible_event<F, M>(
    event: &Event,
    recipient: SeatId,
    ruleset: &ResolvedRuleset,
    tile_resolver: &mut F,
    movement_resolver: &mut M,
) -> Option<VisibleEvent>
where
    F: FnMut(SeatId, PhysicalTileId) -> Option<SeatTileId>,
    M: FnMut(SeatId, &LayoutEdit) -> Option<VisibleMovement>,
{
    project_visible_events_for_event(
        event,
        recipient,
        ruleset,
        ArrangementMode::WithMoves,
        tile_resolver,
        movement_resolver,
    )
    .into_iter()
    .next()
}

/// Project a single authoritative [`Event`] into zero or more [`VisibleEvent`]s for `recipient`,
/// respecting `arrangement_mode` for opponent `Arranged` events.
///
/// Note: `EventKind::HandStarted(Deal)` expands into `OwnDeal` for `recipient` plus one
/// `PublicDeal { seat, count }` for each other seat.
pub fn project_visible_events_for_event<F, M>(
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
        EventKind::HandStarted(deal) => {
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
                        count: hand.len() as u8,
                    });
                }
            }
            out
        }

        EventKind::BranchStarted(_) | EventKind::PostWinFlipped(_) | EventKind::GameEnded(_) => {
            Vec::new()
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
            let owner = event.cause.as_ref().map(|k| k.seat).unwrap_or(SeatId::EAST);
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

        EventKind::Paid(transfer) => {
            vec![VisibleEvent::Public(PublicFact::Paid(transfer.clone()))]
        }

        EventKind::HandSettled(settlement) => {
            vec![VisibleEvent::Public(PublicFact::HandSettled(
                settlement.clone(),
            ))]
        }
    }
}

/// Project an entire slice of authoritative events into `recipient`'s visible history.
pub fn project_visible_history<F, M>(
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
    let mut history = Vec::new();
    for event in events {
        history.extend(project_visible_events_for_event(
            event,
            recipient,
            ruleset,
            arrangement_mode,
            tile_resolver,
            movement_resolver,
        ));
    }
    history
}

/// All authoritative inputs needed to project one [`SeatView`] for `recipient`.
pub struct SeatViewContext<'a> {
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
    /// Optional explicit revealed opponent layouts (e.g. 卡五星 亮倒); falls back to masked slots.
    pub revealed_opponent_layouts: &'a SeatMap<VisibleLayout>,
    /// Optional opponent visible movements used only when `arrangement_mode == ArrangementMode::WithMoves`.
    pub opponent_moves: &'a SeatMap<Vec<VisibleMovement>>,
}

/// Build an owned, hidden-info-isolated [`SeatView`] for `ctx.recipient`.
pub fn project_seat_view(ctx: SeatViewContext<'_>) -> SeatView {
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
            concealed_count: seat_snap.hand.len() as u8,
            melds: visible_melds,
            discards: seat_snap.discards.clone(),
            revealed: seat_snap.revealed.clone(),
            declared: seat_snap.restrictions.declared.clone(),
            missing_suit: public_missing_suit,
        });
    }

    SeatView {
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
        history: ctx.visible_history,
    }
}

/// Mask an opponent's [`HandLayout`] into a [`VisibleLayout`] with all tile faces hidden (`None`)
/// and no private [`SeatTileId`] handles.
pub fn mask_layout(layout: &HandLayout) -> VisibleLayout {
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
pub fn validate_and_slice_cursor(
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
        ActionRules, BranchId, ClaimPriorityConfig, ClaimTimingConfig, ContinuationMode, Deal,
        Draw, DrawCause, EditOrigin, EndRules, EventId, ExactRatio, HandId, MeldId, MovementKind,
        NativeAmount, NativeScore, PaymentRules, ReferenceWinSpec, RulesetId, RulesetVersion,
        ScoringRules, SeatCount, SeatRestrictions, SelfDrawPaymentRule, SetupRules, Suit,
        TileInventorySpec, TileKind, VisibleDiscard, WallCursor, WallProcedure, WallStateSnapshot,
        WinRules,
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
                    hand: HandId(1),
                    dealer: SeatId::EAST,
                    wall: WallStateSnapshot {
                        wall_order: Vec::new(),
                        dice_rolls: Vec::new(),
                        break_index: 0,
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
}
