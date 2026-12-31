// Fixed-wall helpers adapted from all_rulesets_matrix.rs.
use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_runner::{Bot, DrawDiscardBot, RunLimits};
use mahjong_types::*;
fn rules(id: &str) -> ResolvedRuleset {
    let preset = preset_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
    resolve_ruleset(&preset, &[]).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn config(r: &ResolvedRuleset, seed: u64) -> GameConfig {
    let n = r.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: GameId::new(format!("{}-{seed}", r.id)),
        ruleset: r.clone(),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: format!("player-{}", seat.0),
                starting_score: NativeScore::ZERO,
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Automatic)).collect(),
        dealer: SeatId::EAST,
        seed: ShuffleSeed(seed),
    }
}

fn conserved(game: &Game) {
    game.verify_tile_conservation().unwrap();
    game.verify_ledger_conservation().unwrap();
}
const EAST: SeatId = SeatId::EAST;
const RED: TileKind = TileKind::Dragon(Dragon::Red);

fn dots(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn bamboo(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

fn complete() -> [TileKind; 14] {
    [
        dots(1),
        dots(2),
        dots(3),
        dots(4),
        dots(5),
        dots(6),
        bamboo(1),
        bamboo(2),
        bamboo(3),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        dots(9),
        dots(9),
    ]
}

struct Table {
    game: Game,
    access: SeatMap<mahjong_core::SeatAccess>,
}

impl Table {
    // Place an East hand prefix plus any extra draw-order positions on a real
    // wall. Take each physical copy once and undo the break before importing.
    fn fixed(id: &str, east: &[TileKind], extra: &[(usize, TileKind)]) -> Self {
        let r = rules(id);
        let n = r.seat_count().as_usize();
        let size = usize::from(r.setup.starting_hand_size);
        assert!(east.len() <= size + 1);
        let procedure = &r.setup.wall_procedure;
        let dice = vec![
            DiceRoll::new(vec![1; procedure.dice.num_dice as usize]);
            procedure.dice.rolls_per_hand as usize
        ];
        let mut inventory = expand_inventory(&r.setup.tile_inventory);
        let wall = mahjong_core::wall::Wall::build_with_fixed_dice(
            procedure.clone(),
            inventory.clone(),
            EAST,
            dice.clone(),
        )
        .unwrap();
        let mut order = vec![None; inventory.len()];
        let dealer_tiles = east.iter().enumerate().map(|(i, &k)| {
            let pos = if i == size {
                n * size
            } else {
                (i / 4) * 4 * n + i % 4
            };
            (pos, k)
        });
        for (pos, kind) in dealer_tiles.chain(extra.iter().copied()) {
            let idx = inventory
                .iter()
                .position(|t| t.1 == kind)
                .expect("tile available");
            assert!(order[pos].replace(inventory.remove(idx)).is_none());
        }
        let mut remaining = inventory.into_iter();
        let mut ring = order
            .into_iter()
            .map(|t| t.unwrap_or_else(|| remaining.next().unwrap()))
            .collect::<Vec<_>>();
        ring.rotate_right(wall.break_index());
        let (mut game, _) = Game::start_with_fixed_dice(config(&r, 0), ring, dice).unwrap();
        conserved(&game);
        let access = game.bind_seats();
        Self { game, access }
    }

    fn decision(&self, seat: SeatId) -> Decision {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("already finished")
        };
        let key = keys.into_iter().find(|k| k.seat == seat).expect("seat due");
        self.game
            .decision(self.access.get(seat).unwrap(), key)
            .unwrap()
    }

    fn act(&mut self, seat: SeatId, action: Action) -> Transition {
        let d = self.decision(seat);
        assert!(
            d.legal_actions().contains(&action),
            "{action:?} absent from {:?}",
            d.legal_actions()
        );
        let t = self
            .game
            .submit(
                self.access.get(seat).unwrap(),
                Command::Attempt { key: d.key, action },
            )
            .unwrap();
        conserved(&self.game);
        t
    }

    fn pass_window(&mut self) {
        let GameStatus::Waiting(keys) = self.game.status() else {
            panic!("expected window")
        };
        for k in keys {
            self.act(k.seat, Action::Pass);
        }
    }

    fn liang_dao(&mut self) {
        let d = self.decision(EAST);
        let declare = d
            .legal_actions()
            .iter()
            .find(|a| {
                matches!(a, Action::Declare(decl) if decl.kind == DeclarationKind::LiangDao
                && decl.discard == d.view().drawn && decl.exposed_tiles.len() == 13)
            })
            .expect("ready hand may expose all thirteen tiles");
        self.act(EAST, declare.clone());
    }

    fn exhaust(&mut self) -> Vec<i128> {
        let bot = DrawDiscardBot::new();
        for _ in 0..RunLimits::default().max_decisions_per_game {
            let GameStatus::Waiting(keys) = self.game.status() else {
                break;
            };
            for k in keys {
                let d = self.decision(k.seat);
                self.act(k.seat, bot.choose(&d.draw_discard_input()).unwrap());
            }
        }
        let GameStatus::Finished(result) = self.game.status() else {
            panic!("did not exhaust wall")
        };
        assert_eq!(self.game.snapshot().wall.cursor.live_remaining, 0);
        result.final_scores.iter().map(|(_, s)| s.0).collect()
    }
}

const S: SeatId = SeatId::SOUTH;
const N: SeatId = SeatId::NORTH;
const W: SeatId = SeatId::WEST;
impl Table {
    fn skip_opening(&mut self) {
        if self.game.snapshot().phase == Phase::Setup {
            self.pass_window();
        }
    }
    fn discard_face(&mut self, p: SeatId, face: TileKind) {
        let d = self.decision(p);
        let tile = d.view().hand.iter().find(|t| t.kind == face).unwrap();
        self.act(p, Action::Discard(tile.handle));
    }
    fn take_claim(&mut self, p: SeatId, a: Action) {
        self.act(p, a);
        self.pass_window();
    }
}
#[test]
fn regional_wuhan_only_last_four_draws_skip_discard() {
    let mut t = Table::fixed(
        "wuhan-hongzhong-gang",
        &[],
        &[(132, RED), (133, RED), (134, RED), (135, RED)],
    );
    t.exhaust();
    let snap = t.game.snapshot();
    let discards: usize = snap.seat_states.iter().map(|p| p.discards.len()).sum();
    // 136 minus reserve and 53 dealt leaves 73 draws. East also discards on the deal.
    assert_eq!(discards, 1 + 73 - 4);
}

fn replay_same(game: &Game) {
    let r = game.full_record();
    let restored = Game::replay(&r, r.meta.resume_point).unwrap();
    conserved(&restored);
    assert_eq!(restored.status(), game.status());
    assert_eq!(
        restored.snapshot().pending_window,
        game.snapshot().pending_window
    );
}

#[test]
fn regional_wuhan_discarded_lai_cannot_complete_unrelated_wait() {
    let offered = [bamboo(3), dots(9)].map(|discard| {
        let south = [
            dots(1),
            dots(1),
            bamboo(1),
            bamboo(2),
            bamboo(4),
            bamboo(5),
            bamboo(6),
            dots(4),
            dots(5),
            dots(6),
            dots(5),
            dots(5),
            bamboo(9),
        ];
        let slots = [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49]
            .into_iter()
            .zip(south)
            .chain([
                (53, dots(8)),
                (54, discard),
                (132, RED),
                (133, RED),
                (134, RED),
                (135, RED),
            ])
            .collect::<Vec<_>>();
        let mut t = Table::fixed("wuhan-kaikoufan", &[dots(1)], &slots);
        t.discard_face(EAST, dots(1));
        let d = t.decision(S);
        assert_eq!(d.tree_search_input().scoring_context.wildcards, [dots(9)]);
        let pong = d
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Pong(_)))
            .unwrap();
        t.take_claim(S, pong.clone());
        t.discard_face(S, bamboo(9));
        t.pass_window();
        t.act(W, Action::Draw);
        t.discard_face(W, discard);
        replay_same(&t.game);
        t.decision(S).legal_actions().contains(&Action::Win)
    });
    assert_eq!(offered, [true, false]);
}

