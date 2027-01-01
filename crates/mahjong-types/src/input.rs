//! Bot decision inputs (`PolicyInput`, `DrawDiscardInput`, `TreeSearchInput`) and `Decision`.

use serde::{Deserialize, Serialize};

use crate::action::{Action, DecisionKey, OfferedTile, Phase};
use crate::arrangement::{ArrangementMode, ArrangementView, HandLayout};
use crate::ids::{NativeScore, ObligationId, SeatId, SeatMap};
use crate::ruleset::RuleFeatures;
use crate::tile::{Meld, SeatTileId, TileCounts, TileKind, TileRef, Wind};
use crate::view::{
    RevealedTile, SeatRestrictions, SeatView, VisibleDiscard, VisibleEvent, VisibleMeld,
};
use crate::{
    ClaimSource, DeclarationKind, DrawCause, EngineError, EventId, Kong, MeldId, PublicFact,
    SettlementRule, Suit, WinSource,
};

/// How discards are represented in [`PolicyInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiscardMode {
    OrderedBySeat,
    Pooled,
}

/// Whether pooled discard counts cover the entire history or only partial evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Coverage {
    Complete,
    Partial,
}

/// Discard observation inside [`PolicyInput`].
///
/// The enum guarantees a policy receives either ordered per-seat piles OR pooled counts, never both.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiscardView {
    OrderedBySeat {
        piles: SeatMap<Vec<VisibleDiscard>>,
        history: Option<Vec<VisibleEvent>>,
    },
    Pooled {
        counts: TileCounts,
        coverage: Coverage,
    },
}

/// Test whether two discard histories compatible with `(pooled_counts, coverage)` could produce
/// different order- or attribution-dependent restrictions (such as 振听 `in_furiten`,
/// 漏胡 `missed_win_pass`, or `post_chi_forbidden`).
///
/// Returns `true` when pooled discard evidence alone cannot determine those restrictions without
/// leaking hidden seat attribution or discard order:
/// - `Coverage::Partial` with any active wait or restriction is always ambiguous.
/// - If any tile in `waiting_tiles` appears in `pooled_counts` (matching by `base_kind()`), one
///   compatible history attributes that discard to the acting seat (triggering 振听/漏胡) while
///   another attributes it to an opponent in a prior turn (no restriction).
/// - Active discard restrictions can outlive all unclaimed discards.
pub fn check_pooled_ambiguity(
    pooled_counts: &TileCounts,
    coverage: Coverage,
    waiting_tiles: &[TileKind],
    own: &SeatRestrictions,
) -> bool {
    if own.in_furiten || own.missed_win_pass || own.post_chi_forbidden.is_some() {
        return true;
    }
    if coverage == Coverage::Partial {
        return !waiting_tiles.is_empty();
    }

    for &wait in waiting_tiles {
        let wait_base = wait.base_kind();
        let present = pooled_counts
            .iter()
            .any(|(kind, count)| count > 0 && kind.base_kind() == wait_base);
        if present {
            return true;
        }
    }

    false
}

/// Public table facts without discard lists, raw events, or history-derived identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TableFacts {
    pub phase: Phase,
    pub seat: SeatId,
    pub dealer: SeatId,
    pub turn: Option<SeatId>,
    pub active_seats: Vec<SeatId>,
    pub scores: SeatMap<NativeScore>,
    pub melds: SeatMap<Vec<VisibleMeld>>,
    pub concealed_counts: SeatMap<u8>,
    pub revealed: SeatMap<Vec<RevealedTile>>,
    #[serde(default)]
    pub declared: SeatMap<Vec<DeclarationKind>>,
    #[serde(default)]
    pub missing_suits: SeatMap<Option<Suit>>,
    #[serde(default)]
    pub public_indicator_faces: Vec<TileKind>,
    /// Public tail pairs in draw order. No physical IDs or private event links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kong_candidates: Vec<(SeatId, [TileKind; 2])>,
    pub remaining: u16,
}

