use mahjong_rules_core::{ResolvedRulesetExt, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

fn rules(id: &str) -> ResolvedRuleset {
    preset_by_id(id).unwrap().resolve(&[]).unwrap()
}

fn s(suit: Suit, rank: u8) -> TileKind {
    TileKind::suited(suit, rank)
}

fn base_context(seats: SeatCount) -> ScoringContext {
    let active_seats = match seats {
        SeatCount::Four => vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH],
        SeatCount::Three => vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST],
    };
    ScoringContext {
        winner: SeatId::EAST,
        dealer: SeatId::EAST,
        active_seats,
        starting_seat_count: seats,
        seat_wind: Wind::East,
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
    }
}

fn has_pattern(score: &WinScore, name: &str) -> bool {
    score.patterns.iter().any(|a| a.pattern.as_str() == name)
}

#[test]
fn mcr_knitted_straight_must_not_award_quan_dai_wu() {
    let r = rules("mcr-144");
    // Knitted straight (147m 258p 369s) + 555m + 55p contains ranks 1..9, not all 5s.
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                s(Wan, 1),
                s(Wan, 4),
                s(Wan, 7),
                s(Tong, 2),
                s(Tong, 5),
                s(Tong, 8),
                s(Tiao, 3),
                s(Tiao, 6),
                s(Tiao, 9),
                s(Wan, 5),
                s(Wan, 5),
                s(Wan, 5),
                s(Tong, 5),
            ],
            winning_tile: s(Tong, 5),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(10),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatCount::Four),
    };
    let score = r.score_win(&input).unwrap();
    assert!(has_pattern(&score, "zu_he_long"));
    assert!(
        !has_pattern(&score, "quan_dai_wu"),
        "knitted straight with 1..9 falsely awarded quan_dai_wu: {:?}",
        score.patterns
    );
}

#[test]
fn mcr_knitted_straight_must_not_award_quan_dai_yao_or_quan_qiu_ren() {
    let r = rules("mcr-144");
    // Knitted straight (147m 258p 369s) + 1 exposed Pong 111m + pair 99p:
    // 9 tiles are concealed and include simples 2..8.
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                s(Wan, 1),
                s(Wan, 4),
                s(Wan, 7),
                s(Tong, 2),
                s(Tong, 5),
                s(Tong, 8),
                s(Tiao, 3),
                s(Tiao, 6),
                s(Tiao, 9),
                s(Tong, 9),
            ],
            winning_tile: s(Tong, 9),
            melds: vec![Meld {
                id: MeldId(1),
                kind: MeldKind::Pong,
                tiles: vec![s(Wan, 1); 3],
                claimed_tile: Some(s(Wan, 1)),
                from: Some(SeatId::SOUTH),
                concealed: false,
            }],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(10),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatCount::Four),
    };
    let score = r.score_win(&input).unwrap();
    assert!(has_pattern(&score, "zu_he_long"));
    assert!(
        !has_pattern(&score, "quan_dai_yao"),
        "knitted straight with simples 2..8 falsely awarded quan_dai_yao: {:?}",
        score.patterns
    );
    assert!(
        !has_pattern(&score, "quan_qiu_ren"),
        "knitted straight with 9 concealed tiles falsely awarded quan_qiu_ren: {:?}",
        score.patterns
    );
}

#[test]
fn vietnam_extra_flowers_should_score_seat_flower() {
    let r = rules("vietnam-160");
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                s(Wan, 1),
                s(Wan, 2),
                s(Wan, 3),
                s(Wan, 4),
                s(Wan, 5),
                s(Wan, 6),
                s(Tong, 1),
                s(Tong, 2),
                s(Tong, 3),
                s(Tiao, 4),
                s(Tiao, 5),
                s(Tiao, 6),
                s(Tiao, 9),
            ],
            winning_tile: s(Tiao, 9),
            melds: vec![],
            flowers: vec![
                TileKind::Flower(Flower::Extra(0)),
                TileKind::Flower(Flower::Extra(4)),
            ],
            animals: vec![],
        },
        source: WinSource::Discard {
            discard: EventId(10),
            from: SeatId::SOUTH,
        },
        context: base_context(SeatCount::Four),
    };
    let score = r.score_win(&input).unwrap();
    let seat_flower_pts: i128 = score
        .patterns
        .iter()
        .filter(|a| a.pattern.as_str() == "seat_flower")
        .map(|a| a.points)
        .sum();
    assert_eq!(
        seat_flower_pts, 2,
        "East seat extra flowers Extra(0) and Extra(4) did not score seat_flower: {:?}",
        score.patterns
    );
}

#[test]
fn sanma_nuki_extracted_north_should_count_as_dora_when_west_is_indicator() {
    let r = rules("sanma-nuki");
    let mut ctx = base_context(SeatCount::Three);
    ctx.dora_indicators = vec![TileKind::Wind(Wind::West)];
    ctx.ura_dora_indicators = ctx.dora_indicators.clone();
    ctx.declared.push(DeclarationKind::Riichi);
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                s(Tong, 2),
                s(Tong, 3),
                s(Tong, 4),
                s(Tong, 5),
                s(Tong, 6),
                s(Tong, 7),
                s(Tiao, 2),
                s(Tiao, 3),
                s(Tiao, 4),
                s(Tiao, 5),
                s(Tiao, 6),
                s(Tiao, 7),
                s(Tiao, 8),
            ],
            winning_tile: s(Tiao, 8),
            melds: vec![],
            flowers: vec![TileKind::Wind(Wind::North)],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(10),
            cause: DrawCause::Ordinary,
        },
        context: ctx,
    };
    let score = r.score_win(&input).unwrap();
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "ura_dora" && p.fan == 1));
    let dora_fan: u32 = score
        .patterns
        .iter()
        .filter(|a| a.pattern.as_str() == "dora")
        .map(|a| a.fan)
        .sum();
    assert_eq!(
        dora_fan, 1,
        "extracted North in sanma-nuki did not count as dora when West is dora indicator: {:?}",
        score.patterns
    );
}

#[test]
fn sichuan_hongzhong_four_wildcards_must_not_award_gen_without_natural_quad() {
    let r = rules("sichuan-hongzhong");
    let mut ctx = base_context(SeatCount::Four);
    ctx.missing_suit = Some(Tiao);
    // 4 Red Dragon wildcards substituting for distinct suited tiles (no natural 4-of-a-kind).
    let input = WinInput {
        hand: CompletedHand {
            concealed: vec![
                s(Wan, 1),
                s(Wan, 2),
                s(Wan, 4),
                s(Wan, 5),
                s(Wan, 7),
                s(Wan, 8),
                s(Tong, 2),
                s(Tong, 3),
                s(Tong, 6),
                TileKind::Dragon(Dragon::Red),
                TileKind::Dragon(Dragon::Red),
                TileKind::Dragon(Dragon::Red),
                TileKind::Dragon(Dragon::Red),
            ],
            winning_tile: s(Tong, 6),
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(10),
            cause: DrawCause::Ordinary,
        },
        context: ctx,
    };
    let score = r.score_win(&input).unwrap();
    assert!(
        !has_pattern(&score, "gen"),
        "4 physical Red Dragon wildcards falsely awarded gen without a natural quad: {:?}",
        score.patterns
    );
}
