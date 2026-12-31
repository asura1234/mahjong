use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;
const SEATS: [SeatId; 4] = [E, S, W, N];

fn p(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn faces(s: &str) -> Vec<TileKind> {
    let mut v = vec![];
    for group in s.split_whitespace() {
        let (digits, suit) = group.split_at(group.len() - 1);
        let suit = match suit {
            "m" => Suit::Wan,
            "s" => Suit::Tiao,
            "p" => Suit::Tong,
            _ => panic!(),
        };
        v.extend(digits.bytes().map(|n| TileKind::suited(suit, n - b'0')));
    }
    v
}

struct Table(Game, SeatMap<SeatAccess>);
impl Table {
    fn new(id: &str, hands: [&str; 4], extra: &[(usize, TileKind)]) -> Self {
        let r = preset_by_id(id).unwrap().resolve(&[]).unwrap();
        let mut pool = expand_inventory(&r.setup.tile_inventory);
        let dice = vec![DiceRoll::new(vec![4, 3])];
        let offset = Wall::build_with_fixed_dice(
            r.setup.wall_procedure.clone(),
            pool.clone(),
            E,
            dice.clone(),
        )
        .unwrap()
        .break_index();
        let mut order = vec![None; pool.len()];
        let mut pin = |i: usize, k| {
            let j = pool.iter().position(|t| t.1 == k).unwrap();
            assert!(order[i].replace(pool.remove(j)).is_none());
        };
        for (seat, hand) in hands.iter().enumerate() {
            for (i, tile) in faces(hand).into_iter().enumerate() {
                let slot = match i {
                    0..=11 => i / 4 * 16 + seat * 4 + i % 4,
                    12 => 48 + seat,
                    13 if seat == 0 => 52,
                    _ => panic!(),
                };
                pin(slot, tile);
            }
        }
        for &(i, k) in extra {
            pin(i, k);
        }
        let mut rest = pool.into_iter();
        let mut ring = order
            .into_iter()
            .map(|t| t.unwrap_or_else(|| rest.next().unwrap()))
            .collect::<Vec<_>>();
        ring.rotate_right(offset);
        let cfg = GameConfig {
            dealer_streak: 0,
            honba: 0,
            id: id.into(),
            ruleset: r,
            dealer: E,
            seed: ShuffleSeed(0),
            sorting: SeatMap::new(),
            seats: SEATS
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: false,
                })
                .to_vec(),
        };
        let (mut game, _) = Game::start_with_fixed_dice(cfg, ring, dice).unwrap();
        let access = game.bind_seats();
        Self(game, access)
    }
    fn pending(&self) -> Vec<DecisionKey> {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!("game ended")
        };
        keys
    }
    fn decision(&self, seat: SeatId) -> Decision {
        let key = self.pending().into_iter().find(|k| k.seat == seat).unwrap();
        self.0.decision(self.1.get(seat).unwrap(), key).unwrap()
    }
    fn play(&mut self, seat: SeatId, action: Action) {
        let d = self.decision(seat);
        assert!(d.legal_actions().contains(&action), "missing {action:?}");
        self.0
            .submit(
                self.1.get(seat).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }
    fn pass(&mut self) {
        for key in self.pending() {
            self.play(key.seat, Action::Pass);
        }
    }
    fn handle(&self, seat: SeatId, tile: TileKind) -> SeatTileId {
        self.decision(seat)
            .view()
            .hand
            .iter()
            .find(|t| t.kind == tile)
            .unwrap()
            .handle
    }
    fn discard(&mut self, seat: SeatId, tile: TileKind) {
        self.play(seat, Action::Discard(self.handle(seat, tile)));
    }
    fn replay_matches(&self) {
        let snap = self.0.snapshot();
        let replay = Game::replay(&self.0.full_record(), snap.cursor).unwrap();
        assert_eq!(replay.snapshot(), snap);
        replay.verify_tile_conservation().unwrap();
        replay.verify_ledger_conservation().unwrap();
    }
    fn flips(&self) -> usize {
        self.replay_matches();
        self.0
            .full_record()
            .events
            .iter()
            .map(|e| match &e.kind {
                EventKind::PostWinFlipped(f) => f.tiles.len(),
                _ => 0,
            })
            .sum()
    }
}

#[test]
fn regional_four_natural_copies_offer_concealed_kong() {
    let t = Table::new("jilin", ["7777p", "", "", ""], &[]);
    let d = t.decision(E);
    assert_eq!(
        d.view()
            .hand
            .iter()
            .filter(|tile| tile.kind == p(7))
            .count(),
        4
    );
    assert!(d
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Kong(Kong::Concealed(_)))));
}

