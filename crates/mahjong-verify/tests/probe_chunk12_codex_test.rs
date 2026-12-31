use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::expand_inventory;
use mahjong_rules_core::{winning_tiles, ResolvedRulesetExt, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;
use Suit::{Tiao, Tong, Wan};

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];
const MCR: &str = "mcr-144";
const WRC: &str = "riichi-wrc-2025";
const TUI: &str = "guangdong-tuidaohu";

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
fn has(score: &WinScore, pattern: &str) -> bool {
    score.patterns.iter().any(|a| a.pattern.as_str() == pattern)
}

#[test]
fn ippatsu_needs_riichi_and_an_uninterrupted_turn() {
    let r = rules(WRC);
    let mut i = input(E, "12m 456p 789s 444s 11z 3m", ron(S));
    i.context.ippatsu_eligible = true;
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
    i.context.declared.push(DeclarationKind::Riichi);
    assert!(has(&r.score_win(&i).unwrap(), "ippatsu"));
    i.context.ippatsu_eligible = false;
    assert!(!has(&r.score_win(&i).unwrap(), "ippatsu"));
}

#[test]
fn last_tile_counts_visible_copies_before_the_draw() {
    let r = rules(MCR);
    let mut i = input(S, "12m 456p 789s 444s 11z 3m", draw(DrawCause::Ordinary));
    i.context.visible_copies_of_winning_tile = 2;
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(63));
    i.context.visible_copies_of_winning_tile = 3;
    assert_eq!(r.score_win(&i).unwrap().native_gain, NativeAmount(75));
}

#[test]
fn hong_kong_distinguishes_first_draw_and_first_dealer_discard() {
    let r = rules("hong-kong-qingzhang");
    let mut i = input(S, "12m 456p 789s 444s 11z 3m", draw(DrawCause::Ordinary));
    i.context.first_uninterrupted_draw = true;
    let score = r.score_win(&i).unwrap();
    assert!(has(&score, "ren_hu") && !has(&score, "di_hu"));
    assert_eq!(score.native_gain.0, 384);
    let mut i = input(S, "12m 456p 789s 234s 11z 3m", ron(E));
    assert_eq!(r.score_win(&i).unwrap().native_gain.0, 16);
    i.context.dealer_opening_hand = true;
    let score = r.score_win(&i).unwrap();
    assert!(has(&score, "di_hu") && !has(&score, "ren_hu"));
    assert_eq!(score.native_gain.0, 256);
}

#[test]
fn dealt_win_in_tuidaohu_earns_heavenly_hand_without_a_special_action() {
    let r = rules(TUI);
    let mut i = input(E, "123m 456p 789s 444s 11z", draw(DrawCause::Ordinary));
    assert_eq!(r.score_win(&i).unwrap().native_gain.0, 3);
    i.context.dealer_opening_hand = true;
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 6);
    assert!(has(&score, "tian_hu"));
    i.source = WinSource::Other(WinOrigin::OpeningWin);
    assert_eq!(r.score_win(&i), Err(ScoreError::IneligibleWin));
}

#[test]
fn mcr_mixed_kongs_reach_eight_with_self_draw_and_no_honors() {
    let mut i = input(S, "345s 55m 789s", draw(DrawCause::Ordinary));
    for (id, face, concealed) in [(1, "2p", false), (2, "6m", true)] {
        let k = tiles(face)[0];
        i.hand.melds.push(Meld {
            id: MeldId(id),
            kind: if concealed {
                MeldKind::ConcealedKong
            } else {
                MeldKind::OpenKong
            },
            tiles: vec![k; 4],
            claimed_tile: (!concealed).then_some(k),
            from: (!concealed).then_some(W),
            concealed,
        });
    }
    let score = rules(MCR).score_win(&i);
    assert_eq!(score.as_ref().map(|s| s.native_gain.0), Ok(48), "{score:?}");
}

