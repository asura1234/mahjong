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
    ClaimSource, DeclarationKind, DrawCause, EngineError, EventId, Kong, MeldId, PublicFact, Suit,
    WinSource,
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
    #[allow(clippy::too_many_arguments)]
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
                for (index, meld) in visible.iter_mut().enumerate() {
                    meld.id = MeldId(index as u16);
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
                    _ => None,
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
        if mode == DiscardMode::Pooled {
            own.in_furiten = false;
            own.missed_win_pass = false;
            own.post_chi_forbidden = None;
        }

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
            attempts: if mode == DiscardMode::Pooled {
                let mut attempts = self.meld_projection().project(&self.attempts);
                // Only the projected payload may affect order. The engine groups
                // legal and punishable choices, which can reveal a hidden pass.
                attempts.sort_by_cached_key(|action| {
                    serde_json::to_vec(action).expect("action payloads are serializable")
                });
                attempts
            } else {
                self.attempts.clone()
            },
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
        for (index, meld) in melds.iter_mut().enumerate() {
            meld.id = MeldId(index as u16);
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
    fn local(&self, id: MeldId) -> MeldId {
        MeldId(
            self.0
                .iter()
                .position(|&m| m == id)
                .expect("added kong must target an owned meld") as u16,
        )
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
        let mut added = added.into_iter();
        for action in &mut result {
            if matches!(action, Action::Kong(Kong::Added(..))) {
                let (id, tile) = added.next().unwrap();
                *action = Action::Kong(Kong::Added(id, tile));
            }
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
