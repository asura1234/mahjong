//! Bot input projection helpers and pooled-discard ambiguity guard.
//!
//! Ensures `DiscardMode::Pooled` never leaks hidden discard order or seat attribution via
//! opponent movement logs, restriction flags (`in_furiten` / `missed_win_pass`), or candidate ordering.

pub use mahjong_types::check_pooled_ambiguity;
use mahjong_types::{
    ArrangementMode, Coverage, Decision, DiscardMode, DrawDiscardInput, PolicyInput, TileKind,
    TreeSearchInput,
};

/// Convenience helper checking pooled-discard ambiguity directly on a [`Decision`].
pub fn check_decision_pooled_ambiguity(decision: &Decision, waiting_tiles: &[TileKind]) -> bool {
    check_pooled_ambiguity(
        &decision.pooled_discard_counts(),
        Coverage::Complete,
        waiting_tiles,
        &decision.view().own,
    )
}

/// Delegate to [`Decision::policy_input`], which handles all pooled privacy filtering,
/// including suppression of ambiguous repeated-face JiPingHu wins.
pub fn build_policy_input(
    decision: &Decision,
    mode: DiscardMode,
    arrangements: ArrangementMode,
) -> PolicyInput {
    decision.policy_input(mode, arrangements)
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
        Action, ArrangementView, BranchId, ClaimPriorityConfig, ContinuationMode, DecisionId,
        DecisionKey, DiscardView, GameId, HandId, HandLayout, MovementKind, NativeScore,
        ObligationId, Phase, PublicSeat, RuleFeatures, SeatCount, SeatId, SeatMap,
        SeatRestrictions, SeatScoringContext, SeatTileId, SeatView, SelfDrawPaymentRule, Suit,
        TileCounts, TileInventorySpec, TileRef, VisibleDiscard, VisibleLayout, VisibleMovement,
        VisibleSlot, Wind, WindowId,
    };

    fn sample_decision(
        own: SeatRestrictions,
        discards: Vec<VisibleDiscard>,
        history: Vec<mahjong_types::VisibleEvent>,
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
            public_indicator_faces: Vec::new(),
            seat: SeatId::EAST,
            phase: Phase::Discard,
            dealer: SeatId::EAST,
            turn: Some(SeatId::EAST),
            hand: vec![TileRef {
                handle: SeatTileId(1),
                kind: TileKind::suited(Suit::Wan, 5),
            }],
            drawn: Some(SeatTileId(1)),
            own,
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
                    discards,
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
            history,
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
            north_extraction: false,
            gameplay: None,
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
        let decision = sample_decision(
            SeatRestrictions {
                in_furiten: true,
                missed_win_pass: true,
                ..Default::default()
            },
            discards,
            vec![],
        );

        // Waiting on 3p when 3p is in the pool -> ambiguous!
        assert!(check_decision_pooled_ambiguity(
            &decision,
            &[TileKind::suited(Suit::Tong, 3)]
        ));

        // Pooled input strips moves and masks both restrictions.
        let pooled = build_policy_input(&decision, DiscardMode::Pooled, ArrangementMode::WithMoves);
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

    #[test]
    fn public_candidate_pair_survives_pooled_and_ordered_inputs() {
        use mahjong_types::{PublicFact, VisibleEvent};
        let candidates = [
            TileKind::suited(Suit::Wan, 8),
            TileKind::suited(Suit::Tong, 2),
        ];
        let decision = sample_decision(
            SeatRestrictions::default(),
            vec![],
            vec![VisibleEvent::Public(PublicFact::KongCandidates {
                seat: SeatId::SOUTH,
                candidates,
            })],
        );
        for mode in [DiscardMode::OrderedBySeat, DiscardMode::Pooled] {
            let policy = build_policy_input(&decision, mode, ArrangementMode::Hidden);
            assert_eq!(policy.table.kong_candidates, [(SeatId::SOUTH, candidates)]);
        }
    }
}
