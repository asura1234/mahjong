//! Bot input projection helpers and pooled-discard ambiguity guard.
//!
//! Ensures `DiscardMode::Pooled` never leaks hidden discard order or seat attribution via
//! opponent movement logs, restriction flags (`in_furiten` / `missed_win_pass`), or candidate ordering.

use mahjong_types::{
    ArrangementMode, ArrangementView, Coverage, Decision, DiscardMode, DiscardView,
    DrawDiscardInput, PolicyInput, SeatRestrictions, TileCounts, TileKind, TreeSearchInput,
};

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
/// - If `own.in_furiten`, `own.missed_win_pass`, or `own.post_chi_forbidden.is_some()` is set
///   while `pooled_counts` is non-empty, the flag itself depends on hidden order/attribution.
/// - A confirmed empty pool (`Coverage::Complete` and `pooled_counts.is_empty()`) is never
///   ambiguous for discard-derived restrictions.
pub fn check_pooled_ambiguity(
    pooled_counts: &TileCounts,
    coverage: Coverage,
    waiting_tiles: &[TileKind],
    own: &SeatRestrictions,
) -> bool {
    if matches!(coverage, Coverage::Partial) {
        return !waiting_tiles.is_empty()
            || own.in_furiten
            || own.missed_win_pass
            || own.post_chi_forbidden.is_some();
    }

    if pooled_counts.is_empty() {
        return false;
    }

    if own.in_furiten || own.missed_win_pass || own.post_chi_forbidden.is_some() {
        return true;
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

/// Convenience helper checking pooled-discard ambiguity directly on a [`Decision`].
pub fn check_decision_pooled_ambiguity(decision: &Decision, waiting_tiles: &[TileKind]) -> bool {
    let mut pooled = TileCounts::new();
    for seat in &decision.view().table {
        for d in &seat.discards {
            pooled.add(d.tile, 1);
        }
    }
    check_pooled_ambiguity(
        &pooled,
        Coverage::Complete,
        waiting_tiles,
        &decision.view().own,
    )
}

/// Build a [`PolicyInput`] from `decision` with strict `Pooled` discard isolation.
///
/// Guarantees:
/// - In `DiscardMode::Pooled`, opponent movement logs are always stripped (`WithMoves` narrowed
///   to `LayoutOnly`; `Hidden` stays `Hidden`) and no per-seat piles or event history are attached.
/// - When `mode == DiscardMode::Pooled` and `hide_ambiguous_restrictions` is `true`, order- and
///   attribution-dependent restriction flags (`in_furiten`, `missed_win_pass`, `post_chi_forbidden`)
///   are masked whenever pooled counts cannot determine them unambiguously, preventing any leak
///   of 振听 / 漏胡 through flags.
pub fn build_policy_input(
    decision: &Decision,
    mode: DiscardMode,
    arrangements: ArrangementMode,
    hide_ambiguous_restrictions: bool,
) -> PolicyInput {
    let mut input = decision.policy_input(mode, arrangements);

    if matches!(mode, DiscardMode::Pooled) {
        // Guarantee no opponent movement history survives in Pooled mode.
        input.others = input.others.map_values(|_, view| match view {
            ArrangementView::WithMoves { layout, .. } => ArrangementView::LayoutOnly(layout),
            other => other,
        });

        if hide_ambiguous_restrictions {
            let ambiguous = match &input.discards {
                DiscardView::Pooled { counts, coverage } => {
                    check_pooled_ambiguity(counts, *coverage, &[], &input.own)
                }
                DiscardView::OrderedBySeat { .. } => false,
            };
            if ambiguous {
                input.own.in_furiten = false;
                input.own.missed_win_pass = false;
                input.own.post_chi_forbidden = None;
            }
        }
    }

    input
}

/// Wrap [`Decision::draw_discard_input`].
pub fn build_draw_discard_input(decision: &Decision) -> DrawDiscardInput {
    decision.draw_discard_input()
}

/// Wrap [`Decision::tree_search_input`].
pub fn build_tree_search_input(decision: &Decision) -> TreeSearchInput {
    decision.tree_search_input()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::{
        Action, BranchId, ClaimPriorityConfig, ContinuationMode, DecisionId, DecisionKey, GameId,
        HandId, HandLayout, MovementKind, NativeScore, ObligationId, Phase, PublicSeat,
        RuleFeatures, SeatCount, SeatId, SeatMap, SeatScoringContext, SeatTileId, SeatView,
        SelfDrawPaymentRule, Suit, TileInventorySpec, TileRef, VisibleDiscard, VisibleLayout,
        VisibleMovement, VisibleSlot, Wind, WindowId,
    };

    fn sample_decision(
        in_furiten: bool,
        missed_win_pass: bool,
        discards: Vec<VisibleDiscard>,
    ) -> Decision {
        let mut others = SeatMap::new();
        others.insert(
            SeatId::SOUTH,
            ArrangementView::WithMoves {
                layout: VisibleLayout {
                    rows: vec![vec![VisibleSlot { revealed: None }; 13]],
                },
                moves: vec![VisibleMovement {
                    seat: SeatId::SOUTH,
                    kind: MovementKind::Move,
                    from_row: Some(0),
                    from_slot: Some(12),
                    to_row: Some(0),
                    to_slot: Some(3),
                }],
            },
        );

        let view = SeatView {
            seat: SeatId::EAST,
            phase: Phase::Discard,
            dealer: SeatId::EAST,
            turn: Some(SeatId::EAST),
            hand: vec![TileRef {
                handle: SeatTileId(1),
                kind: TileKind::suited(Suit::Wan, 5),
            }],
            drawn: Some(SeatTileId(1)),
            own: SeatRestrictions {
                in_furiten,
                missed_win_pass,
                ..Default::default()
            },
            layout: HandLayout {
                rows: vec![vec![SeatTileId(1)]],
            },
            others,
            table: vec![
                PublicSeat {
                    seat: SeatId::EAST,
                    active: true,
                    score: NativeScore(1000),
                    concealed_count: 1,
                    melds: Vec::new(),
                    discards: discards.clone(),
                    revealed: Vec::new(),
                    declared: Vec::new(),
                    missing_suit: None,
                },
                PublicSeat {
                    seat: SeatId::SOUTH,
                    active: true,
                    score: NativeScore(1000),
                    concealed_count: 13,
                    melds: Vec::new(),
                    discards: Vec::new(),
                    revealed: Vec::new(),
                    declared: Vec::new(),
                    missing_suit: None,
                },
            ],
            remaining: 50,
            history: Vec::new(),
        };

        let features = RuleFeatures {
            schema_version: RuleFeatures::CURRENT_SCHEMA_VERSION,
            seat_count: SeatCount::Four,
            starting_hand_size: 13,
            tile_inventory: TileInventorySpec::Standard136,
            has_exchange: false,
            has_missing_suit: false,
            allows_chi: true,
            allows_pong: true,
            allows_kong: true,
            allows_riichi: true,
            allows_flowers: false,
            has_wildcards: false,
            continuation: ContinuationMode::EndOnFirstWin,
            min_score_points: 0,
            min_score_excludes_bonus: false,
            max_fan: None,
            max_native: None,
            claim_priority: ClaimPriorityConfig::default(),
            self_draw_payment: SelfDrawPaymentRule::AllActiveEqual,
            settlement_rules: Vec::new(),
            accepted_shapes: Vec::new(),
            canonical_hash: String::new(),
        };

        Decision::new(
            DecisionKey {
                game: GameId::new("g1"),
                hand: HandId(1),
                branch: BranchId(0),
                window: WindowId(1),
                seat: SeatId::EAST,
                decision: DecisionId(1),
            },
            ObligationId(1),
            None,
            vec![Action::Discard(SeatTileId(1))],
            vec![Action::Discard(SeatTileId(1))],
            view,
            features,
            Vec::new(),
            SeatScoringContext {
                seat: SeatId::EAST,
                dealer: SeatId::EAST,
                active_seats: vec![SeatId::EAST, SeatId::SOUTH],
                seat_wind: Wind::East,
                round_wind: Wind::East,
                is_last_wall_tile: false,
                dora_indicators: Vec::new(),
                wildcards: Vec::new(),
                flowers: Vec::new(),
            },
        )
    }

    #[test]
    fn pooled_mode_strips_movement_history_and_masks_ambiguous_furiten_and_missed_win() {
        let discards = vec![VisibleDiscard {
            tile: TileKind::suited(Suit::Tong, 3),
            claimed: false,
            riichi_declaration: false,
        }];
        let decision = sample_decision(true, true, discards);

        // Waiting on 3p when 3p is in the pool -> ambiguous!
        assert!(check_decision_pooled_ambiguity(
            &decision,
            &[TileKind::suited(Suit::Tong, 3)]
        ));

        // Building Pooled PolicyInput with hide_ambiguous_restrictions = true strips moves
        // and masks in_furiten / missed_win_pass.
        let pooled = build_policy_input(
            &decision,
            DiscardMode::Pooled,
            ArrangementMode::WithMoves,
            true,
        );
        assert!(matches!(
            pooled.discards,
            DiscardView::Pooled {
                coverage: Coverage::Complete,
                ..
            }
        ));
        assert!(matches!(
            pooled.others.get(SeatId::SOUTH),
            Some(ArrangementView::LayoutOnly(_))
        ));
        assert!(!pooled.own.in_furiten);
        assert!(!pooled.own.missed_win_pass);

        // OrderedBySeat preserves both movement history and restrictions.
        let ordered = build_policy_input(
            &decision,
            DiscardMode::OrderedBySeat,
            ArrangementMode::WithMoves,
            true,
        );
        assert!(matches!(
            ordered.others.get(SeatId::SOUTH),
            Some(ArrangementView::WithMoves { .. })
        ));
        assert!(ordered.own.in_furiten);
        assert!(ordered.own.missed_win_pass);
    }

    #[test]
    fn empty_complete_pool_is_not_ambiguous_but_partial_pool_with_waits_is() {
        let empty = TileCounts::new();
        let clean = SeatRestrictions::default();
        let waits = [TileKind::suited(Suit::Tiao, 6)];

        assert!(!check_pooled_ambiguity(
            &empty,
            Coverage::Complete,
            &waits,
            &clean
        ));
        assert!(check_pooled_ambiguity(
            &empty,
            Coverage::Partial,
            &waits,
            &clean
        ));

        // Pool containing only unrelated tile 1m is not ambiguous for a wait on 6s.
        let unrelated = TileCounts::from_tiles([TileKind::suited(Suit::Wan, 1)]);
        assert!(!check_pooled_ambiguity(
            &unrelated,
            Coverage::Complete,
            &waits,
            &clean
        ));

        // Pool containing 6s IS ambiguous for a wait on 6s.
        let with_wait = TileCounts::from_tiles([TileKind::suited(Suit::Tiao, 6)]);
        assert!(check_pooled_ambiguity(
            &with_wait,
            Coverage::Complete,
            &waits,
            &clean
        ));
    }
}