#[test]
fn regional_hangzhou_dealer_collects_one_share_per_opponent() {
    let mut t = Table::new("hangzhou-white", ["123456m 123s 55p 789p", "", "", ""], &[]);
    t.play(E, Action::Win);
    t.replay_matches();
    let GameStatus::Finished(result) = t.0.status() else {
        panic!()
    };
    assert_eq!(
        SEATS.map(|seat| *result.net_beans.get(seat).unwrap()),
        [75, -25, -25, -25].map(ExactRatio::from_int)
    );
}

#[test]
fn regional_jj_multiple_winners_skip_flips() {
    let mut t = Table::new(
        "dazhong-jj",
        ["9p", "123456m 123789s 9p", "123456m 123789s 9p", ""],
        &[],
    );
    t.discard(E, p(9));
    t.play(S, Action::Win);
    t.play(W, Action::Win);
    t.play(N, Action::Pass);
    assert_eq!(
        t.0.full_record()
            .events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::Won { .. }))
            .count(),
        2
    );
    assert_eq!(t.flips(), 0);
}

#[test]
fn regional_harbin_closed_hand_cannot_declare_and_learn_bao() {
    let t = Table::new(
        "harbin",
        ["123456m 111789s 94p", "", "", ""],
        &[(111, p(6))],
    );
    let discard = t.handle(E, p(4));
    let d = t.decision(E);
    assert!(!d.legal_actions().iter().any(|a| matches!(a,
        Action::Declare(decl) if decl.kind == DeclarationKind::BaoTing && decl.discard == Some(discard))));
    assert!(!d.view().own.riichi_locked);
    assert!(!d.view().table[E.index()]
        .revealed
        .iter()
        .any(|tile| tile.reason == "bao"));
}

#[test]
fn regional_hangzhou_seven_pairs_stacks_with_bao_tou() {
    let mut t = Table::new(
        "hangzhou-white",
        ["9p", "114477m 114477p", "", ""],
        &[
            (49, TileKind::Dragon(Dragon::White)),
            (53, TileKind::suited(Suit::Tiao, 2)),
        ],
    );
    t.discard(E, p(9));
    t.pass();
    t.play(S, Action::Draw);
    t.play(S, Action::Win);
    t.replay_matches();
    let GameStatus::Finished(result) = t.0.status() else {
        panic!()
    };
    assert_eq!(*result.net_beans.get(S).unwrap(), ExactRatio::from_int(400));
}

#[test]
fn regional_fuzhou_three_gold_in_deal_wins_before_east_discards() {
    let mut slots = vec![(143, p(7))];
    for (i, k) in faces("777p 147m 258p 369s 159m 8s").into_iter().enumerate() {
        slots.push((4 + i / 4 * 16 + i % 4, k));
    }
    let t = Table::new("fuzhou", ["", "", "", ""], &slots);
    if let GameStatus::Finished(result) = t.0.status() {
        assert!(*result.net_beans.get(S).unwrap() > ExactRatio::ZERO);
        return;
    }
    let d = t.decision(S);
    assert_eq!(d.tree_search_input().scoring_context.wildcards, [p(7)]);
    assert_eq!(d.view().hand.iter().filter(|x| x.kind == p(7)).count(), 3);
    // Score the 16 dealt tiles without adding the marker as a fourth copy.
    let mut concealed = faces("777p 147m 258p 369s 159m 8s");
    let input = WinInput {
        hand: CompletedHand {
            winning_tile: concealed.pop().unwrap(),
            concealed,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::Other(WinOrigin::OpeningWin),
        context: ScoringContext {
            dealer_streak: 0,
            honba: 0,
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            nine_gates_true_wait: false,
            drawable_tiles_remaining: None,
            winner: S,
            dealer: E,
            active_seats: SeatCount::Four.seats().collect(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::South,
            round_wind: Wind::East,
            missing_suit: None,
            declared: vec![],
            is_last_wall_tile: false,
            is_last_discard: false,
            first_discard_after_kong: false,
            chained_kong: false,
            linked_kong_event: None,
            dora_indicators: vec![],
            ura_dora_indicators: vec![],
            wildcards: d.tree_search_input().scoring_context.wildcards.clone(),
            post_win_flips: vec![],
        },
    };
    let rules = preset_by_id("fuzhou").unwrap().resolve(&[]).unwrap();
    let score = mahjong_rules_core::score_win(&rules, &input).unwrap();
    assert_eq!(score.native_gain, NativeAmount(54));
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "san_jin_dao"));
    assert!(!score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "qiang_jin"));
    assert!(
        d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::OpeningWin | Action::Win)),
        "only {:?}",
        d.legal_actions()
    );
}

