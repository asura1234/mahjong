use mahjong_core::{Game, SeatAccess};
use mahjong_rules_core::{expand_inventory, score_win, RulesetExt};
use mahjong_rules_presets::hubei_hunan::{
    changsha, hunan_hongzhong, wuhan_hongzhong_gang, wuhan_kaikoufan,
};
use mahjong_types::*;
use SeatId as S;

fn wan(n: u8) -> TileKind {
    TileKind::suited(Suit::Wan, n)
}
fn tong(n: u8) -> TileKind {
    TileKind::suited(Suit::Tong, n)
}
fn tiao(n: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, n)
}

fn game_config(preset: Ruleset) -> GameConfig {
    let ruleset = preset.resolve(&[]).unwrap();
    let n = ruleset.seat_count();
    GameConfig {
        dealer_streak: 0,
        honba: 0,
        id: "probe".into(),
        ruleset,
        dealer: S::EAST,
        seed: ShuffleSeed(341),
        seats: n
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: true,
            })
            .collect(),
        sorting: n.seats().map(|s| (s, SortPlan::Manual)).collect(),
    }
}

struct Table {
    g: Game,
    b: SeatMap<SeatAccess>,
}

impl Table {
    fn new(mut g: Game) -> Self {
        let b = g.bind_seats();
        Self { g, b }
    }
    fn keys(&self) -> Vec<DecisionKey> {
        match self.g.status() {
            GameStatus::Waiting(keys) => keys,
            GameStatus::Finished(_) => vec![],
        }
    }
    fn decision(&self, s: S) -> Decision {
        let key = self.keys().into_iter().find(|k| k.seat == s).unwrap();
        self.g.decision(self.b.get(s).unwrap(), key).unwrap()
    }
    fn act(&mut self, s: S, a: Action) -> Transition {
        let d = self.decision(s);
        self.g
            .submit(
                self.b.get(s).unwrap(),
                Command::Attempt {
                    key: d.key,
                    action: a,
                },
            )
            .unwrap()
    }
    fn pass_all(&mut self) {
        for k in self.keys() {
            self.act(k.seat, Action::Pass);
        }
    }
}

fn start_fixed_four_seat(
    mut c: GameConfig,
    hands: [Vec<TileKind>; 4],
    tail_tiles: &[TileKind],
) -> Table {
    c.ruleset.setup.wall_procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let mut stock = expand_inventory(&c.ruleset.setup.tile_inventory);
    let total = stock.len();
    let mut ring = vec![None; total];
    let mut place = |idx: usize, k: TileKind| {
        let i = stock
            .iter()
            .position(|t| t.1 == k)
            .unwrap_or_else(|| panic!("missing tile {k:?}"));
        ring[idx] = Some(stock.remove(i));
    };
    for (seat, hand) in hands.iter().enumerate() {
        for (i, &k) in hand.iter().enumerate() {
            let idx = match i {
                0..=11 => (i / 4) * 16 + 4 * seat + i % 4,
                12 => 48 + seat,
                13 if seat == 0 => 52,
                _ => panic!("too many tiles"),
            };
            place(idx, k);
        }
    }
    for (i, &k) in tail_tiles.iter().enumerate() {
        place(total - 1 - i, k);
    }
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(42), 0);
    rng.shuffle(&mut stock);
    let tiles = ring
        .into_iter()
        .map(|t| t.unwrap_or_else(|| stock.pop().unwrap()))
        .collect();
    let d = &c.ruleset.setup.wall_procedure.dice;
    let dice = vec![DiceRoll::new(vec![3; d.num_dice as usize]); d.rolls_per_hand as usize];
    Table::new(Game::start_with_fixed_dice(c, tiles, dice).unwrap().0)
}

fn basic_context(winner: S, dealer: S) -> ScoringContext {
    ScoringContext {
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
        starting_seat_count: SeatCount::Four,
        active_seats: SeatCount::Four.seats().collect(),
        winner,
        dealer,
        seat_wind: Wind::East,
        round_wind: Wind::East,
        is_last_wall_tile: false,
        is_last_discard: false,
        first_discard_after_kong: false,
        chained_kong: false,
        declared: vec![],
        missing_suit: None,
        wildcards: vec![],
        dora_indicators: vec![],
        ura_dora_indicators: vec![],
        linked_kong_event: None,
        post_win_flips: vec![],
    }
}

