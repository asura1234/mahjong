use mahjong_core::{wall::Wall, Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

const E: SeatId = SeatId::EAST;
const S: SeatId = SeatId::SOUTH;
const W: SeatId = SeatId::WEST;
const N: SeatId = SeatId::NORTH;

fn m(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}
fn p(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn s(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}

struct Table(Game, SeatMap<SeatAccess>);

impl Table {
    fn deal(id: &str, hands: [&[TileKind]; 4]) -> Self {
        let ruleset = preset_by_id(id).unwrap().resolve(&[]).unwrap();
        let n = ruleset.seat_count();
        let mut pool = expand_inventory(&ruleset.setup.tile_inventory);
        let procedure = ruleset.setup.wall_procedure.clone();
        let dice = vec![DiceRoll::new(vec![3, 3])];
        let offset = Wall::build_with_fixed_dice(procedure, pool.clone(), E, dice.clone())
            .unwrap()
            .break_index();
        let mut order = vec![None; pool.len()];
        for (seat, hand) in hands.iter().enumerate() {
            for (i, &face) in hand.iter().enumerate() {
                let slot = if i < 12 {
                    16 * (i / 4) + 4 * seat + i % 4
                } else {
                    48 + seat
                };
                let index = pool.iter().position(|t| t.1 == face).unwrap();
                order[slot] = Some(pool.remove(index));
            }
        }
        DeterministicRng::from_seed(ShuffleSeed(42), 0).shuffle(&mut pool);
        let mut ring: Vec<_> = order
            .into_iter()
            .map(|v| v.unwrap_or_else(|| pool.pop().unwrap()))
            .collect();
        ring.rotate_right(offset);
        let config = GameConfig {
            id: "claims".into(),
            ruleset,
            dealer: E,
            seed: ShuffleSeed(42),
            seats: n
                .seats()
                .map(|seat| StartingSeat {
                    seat,
                    id: seat.to_string(),
                    starting_score: NativeScore(25000),
                    is_bot_placeholder: true,
                })
                .collect(),
            dealer_streak: 0,
            honba: 0,
            sorting: n.seats().map(|seat| (seat, SortPlan::Manual)).collect(),
        };
        let mut game = Game::start_with_fixed_dice(config, ring, dice).unwrap().0;
        let seats = game.bind_seats();
        Self(game, seats)
    }

    fn decision(&self, seat: SeatId) -> Decision {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!("unexpected end")
        };
        let key = keys.into_iter().find(|k| k.seat == seat).unwrap();
        self.0.decision(self.1.get(seat).unwrap(), key).unwrap()
    }

    fn act(&mut self, seat: SeatId, action: Action) {
        let d = self.decision(seat);
        assert!(
            d.legal_actions().contains(&action),
            "{seat} {action:?} outside {:?}",
            d.legal_actions()
        );
        self.0
            .submit(
                self.1.get(seat).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        self.0.verify_tile_conservation().unwrap();
        self.0.verify_ledger_conservation().unwrap();
    }

    fn discard_action(&self, seat: SeatId, face: TileKind) -> Action {
        let d = self.decision(seat);
        Action::Discard(
            d.view()
                .hand
                .iter()
                .find(|t| t.kind == face)
                .unwrap()
                .handle,
        )
    }

    fn discard(&mut self, seat: SeatId, face: TileKind) {
        self.act(seat, self.discard_action(seat, face))
    }

    fn pass_rest(&mut self) {
        let GameStatus::Waiting(keys) = self.0.status() else {
            panic!("unexpected end")
        };
        for k in keys {
            self.act(k.seat, Action::Pass);
        }
    }

    fn pong(&mut self, seat: SeatId) {
        let d = self.decision(seat);
        let a = d
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(Some(_))))
            .unwrap();
        self.act(seat, a.clone());
        self.pass_rest();
    }
}

fn two_sided() -> [TileKind; 13] {
    [
        m(2),
        m(3),
        p(2),
        p(2),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        s(5),
        s(5),
    ]
}

#[test]
fn jipinghu_pass_keeps_the_other_wait_live() {
    let mut t = Table::deal("guangdong-jipinghu", [&[m(1)], &[m(4)], &two_sided(), &[]]);
    t.discard(E, m(1));
    assert!(t.decision(W).legal_actions().contains(&Action::Win));
    t.pass_rest();
    t.act(S, Action::Draw);
    t.discard(S, m(4));
    assert!(
        t.decision(W).legal_actions().contains(&Action::Win),
        "only 1m was passed, 4m must win"
    );
}