impl TableFacts {
    // A JiPingHu claim clears the caller's own passed wins. For other seats,
    // any visible face in the meld could be the discard that left the pool.
    fn could_have_claimed(&self, actor: SeatId, face: TileKind) -> bool {
        self.melds
            .iter()
            .filter(|(seat, _)| *seat != actor)
            .flat_map(|(_, melds)| melds)
            .any(|meld| {
                meld.from.is_some()
                    && meld
                        .tiles
                        .iter()
                        .flatten()
                        .any(|tile| tile.base_kind() == face.base_kind())
            })
    }
}

/// Minimal hand-only scoring facts permitted for `TreeSearchBot`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatScoringContext {
    pub seat: SeatId,
    pub dealer: SeatId,
    pub active_seats: Vec<SeatId>,
    pub seat_wind: Wind,
    pub round_wind: Wind,
    pub is_last_wall_tile: bool,
    pub dora_indicators: Vec<TileKind>,
    pub wildcards: Vec<TileKind>,
    pub flowers: Vec<TileKind>,
}

/// Full policy input projected for neural playing models.
///
/// Carries no game reference, seat binding, dispatch key, or replay reader.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PolicyInput {
    pub rule_features: RuleFeatures,
    pub hand: Vec<TileRef>,
    pub layout: HandLayout,
    pub others: SeatMap<ArrangementView>,
    pub drawn: Option<SeatTileId>,
    pub own: SeatRestrictions,
    pub table: TableFacts,
    pub discards: DiscardView,
    pub offered: Option<OfferedTile>,
    pub attempts: Vec<Action>,
}

/// Minimal input for the Stage-1 `DrawDiscardBot` (摸啥打啥).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DrawDiscardInput {
    pub drawn: Option<SeatTileId>,
    pub legal: Vec<Action>,
}

/// Hand-only input for `TreeSearchBot` (excludes opponent rivers and history).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TreeSearchInput {
    pub hand: Vec<TileRef>,
    pub drawn: Option<SeatTileId>,
    pub melds: Vec<Meld>,
    pub own: SeatRestrictions,
    pub scoring_context: SeatScoringContext,
    pub rule_features: RuleFeatures,
    pub phase: Phase,
    pub offered: Option<OfferedTile>,
    pub legal: Vec<Action>,
}

/// Frozen per-seat decision constructed by `Game::decision` for the trusted runner.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Decision {
    pub key: DecisionKey,
    pub obligation: ObligationId,
    pub offered: Option<OfferedTile>,
    pub attempts: Vec<Action>,
    legal: Vec<Action>,
    view: SeatView,
    rule_features: RuleFeatures,
    own_melds: Vec<Meld>,
    scoring_context: SeatScoringContext,
}