/// rulesets.md:430: "大胡 pays 6 per matching all-triplets, all 2/5/8, pure suit or 七对, waiving the pair test."
#[test]
fn changsha_jiang_jiang_hu_accepts_all_258_hand_without_four_sets() {
    let rules = changsha().resolve(&[]).unwrap();
    // 14 tiles, all ranks in {2, 5, 8}, NOT 4 sets + pair and NOT 7 pairs.
    let hand = CompletedHand {
        concealed: vec![
            wan(2),
            wan(2),
            wan(5),
            wan(5),
            wan(8),
            wan(8),
            tong(2),
            tong(2),
            tong(5),
            tong(8),
            tiao(2),
            tiao(5),
            tiao(8),
        ],
        winning_tile: tiao(8),
        melds: vec![],
        flowers: vec![],
        animals: vec![],
    };
    let input = WinInput {
        hand,
        source: WinSource::SelfDraw {
            draw: EventId(1),
            cause: DrawCause::Ordinary,
        },
        context: basic_context(S::SOUTH, S::EAST),
    };
    let score = score_win(&rules, &input)
        .expect("all-2/5/8 hand should win as Changsha jiang_jiang_hu without requiring four sets");
    assert!(
        score
            .patterns
            .iter()
            .any(|p| p.pattern.as_str() == "jiang_jiang_hu"),
        "expected jiang_jiang_hu award, got {:?}",
        score.patterns
    );
}

/// rulesets.md:430: "First offer the actor a self-win on either, then opponents a ron on either,
/// one award per winner. Add one 大胡 for this event, still require a valid shape."
#[test]
fn changsha_kong_replacement_win_awards_one_da_hu() {
    let rules = changsha().resolve(&[]).unwrap();
    // Valid small hand (2/5/8 pair: 2m 2m, plus 4 sequences/triplets) winning on kong replacement.
    let hand = CompletedHand {
        concealed: vec![
            wan(1),
            wan(2),
            wan(3),
            tong(4),
            tong(5),
            tong(6),
            tiao(7),
            tiao(8),
            tiao(9),
            wan(2),
        ],
        winning_tile: wan(2),
        melds: vec![Meld {
            id: MeldId(1),
            kind: MeldKind::OpenKong,
            tiles: vec![tong(9); 4],
            claimed_tile: Some(tong(9)),
            from: Some(S::WEST),
            concealed: false,
        }],
        flowers: vec![],
        animals: vec![],
    };
    let input = WinInput {
        hand,
        source: WinSource::SelfDraw {
            draw: EventId(10),
            cause: DrawCause::KongReplacement(EventId(9)),
        },
        context: basic_context(S::SOUTH, S::EAST),
    };
    let score = score_win(&rules, &input).unwrap();
    // 1 大胡 = 6 base per opponent; dealer (EAST) pays 6+1=7, WEST & NORTH pay 6 each => 19 total.
    // Without the 大胡 award, small hand pays 2 + 1 + 1 = 4 total.
    assert_eq!(
        score.native_gain,
        NativeAmount(19),
        "kong replacement win in Changsha should add one 大胡 (6 base), got {:?}",
        score
    );
    let mut ron = input;
    ron.source = WinSource::Discard {
        discard: EventId(11),
        from: S::EAST,
    };
    ron.context.first_discard_after_kong = true;
    let score = score_win(&rules, &ron).unwrap();
    assert_eq!(score.native_gain, NativeAmount(7));
    assert!(score
        .patterns
        .iter()
        .any(|p| p.pattern.as_str() == "gang_shang_pao"));
    ron.context.first_discard_after_kong = false;
    assert_eq!(
        score_win(&rules, &ron).unwrap().native_gain,
        NativeAmount(2)
    );
}

