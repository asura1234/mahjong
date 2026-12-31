//! Behavioral probes for `mahjong-core` access and input projection.
use mahjong_core::{
    input::{build_policy_input, check_decision_pooled_ambiguity},
    Game, SeatAccess,
};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::riichi_wrc_2025;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;

fn m(rank: u8) -> TileKind {
    TileKind::suited(Suit::Wan, rank)
}
fn p(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn t(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

type Ring = Vec<(PhysicalTileId, TileKind)>;

fn ring(r: &ResolvedRuleset, hands: [Vec<TileKind>; 4], draws: &[TileKind]) -> Ring {
    let n = r.seat_count().as_usize();
    let mut stock = expand_inventory(&r.setup.tile_inventory);
    let mut slots = vec![None; stock.len()];
    let mut reserve = |i: usize, k: TileKind| {
        let index = stock
            .iter()
            .position(|x| x.1 == k)
            .unwrap_or_else(|| panic!("missing {k:?}"));
        assert!(slots[i].replace(stock.remove(index)).is_none());
    };
    for (seat, hand) in hands.into_iter().enumerate() {
        for (j, k) in hand.into_iter().enumerate() {
            assert!(seat < n);
            let slot = match j {
                0..=11 => (j / 4 * n + seat) * 4 + j % 4,
                12 => 12 * n + seat,
                13 if seat == 0 => 13 * n,
                _ => panic!("too many tiles"),
            };
            reserve(slot, k);
        }
    }
    for (i, &k) in draws.iter().enumerate() {
        reserve(13 * n + 1 + i, k);
    }
    DeterministicRng::from_seed(ShuffleSeed(91), 0).shuffle(&mut stock);
    slots
        .into_iter()
        .map(|x| x.unwrap_or_else(|| stock.pop().unwrap()))
        .collect()
}

struct Table {
    game: Game,
    seats: SeatMap<SeatAccess>,
}

impl Table {
    fn start(mut ruleset: ResolvedRuleset, wall: Ring) -> Self {
        let n = ruleset.seat_count();
        let spec = &mut ruleset.setup.wall_procedure.dice;
        spec.break_policy = WallBreakPolicy::SequentialFromIndex;
        let dice =
            vec![DiceRoll::new(vec![3; spec.num_dice as usize]); spec.rolls_per_hand as usize];
        let config = GameConfig {
            id: "probe-input".into(),
            ruleset,
            dealer_streak: 0,
            honba: 0,
            dealer: E,
            seed: ShuffleSeed(91),
            sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: true,
                })
                .collect(),
        };
        let mut game = Game::start_with_fixed_dice(config, wall, dice).unwrap().0;
        let seats = game.bind_seats();
        Self { game, seats }
    }

    fn access(&self, seat: SeatId) -> &SeatAccess {
        self.seats.get(seat).unwrap()
    }

    fn pending_keys(&self) -> Vec<DecisionKey> {
        match self.game.status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => Vec::new(),
        }
    }

    fn key(&self, seat: SeatId) -> DecisionKey {
        self.pending_keys()
            .into_iter()
            .find(|k| k.seat == seat)
            .unwrap_or_else(|| panic!("no pending decision for {seat:?}"))
    }

    fn decision(&self, seat: SeatId) -> Decision {
        let key = self.key(seat);
        self.game.decision(self.access(seat), key).unwrap()
    }

    fn act(&mut self, seat: SeatId, action: Action) {
        let key = self.key(seat);
        let access = self.seats.get(seat).unwrap();
        self.game
            .submit(access, Command::Attempt { key, action })
            .unwrap();
    }

    fn discard_kind(&mut self, seat: SeatId, kind: TileKind) {
        if self.decision(seat).view().phase == Phase::Draw {
            self.act(seat, Action::Draw);
        }
        let d = self.decision(seat);
        assert_eq!(
            d.view().phase,
            Phase::Discard,
            "expected Discard phase for {seat:?}, got {:?}",
            d.view().phase
        );
        let handle = d
            .view()
            .hand
            .iter()
            .find(|tr| tr.kind == kind)
            .unwrap_or_else(|| panic!("{seat:?} does not hold {kind:?}"))
            .handle;
        self.act(seat, Action::Discard(handle));
    }

    fn pass_all_claims(&mut self) {
        let pending = self.pending_keys();
        for key in pending {
            let access = self.seats.get(key.seat).unwrap();
            let d = self.game.decision(access, key.clone()).unwrap();
            if d.view().phase != Phase::DiscardClaims {
                continue;
            }
            self.game
                .submit(
                    access,
                    Command::Attempt {
                        key,
                        action: Action::Pass,
                    },
                )
                .unwrap();
        }
    }
}