#[test]
fn changsha_and_four_red_openings_have_distinct_settlements() {
    for (id, amount, ends_hand, apply_birds, choose_two) in [
        ("changsha", 1, false, false, true),
        ("hunan-hongzhong", 2, true, true, false),
    ] {
        let r = rules(id);
        assert_eq!(
            r.actions.priority.allow_two_tile_kong_replacement,
            choose_two
        );
        assert!(r
            .payments
            .settlement_rules
            .contains(&SettlementRule::OpeningHandBonus {
                native_per_opponent: NativeAmount(amount),
                ends_hand,
                apply_birds,
            }));
    }
    assert!(
        !rules("hunan-zhuanzhuan")
            .actions
            .priority
            .allow_two_tile_kong_replacement
    );
}

#[test]
fn wuhan_pending_extractions_block_calls_only_for_forced_faces() {
    for (id, extra) in [
        ("wuhan-hongzhong-gang", None),
        ("wuhan-kaikoufan", None),
        ("wuhan-hongzhong-facai-gang", Some("holds_fa_cai")),
        ("wuhan-qipi-silai", Some("holds_pi")),
    ] {
        let r = rules(id);
        for held in [
            "holds_hong_zhong",
            "holds_fa_cai",
            "holds_pi",
            "holds_lai_zi",
        ] {
            let legal = mahjong_rules_core::classify_attempt(&r, ActionKind::Pong, |f| {
                matches!(
                    f,
                    Fact::HasPairForOffered | Fact::DiscardResponse | Fact::MayClaim
                ) || matches!(f, Fact::Custom { name, .. } if name == held)
            });
            assert_eq!(
                legal == Ruling::Legal,
                held != "holds_hong_zhong" && Some(held) != extra,
                "{id} {held}"
            );
        }
    }
}