#[test]
fn mcr_nine_gates_requires_nine_sided_wait() {
    let r = rules(MCR);
    let i = input(S, "1112355678999m 4m", ron(E));
    assert!(winning_tiles(&r, &i.hand.concealed, &[], &[], None, None).len() < 9);
    let score = r.score_win(&i).unwrap();
    assert!(!has(&score, "jiu_lian_bao_deng"), "{score:?}");
    let mut nine = input(S, "1112345678999m 5m", ron(E));
    assert!(has(&r.score_win(&nine).unwrap(), "jiu_lian_bao_deng"));
    nine.context.wait_count = 9;
    nine.context.nine_gates_true_wait = true;
    assert!(has(&r.score_win(&nine).unwrap(), "jiu_lian_bao_deng"));
}

#[test]
fn mcr_knitted_straight_with_chow_and_suited_pair_counts_all_chows() {
    let i = input(S, "147m 258p 369s 345s 55p", ron(E));
    let score = rules(MCR).score_win(&i).unwrap();
    assert!(has(&score, "zu_he_long"));
    assert!(has(&score, "ping_hu"), "{score:?}");
    assert!(!has(&score, "quan_dai_wu"), "{score:?}");
}

#[test]
fn hangzhou_retained_wild_pairs_with_draw_despite_matching_run_tile() {
    let mut i = input(S, "123m 456p 789s 444s 3m", draw(DrawCause::Ordinary));
    i.hand.concealed.push(TileKind::Dragon(Dragon::White));
    let score = rules("hangzhou-white").score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 8, "{score:?}");
}

#[test]
fn hangzhou_seven_pairs_and_wild_draw_pair_double_independently() {
    let mut i = input(S, "1144m 2277p 3388s 9m", draw(DrawCause::Ordinary));
    i.hand.concealed.push(TileKind::Dragon(Dragon::White));
    let score = rules("hangzhou-white").score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 16, "{score:?}");
}

#[test]
fn nanjing_pair_on_one_of_two_waits_earns_no_soft_flower() {
    let r = rules("nanjing");
    let i = input(S, "1234m 123p 456s 789p 4m", ron(W));
    let waits = winning_tiles(&r, &i.hand.concealed, &[], &[], None, None);
    assert!(tiles("14m").iter().all(|k| waits.contains(k)));
    let score = r.score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 30, "{score:?}");
}

#[test]
fn vietnam_counts_seat_flowers_in_both_extra_groups() {
    let mut i = input(S, "123m 456p 789s 444s 11z", ron(E));
    i.hand.flowers = (0..8).map(|n| TileKind::Flower(Flower::Extra(n))).collect();
    let score = rules("vietnam-160").score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 12, "{score:?}");
}

#[test]
fn mcr_thirteen_orphans_does_not_score_all_terminals_and_honors() {
    let mut i = input(S, "19m 19p 19s 1234z 1m", ron(E));
    i.hand.concealed.extend(Dragon::ALL.map(TileKind::Dragon));
    let score = rules(MCR).score_win(&i).unwrap();
    assert!(has(&score, "shi_san_yao"));
    assert_eq!(score.native_gain.0, 112, "{score:?}");
    assert!(!has(&score, "hun_yao_jiu") && !has(&score, "quan_qiu_ren"));
}

#[test]
fn jipinghu_final_discard_gets_no_last_draw_floor() {
    let mut i = input(S, "123m 456p 789s 444s 11z", ron(W));
    i.context.is_last_wall_tile = true;
    i.context.is_last_discard = true;
    i.context.drawable_tiles_remaining = Some(0);
    let score = rules("guangdong-jipinghu").score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 1, "{score:?}");
    i.context.is_last_discard = false;
    i.source = draw(DrawCause::Ordinary);
    assert_eq!(
        rules("guangdong-jipinghu")
            .score_win(&i)
            .unwrap()
            .native_gain
            .0,
        24
    );
}

#[test]
fn wrc_double_riichi_replaces_single_riichi() {
    let mut i = input(S, "12m 456p 789s 444s 11z 3m", ron(W));
    i.context.declared.push(DeclarationKind::DoubleRiichi);
    let score = rules(WRC).score_win(&i).unwrap();
    assert!(has(&score, "double_riichi") && !has(&score, "riichi"));
    // 2 han, 40 fu, nondealer.
    assert_eq!(score.native_gain.0, 2600, "{score:?}");
}

