use mahjong_core::input::build_policy_input;
use mahjong_types::{ArrangementMode, DiscardMode, NativeScore};

#[path = "../src/lib.rs"]
pub mod fixture;
use fixture::furiten_pair;

#[test]
fn pooled_policy_input_hides_furiten_attribution_from_direct_and_guarded_projections() {
    let (dec_a, dec_b) = furiten_pair(NativeScore(25_000));

    // Confirm Game A has East in furiten while Game B does not, with identical pooled discards.
    assert!(dec_a.view().own.in_furiten);
    assert!(!dec_b.view().own.in_furiten);

    // Guard against revealing who discarded 5m through the direct projection’s furiten flag.
    let direct_a = dec_a.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    let direct_b = dec_b.policy_input(DiscardMode::Pooled, ArrangementMode::WithMoves);
    assert_eq!(direct_a.discards, direct_b.discards);
    assert_eq!(
        direct_a.own, direct_b.own,
        "Decision::policy_input(DiscardMode::Pooled, ...) leaked discard ownership via own.in_furiten"
    );
}

#[test]
fn build_policy_input_pooled_hides_furiten_via_attempts_ordering() {
    let (dec_a, dec_b) = furiten_pair(NativeScore(25_000));
    assert!(dec_a.view().own.in_furiten);
    assert!(!dec_b.view().own.in_furiten);

    // Guard against leaking furiten by listing legal attempts before punishable ones.
    let guarded_a = build_policy_input(&dec_a, DiscardMode::Pooled, ArrangementMode::Hidden);
    let guarded_b = build_policy_input(&dec_b, DiscardMode::Pooled, ArrangementMode::Hidden);
    assert_eq!(guarded_a.discards, guarded_b.discards);
    assert_eq!(guarded_a.own, guarded_b.own);
    assert_eq!(
        guarded_a.attempts, guarded_b.attempts,
        "build_policy_input(DiscardMode::Pooled, ...) leaked discard ownership via attempts ordering"
    );
}