#[test]
fn kawuxing_draw_fees_and_ready_prices_are_city_specific() {
    for (id, fee, max) in [
        ("hubei-kawuxing", 1, None),
        ("kawuxing-yicheng", 0, None),
        ("kawuxing-xiaogan", 0, Some(true)),
        ("kawuxing-shiyan", 0, Some(true)),
        ("kawuxing-suizhou", 0, Some(false)),
    ] {
        let r = rules(id);
        assert_eq!(
            r.actions.declarations[0].first_declarer_draw_fee,
            NativeAmount(fee)
        );
        let price = r
            .payments
            .settlement_rules
            .iter()
            .find_map(|rule| match rule {
                SettlementRule::ChaJiao {
                    use_max_eligible_hand,
                    exclude_circumstance_bonuses,
                    ..
                } => {
                    assert!(exclude_circumstance_bonuses);
                    Some(*use_max_eligible_hand)
                }
                _ => None,
            });
        assert_eq!(price, max, "{id}");
    }
}

#[test]
fn regional_hunan_four_red_deal_ends_as_self_draw() {
    let t = Table::fixed(
        "hunan-hongzhong",
        &[RED; 4],
        &[(111, dots(3)), (110, dots(4))],
    );
    replay_same(&t.game);
    let snap = t.game.snapshot();
    assert!(
        matches!(t.game.status(), GameStatus::Finished(_)),
        "after taking four reds: {:?}, scores {:?}",
        snap.phase,
        snap.seat_states
            .iter()
            .map(|s| s.score.0)
            .collect::<Vec<_>>()
    );
}

#[test]
fn regional_hunan_fourth_red_draw_is_mandatory() {
    let mut t = Table::fixed(
        "hunan-hongzhong",
        &[],
        &[(4, RED), (5, RED), (6, RED), (53, RED)],
    );
    t.skip_opening();
    t.act(
        EAST,
        Action::Discard(t.decision(EAST).view().drawn.unwrap()),
    );
    t.pass_window();
    t.act(S, Action::Draw);
    assert!(
        matches!(t.game.status(), GameStatus::Finished(_)),
        "fourth red left {:?}",
        t.game.snapshot().phase
    );
}

#[test]
fn regional_hunan_open_kong_tariffs() {
    let paid = ["hunan-hongzhong", "hunan-zhuanzhuan"].map(|id| {
        let mut t = Table::fixed(id, &[dots(9)], &[(4, dots(9)), (5, dots(9)), (6, dots(9))]);
        t.skip_opening();
        t.discard_face(EAST, dots(9));
        let d = t.decision(S);
        let kong = d
            .legal_actions()
            .iter()
            .find(|a| matches!(a, Action::Kong(Kong::Open(_))))
            .unwrap();
        t.take_claim(S, kong.clone());
        let snap = t.game.snapshot();
        assert_eq!(snap.seat_states[0].score.0, -snap.seat_states[1].score.0);
        snap.seat_states[1].score.0
    });
    assert_eq!(paid, [3, 1]);
}

