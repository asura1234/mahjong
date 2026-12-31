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

        for seat in &self.view.table {
            if seat.active {
                active_seats.push(seat.seat);
            }
            scores.insert(seat.seat, seat.score);
            melds.insert(seat.seat, seat.melds.clone());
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
                let history = if matches!(effective_arrangements, ArrangementMode::Hidden) {
                    self.view
                        .history
                        .iter()
                        .filter(|ev| !matches!(ev, VisibleEvent::Arranged(_)))
                        .cloned()
                        .collect()
                } else {
                    self.view.history.clone()
                };
                DiscardView::OrderedBySeat {
                    piles,
                    history: Some(history),
                }
            }
            DiscardMode::Pooled => {
                let mut counts = TileCounts::new();
                for seat in &self.view.table {
                    for d in &seat.discards {
                        if !d.claimed {
                            counts.add(d.tile, 1);
                        }
                    }
                }
                DiscardView::Pooled {
                    counts,
                    coverage: Coverage::Complete,
                }
            }
        };

        PolicyInput {
            rule_features: self.rule_features.clone(),
            hand: self.view.hand.clone(),
            layout: self.view.layout.clone(),
            others,
            drawn: self.view.drawn,
            own: self.view.own.clone(),
            table,
            discards,
            offered: self.offered,
            attempts: self.attempts.clone(),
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
        TreeSearchInput {
            hand: self.view.hand.clone(),
            drawn: self.view.drawn,
            melds: self.own_melds.clone(),
            own: self.view.own.clone(),
            scoring_context: self.scoring_context.clone(),
            rule_features: self.rule_features.clone(),
            phase: self.view.phase,
            offered: self.offered,
            legal: self.legal.clone(),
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