impl Decision {
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the public Decision constructor compatible with engine callers."
    )]
    pub fn new(
        key: DecisionKey,
        obligation: ObligationId,
        offered: Option<OfferedTile>,
        attempts: Vec<Action>,
        legal: Vec<Action>,
        view: SeatView,
        rule_features: RuleFeatures,
        own_melds: Vec<Meld>,
        scoring_context: SeatScoringContext,
    ) -> Self {
        Self {
            key,
            obligation,
            offered,
            attempts,
            legal,
            view,
            rule_features,
            own_melds,
            scoring_context,
        }
    }

    pub fn legal_actions(&self) -> &[Action] {
        &self.legal
    }

    pub fn view(&self) -> &SeatView {
        &self.view
    }

    pub fn rule_features(&self) -> &RuleFeatures {
        &self.rule_features
    }

    /// Counts only resolved, unclaimed discards. A current offer is supplied separately.
    pub fn pooled_discard_counts(&self) -> TileCounts {
        let mut counts = TileCounts::new();
        for seat in &self.view.table {
            for (index, d) in seat.discards.iter().enumerate() {
                let pending = index + 1 == seat.discards.len()
                    && self.offered.is_some_and(|offer| {
                        offer.from == seat.seat
                            && offer.kind == Some(d.tile)
                            && matches!(
                                offer.source,
                                ClaimSource::Discard | ClaimSource::Declaration(_)
                            )
                    });
                if !d.claimed && !pending {
                    counts.add(d.tile, 1);
                }
            }
        }
        counts
    }

    /// Project this decision into a [`PolicyInput`] with the requested discard and arrangement modes.
    ///
    /// Automatically strips positional/movement evidence when `ArrangementMode::Hidden` or when
    /// `DiscardMode::Pooled` would otherwise allow reconstructing discard attribution or order.
    /// Pooled inputs also mask discard-derived restrictions, omit ambiguous JiPingHu wins,
    /// and sort attempts by their projected payload.
    pub fn policy_input(&self, mode: DiscardMode, arrangements: ArrangementMode) -> PolicyInput {
        let mut active_seats = Vec::new();
        let mut scores = SeatMap::new();
        let mut melds = SeatMap::new();
        let mut concealed_counts = SeatMap::new();
        let mut revealed = SeatMap::new();
        let mut declared = SeatMap::new();
        let mut missing_suits = SeatMap::new();

        for seat in &self.view.table {
            if seat.active {
                active_seats.push(seat.seat);
            }
            scores.insert(seat.seat, seat.score);
            let mut visible = seat.melds.clone();
            if mode == DiscardMode::Pooled {
                visible.sort_by(|a, b| (a.kind, &a.tiles, a.from).cmp(&(b.kind, &b.tiles, b.from)));
                for (id, meld) in MeldProjection::local_ids().zip(&mut visible) {
                    meld.id = id;
                }
            }
            melds.insert(seat.seat, visible);
            declared.insert(seat.seat, seat.declared.clone());
            missing_suits.insert(seat.seat, seat.missing_suit);
            concealed_counts.insert(seat.seat, seat.concealed_count);
            revealed.insert(seat.seat, seat.revealed.clone());
        }

        let table = TableFacts {
            phase: self.view.phase,
            seat: self.view.seat,
            dealer: self.view.dealer,
            turn: self.view.turn,
            active_seats,
            scores,
            melds,
            concealed_counts,
            revealed,
            declared,
            missing_suits,
            public_indicator_faces: self.view.public_indicator_faces.clone(),
            kong_candidates: self
                .view
                .history
                .iter()
                .filter_map(|e| match e {
                    VisibleEvent::Public(PublicFact::KongCandidates { seat, candidates }) => {
                        Some((*seat, *candidates))
                    }
                    VisibleEvent::OwnDeal(_)
                    | VisibleEvent::PublicDeal { .. }
                    | VisibleEvent::OwnDraw(_)
                    | VisibleEvent::OtherDraw { .. }
                    | VisibleEvent::Offered(_)
                    | VisibleEvent::Arranged(_)
                    | VisibleEvent::Public(_)
                    | VisibleEvent::Private(_) => None,
                })
                .collect(),
            remaining: self.view.remaining,
        };

        // Effective arrangement mode can only narrow evidence; pooled discards forbid movement logs.
        let effective_arrangements = match (mode, arrangements) {
            (DiscardMode::Pooled, ArrangementMode::WithMoves) => ArrangementMode::LayoutOnly,
            (_, other) => other,
        };

        let others = self
            .view
            .others
            .clone()
            .map_values(|_, avail| narrow_arrangement_view(avail, effective_arrangements));

        let discards = match mode {
            DiscardMode::OrderedBySeat => {
                let mut piles = SeatMap::new();
                for seat in &self.view.table {
                    piles.insert(seat.seat, seat.discards.clone());
                }
                let history = if effective_arrangements == ArrangementMode::WithMoves {
                    self.view.history.clone()
                } else {
                    without_movements(&self.view.history)
                };
                DiscardView::OrderedBySeat {
                    piles,
                    history: Some(history),
                }
            }
            DiscardMode::Pooled => DiscardView::Pooled {
                counts: self.pooled_discard_counts(),
                coverage: Coverage::Complete,
            },
        };

        let mut own = self.view.own.clone();
        let attempts = if let DiscardView::Pooled { counts, coverage } = &discards {
            own.in_furiten = false;
            own.missed_win_pass = false;
            own.post_chi_forbidden = None;

            let mut attempts = self.meld_projection().project(&self.attempts);
            // A previous pass on this face may have expired before the current
            // 鸡平胡 offer. Use only pooled evidence and the masked restrictions.
            if let Some(face) = self.offered.and_then(|offer| offer.kind) {
                if self
                    .rule_features
                    .settlement_rules
                    .iter()
                    .any(|r| matches!(r, SettlementRule::JiPingHuCap { .. }))
                    && (check_pooled_ambiguity(counts, *coverage, &[face], &own)
                        || table.could_have_claimed(self.view.seat, face))
                {
                    attempts.retain(|a| *a != Action::Win);
                }
            }
            // Only the projected payload may affect order. The engine groups
            // legal and punishable choices, which can reveal a hidden pass.
            #[expect(
                clippy::expect_used,
                reason = "Action payloads derive Serialize and contain only JSON-compatible fields."
            )]
            attempts.sort_by_cached_key(|action| {
                serde_json::to_vec(action).expect("action payloads are serializable")
            });
            attempts
        } else {
            self.attempts.clone()
        };

        PolicyInput {
            rule_features: self.rule_features.clone(),
            hand: self.view.hand.clone(),
            layout: self.view.layout.clone(),
            others,
            drawn: self.view.drawn,
            own,
            table,
            discards,
            offered: self.offered,
            attempts,
        }
    }

    /// Project this decision into a minimal [`DrawDiscardInput`].
    pub fn draw_discard_input(&self) -> DrawDiscardInput {
        DrawDiscardInput {
            drawn: self.view.drawn,
            legal: self.legal.clone(),
        }
    }

    /// Project this decision into a hand-only [`TreeSearchInput`] (no rivers or opponent history).
    pub fn tree_search_input(&self) -> TreeSearchInput {
        let projection = self.meld_projection();
        let mut melds = self.own_melds.clone();
        melds.sort_by_key(|meld| projection.local(meld.id));
        for (id, meld) in MeldProjection::local_ids().zip(&mut melds) {
            meld.id = id;
        }
        TreeSearchInput {
            hand: self.view.hand.clone(),
            drawn: self.view.drawn,
            melds,
            own: self.view.own.clone(),
            scoring_context: self.scoring_context.clone(),
            rule_features: self.rule_features.clone(),
            phase: self.view.phase,
            offered: self.offered,
            legal: projection.project(&self.legal),
        }
    }

    /// Trusted inverse for replies using the pooled or hand-only meld namespace.
    /// Keep this map with the dispatch, never in a controller request.
    pub fn meld_projection(&self) -> MeldProjection {
        let mut melds: Vec<_> = self.own_melds.iter().collect();
        melds.sort_by(|a, b| (a.kind, &a.tiles, a.from).cmp(&(b.kind, &b.tiles, b.from)));
        MeldProjection(melds.into_iter().map(|m| m.id).collect())
    }
}