#[test]
fn regional_hunan_passing_pong_locks_same_face() {
    let offered = ["hunan-hongzhong", "hunan-zhuanzhuan"].map(|id| {
        let mut t = Table::fixed(id, &[dots(9)], &[(8, dots(9)), (9, dots(9)), (53, dots(9))]);
        t.skip_opening();
        t.discard_face(EAST, dots(9));
        let pong = |d: Decision| {
            d.legal_actions()
                .iter()
                .any(|a| matches!(a, Action::Pong(Some(_))))
        };
        assert!(pong(t.decision(W)));
        t.pass_window();
        t.act(S, Action::Draw);
        t.discard_face(S, dots(9));
        pong(t.decision(W))
    });
    assert_eq!(offered, [false, false]);
}

#[test]
fn regional_zhuanzhuan_pong_releases_ron_lock() {
    let hand = [
        dots(9),
        dots(9),
        bamboo(1),
        bamboo(2),
        bamboo(3),
        bamboo(4),
        bamboo(5),
        bamboo(6),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        bamboo(2),
        bamboo(2),
    ];
    let slots = [8, 9, 10, 11, 24, 25, 26, 27, 40, 41, 42, 43, 50, 53]
        .into_iter()
        .zip(hand.into_iter().chain([bamboo(2)]))
        .collect::<Vec<_>>();
    let mut t = Table::fixed("hunan-zhuanzhuan", &[dots(9)], &slots);
    t.discard_face(EAST, dots(9));
    let d = t.decision(W);
    assert!(d.legal_actions().contains(&Action::Win));
    let pong = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Pong(Some(_))))
        .unwrap();
    t.take_claim(W, pong.clone());
    t.discard_face(W, bamboo(2));
    t.pass_window();
    t.act(N, Action::Draw);
    t.discard_face(N, bamboo(2));
    let d = t.decision(W);
    assert!(
        d.legal_actions().contains(&Action::Win),
        "after pong {:?}",
        d.legal_actions()
    );
}

fn changsha_choice() -> Table {
    let quad = TileKind::suited(Suit::Wan, 1);
    let mut hand = vec![quad; 4];
    hand.extend([
        dots(1),
        dots(2),
        dots(3),
        dots(4),
        dots(5),
        dots(6),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        bamboo(2),
    ]);
    let mut slots = vec![(107, dots(8)), (106, bamboo(2))];
    // South can take the first candidate after East declines the second.
    let south = [2, 3, 4, 5, 6, 7, 7, 8, 9].map(|n| TileKind::suited(Suit::Wan, n));
    slots.extend(
        [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49]
            .into_iter()
            .zip(
                south
                    .into_iter()
                    .chain([bamboo(1), bamboo(2), bamboo(3), dots(8)]),
            ),
    );
    let mut t = Table::fixed("changsha", &hand, &slots);
    t.skip_opening();
    let d = t.decision(EAST);
    let kong = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .unwrap();
    let before = t.game.snapshot().wall.cursor.live_remaining;
    t.act(EAST, kong.clone());
    assert_eq!(before, t.game.snapshot().wall.cursor.live_remaining);
    assert_eq!(
        t.decision(EAST).legal_actions(),
        [
            Action::ChooseKongReplacement(KongReplacementChoice::Single),
            Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo)
        ]
    );
    replay_same(&t.game);
    t
}

#[test]
fn regional_changsha_ready_kong_offers_two_tail_alternative() {
    let mut t = changsha_choice();
    let before = t.game.snapshot().wall.cursor.live_remaining;
    t.act(
        EAST,
        Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
    );
    assert_eq!(t.game.snapshot().wall.cursor.live_remaining, before - 2);
    replay_same(&t.game);
    let record = t.game.full_record();
    let (link, kong) = record
        .events
        .iter()
        .find_map(|e| match e.kind {
            EventKind::KongCandidates {
                kong_event_id,
                candidates,
                ..
            } => {
                assert_eq!(candidates.map(|t| t.1), [dots(8), bamboo(2)]);
                Some((e.sequence, kong_event_id))
            }
            _ => None,
        })
        .unwrap();
    t.act(EAST, Action::WinKongCandidate(KongCandidate::Second));
    assert!(t.game.full_record().events.iter().any(|e|matches!(&e.kind,
        EventKind::Won{seat:EAST,source:WinSource::SelfDraw{draw,cause:DrawCause::KongReplacement(k)},score}
        if *draw==link && *k==kong && score.patterns.iter().any(|p|p.pattern.as_str()=="gang_shang_hua"))));
    replay_same(&t.game);
}