#[test]
fn wrc_double_twin_sequences_pay_three_han() {
    let i = input(S, "112233m 445566p 1z 1z", ron(W));
    let score = rules(WRC).score_win(&i).unwrap();
    assert!(has(&score, "ryanpeikou") && !has(&score, "iipeikou"));
    // 3 han, 40 fu, nondealer. The lower seven-pairs interpretation pays 1600.
    assert_eq!(score.native_gain.0, 5200, "{score:?}");
}

#[test]
fn mcr_seven_pairs_is_never_a_melded_hand() {
    let i = input(S, "1144m 2277p 3388s 11z", ron(W));
    let score = rules(MCR).score_win(&i).unwrap();
    assert!(has(&score, "qi_dui"));
    assert!(!has(&score, "quan_qiu_ren"), "{score:?}");
}

#[test]
fn wrc_pinfu_with_double_twin_sequences_scores_four_han() {
    let i = input(S, "12233m 445566p 88s 1m", ron(W));
    let score = rules(WRC).score_win(&i).unwrap();
    assert_eq!(score.native_gain.0, 8000, "{score:?}");
}

#[test]
fn bao_tou_requires_a_retained_wild_available_for_the_pair() {
    let r = rules("hangzhou-white");
    let mut i = input(S, "123m 456p 789s 444s 3m", draw(DrawCause::Ordinary));
    let white = TileKind::Dragon(Dragon::White);
    i.hand.concealed.push(white);
    i.hand.winning_tile = white;
    assert!(has(&r.score_win(&i).unwrap(), "bao_tou"));
    // The only white must complete 12m. Both West tiles are natural.
    let mut forced = input(S, "12m 456p 789s 444s 33z", draw(DrawCause::Ordinary));
    forced.hand.concealed.push(white);
    assert!(!has(&r.score_win(&forced).unwrap(), "bao_tou"));
}

#[test]
fn hk_and_taiwan_use_chrysanthemum_for_west() {
    for (id, hand) in [
        ("hong-kong-qingzhang", "123m 456p 789s 444s 11z"),
        ("taiwan-16", "123m 456p 789s 444s 123s 11z"),
    ] {
        let r = rules(id);
        let mut i = input(W, hand, draw(DrawCause::Ordinary));
        i.hand.flowers.push(TileKind::Flower(Flower::Chrysanthemum));
        assert!(has(&r.score_win(&i).unwrap(), "zheng_hua"));
    }
}

#[test]
fn dynamic_wildcard_adds_a_second_face_to_a_pair_wait() {
    let r = rules(MCR);
    let mut i = input(S, "123m 456p 789s 444s 11z", ron(W));
    assert!(has(&r.score_win(&i).unwrap(), "dan_diao_jiang"));
    // The winning lone East can also be paired by drawing an active 9p.
    i.context.wildcards = tiles("9p");
    assert!(!has(&r.score_win(&i).unwrap(), "dan_diao_jiang"));
    i.context.wildcards.clear();
    i.context.wait_count = 2;
    assert!(!has(&r.score_win(&i).unwrap(), "dan_diao_jiang"));
}

#[test]
fn taiwan_first_draw_and_dealers_first_discard_both_award_earthly_hand() {
    let r = rules("taiwan-16");
    let mut i = input(W, "123m 456p 789s 444s 123s 11z", draw(DrawCause::Ordinary));
    i.context.first_uninterrupted_draw = true;
    assert!(has(&r.score_win(&i).unwrap(), "di_hu"));
    i.source = ron(E);
    i.context.first_uninterrupted_draw = false;
    i.context.dealer_opening_hand = true;
    assert!(has(&r.score_win(&i).unwrap(), "di_hu"));
    i.source = ron(S);
    assert!(!has(&r.score_win(&i).unwrap(), "di_hu"));
}