/// rulesets.md:422: "With four drawable tiles left use one head draw per seat in turn,
/// only self-draw allowed, no discard or 杠."
/// After drawing the 5th-to-last tile, remaining == 4; that draw is NOT yet in the last four.
#[test]
fn wuhan_last_four_blocks_discard_one_draw_too_early() {
    let mut c = game_config(wuhan_hongzhong_gang());
    // Standard 136 tiles: 53 dealt + 10 reserved = 63, leaving 73 drawable tiles.
    // Increase reserved_tiles so that after the initial deal (53 tiles), exactly 5 drawable tiles remain.
    // 136 - 53 - 5 = 78 reserved tiles.
    c.ruleset.setup.wall_procedure.dead_wall.reserved_tiles = 78;
    // Give all four seats plain suited hands (no Red Dragons so no forced SpecialKong).
    let no_red = |s: Suit| {
        vec![
            TileKind::suited(s, 1),
            TileKind::suited(s, 2),
            TileKind::suited(s, 3),
            TileKind::suited(s, 4),
            TileKind::suited(s, 5),
            TileKind::suited(s, 6),
            TileKind::suited(s, 7),
            TileKind::suited(s, 8),
            TileKind::suited(s, 9),
            TileKind::suited(s, 1),
            TileKind::suited(s, 2),
            TileKind::suited(s, 3),
            TileKind::suited(s, 4),
        ]
    };
    let mut east = no_red(Suit::Wan);
    east.push(wan(9));
    let mut t = start_fixed_four_seat(
        c,
        [
            east,
            no_red(Suit::Tong),
            no_red(Suit::Tiao),
            no_red(Suit::Tong),
        ],
        &[],
    );
    // East starts in Phase::Discard with 5 drawable tiles remaining; discard one.
    assert_eq!(t.decision(S::EAST).view().remaining, 5);
    let east_discard = t
        .decision(S::EAST)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Discard(_)))
        .cloned()
        .expect("East should be able to discard with 5 tiles left");
    t.act(S::EAST, east_discard);
    t.pass_all();

    // South draws the 5th-to-last tile: remaining drops from 5 to 4.
    assert_eq!(t.decision(S::SOUTH).view().remaining, 5);
    t.act(S::SOUTH, Action::Draw);
    assert_eq!(t.decision(S::SOUTH).view().remaining, 4);

    // With 4 drawable tiles still remaining AFTER South's draw, South just drew the 5th-to-last
    // tile and must still be allowed to discard (not forced into the 4-draw-only circuit).
    let south_legal = t.decision(S::SOUTH).legal_actions().to_vec();
    assert!(
        south_legal.iter().any(|a| matches!(a, Action::Discard(_))),
        "South drew the 5th-to-last tile (4 remaining) and should still be able to discard, got {south_legal:?}"
    );
}

/// rulesets.md:432: "Four 中 held on deal or draw wins immediately as self-draw."
/// A non-pattern 4-中 hand must not win by robbing an added kong (RobKong).
#[test]
fn hunan_hongzhong_si_hong_zhong_cannot_win_on_rob_kong() {
    let rules = hunan_hongzhong().resolve(&[]).unwrap();
    // 4 Red Dragons + 9 disconnected suited tiles (not 4 sets + pair, not 7 pairs).
    let hand = CompletedHand {
        concealed: vec![
            TileKind::Dragon(Dragon::Red),
            TileKind::Dragon(Dragon::Red),
            TileKind::Dragon(Dragon::Red),
            TileKind::Dragon(Dragon::Red),
            wan(1),
            wan(4),
            wan(7),
            tong(1),
            tong(4),
            tong(7),
            tiao(1),
            tiao(4),
            tiao(7),
        ],
        winning_tile: tiao(9),
        melds: vec![],
        flowers: vec![],
        animals: vec![],
    };
    let input = WinInput {
        hand,
        source: WinSource::RobKong {
            from: S::SOUTH,
            offer: EventId(10),
        },
        context: basic_context(S::EAST, S::EAST),
    };
    let res = score_win(&rules, &input);
    assert!(
        res.is_err(),
        "hunan-hongzhong si_hong_zhong should not allow robbing an added kong without a standard/7-pairs shape, got {res:?}"
    );

    let mut draw = input;
    draw.source = WinSource::SelfDraw {
        draw: EventId(11),
        cause: DrawCause::Ordinary,
    };
    assert_eq!(
        score_win(&rules, &draw).unwrap().native_gain,
        NativeAmount(6)
    );
    draw.source = WinSource::RobKong {
        offer: EventId(13),
        from: S::SOUTH,
    };
    draw.hand.concealed = vec![TileKind::Dragon(Dragon::Red); 4];
    draw.hand.concealed.extend([
        wan(1),
        wan(2),
        wan(3),
        tong(1),
        tong(2),
        tong(3),
        tiao(1),
        tiao(2),
        tiao(3),
    ]);
    assert_eq!(
        score_win(&rules, &draw).unwrap().native_gain,
        NativeAmount(6)
    );
}