#[test]
fn changsha_candidates_allow_ron_only_after_actor_passes() {
    let mut t = changsha_choice();
    t.act(
        EAST,
        Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
    );
    assert!(
        matches!(t.game.status(), GameStatus::Waiting(keys) if keys.len()==1 && keys[0].seat==EAST)
    );
    t.act(EAST, Action::Pass);
    replay_same(&t.game);
    t.act(S, Action::WinKongCandidate(KongCandidate::First));
    t.pass_window();
    assert!(t.game.full_record().events.iter().any(|e| matches!(&e.kind,
        EventKind::Won{seat:S,source:WinSource::Discard{from:EAST,..},score}
        if score.patterns.iter().any(|p|p.pattern.as_str()=="gang_shang_pao"))));
    replay_same(&t.game);
}

#[test]
fn changsha_unclaimed_pair_locks_actor_and_single_draw_stays_private() {
    let mut t = changsha_choice();
    t.act(
        EAST,
        Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
    );
    t.act(EAST, Action::Pass);
    t.pass_window();
    assert!(
        t.game.snapshot().seat_states[EAST.index()]
            .restrictions
            .riichi_locked
    );
    assert!(t.decision(S).legal_actions().contains(&Action::Draw));
    replay_same(&t.game);
    let mut t = changsha_choice();
    let before = t.game.snapshot().wall.cursor.live_remaining;
    t.act(
        EAST,
        Action::ChooseKongReplacement(KongReplacementChoice::Single),
    );
    assert_eq!(t.game.snapshot().wall.cursor.live_remaining, before - 1);
    assert!(!t
        .game
        .full_record()
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::KongCandidates { .. })));
    replay_same(&t.game);
}

#[test]
fn regional_wuhan_opening_clears_non_dealer_red_before_east_discard() {
    let mut t = Table::fixed(
        "wuhan-hongzhong-gang",
        &[dots(9)],
        &[
            (4, RED),
            (5, dots(9)),
            (6, dots(9)),
            (132, RED),
            (133, RED),
            (134, RED),
        ],
    );
    if t.game.snapshot().phase == Phase::Discard {
        t.discard_face(EAST, dots(9));
        let d = t.decision(S);
        assert!(
            !d.view().hand.iter().any(|tile| tile.kind == RED)
                || !d
                    .legal_actions()
                    .iter()
                    .any(|a| matches!(a, Action::Pong(_))),
            "South can pong before clearing its dealt red: {:?}",
            d.legal_actions()
        );
    }
}

fn city(id: &str, east: &[TileKind]) -> Table {
    let scattered = [
        dots(1),
        dots(2),
        dots(4),
        dots(6),
        dots(7),
        bamboo(1),
        bamboo(3),
        bamboo(4),
        bamboo(6),
        bamboo(9),
        RED,
        TileKind::Dragon(Dragon::White),
        TileKind::Dragon(Dragon::Green),
    ];
    let slots = [
        4, 5, 6, 7, 16, 17, 18, 19, 28, 29, 30, 31, 37, 8, 9, 10, 11, 20, 21, 22, 23, 32, 33, 34,
        35, 38,
    ]
    .into_iter()
    .zip(scattered.into_iter().chain(scattered))
    .collect::<Vec<_>>();
    Table::fixed(id, east, &slots)
}

#[test]
fn regional_shiyan_plain_pair_wait_counts_at_exhaustion() {
    let mut t = city("kawuxing-shiyan", &complete());
    let scores = t.exhaust();
    assert_eq!(scores, [2, -1, -1]);
}

#[test]
fn regional_suizhou_chajiao_is_flat_even_for_declared_wait() {
    let mut t = city("kawuxing-suizhou", &complete());
    t.liang_dao();
    assert_eq!(t.exhaust(), [2, -1, -1]);
}

#[test]
fn regional_xiaogan_chajiao_excludes_concealed_triplets() {
    let mut hand = complete();
    hand[..3].fill(dots(3));
    let mut t = city("kawuxing-xiaogan", &hand);
    t.liang_dao();
    assert_eq!(t.exhaust(), [4, -2, -2]);
}