#[test]
fn regional_ningbo_discarded_marker_face_cannot_substitute() {
    // The offered 9p is isolated. The 23s sequence needs 1s or 4s.
    let mut t = Table::new(
        "ningbo-three",
        ["9p", "123m 456p 78923s 55m", "", ""],
        &[(143, p(9))],
    );
    t.discard(E, p(9));
    let d = t.decision(S);
    assert_eq!(d.tree_search_input().scoring_context.wildcards, [p(9)]);
    assert!(!d.legal_actions().contains(&Action::Win));
}

fn jj_chi(same_face: bool) -> Table {
    let south = if same_face {
        "123p 123789s 111m 9p"
    } else {
        "124p 123789s 111m 9p"
    };
    let mut t = Table::new("dazhong-jj", ["3p", south, "9p", ""], &[]);
    t.discard(E, p(3));
    let chi = t
        .decision(S)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Chi(Some(_))))
        .unwrap()
        .clone();
    t.play(S, chi);
    t.pass();
    t.discard(S, p(if same_face { 3 } else { 4 }));
    t.pass();
    t
}

#[test]
fn regional_jj_chi_supplier_pays_one() {
    let t = jj_chi(false);
    let payments: Vec<_> =
        t.0.full_record()
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(x) => Some((x.from, x.to, x.native)),
                _ => None,
            })
            .collect();
    assert_eq!(
        payments,
        [(Account::Seat(E), Account::Seat(S), ExactRatio::ONE)]
    );
}

#[test]
fn regional_jj_chi_adds_two_flip_credits() {
    let mut t = jj_chi(false);
    t.play(W, Action::Draw);
    t.discard(W, p(9));
    t.play(S, Action::Win);
    t.pass();
    assert_eq!(t.flips(), 7);
}

#[test]
fn jj_same_face_chi_discard_reverses_fee_and_credits() {
    let mut t = jj_chi(true);
    let payments: Vec<_> =
        t.0.full_record()
            .events
            .into_iter()
            .filter_map(|e| match e.kind {
                EventKind::Paid(x) => Some((x.from, x.to, x.native)),
                _ => None,
            })
            .collect();
    assert_eq!(
        payments,
        [
            (Account::Seat(E), Account::Seat(S), ExactRatio::ONE),
            (Account::Seat(S), Account::Seat(E), ExactRatio::ONE)
        ]
    );
    t.play(W, Action::Draw);
    t.discard(W, p(9));
    t.play(S, Action::Win);
    t.pass();
    assert_eq!(t.flips(), 5);
    t.replay_matches();
}

fn harbin_draw(treasure: TileKind) -> Table {
    // West calls 3p from East, discards 4p, waits for 9p with an exposed sequence.
    let mut t = Table::new(
        "harbin",
        ["3p", "", "124p 123789s 111m 9p", ""],
        &[(111, treasure), (56, treasure)],
    );
    t.discard(E, p(3));
    let discard = t.handle(W, p(4));
    let call = t.decision(W).legal_actions().iter().find(|a| matches!(a, Action::Declare(d) if d.kind == DeclarationKind::ChiTing && d.discard == Some(discard))).unwrap().clone();
    t.play(W, call);
    t.pass();
    t.pass();
    for seat in [N, E, S] {
        t.play(seat, Action::Draw);
        t.play(
            seat,
            Action::Discard(t.decision(seat).view().drawn.unwrap()),
        );
        t.pass();
    }
    t.play(W, Action::Draw);
    t.replay_matches();
    let d = t.decision(W);
    assert!(d.view().table[W.index()]
        .revealed
        .iter()
        .any(|x| x.reason == "bao" && x.kind == treasure));
    assert!(d
        .view()
        .hand
        .iter()
        .any(|x| Some(x.handle) == d.view().drawn && x.kind == treasure));
    t
}

#[test]
fn regional_harbin_off_wait_bao_allows_win() {
    let mut t = harbin_draw(p(6));
    t.play(W, Action::Win);
    t.replay_matches();
    let GameStatus::Finished(result) = t.0.status() else {
        panic!()
    };
    assert_eq!(*result.net_beans.get(W).unwrap(), ExactRatio::from_int(600));
}

#[test]
fn regional_harbin_natural_bao_quadruples_share() {
    let mut t = harbin_draw(p(9));
    t.play(W, Action::Win);
    t.replay_matches();
    let GameStatus::Finished(result) = t.0.status() else {
        panic!()
    };
    assert_eq!(
        *result.net_beans.get(W).unwrap(),
        ExactRatio::from_int(1200)
    );
}