#[test]
fn hunan_hongzhong_opening_four_red_dragons_ends_hand_with_birds() {
    let t = start_fixed_four_seat(
        game_config(hunan_hongzhong()),
        [
            vec![TileKind::Dragon(Dragon::Red); 4],
            vec![],
            vec![],
            vec![],
        ],
        &[wan(1), tong(5)],
    );
    t.g.verify_tile_conservation().unwrap();
    t.g.verify_ledger_conservation().unwrap();

    assert!(
        matches!(t.g.status(), GameStatus::Finished(_)),
        "four red dragons on deal should end the hand immediately as self-draw, got {:?}",
        t.g.status()
    );
    assert_eq!(
        t.g.snapshot().wall.post_win_flips.len(),
        2,
        "opening four-red-dragon self-draw win should flip two tail birds"
    );
}

/// rulesets.md:422: "They occupy no set, cannot 开口, cannot be robbed, and cannot stay in a win."
/// "With four drawable tiles left use one head draw per seat in turn, only self-draw allowed,
/// no discard or 杠. A special then consumes the draw without winning."
#[test]
fn wuhan_forced_special_tile_cannot_stay_in_winning_hand() {
    let rules = wuhan_hongzhong_gang().resolve(&[]).unwrap();
    // Open all-triplets hand with a pair of Red Dragons (forced special tile in Wuhan).
    let hand = CompletedHand {
        concealed: vec![
            wan(1),
            wan(1),
            wan(1),
            tong(3),
            tong(3),
            tong(3),
            tiao(7),
            tiao(7),
            tiao(7),
            TileKind::Dragon(Dragon::Red),
        ],
        winning_tile: TileKind::Dragon(Dragon::Red),
        melds: vec![Meld {
            id: MeldId(1),
            kind: MeldKind::Pong,
            tiles: vec![wan(9); 3],
            claimed_tile: Some(wan(9)),
            from: Some(S::WEST),
            concealed: false,
        }],
        flowers: vec![],
        animals: vec![],
    };
    let input = WinInput {
        hand,
        source: WinSource::SelfDraw {
            draw: EventId(1),
            cause: DrawCause::Ordinary,
        },
        context: basic_context(S::EAST, S::EAST),
    };
    let res = score_win(&rules, &input);
    assert!(
        res.is_err(),
        "wuhan-hongzhong-gang should reject a win containing forced special tile 红中, got {res:?}"
    );

    // Also test wuhan-kaikoufan where a held wildcard pairs with a drawn 红中 (e.g. during last 4 tiles).
    let kk_rules = wuhan_kaikoufan().resolve(&[]).unwrap();
    let mut ctx = basic_context(S::EAST, S::EAST);
    ctx.wildcards = vec![wan(5)];
    let kk_hand = CompletedHand {
        concealed: vec![
            wan(1),
            wan(1),
            wan(1),
            tong(3),
            tong(3),
            tong(3),
            tiao(7),
            tiao(7),
            tiao(7),
            wan(5), // wildcard
        ],
        winning_tile: TileKind::Dragon(Dragon::Red),
        melds: vec![Meld {
            id: MeldId(1),
            kind: MeldKind::Pong,
            tiles: vec![wan(9); 3],
            claimed_tile: Some(wan(9)),
            from: Some(S::WEST),
            concealed: false,
        }],
        flowers: vec![],
        animals: vec![],
    };
    let kk_res = score_win(
        &kk_rules,
        &WinInput {
            hand: kk_hand,
            source: WinSource::SelfDraw {
                draw: EventId(1),
                cause: DrawCause::Ordinary,
            },
            context: ctx,
        },
    );
    assert!(
        kk_res.is_err(),
        "wuhan-kaikoufan should reject a win containing drawn 红中, got {kk_res:?}"
    );
}