#[test]
fn regional_changsha_reveals_which_quad_earned_opening_payment() {
    let views = [1,3].map(|rank| {
        let mut east = vec![TileKind::suited(Suit::Wan,rank);4];
        east.extend([dots(1),dots(2),dots(3),dots(4),dots(5),dots(6),bamboo(7),bamboo(8),bamboo(9),bamboo(2)]);
        let south = [dots(1),dots(2),dots(3),dots(4),dots(5),dots(6),dots(7),dots(8),dots(9),bamboo(1),bamboo(2),bamboo(3),bamboo(4)];
        let slots = [4,5,6,7,20,21,22,23,36,37,38,39,49].into_iter().zip(south).collect::<Vec<_>>();
        let mut t = Table::fixed("changsha",&east,&slots);
        t.take_claim(EAST,Action::OpeningWin);
        replay_same(&t.game);
        let v = t.game.view(t.access.get(S).unwrap()).unwrap();
        assert_eq!(v.table[0].score.0, 6);
        assert!(v.history.iter().any(|e| matches!(e, VisibleEvent::Public(PublicFact::Won{seat:EAST,score,..}) if score.patterns.iter().any(|p| p.pattern.as_str() == "si_xi"))));
        v
    });
    assert!(
        views[0] != views[1],
        "South sees identical views for 1111m and 3333m after Si Xi, revealed: {:?}",
        views[0].table[0].revealed
    );
}

#[test]
fn regional_suizhou_five_wait_still_settles_at_one() {
    let mut hand = complete();
    hand.swap(4, 13);
    let mut t = city("kawuxing-suizhou", &hand);
    let scores = t.exhaust();
    replay_same(&t.game);
    assert_eq!(scores, [2, -1, -1]);
}

#[test]
fn regional_xiaogan_five_wait_excludes_shu_kan() {
    let mut hand = complete();
    hand[..3].fill(dots(3));
    hand.swap(4, 13);
    let mut t = city("kawuxing-xiaogan", &hand);
    let scores = t.exhaust();
    replay_same(&t.game);
    assert_eq!(scores, [4, -2, -2]);
}

#[test]
fn regional_liang_dao_passed_ron_resets_on_own_draw() {
    let mut t = Table::fixed(
        "hubei-kawuxing",
        &complete(),
        &[(40, dots(9)), (41, RED), (42, RED), (43, dots(9))],
    );
    t.liang_dao();
    t.pass_window();
    for p in [S, W, EAST, S] {
        t.act(p, Action::Draw);
        let h = t.decision(p).view().drawn.unwrap();
        t.act(p, Action::Discard(h));
        if p == S {
            let d = t.decision(EAST);
            assert!(
                d.legal_actions().contains(&Action::Win),
                "9p after {} remaining: {:?} {:?}",
                d.view().remaining,
                d.view().own,
                d.legal_actions()
            );
        }
        t.pass_window();
    }
}

#[test]
fn regional_zhuanzhuan_later_pong_clears_passed_win() {
    let hand = [
        dots(9),
        dots(9),
        bamboo(1),
        bamboo(2),
        bamboo(3),
        bamboo(4),
        bamboo(5),
        bamboo(6),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        dots(4),
        dots(4),
    ];
    let slots = [12, 13, 14, 15, 28, 29, 30, 31, 44, 45, 46, 47, 51]
        .into_iter()
        .zip(hand)
        .chain([(53, dots(9)), (54, dots(4))])
        .collect::<Vec<_>>();
    let mut t = Table::fixed("hunan-zhuanzhuan", &[dots(4)], &slots);
    t.discard_face(EAST, dots(4));
    assert!(t.decision(N).legal_actions().contains(&Action::Win));
    t.pass_window();
    t.act(S, Action::Draw);
    t.discard_face(S, dots(9));
    let d = t.decision(N);
    let pong = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Pong(Some(_))))
        .unwrap();
    t.take_claim(N, pong.clone());
    t.discard_face(N, dots(4));
    t.pass_window();
    t.act(EAST, Action::Draw);
    t.discard_face(EAST, dots(4));
    let d = t.decision(N);
    assert!(
        d.legal_actions().contains(&Action::Win),
        "after later pong {:?} {:?}",
        d.view().own,
        d.legal_actions()
    );
}

