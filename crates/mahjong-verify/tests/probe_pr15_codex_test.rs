use mahjong_rules_core::matches_pattern;
use mahjong_types::{HandPattern, JokerSlot, Suit, TileKind};

#[test]
fn negated_flush_does_not_turn_represented_count_overflow_into_a_match() {
    let dot = |rank| TileKind::suited(Suit::Tong, rank);
    let wild = TileKind::Joker(JokerSlot::General);
    let mut tiles = vec![dot(2); 255];
    tiles.extend([dot(1), dot(3), dot(5), dot(5), wild]);
    let groups = HandPattern::SetsAndPair {
        sets: 86,
        require_sequences: false,
        forbid_sequences: false,
        pair_ranks: Some(vec![5]),
    };
    let flush = HandPattern::Custom("qing_yi_se".into());
    let matches = |pattern: &HandPattern| matches_pattern(pattern, &tiles, &[], &[], &[wild]);
    assert!(matches(&groups));
    assert!(matches(&flush));

    // 123, 85 triplets of 2 and a pair of 5 need a 256th 2-dot.
    // The base fails fast when rebuilding those faces in a byte counter.
    let negated = HandPattern::Not(Box::new(HandPattern::AllOf(vec![groups, flush])));
    #[expect(
        clippy::disallowed_methods,
        reason = "Verify that represented-face count overflow fails fast instead of turning a negated flush into a match."
    )]
    let outcome = std::panic::catch_unwind(|| matches(&negated));
    let Err(cause) = outcome else {
        panic!("expected the represented faces invariant failure, got {outcome:?}");
    };
    let message = cause
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| cause.downcast_ref::<&str>().copied());
    assert_eq!(message, Some("represented faces"));
}