#[test]
fn wrc_passing_a_yakuless_completion_blocks_tanyao_ron() {
    let mut t = Table::deal("riichi-wrc-2025", [&[m(1)], &[m(4)], &two_sided(), &[]]);
    // Let West draw before the 1m offer so Renhō cannot provide a yaku.
    for seat in [E, S, W, N] {
        if seat != E {
            t.act(seat, Action::Draw);
        }
        let drawn = t.decision(seat).view().drawn.unwrap();
        t.act(seat, Action::Discard(drawn));
        t.pass_rest();
    }
    t.act(E, Action::Draw);
    t.discard(E, m(1));
    assert!(
        !t.decision(W).legal_actions().contains(&Action::Win),
        "1m has no yaku"
    );
    t.pass_rest();
    t.act(S, Action::Draw);
    t.discard(S, m(4));
    assert!(
        !t.decision(W).legal_actions().contains(&Action::Win),
        "4m ron during temporary furiten"
    );
}

#[test]
fn hunan_passing_pong_blocks_the_fourth_copy_until_draw() {
    let mut t = Table::deal("hunan-zhuanzhuan", [&[m(5)], &[m(5)], &[m(5), m(5)], &[]]);
    let can_pong = |t: &Table| {
        t.decision(W)
            .legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Pong(Some(_))))
    };
    t.discard(E, m(5));
    assert!(can_pong(&t));
    t.pass_rest();
    t.act(S, Action::Draw);
    t.discard(S, m(5));
    assert!(!can_pong(&t), "second 5m pong offered before West drew");
}

#[test]
fn zhuanzhuan_pong_clears_the_missed_win() {
    let hand = [
        m(5),
        m(5),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
        s(5),
        s(5),
    ];
    let mut t = Table::deal("hunan-zhuanzhuan", [&[m(5)], &[], &hand, &[s(5)]]);
    t.discard(E, m(5));
    assert!(t.decision(W).legal_actions().contains(&Action::Win));
    t.pong(W);
    t.discard(W, s(5));
    t.pass_rest();
    t.act(N, Action::Draw);
    t.discard(N, s(5));
    assert!(
        t.decision(W).legal_actions().contains(&Action::Win),
        "pong should clear the win lock"
    );
}

#[test]
fn dazhong_pong_charges_the_supplier_two_points() {
    let mut t = Table::deal("dazhong-jj", [&[m(5)], &[], &[m(5), m(5)], &[]]);
    t.discard(E, m(5));
    t.pong(W);
    let players = t.0.snapshot().seat_states;
    assert_eq!(players[2].melds[0].kind, MeldKind::Pong);
    assert_eq!((players[0].score.0, players[2].score.0), (24998, 25002));
}

#[test]
fn wrc_chi_blocks_both_ends_of_a_swap() {
    let hand = [
        m(3),
        m(4),
        m(5),
        m(6),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
    ];
    let mut t = Table::deal("riichi-wrc-2025", [&[m(3)], &hand, &[], &[]]);
    t.discard(E, m(3));
    let d = t.decision(S);
    let chi = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Chi(Some(_))))
        .unwrap();
    t.act(S, chi.clone());
    t.pass_rest();
    let d = t.decision(S);
    let allowed = |k| d.legal_actions().contains(&t.discard_action(S, k));
    assert_eq!(
        (allowed(m(3)), allowed(m(6)), allowed(p(1))),
        (false, false, true)
    );
}

#[test]
fn changsha_ready_open_kong_leaves_a_choice_before_replacement() {
    // After the kong, 123p 456p 789p 5s waits on 5s for the qualifying pair.
    let hand = [
        m(5),
        m(5),
        m(5),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
        s(5),
    ];
    let mut t = Table::deal("changsha", [&[m(5)], &[], &hand, &[]]);
    t.pass_rest(); // opening bonuses
    t.discard(E, m(5));
    let d = t.decision(W);
    let mut options = d
        .legal_actions()
        .iter()
        .filter(|a| matches!(a, Action::Kong(_)));
    let open = options.next().unwrap();
    assert!(matches!(open, Action::Kong(Kong::Open(_))));
    if options.next().is_some() {
        // An explicit choice at call time also lets the caller choose the two-tile route.
        return;
    }
    let before = t.0.snapshot().wall.cursor;
    assert!(before.live_remaining >= 2);
    t.act(W, open.clone());
    t.pass_rest();
    let after = t.0.snapshot();
    assert_eq!(after.seat_states[2].melds[0].kind, MeldKind::OpenKong);
    assert_eq!(
        after.wall.cursor.replacements_drawn, before.replacements_drawn,
        "only one kong action and the private replacement was already consumed"
    );
}