#[derive(Debug, Clone)]
pub struct MeldProjection(Vec<MeldId>);

impl MeldProjection {
    // Use the same zero-based, wrapping u16 namespace for all projections,
    // including oversized inputs loaded from an external record.
    fn local_ids() -> impl Iterator<Item = MeldId> {
        (0..=u16::MAX).cycle().map(MeldId)
    }

    fn local(&self, id: MeldId) -> MeldId {
        #[expect(
            clippy::expect_used,
            reason = "The projection includes every owned meld and added kong actions target owned melds."
        )]
        Self::local_ids()
            .zip(&self.0)
            .find_map(|(local, &owned)| (owned == id).then_some(local))
            .expect("added kong must target an owned meld")
    }

    fn project(&self, actions: &[Action]) -> Vec<Action> {
        let mut result = actions.to_vec();
        let mut added = Vec::new();
        for action in actions {
            if let Action::Kong(Kong::Added(id, tile)) = action {
                added.push((self.local(*id), *tile));
            }
        }
        // Do not reveal the order of the original meld list via candidate order.
        added.sort_unstable();
        let slots = result
            .iter_mut()
            .filter(|action| matches!(action, Action::Kong(Kong::Added(..))));
        for (action, (id, tile)) in slots.zip(added) {
            *action = Action::Kong(Kong::Added(id, tile));
        }
        result
    }

    pub fn restore(&self, mut reply: Action) -> Result<Action, EngineError> {
        if let Action::Kong(Kong::Added(id, _)) = &mut reply {
            *id = *self
                .0
                .get(usize::from(id.0))
                .ok_or(EngineError::InvalidArgument)?;
        }
        Ok(reply)
    }
}