/// Two Riichi positions with identical pooled discards and identical hand/offer,
/// differing only in whether East or South discarded East's waiting tile (5m).
/// In `DiscardMode::Pooled` with `hide_ambiguous_restrictions = true`, `attempts`
/// ordering must not leak `in_furiten` (and thus hidden discard attribution).
#[test]
fn pooled_policy_input_attempts_order_does_not_leak_furiten_attribution() {
    let rules = riichi_wrc_2025().resolve(&[]).unwrap();

    // East's 13-tile tenpai hand (all simples / tanyao, waiting on 5m):
    // 2m 3m 4m | 2p 3p 4p | 6s 7s 8s | 3p 3p | 4m 6m
    let east_tenpai = vec![
        m(2),
        m(3),
        m(4),
        p(2),
        p(3),
        p(4),
        t(6),
        t(7),
        t(8),
        p(3),
        p(3),
        m(4),
        m(6),
    ];
    let filler_s = vec![
        p(1),
        p(1),
        p(9),
        p(9),
        t(1),
        t(1),
        t(9),
        t(9),
        m(1),
        m(1),
        m(9),
        m(9),
    ];
    let filler_w = vec![
        p(7),
        p(8),
        p(9),
        t(2),
        t(3),
        t(4),
        m(7),
        m(8),
        m(9),
        p(5),
        p(6),
        t(5),
        p(8),
    ];
    let filler_n = vec![
        p(5),
        p(6),
        p(7),
        t(3),
        t(4),
        t(5),
        m(7),
        m(8),
        m(9),
        p(8),
        p(8),
        t(8),
        t(9),
    ];
    // Draws: S(t1)=p(7), W(t1)=t(1), N(t1)=p(9), E(t2)=m(1), S(t2)=m(5)
    let draws = [p(7), t(1), p(9), m(1), m(5)];

    // Game A: Turn 1 E discards 5m (furiten), S discards 2s, W discards 8p, N discards 9s;
    //         Turn 2 E draws & discards 1m, S draws & discards 5m.
    let mut east_a = east_tenpai.clone();
    east_a.push(m(5));
    let mut south_a = filler_s.clone();
    south_a.push(t(2));
    let wall_a = ring(
        &rules,
        [east_a, south_a, filler_w.clone(), filler_n.clone()],
        &draws,
    );
    let mut game_a = Table::start(rules.clone(), wall_a);
    game_a.discard_kind(E, m(5));
    game_a.pass_all_claims();
    game_a.discard_kind(S, t(2));
    game_a.pass_all_claims();
    game_a.discard_kind(W, p(8));
    game_a.pass_all_claims();
    game_a.discard_kind(N, t(9));
    game_a.pass_all_claims();
    game_a.discard_kind(E, m(1));
    game_a.pass_all_claims();
    game_a.discard_kind(S, m(5));

    // Game B: Turn 1 E discards 2s (NOT furiten), S discards 5m (E passes temporary),
    //         W discards 8p, N discards 9s;
    //         Turn 2 E draws & discards 1m (clears temporary missed_win_pass), S draws & discards 5m.
    let mut east_b = east_tenpai.clone();
    east_b.push(t(2));
    let mut south_b = filler_s.clone();
    south_b.push(m(5));
    let wall_b = ring(&rules, [east_b, south_b, filler_w, filler_n], &draws);
    let mut game_b = Table::start(rules, wall_b);
    game_b.discard_kind(E, t(2));
    game_b.pass_all_claims();
    game_b.discard_kind(S, m(5));
    game_b.pass_all_claims();
    game_b.discard_kind(W, p(8));
    game_b.pass_all_claims();
    game_b.discard_kind(N, t(9));
    game_b.pass_all_claims();
    game_b.discard_kind(E, m(1));
    game_b.pass_all_claims();
    game_b.discard_kind(S, m(5));

    let dec_a = game_a.decision(E);
    let dec_b = game_b.decision(E);

    // Sanity: Game A is furiten (Win is NOT legal), Game B is not furiten (Win IS legal).
    assert!(dec_a.view().own.in_furiten, "Game A East should be furiten");
    assert!(
        !dec_b.view().own.in_furiten,
        "Game B East should not be furiten"
    );
    assert!(
        !dec_a.legal_actions().contains(&Action::Win),
        "Game A East is furiten so Win must not be legal"
    );
    assert!(
        dec_b.legal_actions().contains(&Action::Win),
        "Game B East is not furiten so Win must be legal; legal={:?}",
        dec_b.legal_actions()
    );

    let pooled_a = build_policy_input(&dec_a, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    let pooled_b = build_policy_input(&dec_b, DiscardMode::Pooled, ArrangementMode::Hidden, true);

    assert_eq!(pooled_a.discards, pooled_b.discards);
    assert_eq!(pooled_a.own, pooled_b.own);
    assert_eq!(
        pooled_a.attempts, pooled_b.attempts,
        "Pooled PolicyInput attempts ordering leaked furiten/discard attribution"
    );
}

/// When the only discard in the hand is claimed (e.g. South chis East's Turn-1 discard),
/// `DiscardView::Pooled` has empty `counts` (because claimed discards are omitted),
/// yet `post_chi_forbidden` is set on South. `build_policy_input` with
/// `hide_ambiguous_restrictions = true` must mask `post_chi_forbidden` consistently
/// with `check_decision_pooled_ambiguity`.
#[test]
fn pooled_policy_input_masks_post_chi_forbidden_when_only_discard_was_claimed() {
    let mut rules = riichi_wrc_2025().resolve(&[]).unwrap();
    rules.actions.priority.post_chi_same_tile_forbidden = true;

    let east = vec![
        m(5),
        p(1),
        p(1),
        p(9),
        p(9),
        t(1),
        t(1),
        t(9),
        t(9),
        m(1),
        m(1),
        m(9),
        m(9),
        p(2),
    ];
    let south = vec![
        m(4),
        m(6),
        m(5),
        p(2),
        p(3),
        p(4),
        t(2),
        t(3),
        t(4),
        p(7),
        p(8),
        p(9),
        t(7),
    ];
    let west = vec![
        p(3),
        p(4),
        p(5),
        t(3),
        t(4),
        t(5),
        m(7),
        m(8),
        m(9),
        p(6),
        p(6),
        t(6),
        t(6),
    ];
    let north = vec![
        p(5),
        p(6),
        p(7),
        t(5),
        t(6),
        t(7),
        m(2),
        m(3),
        m(7),
        m(8),
        t(8),
        t(8),
        p(8),
    ];
    let wall = ring(&rules, [east, south, west, north], &[]);
    let mut table = Table::start(rules, wall);

    // East discards 5m (the very first discard of the hand).
    table.discard_kind(E, m(5));

    // South chis 5m; other seats pass if prompted.
    let pending = table.pending_keys();
    for key in pending {
        if key.seat == S {
            let d = table.decision(S);
            let chi = d
                .legal_actions()
                .iter()
                .find(|a| matches!(a, Action::Chi(_)))
                .cloned()
                .expect("South should be able to chi 5m");
            table.act(S, chi);
        } else {
            table.act(key.seat, Action::Pass);
        }
    }

    // Now it is South's discard decision with post_chi_forbidden == Some(5m)
    // and ZERO unclaimed discards in the river.
    let dec = table.decision(S);
    assert_eq!(dec.view().own.post_chi_forbidden, Some(m(5)));
    assert!(
        check_decision_pooled_ambiguity(&dec, &[]),
        "check_decision_pooled_ambiguity should report ambiguity for post_chi_forbidden"
    );

    let pooled = build_policy_input(&dec, DiscardMode::Pooled, ArrangementMode::Hidden, true);
    assert_eq!(
        pooled.own.post_chi_forbidden, None,
        "build_policy_input failed to mask post_chi_forbidden when only discard was claimed"
    );
}