#[test]
fn sichuan_earthly_hand_uses_only_the_first_uninterrupted_self_draw() {
    let r = rules("sichuan-xuezhan");
    let mut i = input(S, "123m 456p 789m 333p 22m", draw(DrawCause::Ordinary));
    i.context.missing_suit = Some(Tiao);
    assert_eq!(r.score_win(&i).unwrap().native_gain.0, 6);
    i.context.first_uninterrupted_draw = true;
    assert_eq!(r.score_win(&i).unwrap().native_gain.0, 27);
    i.context.first_uninterrupted_draw = false;
    i.context.dealer_opening_hand = true;
    i.source = ron(E);
    assert_eq!(r.score_win(&i).unwrap().native_gain.0, 1);
}

// Short hands are padded with unused inventory, in order, after pinning all draws.
struct Table {
    game: Game,
    access: SeatMap<SeatAccess>,
}

impl Table {
    fn new(id: &str, hands: [&str; 4], draws: &str) -> Self {
        let r = rules(id);
        let mut pool = expand_inventory(&r.setup.tile_inventory);
        let mut order = vec![None; pool.len()];
        let mut pin = |index: usize, k: TileKind| {
            let pos = pool
                .iter()
                .position(|t| t.1 == k)
                .unwrap_or_else(|| panic!("out of {k:?} at {index}"));
            assert!(order[index].replace(pool.remove(pos)).is_none());
        };
        for p in SEATS {
            let hand = tiles(hands[p.index()]);
            assert!(hand.len() <= 13 + usize::from(p == E));
            for (j, k) in hand.into_iter().enumerate() {
                let owner = p;
                let slot = match j {
                    0..=11 => 16 * (j / 4) + owner.index() * 4 + j % 4,
                    12 => 48 + owner.index(),
                    _ => 52,
                };
                pin(slot, k);
            }
        }
        for (j, k) in tiles(draws).into_iter().enumerate() {
            pin(53 + j, k);
        }
        if r.id.as_str() == WRC {
            pin(130, TileKind::Wind(Wind::West));
        }
        let mut pool = pool.into_iter();
        let mut ring: Vec<_> = order
            .into_iter()
            .map(|v| v.unwrap_or_else(|| pool.next().unwrap()))
            .collect();
        let dice = match id {
            MCR => vec![DiceRoll::new(vec![4, 3]), DiceRoll::new(vec![2, 2])],
            "hong-kong-qingzhang" => vec![DiceRoll::new(vec![4, 3, 2])],
            _ => vec![DiceRoll::new(vec![4, 3])],
        };
        let offset = Wall::build_with_fixed_dice(
            r.setup.wall_procedure.clone(),
            ring.clone(),
            E,
            dice.clone(),
        )
        .unwrap()
        .break_index();
        ring.rotate_right(offset);
        let config = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: "worked".into(),
            ruleset: r,
            sorting: SeatMap::new(),
            dealer: E,
            seed: ShuffleSeed(0),
            seats: SEATS
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: false,
                })
                .to_vec(),
        };
        Self::bind(Game::start_with_fixed_dice(config, ring, dice).unwrap().0)
    }
    fn bind(mut game: Game) -> Self {
        let access = game.bind_seats();
        Self { game, access }
    }
    fn seat(&self, p: SeatId) -> SeatSnapshot {
        self.game.snapshot().seat_states.swap_remove(p.index())
    }
    fn pending(&self) -> Vec<DecisionKey> {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("hand finished")
        };
        keys
    }
    fn decision(&self, p: SeatId) -> Decision {
        let key = self.pending().into_iter().find(|k| k.seat == p).unwrap();
        self.game
            .decision(self.access.get(p).unwrap(), key)
            .unwrap()
    }
    fn play(&mut self, p: SeatId, action: Action) {
        let d = self.decision(p);
        assert!(
            d.legal_actions().contains(&action),
            "{} {p} cannot {action:?} during {:?}",
            self.game.ruleset().id,
            self.game.snapshot().phase
        );
        self.game
            .submit(
                self.access.get(p).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.game.verify_tile_conservation().unwrap();
        self.game.verify_ledger_conservation().unwrap();
    }
    fn handle(&self, p: SeatId, k: TileKind) -> SeatTileId {
        self.seat(p).hand.iter().find(|t| t.2 == k).unwrap().1
    }
    fn discard(&mut self, p: SeatId, k: TileKind) {
        self.play(p, Action::Discard(self.handle(p, k)));
    }
    fn resolve(&mut self, winners: &[SeatId]) {
        assert!(matches!(
            self.game.snapshot().phase,
            Phase::DiscardClaims | Phase::RobKong
        ));
        let mut answered = 0;
        for key in self.pending() {
            let action = if winners.contains(&key.seat) {
                answered += 1;
                Action::Win
            } else {
                Action::Pass
            };
            self.play(key.seat, action);
        }
        assert_eq!(answered, winners.len());
    }
    fn discard_draw(&mut self, p: SeatId) {
        self.play(p, Action::Draw);
        self.play(p, Action::Discard(self.seat(p).drawn.unwrap()));
    }
    fn score(&self) -> WinScore {
        self.game
            .snapshot()
            .events
            .into_iter()
            .find_map(|e| match e.kind {
                EventKind::Won { score, .. } => Some(score),
                _ => None,
            })
            .unwrap()
    }
}