fn without_movements(history: &[VisibleEvent]) -> Vec<VisibleEvent> {
    filter_movements(history, None)
}

/// Drop movements other than those of an optional retained seat. Links in the
/// result address the final one-based positions, even after repeated filtering.
pub fn filter_movements(history: &[VisibleEvent], keep: Option<SeatId>) -> Vec<VisibleEvent> {
    let mut visible = Vec::with_capacity(history.len());
    let mut positions = vec![EventId(0); history.len() + 1];
    for (index, event) in history.iter().enumerate() {
        if matches!(event, VisibleEvent::Arranged(m) if Some(m.seat) != keep) {
            continue;
        }
        let mut event = event.clone();
        event.remap_links(|id| {
            usize::try_from(id.0)
                .ok()
                .and_then(|i| positions.get(i).copied())
        });
        visible.push(event);
        positions[index + 1] = EventId(visible.len() as u64);
    }
    visible
}

impl VisibleEvent {
    /// Rewrite all causal links into the recipient's namespace. Zero is
    /// reserved for an unavailable target and never names a visible event.
    pub fn remap_links(&mut self, mut position: impl FnMut(EventId) -> Option<EventId>) {
        let Self::Public(PublicFact::Won { source, .. }) = self else {
            return;
        };
        let mut remap = |id: &mut EventId| *id = position(*id).unwrap_or_default();
        match source {
            WinSource::SelfDraw { draw, cause } => {
                remap(draw);
                match cause {
                    DrawCause::KongReplacement(id)
                    | DrawCause::FlowerReplacement(id)
                    | DrawCause::OtherReplacement(id) => remap(id),
                    DrawCause::Ordinary => {}
                }
            }
            WinSource::Discard { discard, .. } => remap(discard),
            WinSource::RobKong { offer, .. } => remap(offer),
            WinSource::Other(_) => {}
        }
    }
}