#[test]
fn regional_shenyang_ting_preserves_kong_with_same_pair_wait() {
    let seven = TileKind::suited(Suit::Tiao, 7);
    let mut t = Table::new(
        "shenyang",
        ["3p", "124p 123m 777456s 9p", "", ""],
        &[(56, seven)],
    );
    t.discard(E, p(3));
    let chi = t
        .decision(S)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Chi(Some(_))))
        .unwrap()
        .clone();
    t.play(S, chi);
    t.pass();
    let discard = t.handle(S, p(4));
    let ting = t.decision(S).legal_actions().iter().find(|a| matches!(a, Action::Declare(d) if d.kind == DeclarationKind::BaoTing && d.discard == Some(discard))).unwrap().clone();
    t.play(S, ting);
    t.pass();
    for seat in [W, N, E] {
        t.play(seat, Action::Draw);
        t.play(
            seat,
            Action::Discard(t.decision(seat).view().drawn.unwrap()),
        );
        t.pass();
    }
    t.play(S, Action::Draw);
    let d = t.decision(S);
    assert!(d.view().own.riichi_locked);
    assert_eq!(d.view().hand.iter().filter(|x| x.kind == seven).count(), 4);
    assert!(d
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Kong(Kong::Concealed(_)))));
}

#[test]
fn regional_fuzhou_three_gold_scores_without_the_marker() {
    let mut slots = vec![(143, p(7))];
    for (i, k) in faces("777p 147m 258p 369s 159m 8s").into_iter().enumerate() {
        slots.push((4 + i / 4 * 16 + i % 4, k));
    }
    let mut t = Table::new("fuzhou", ["", "", "", ""], &slots);
    if matches!(t.0.status(), GameStatus::Waiting(_)) {
        t.play(S, Action::OpeningWin);
        if matches!(t.0.status(), GameStatus::Waiting(_)) {
            t.pass();
        }
    }
    t.replay_matches();
    let snap = t.0.snapshot();
    let score = snap
        .events
        .iter()
        .find_map(|event| match &event.kind {
            EventKind::Won { seat: S, score, .. } => Some(score),
            _ => None,
        })
        .expect("three held gold must win before East discards");
    assert!(score
        .patterns
        .iter()
        .any(|x| x.pattern.as_str() == "san_jin_dao"));
    assert!(!score
        .patterns
        .iter()
        .any(|x| x.pattern.as_str() == "qiang_jin"));
    assert_eq!(score.native_gain, NativeAmount(54));
}

#[test]
fn regional_jj_single_winner_without_credits_flips_five() {
    let mut t = Table::new("dazhong-jj", ["9p", "123456m 123789s 9p", "", ""], &[]);
    t.discard(E, p(9));
    t.play(S, Action::Win);
    t.pass();
    assert_eq!(t.flips(), 5);
}

#[test]
fn fuzhou_marker_cannot_supply_a_third_held_gold() {
    // With no natural set, even three wildcards cannot complete five sets.
    let mut slots = vec![(143, p(7))];
    for (i, k) in faces("77p 147m 258p 369s 159m 48s").into_iter().enumerate() {
        slots.push((4 + i / 4 * 16 + i % 4, k));
    }
    let t = Table::new("fuzhou", ["", "", "", ""], &slots);
    let d = t.decision(S);
    assert_eq!(d.tree_search_input().scoring_context.wildcards, [p(7)]);
    assert_eq!(d.view().hand.iter().filter(|x| x.kind == p(7)).count(), 2);
    assert!(!d.legal_actions().contains(&Action::OpeningWin));
}

#[test]
fn harbin_chi_ting_without_a_legal_wait_cannot_reveal_bao() {
    // After 123p and dropping 4p, only 9p completes 123s 789s 456m 9p.
    // That completion lacks both a triplet and a red dragon pair.
    let mut t = Table::new(
        "harbin",
        ["3p", "", "124p 123789s 456m 9p", ""],
        &[(111, p(6))],
    );
    t.discard(E, p(3));
    let discard = t.handle(W, p(4));
    let d = t.decision(W);
    let call = d.legal_actions().iter().find(|a| {
        matches!(a, Action::Declare(decl) if decl.kind == DeclarationKind::ChiTing
            && decl.discard == Some(discard))
    });
    if let Some(call) = call {
        t.play(W, call.clone());
        t.pass();
        t.pass();
        let view = t.0.view(t.1.get(W).unwrap()).unwrap();
        assert!(!view.table[W.index()]
            .revealed
            .iter()
            .any(|x| x.reason == "bao"));
    }
    assert!(call.is_none());
}