#[test]
fn uninterrupted_ron_after_riichi_scores_ippatsu() {
    // Ordinary riichi on the second discard. South immediately discards the winning 3m.
    let mut t = Table::new(WRC, ["12m 456p 789s 444s 11z 8m", "", "", ""], "123s 9m 3m");
    t.discard(E, TileKind::suited(Wan, 8));
    t.resolve(&[]);
    for seat in [S, W, N] {
        t.discard_draw(seat);
        t.resolve(&[]);
    }
    t.play(E, Action::Draw);
    t.play(E, Action::Riichi(t.seat(E).drawn.unwrap()));
    t.resolve(&[]);
    t.discard_draw(S);
    t.resolve(&[E]);
    let score = t.score();
    assert!(has(&score, "riichi"));
    assert!(has(&score, "ippatsu"), "{score:?}");
}

#[test]
fn fourth_visible_copy_after_three_discards_scores_last_tile() {
    let mut t = Table::new(
        MCR,
        ["3m", "12m 456p 789s 444s 11z", "", ""],
        "2z 33m 2z 3m",
    );
    t.discard(E, TileKind::suited(Wan, 3));
    t.resolve(&[]);
    for seat in [S, W, N, E] {
        t.discard_draw(seat);
        t.resolve(&[]);
    }
    t.play(S, Action::Draw);
    t.play(S, Action::Win);
    let score = t.score();
    assert!(has(&score, "hu_jue_zhang"), "{score:?}");
}

#[test]
fn hong_kong_nondealer_first_draw_scores_blessing_of_man() {
    let mut t = Table::new(
        "hong-kong-qingzhang",
        ["9m", "12m 456p 789s 444s 11z", "", ""],
        "3m",
    );
    t.discard(E, TileKind::suited(Wan, 9));
    t.resolve(&[]);
    t.play(S, Action::Draw);
    t.play(S, Action::Win);
    let score = t.score();
    assert!(has(&score, "ren_hu"), "{score:?}");
    assert_eq!(score.native_gain.0, 384);
}

#[test]
fn hong_kong_first_east_discard_scores_earthly_hand() {
    let mut t = Table::new(
        "hong-kong-qingzhang",
        ["3m", "12m 456p 789s 234s 11z", "", ""],
        "",
    );
    t.discard(E, TileKind::suited(Wan, 3));
    t.resolve(&[S]);
    let score = t.score();
    assert!(has(&score, "di_hu"), "{score:?}");
    assert_eq!(score.native_gain.0, 256);
}

#[test]
fn dealt_win_in_tuidaohu_earns_heavenly_hand() {
    let mut t = Table::new(TUI, ["123m 456p 789s 444s 11z", "", "", ""], "");
    t.play(E, Action::Win);
    let score = t.score();
    assert_eq!(score.native_gain.0, 6, "{score:?}");
}