#[test]
fn dazhong_pong_adds_four_flips_for_a_sole_winner() {
    let hand = [
        m(5),
        m(5),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
        s(5),
        s(9),
    ];
    let mut t = Table::deal("dazhong-jj", [&[m(5)], &[], &hand, &[s(5)]]);
    t.discard(E, m(5));
    t.pong(W);
    t.discard(W, s(9));
    t.pass_rest();
    t.act(N, Action::Draw);
    t.discard(N, s(5));
    assert!(t.0.snapshot().wall.cursor.live_remaining >= 9);
    t.act(W, Action::Win);
    t.pass_rest();
    let record = t.0.full_record();
    let winners: Vec<_> = record
        .events
        .iter()
        .filter_map(|e| match e.kind {
            EventKind::Won { seat, .. } => Some(seat),
            _ => None,
        })
        .collect();
    assert_eq!(winners, [W]);
    assert_eq!(t.0.snapshot().wall.post_win_flips.len(), 9);
}

#[test]
fn changsha_tree_search_accepts_a_winning_public_kong_candidate() {
    use mahjong_bots::{Bot, TreeSearchBot};

    // West keeps 123p 456p 789p and a single 2p. The fixed tail is 8m, 2p.
    let hand = [
        m(5),
        m(5),
        m(5),
        p(1),
        p(2),
        p(3),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
        p(9),
        p(2),
    ];
    let mut t = Table::deal("changsha", [&[m(5), s(9)], &[], &hand, &[]]);
    t.pass_rest();
    t.discard(E, m(5));
    let d = t.decision(W);
    let kong = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Open(_))))
        .unwrap();
    t.act(W, kong.clone());
    t.pass_rest();
    t.act(
        W,
        Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
    );
    let input = t.decision(W).tree_search_input();
    let win = Action::WinKongCandidate(KongCandidate::Second);
    assert!(input.legal.contains(&win), "{:?}", input.legal);
    let bot = TreeSearchBot::new(t.0.ruleset().clone());
    let choice = bot.choose(&input).unwrap();
    t.act(W, win.clone());
    assert!(t.0.full_record().events.iter().any(|event| matches!(
        event.kind,
        EventKind::Won {
            seat: W,
            source: WinSource::SelfDraw { .. },
            ..
        }
    )));
    assert_eq!(choice, win);
}

#[test]
fn fork_after_snapshot_restore_appends_the_unpublished_claim_reply() {
    use mahjong_core::ReplayJsonl;

    let mut t = Table::deal("guangdong-jipinghu", [&[m(1)], &[], &two_sided(), &[]]);
    t.discard(E, m(1));
    let mut log = Vec::new();
    ReplayJsonl::write_events(&mut log, &t.0.full_record().events).unwrap();
    let pass =
        t.0.submit(
            t.1.get(W).unwrap(),
            Command::Attempt {
                key: t.decision(W).key,
                action: Action::Pass,
            },
        )
        .unwrap();
    assert!(pass.events.is_empty());
    ReplayJsonl::write_events(&mut log, &pass.events).unwrap();

    // Saving the private snapshot does not append any transition to the host log.
    let restored = Game::restore(t.0.snapshot()).unwrap();
    let (child, fork) = restored.fork(BranchId(1)).unwrap();
    let expected = child.full_record();
    assert_eq!(expected, t.0.fork(BranchId(1)).unwrap().0.full_record());
    ReplayJsonl::write_events(&mut log, &fork.events).unwrap();
    let recovered = ReplayJsonl::read_local(&expected.meta, log.as_slice())
        .expect("appending the fork must preserve the pending pass before BranchStarted");
    assert_eq!(recovered, expected);
}