fn narrow_arrangement_view(view: ArrangementView, requested: ArrangementMode) -> ArrangementView {
    match (view, requested) {
        (ArrangementView::Hidden, _) | (_, ArrangementMode::Hidden) => ArrangementView::Hidden,
        (
            ArrangementView::LayoutOnly(layout),
            ArrangementMode::LayoutOnly | ArrangementMode::WithMoves,
        ) => ArrangementView::LayoutOnly(layout),
        (ArrangementView::WithMoves { layout, .. }, ArrangementMode::LayoutOnly) => {
            ArrangementView::LayoutOnly(layout)
        }
        (ArrangementView::WithMoves { layout, moves }, ArrangementMode::WithMoves) => {
            ArrangementView::WithMoves { layout, moves }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MovementKind, VisibleMovement, WinScore};

    fn ji_ping_hu_offer(face: TileKind, discard_count: usize) -> Decision {
        use crate::{
            BranchId, ClaimPriorityConfig, ContinuationMode, DecisionId, GameId, HandId,
            PublicSeat, SeatCount, SelfDrawPaymentRule, TileInventorySpec, WindowId,
        };

        let seat = SeatId::SOUTH;
        let from = SeatId::EAST;
        let discard = VisibleDiscard {
            tile: face,
            claimed: false,
            riichi_declaration: false,
        };
        let attempts = vec![Action::Win, Action::Pass];
        Decision::new(
            DecisionKey {
                game: GameId::new("repeated-offer"),
                hand: HandId(1),
                branch: BranchId(0),
                window: WindowId(1),
                seat,
                decision: DecisionId(1),
            },
            ObligationId(1),
            Some(OfferedTile {
                source: ClaimSource::Discard,
                from,
                kind: Some(face),
            }),
            attempts.clone(),
            attempts,
            SeatView {
                seat,
                phase: Phase::DiscardClaims,
                dealer: from,
                turn: Some(from),
                hand: vec![],
                drawn: None,
                own: SeatRestrictions::default(),
                layout: HandLayout::default(),
                others: SeatMap::new(),
                table: vec![PublicSeat {
                    seat: from,
                    active: true,
                    score: NativeScore::ZERO,
                    concealed_count: 13,
                    melds: vec![],
                    discards: vec![discard; discard_count],
                    revealed: vec![],
                    declared: vec![],
                    missing_suit: None,
                }],
                public_indicator_faces: vec![],
                remaining: 50,
                history: vec![],
            },
            RuleFeatures {
                schema_version: RuleFeatures::CURRENT_SCHEMA_VERSION,
                seat_count: SeatCount::Four,
                starting_hand_size: 13,
                tile_inventory: TileInventorySpec::Standard136,
                has_exchange: false,
                has_missing_suit: false,
                allows_chi: true,
                allows_pong: true,
                allows_kong: true,
                allows_riichi: false,
                allows_flowers: false,
                north_extraction: false,
                gameplay: None,
                has_wildcards: false,
                continuation: ContinuationMode::EndOnFirstWin,
                min_score_points: 0,
                min_score_excludes_bonus: false,
                max_fan: Some(3),
                max_native: None,
                claim_priority: ClaimPriorityConfig::default(),
                self_draw_payment: SelfDrawPaymentRule::AllActiveEqual,
                settlement_rules: vec![SettlementRule::JiPingHuCap { max_fan: 3 }],
                accepted_shapes: vec![],
                canonical_hash: String::new(),
            },
            vec![],
            SeatScoringContext {
                seat,
                dealer: from,
                active_seats: vec![from, seat],
                seat_wind: Wind::South,
                round_wind: Wind::East,
                is_last_wall_tile: false,
                dora_indicators: vec![],
                wildcards: vec![],
                flowers: vec![],
            },
        )
    }

    #[test]
    fn pooled_policy_hides_win_on_a_repeated_ji_ping_hu_offer() {
        let face = TileKind::suited(Suit::Wan, 5);
        let mut decision = ji_ping_hu_offer(face, 2);
        let attempts = decision.attempts.clone();
        let project = |d: &Decision, mode| d.policy_input(mode, ArrangementMode::Hidden).attempts;
        assert_eq!(project(&decision, DiscardMode::Pooled), [Action::Pass]);
        assert_eq!(project(&decision, DiscardMode::OrderedBySeat), attempts);

        // The pending discard alone does not establish a previous pass.
        decision.view.table[0].discards.remove(0);
        assert!(project(&decision, DiscardMode::Pooled).contains(&Action::Win));

        // Only visible faces in an open meld supply evidence of a past claim.
        decision.view.table[0].melds.push(VisibleMeld {
            id: MeldId(0),
            kind: crate::MeldKind::ConcealedKong,
            tiles: vec![Some(face); 4],
            from: None,
        });
        assert!(project(&decision, DiscardMode::Pooled).contains(&Action::Win));
        decision.view.table[0].melds[0] = VisibleMeld {
            id: MeldId(0),
            kind: crate::MeldKind::Chi,
            tiles: vec![
                Some(TileKind::suited(Suit::Wan, 4)),
                Some(TileKind::red_five(Suit::Wan)),
                Some(TileKind::suited(Suit::Wan, 6)),
            ],
            from: Some(SeatId::NORTH),
        };
        assert_eq!(project(&decision, DiscardMode::Pooled), [Action::Pass]);
        assert_eq!(project(&decision, DiscardMode::OrderedBySeat), attempts);
        decision.rule_features.settlement_rules.clear();
        assert!(project(&decision, DiscardMode::Pooled).contains(&Action::Win));
    }

    #[test]
    fn pooled_ji_ping_hu_distinguishes_own_pong_from_opponents_pong() {
        let face = TileKind::suited(Suit::Wan, 5);
        let mut decision = ji_ping_hu_offer(face, 1);
        decision.view.table.push(crate::PublicSeat {
            seat: decision.view.seat,
            discards: vec![],
            ..decision.view.table[0].clone()
        });
        let pong = VisibleMeld {
            id: MeldId(0),
            kind: crate::MeldKind::Pong,
            tiles: vec![Some(face); 3],
            from: Some(SeatId::NORTH),
        };
        let project = |d: &Decision| {
            d.policy_input(DiscardMode::Pooled, ArrangementMode::Hidden)
                .attempts
        };
        decision.view.table[1].melds.push(pong.clone());
        assert!(project(&decision).contains(&Action::Win));

        decision.view.table[1].melds.clear();
        decision.view.table[0].melds.push(pong);
        assert_eq!(project(&decision), [Action::Pass]);
    }

    #[test]
    fn narrowed_history_remaps_replacement_draws_and_robbed_offers() {
        let seat = SeatId::SOUTH;
        let movement = VisibleEvent::Arranged(VisibleMovement {
            seat,
            kind: MovementKind::Merge,
            from_row: None,
            from_slot: None,
            to_row: None,
            to_slot: None,
        });
        let win = |source| {
            VisibleEvent::Public(PublicFact::Won {
                seat,
                source,
                score: WinScore {
                    patterns: vec![],
                    native_gain: crate::NativeAmount(1),
                    gold_beans: crate::ExactRatio::ONE,
                },
            })
        };
        let draw = VisibleEvent::OtherDraw {
            seat,
            revealed: None,
        };
        let exposed = VisibleEvent::Public(PublicFact::FlowerExposed {
            seat,
            tile: TileKind::Flower(crate::Flower::Spring),
        });
        let offered = VisibleEvent::Offered(OfferedTile {
            source: ClaimSource::AddedKong,
            from: SeatId::WEST,
            kind: Some(TileKind::Wind(Wind::East)),
        });
        let history = vec![
            movement.clone(),
            exposed.clone(),
            movement.clone(),
            draw.clone(),
            win(WinSource::SelfDraw {
                draw: EventId(4),
                cause: DrawCause::FlowerReplacement(EventId(2)),
            }),
            movement,
            offered.clone(),
            win(WinSource::RobKong {
                offer: EventId(7),
                from: SeatId::WEST,
            }),
        ];
        assert_eq!(
            without_movements(&history),
            vec![
                exposed,
                draw,
                win(WinSource::SelfDraw {
                    draw: EventId(2),
                    cause: DrawCause::FlowerReplacement(EventId(1))
                }),
                offered,
                win(WinSource::RobKong {
                    offer: EventId(4),
                    from: SeatId::WEST
                })
            ]
        );
    }
}