#[test]
fn wuhan_forces_replacement_red_before_the_dealer_can_discard() {
    let mut t = Table::fixed(
        "wuhan-hongzhong-gang",
        &[RED],
        &[(125, RED), (124, dots(8)), (126, RED), (127, RED)],
    );
    for _ in 0..2 {
        let d = t.decision(EAST);
        let h = d.view().hand.iter().find(|t| t.kind == RED).unwrap().handle;
        let a = Action::Kong(Kong::SpecialSingle(h));
        assert_eq!(d.legal_actions(), std::slice::from_ref(&a));
        t.act(EAST, a);
    }
    assert!(t
        .decision(EAST)
        .legal_actions()
        .iter()
        .any(|a| matches!(a, Action::Discard(_))));
    assert_eq!(
        t.game.snapshot().seat_states[EAST.index()]
            .melds
            .iter()
            .filter(|m| m.kind == MeldKind::SpecialSingleKong && m.tiles == [RED])
            .count(),
        2
    );
    replay_same(&t.game);
}

#[test]
fn changsha_all_258_wait_after_kong_can_choose_two_tail_tiles() {
    let wan = |n| TileKind::suited(Suit::Wan, n);
    let hand = [
        wan(2),
        wan(2),
        wan(2),
        wan(2),
        wan(5),
        wan(5),
        wan(8),
        wan(8),
        dots(2),
        dots(5),
        dots(8),
        bamboo(2),
        bamboo(5),
        bamboo(8),
    ];
    let mut t = Table::fixed("changsha", &hand, &[(107, dots(2)), (106, bamboo(5))]);
    t.skip_opening();
    let kong = t
        .decision(EAST)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .unwrap()
        .clone();
    let before = t.game.snapshot().wall.cursor.live_remaining;
    t.act(EAST, kong);
    let snap = t.game.snapshot();
    let melds = &snap.seat_states[EAST.index()].melds;
    let r = t.game.ruleset();
    let waits = mahjong_rules_core::winning_tiles(r, &hand[4..], melds, &[], None, None);
    assert!(waits.contains(&dots(2)) && waits.contains(&bamboo(5)));
    let d = t.decision(EAST);
    assert!(
        d.legal_actions().contains(&Action::ChooseKongReplacement(
            KongReplacementChoice::ExposeTwo
        )),
        "both tail tiles complete all 2/5/8, shanten {}, wall {before} -> {}, actions {:?}",
        mahjong_rules_core::shanten(r, &hand[4..], melds, None),
        snap.wall.cursor.live_remaining,
        d.legal_actions()
    );
}

#[test]
fn wuhan_last_ordinary_discard_cannot_divert_a_final_head_draw_to_a_kong() {
    let mut t = Table::fixed(
        "wuhan-hongzhong-gang",
        &[],
        &[
            (8, dots(9)),
            (9, dots(9)),
            (10, dots(9)),
            (121, dots(9)),
            (122, bamboo(1)),
            (125, bamboo(8)),
            (132, RED),
            (133, RED),
            (134, RED),
            (135, RED),
        ],
    );
    // Play without calls through South's fifth-to-last draw.
    for i in 0..69 {
        let seat = [EAST, S, W, N][i % 4];
        t.act(
            seat,
            Action::Discard(t.decision(seat).view().drawn.unwrap()),
        );
        t.pass_window();
        t.act([S, W, N, EAST][i % 4], Action::Draw);
    }
    assert_eq!(t.decision(S).view().remaining, 4);
    t.discard_face(S, dots(9));
    let d = t.decision(W);
    if let Some(kong) = d
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Open(_))))
    {
        t.take_claim(W, kong.clone());
        replay_same(&t.game);
        let west = t.decision(W);
        let drawn = west
            .view()
            .hand
            .iter()
            .find(|tile| Some(tile.handle) == west.view().drawn)
            .unwrap();
        panic!("West completed a kong with four left and drew {:?} from the tail, leaving {} head draws", drawn.kind, west.view().remaining);
    }
    t.pass_window();
    t.act(W, Action::Draw);
    let west = t.decision(W);
    let drawn = west
        .view()
        .hand
        .iter()
        .find(|tile| Some(tile.handle) == west.view().drawn)
        .unwrap();
    assert_eq!(drawn.kind, bamboo(1));
}
