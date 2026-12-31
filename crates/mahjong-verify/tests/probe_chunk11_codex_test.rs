//! Scoring regressions for the practice tariffs in docs/product/rulesets.md.
// Input helpers adapted from hand_calculated_fixtures.rs.
use mahjong_rules_core::{compute_win_transfers, ResolvedRulesetExt, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
fn rules(id: &str) -> ResolvedRuleset {
    preset_by_id(id).unwrap().resolve(&[]).unwrap()
}

// Standard m/p/s notation, with 0 for a red five and 1z..4z for winds.
fn tiles(text: &str) -> Vec<TileKind> {
    let mut result = vec![];
    for group in text.split_whitespace() {
        let (ranks, suffix) = group.split_at(group.len() - 1);
        for digit in ranks.chars() {
            let rank = digit.to_digit(10).unwrap() as u8;
            if suffix == "z" {
                result.push(TileKind::Wind(Wind::ALL[rank as usize - 1]));
            } else {
                let suit = match suffix {
                    "m" => Wan,
                    "p" => Tong,
                    "s" => Tiao,
                    _ => panic!("bad group {group}"),
                };
                result.push(if rank == 0 {
                    TileKind::red_five(suit)
                } else {
                    TileKind::suited(suit, rank)
                });
            }
        }
    }
    result
}

fn ron(from: SeatId) -> WinSource {
    WinSource::Discard {
        discard: EventId(20),
        from,
    }
}
fn draw(cause: DrawCause) -> WinSource {
    WinSource::SelfDraw {
        draw: EventId(20),
        cause,
    }
}
fn input(winner: SeatId, hand: &str, source: WinSource) -> WinInput {
    let mut concealed = tiles(hand);
    let winning_tile = concealed.pop().unwrap();
    WinInput {
        hand: CompletedHand {
            concealed,
            winning_tile,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source,
        context: ScoringContext {
            winner,
            dealer: E,
            active_seats: SEATS.to_vec(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::ALL[winner.index()],
            round_wind: Wind::East,
            missing_suit: None,
            declared: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: vec![],
            post_win_flips: vec![],
        },
    }
}

fn open_set(i: &mut WinInput, kind: MeldKind, faces: &str) {
    let tiles = tiles(faces);
    i.hand.melds.push(Meld {
        id: MeldId(1),
        kind,
        claimed_tile: Some(tiles[0]),
        tiles,
        from: Some(N),
        concealed: false,
    });
}

mod scoring_contract {
    use super::*;

    fn payments(id: &str, i: &WinInput) -> [i128; 4] {
        paid_by_seat(&rules(id), i)
    }

    fn paid_by_seat(r: &ResolvedRuleset, i: &WinInput) -> [i128; 4] {
        let score = r.score_win(i).unwrap();
        let mut paid = [0; 4];
        for transfer in compute_win_transfers(r, i, &score) {
            let Account::Seat(from) = transfer.from else {
                panic!("unexpected pool payment")
            };
            assert_eq!(transfer.to, Account::Seat(i.context.winner));
            assert_eq!(transfer.native.den(), 1);
            paid[from.index()] += transfer.native.num();
        }
        assert_eq!(score.native_gain.0, paid.iter().sum::<i128>());
        paid
    }

    #[test]
    fn discarded_ningbo_wild_must_complete_the_hand_naturally() {
        let r = rules("ningbo-three");
        let mut i = input(S, "12m 456p 789s 234s 66p 9m", draw(DrawCause::Ordinary));
        i.context.wildcards.push(i.hand.winning_tile);
        assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(3));
        i.source = ron(W);
        assert!(r.score_win(&i).is_err(), "Discarded 9m substituted for 3m");
    }

    #[test]
    fn hangzhou_doubles_only_the_dealer_payment() {
        let hand = "123m 456m 789p 234s 66p";
        let nondealer = input(S, hand, draw(DrawCause::Ordinary));
        assert_eq!(payments("hangzhou-white", &nondealer), [2, 0, 1, 1]);
        let dealer = input(E, hand, draw(DrawCause::Ordinary));
        assert_eq!(payments("hangzhou-white", &dealer), [0, 1, 1, 1]);
    }

    #[test]
    fn vietnam_robbery_uses_ordinary_ron_shares() {
        let mut i = input(S, "12m 456m 789p 234s 66p 3m", ron(W));
        assert_eq!(payments("vietnam-160", &i), [1, 0, 2, 1]);
        i.source = WinSource::RobKong {
            offer: EventId(20),
            from: W,
        };
        assert_eq!(payments("vietnam-160", &i), [1, 0, 2, 1]);
    }

    #[test]
    fn malaysia_robbery_uses_ordinary_ron_shares() {
        let mut i = input(S, "12p 456p 678p 789p 22p 3p", ron(W));
        i.context.starting_seat_count = SeatCount::Three;
        i.context.active_seats.pop();
        i.hand.animals.push(Animal::Cat);
        assert_eq!(payments("malaysia-3p", &i), [100, 0, 200, 0]);
        i.source = WinSource::RobKong {
            offer: EventId(20),
            from: W,
        };
        assert_eq!(payments("malaysia-3p", &i), [100, 0, 200, 0]);
    }

    #[test]
    fn vietnam_last_discard_supplier_covers_all_four_shares() {
        let mut i = input(S, "12m 456m 789p 234s 66p 3m", ron(W));
        i.context.is_last_wall_tile = true;
        i.context.is_last_discard = true;
        i.context.drawable_tiles_remaining = Some(0);
        let r = rules("vietnam-160");
        assert_eq!(paid_by_seat(&r, &i), [0, 0, 4, 0]);
        i.context.is_last_wall_tile = false;
        i.context.is_last_discard = false;
        i.context.drawable_tiles_remaining = Some(4);
        assert_eq!(paid_by_seat(&r, &i), [0, 0, 4, 0]);
        i.context.drawable_tiles_remaining = Some(5);
        assert_eq!(paid_by_seat(&r, &i), [1, 0, 2, 1]);
    }

    #[test]
    fn tuidaohu_direct_kong_supplier_pays_all_three_shares() {
        let mut i = input(
            S,
            "123m 456m 789p 66p",
            draw(DrawCause::KongReplacement(EventId(19))),
        );
        i.context.linked_kong_event = Some(EventId(19));
        i.context.direct_kong_supplier = Some(N);
        open_set(&mut i, MeldKind::OpenKong, "3333s");
        let r = rules("guangdong-tuidaohu");
        assert_eq!(paid_by_seat(&r, &i), [0, 0, 0, 3]);
        i.context.direct_kong_supplier = None;
        assert_eq!(paid_by_seat(&r, &i), [1, 0, 1, 1]);
        i.context.direct_kong_supplier = Some(S);
        assert_eq!(r.score_win(&i), Err(ScoreError::InvalidContext));
    }

    #[test]
    fn singapore_animal_pair_is_settled_at_exposure_only() {
        let mut i = input(S, "12m 456m 789p 234s 66p 3m", ron(W));
        i.hand.animals = vec![Animal::Cat, Animal::Rat];
        // Two animals give two tai. Their exposure payment is a separate event.
        assert_eq!(payments("singapore", &i), [0, 0, 4, 0]);
    }

    #[test]
    fn sichuan_wild_seven_pairs_preserve_pure_suit() {
        let mut i = input(S, "11224455778899m", ron(W));
        // The concealed red dragon pairs with the winning 9m.
        i.hand.concealed.pop();
        i.hand.concealed.push(TileKind::Dragon(Dragon::Red));
        i.context.missing_suit = Some(Tiao);
        assert_eq!(payments("sichuan-hongzhong", &i), [0, 0, 8, 0]);
    }

    #[test]
    fn riichi_rejects_two_red_fives_of_one_suit() {
        let i = input(S, "123m 456p 789p 234s 00m", draw(DrawCause::Ordinary));
        let r = rules("riichi-red-five");
        assert_eq!(r.score_win(&i), Err(ScoreError::InvalidHand));
        let mut i = input(S, "123m 456p 789p 05m", draw(DrawCause::Ordinary));
        open_set(&mut i, MeldKind::Chi, "406m");
        assert_eq!(r.score_win(&i), Err(ScoreError::InvalidHand));
        // The red copy replaces one ordinary five in each suit.
        let i = input(S, "555345m 123p 456s 22z", draw(DrawCause::Ordinary));
        assert_eq!(r.score_win(&i), Err(ScoreError::InvalidHand));
    }

    #[test]
    fn wuhan_rejects_ron_on_an_exhausted_wall() {
        let r = rules("wuhan-hongzhong-gang");
        let mut i = input(S, "123m 456p 78s 55m 9s", ron(W));
        open_set(&mut i, MeldKind::Pong, "444s");
        i.context.drawable_tiles_remaining = Some(5);
        assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(2));
        i.context.drawable_tiles_remaining = Some(4);
        assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
        i.context.is_last_wall_tile = true;
        i.context.is_last_discard = true;
        i.context.drawable_tiles_remaining = Some(0);
        assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
    }

    #[test]
    fn nanchang_separate_jing_settlement_is_independent_of_slug() {
        let mut i = input(
            S,
            "147m 258p 369s 1234z 5m",
            WinSource::RobKong {
                offer: EventId(20),
                from: W,
            },
        );
        i.hand.winning_tile = TileKind::Dragon(Dragon::Red);
        i.context.wildcards = tiles("56m");
        let mut preset = preset_by_id("nanchang").unwrap();
        // 十三烂 doubles the ordinary robbery of 4 + 1 + 1. No jing held.
        assert_eq!(
            preset
                .resolve(&[])
                .unwrap()
                .score_win(&i)
                .unwrap()
                .native_gain,
            NativeAmount(12)
        );
        let before = preset.resolve(&[]).unwrap().features().canonical_hash;
        preset.id = "same-practice-table".into();
        assert_eq!(
            preset.resolve(&[]).unwrap().features().canonical_hash,
            before
        );
        assert_eq!(
            preset
                .resolve(&[])
                .unwrap()
                .score_win(&i)
                .unwrap()
                .native_gain,
            NativeAmount(12)
        );
    }

    #[test]
    fn robbery_uses_resolved_shares_only_for_robbery() {
        let mut i = input(
            S,
            "12m 456m 789p 234s 66p 3m",
            WinSource::RobKong {
                offer: EventId(14),
                from: W,
            },
        );
        let mut r = rules("vietnam-160");
        for (policy, expected) in [
            (RobbedKongPayment::AsDiscard, [1, 0, 2, 1]),
            (RobbedKongPayment::PromoterAllShares, [0, 0, 3, 0]),
            (
                RobbedKongPayment::Split {
                    promoter: 4,
                    each_other: 1,
                },
                [1, 0, 4, 1],
            ),
        ] {
            r.payments.settlement_rules = vec![SettlementRule::RobbedAddedKong(policy)];
            assert_eq!(paid_by_seat(&r, &i), expected);
        }
        i.source = ron(W);
        assert_eq!(paid_by_seat(&r, &i), [1, 0, 2, 1]);
    }
}

mod last_discard_without_count {
    use super::*;

    fn exhausted(mut i: WinInput) -> WinInput {
        i.context.is_last_wall_tile = true;
        i.context.is_last_discard = true;
        let mut value = serde_json::to_value(i).unwrap();
        value["context"]
            .as_object_mut()
            .unwrap()
            .remove("drawable_tiles_remaining")
            .unwrap();
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn vietnam_final_discard_still_charges_only_the_supplier() {
        let r = rules("vietnam-160");
        let i = exhausted(input(S, "12m 456m 789p 234s 66p 3m", ron(W)));
        let score = r.score_win(&i).unwrap();
        let payments: Vec<_> = compute_win_transfers(&r, &i, &score)
            .into_iter()
            .map(|t| (t.from, t.native))
            .collect();
        assert_eq!(payments, vec![(Account::Seat(W), ExactRatio::from_int(4))]);
    }

    #[test]
    fn wuhan_final_discard_still_forbids_ron() {
        let r = rules("wuhan-hongzhong-gang");
        let mut i = input(S, "123m 456p 78s 55m 9s", ron(W));
        open_set(&mut i, MeldKind::Pong, "444s");
        assert_eq!(r.score_win(&exhausted(i)), Err(ScoreError::IneligibleWin));
    }
}

#[test]
fn unspecified_robbery_cannot_collect_both_kong_awards() {
    let mut preset = preset_by_id("ningbo-three").unwrap();
    for clause in preset.rules.iter_mut().flat_map(|rule| &mut rule.clauses) {
        if let Effect::ConfigurePriority(priority) = &mut clause.effect {
            priority.allow_rob_added_kong = true;
            priority.allow_rob_concealed_kong = true;
        }
    }
    let award = |fact, name: &str| Clause {
        hook: Hook::ScoreWin,
        when: Predicate::Fact(fact),
        effect: Effect::Award(PatternAwardSpec {
            pattern: name.into(),
            value: AwardValue::Points(2),
            qualifying: true,
            excludes: vec![],
        }),
    };
    preset.rules.push(Rule {
        id: "robbery_awards".into(),
        clauses: vec![
            award(Fact::RobAddedKongWin, "rob_added"),
            award(Fact::RobConcealedKongWin, "rob_concealed"),
        ],
    });
    let r = preset.resolve(&[]).unwrap();
    let i = input(
        S,
        "12m 456m 789p 234s 66p 3m",
        WinSource::RobKong {
            offer: EventId(20),
            from: W,
        },
    );
    // Both possible offers pay a base of one and exactly one two-point award.
    for kind in [MeldKind::AddedKong, MeldKind::ConcealedKong] {
        let (score, _) =
            mahjong_rules_core::quote_with_marker_and_rob(&r, &i, None, Some(kind)).unwrap();
        assert_eq!(score.native_gain, NativeAmount(3));
    }
    match r.score_win(&i) {
        Err(ScoreError::InvalidContext) => (),
        result => assert_eq!(result.map(|s| s.native_gain), Ok(NativeAmount(3))),
    }
}
