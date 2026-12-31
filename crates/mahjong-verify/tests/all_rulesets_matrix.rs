//! Independent v1 expectations from docs/product/rulesets.md.
//! Keep this fixture self-contained so a checkout without temp/ still runs it.
use mahjong_core::{Game, ReplayJsonl};
use mahjong_rules_core::{
    compute_win_transfers, expand_inventory, resolve_ruleset, ResolvedRulesetExt,
};
use mahjong_rules_presets::{all_presets, preset_by_id};
use mahjong_runner::{
    Bot, Controller, DrawDiscardBot, FakeClock, RunLimits, RunMode, Runner, SeatBot, TreeSearchBot,
};
use mahjong_types::*;
use std::collections::BTreeSet;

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

fn round_trip(game: &Game) {
    let mut catalog = ArchiveCatalog::new();
    catalog.register(game.ruleset().clone());
    let original = game.full_record();
    let mut bytes = vec![];
    ReplayJsonl::write_game(&mut bytes, &original, &catalog).expect("full archive write");
    let mut src = bytes.as_slice();
    let record = ReplayJsonl::read_game(&mut src, &catalog)
        .expect("full archive read")
        .unwrap();
    assert!(src.is_empty());
    assert!(record == original, "archive changed events or metadata");
    let restored = Game::replay(&record, record.meta.resume_point).expect("replay to end");
    conserved(&restored);
    assert_eq!(
        restored.status(),
        game.status(),
        "final scores and exact net beans"
    );
    assert_eq!(
        restored.snapshot().deposit_pool,
        game.snapshot().deposit_pool
    );
}

fn play(r: &ResolvedRuleset, seed: u64, mixed: bool) {
    let n = r.seat_count();
    let (game, _) =
        Game::start(config(r, seed)).unwrap_or_else(|e| panic!("seed {seed} start: {e}"));
    conserved(&game);
    let controllers = n
        .seats()
        .map(|s| (s, Controller::Bot(BotId::new(format!("bot-{}", s.0)))))
        .collect();
    let bots = n
        .seats()
        .map(|s| {
            let bot = if mixed && s == SeatId::EAST {
                SeatBot::tree_search(TreeSearchBot::new(r.clone()))
            } else {
                SeatBot::draw_discard(DrawDiscardBot::new())
            };
            (s, bot)
        })
        .collect();
    let mut runner =
        Runner::new(game, RunMode::EngineTest, controllers, RunLimits::default()).unwrap();
    // true makes the runner call both conservation checks after every reply.
    let summary = runner
        .run_bot_game(&bots, &FakeClock::default(), true)
        .unwrap_or_else(|e| panic!("seed {seed} mixed={mixed}: {e:?}"));
    assert_eq!(summary.tile_conservation_failures, 0, "seed {seed}");
    assert_eq!(summary.ledger_conservation_failures, 0, "seed {seed}");
    assert!(summary.decisions > 0 && !summary.result.abandoned);
    assert_eq!(summary.result.final_scores.len(), n.as_usize());
    assert_eq!(summary.result.net_beans.len(), n.as_usize());
    assert_eq!(runner.game().status(), GameStatus::Finished(summary.result));
    if mixed {
        round_trip(runner.game());
    }
}

fn parse_tiles(text: &str) -> Vec<TileKind> {
    let mut result = vec![];
    for group in text.split_whitespace() {
        let (ranks, suffix) = group.split_at(group.len() - 1);
        for digit in ranks.chars() {
            let rank = digit.to_digit(10).unwrap() as u8;
            if suffix == "z" {
                let kind = match rank {
                    1..=4 => TileKind::Wind(Wind::ALL[rank as usize - 1]),
                    5 => TileKind::Dragon(Dragon::White),
                    6 => TileKind::Dragon(Dragon::Green),
                    7 => TileKind::Dragon(Dragon::Red),
                    _ => panic!("bad honor {group}"),
                };
                result.push(kind);
            } else {
                let suit = match suffix {
                    "m" => Suit::Wan,
                    "p" => Suit::Tong,
                    "s" => Suit::Tiao,
                    _ => panic!("bad group {group}"),
                };
                result.push(TileKind::suited(suit, rank));
            }
        }
    }
    result
}

fn ref_input(r: &ResolvedRuleset, winner: SeatId, hand_text: &str, source: WinSource) -> WinInput {
    let mut concealed = parse_tiles(hand_text);
    let winning_tile = concealed.pop().unwrap();
    let seats: Vec<SeatId> = r.seat_count().seats().collect();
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
            winner,
            dealer: SeatId::EAST,
            active_seats: seats,
            starting_seat_count: r.seat_count(),
            seat_wind: Wind::ALL[winner.index()],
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
            wildcards: vec![],
            post_win_flips: vec![],
        },
    }
}

fn open_meld(input: &mut WinInput, kind: MeldKind, text: &str, from: SeatId) {
    let tiles = parse_tiles(text);
    input.hand.melds.push(Meld {
        id: MeldId(input.hand.melds.len() as u16),
        kind,
        claimed_tile: tiles.first().copied(),
        tiles,
        from: Some(from),
        concealed: false,
    });
}

fn verify_reference_win(r: &ResolvedRuleset, expected_gain: i128) {
    let ron = |from: SeatId| WinSource::Discard {
        discard: EventId(20),
        from,
    };
    let self_draw = WinSource::SelfDraw {
        draw: EventId(20),
        cause: DrawCause::Ordinary,
    };
    let e = SeatId::EAST;
    let s = SeatId::SOUTH;
    let w = SeatId::WEST;
    let n = SeatId::NORTH;

    // Each hand lists the native shares owed by its payers under rulesets.md.
    let (input, payers): (_, &[(SeatId, i128)]) = match r.id.as_str() {
        "mcr-144" | "mcr-botzone-136" => {
            // 8-point 无番和 ron: 16 + 8 + 8 = 32
            let mut i = ref_input(r, e, "234m 123p 33z 67s 8s", ron(s));
            open_meld(&mut i, MeldKind::Pong, "555p", s);
            (i, &[(s, 16), (w, 8), (n, 8)])
        }
        "hong-kong-qingzhang" => {
            // Open 3-fan ron (all triplets, 1 non-seat flower -> 3 fan = 2 * 8 = 16)
            let mut i = ref_input(r, s, "444p 666s 22p 88m 8m", ron(w));
            open_meld(&mut i, MeldKind::Pong, "222m", e);
            i.hand.flowers.push(TileKind::Flower(Flower::Autumn));
            (i, &[(w, 16)])
        }
        "taiwan-16" => {
            // Nondealer 0-tai ron (5 sets + pair, includes a triplet to avoid ping_hu): 30
            let mut i = ref_input(r, s, "222m 456m 789p 55p 67s 8s", ron(w));
            open_meld(&mut i, MeldKind::Chi, "123p", e);
            (i, &[(w, 30)])
        }
        "riichi-wrc-2025" | "riichi-red-five" => {
            // Nondealer 1 han 30 fu pinfu ron: 1000
            (
                ref_input(r, s, "123789s 456p 77m 45m 3m", ron(e)),
                &[(e, 1000)],
            )
        }
        "sanma-nuki" | "sanma-kita" => {
            // Nondealer 1 han 30 fu tsumo (500 + 300 = 800): open tanyao with 30 fu
            let mut i = ref_input(r, s, "234p 567p 345s 8p 8p", self_draw);
            open_meld(&mut i, MeldKind::Pong, "222s", w);
            (i, &[(e, 500), (w, 300)])
        }
        "sichuan-xuezhan" | "sichuan-xueliu" => {
            let mut i = ref_input(r, e, "123456m 23455p 78m 9m", ron(s));
            i.context.missing_suit = Some(Suit::Tiao);
            (i, &[(s, 1)])
        }
        "sichuan-hongzhong" => {
            // Soft reference uses one 红中 (no zero-wildcard doubling): 1
            let mut i = ref_input(r, e, "123456m 2345p 7z 78m 9m", ron(s));
            i.context.missing_suit = Some(Suit::Tiao);
            i.context.wildcards = vec![RED];
            (i, &[(s, 1)])
        }
        "guangdong-jipinghu" => {
            // 鸡胡 ron: 1 (no wind/dragon triplets)
            (
                ref_input(r, e, "123m 456p 789s 222p 55m", ron(s)),
                &[(s, 1)],
            )
        }
        "guangdong-tuidaohu"
        | "guangdong-100"
        | "guangdong-huizhou"
        | "guangdong-hongzhong-wang" => {
            // Small self-draw 3 x 1 = 3
            let hand = if r.id.as_str() == "guangdong-100" {
                "123p 456p 789s 234s 55p"
            } else {
                "123m 456p 789s 234m 55p"
            };
            (ref_input(r, e, hand, self_draw), &[(s, 1), (w, 1), (n, 1)])
        }
        "wuhan-kaikoufan" | "wuhan-qipi-silai" => {
            // Open soft ron with one wildcard in concealed hand (2/5/8 pair, 1 opening fan = 2)
            let mut i = ref_input(r, e, "456p 789s 55m 2m 6z 4m", ron(s));
            open_meld(&mut i, MeldKind::Chi, "123m", n);
            i.context.wildcards = vec![TileKind::Dragon(Dragon::Green)];
            (i, &[(s, 2)])
        }
        "wuhan-hongzhong-gang" | "wuhan-hongzhong-facai-gang" => {
            // Open ron (2/5/8 pair, 1 opening fan = 2)
            let mut i = ref_input(r, e, "456p 789s 55m 23m 4m", ron(s));
            open_meld(&mut i, MeldKind::Chi, "123m", n);
            (i, &[(s, 2)])
        }
        "hubei-kawuxing" | "kawuxing-xiaogan" | "kawuxing-suizhou" | "kawuxing-shiyan"
        | "kawuxing-yicheng" => {
            // 3-player plain self-draw (no 46+5 ka_wu_xing): 2 x 1 = 2
            (
                ref_input(r, e, "123p 789p 789s 234s 22p", self_draw),
                &[(s, 1), (w, 1)],
            )
        }
        "changsha" => {
            // Nondealer 小胡 ron (2/5/8 pair): 1
            (
                ref_input(r, s, "123m 456p 789s 234m 55p", ron(w)),
                &[(w, 1)],
            )
        }
        "hunan-hongzhong" => {
            // Self-draw 3 x 2 = 6 (no birds)
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", self_draw),
                &[(s, 2), (w, 2), (n, 2)],
            )
        }
        "hunan-zhuanzhuan"
        | "guiyang-shangji"
        | "guiyang-shangxiaji"
        | "ningbo-three"
        | "ningbo-seven"
        | "ningbo-xueliu-seven" => {
            // Plain ron: 1
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", ron(s)),
                &[(s, 1)],
            )
        }
        "dazhong-jj" => {
            // Basic ron: 6
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", ron(s)),
                &[(s, 6)],
            )
        }
        "jilin" => {
            // Two-sided ron (3 suits, terminal/honor, triplet/honor pair, 67s+8s wait): 1
            (
                ref_input(r, e, "123m 456p 111m 55p 67s 8s", ron(s)),
                &[(s, 1)],
            )
        }
        "shanghai-qiaoma" => {
            // Declared 敲 ron, 0 flowers: 1
            let mut i = ref_input(r, e, "123m 456p 789s 234m 55p", ron(s));
            i.context.declared.push(DeclarationKind::Qiao);
            (i, &[(s, 1)])
        }
        "shanghai-baida" => {
            // Self-draw 3 x 1 = 3, 0 flowers
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", self_draw),
                &[(s, 1), (w, 1), (n, 1)],
            )
        }
        "shanghai-qinghunpeng" => {
            // All-triplets ron, 0 flowers: 1
            (
                ref_input(r, e, "111m 444p 777s 222m 55p", ron(s)),
                &[(s, 1)],
            )
        }
        "hangzhou-white" | "hangzhou-flip" => {
            // Nondealer self-draw: dealer pays 2, other two pay 1 each = 4
            (
                ref_input(r, s, "123m 456p 789s 234m 55p", self_draw),
                &[(e, 2), (w, 1), (n, 1)],
            )
        }
        "shenyang" => {
            // Open ron (open set, 3 suits, terminal/honor, triplet/dragon pair): 1
            let mut i = ref_input(r, e, "456p 789s 111m 55p", ron(s));
            open_meld(&mut i, MeldKind::Chi, "123m", n);
            (i, &[(s, 1)])
        }
        "nanjing" => {
            // Open small hand with 4 hard flowers, two-sided wait ron (0 soft flowers): 10 + 2*4 = 18
            let mut i = ref_input(r, e, "456p 789s 55p 23m 4m", ron(s));
            open_meld(&mut i, MeldKind::Pong, "666m", w);
            // Mix seasons and plants to avoid a separate 花杠 payment.
            i.hand.flowers.extend([
                TileKind::Flower(Flower::Spring),
                TileKind::Flower(Flower::Summer),
                TileKind::Flower(Flower::Plum),
                TileKind::Flower(Flower::Orchid),
            ]);
            (i, &[(s, 18)])
        }
        "nanchang" => {
            // Ron 2 + 1 + 1 = 4 (0 jing)
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", ron(s)),
                &[(s, 2), (w, 1), (n, 1)],
            )
        }
        "fuzhou" => {
            // Ron 3 x 3 = 9 (5 sets + pair, 0 flowers, 0 gold)
            (
                ref_input(r, e, "123m 456m 789p 234s 567s 55p", ron(s)),
                &[(s, 3), (w, 3), (n, 3)],
            )
        }
        "harbin" => {
            // Declared 听 open ron (open set, sequence, triplet/red pair, terminal/red, >=2 suits): 1
            let mut i = ref_input(r, e, "456p 789s 111m 55p", ron(s));
            open_meld(&mut i, MeldKind::Chi, "123m", w);
            i.context.declared.push(DeclarationKind::ChiTing);
            (i, &[(s, 1)])
        }
        "singapore" => {
            // 1-tai ron (dragon triplet = 1 tai -> 2^1 = 2)
            (
                ref_input(r, e, "123m 456p 789s 777z 55p", ron(s)),
                &[(s, 2)],
            )
        }
        "malaysia-3p" => {
            // 5-fan ron: pure dots (3) + all triplets (2) = 5 fan -> 20*5 = 100 share -> 200 + 100 = 300
            (
                ref_input(r, e, "111p 333p 555p 777p 99p", ron(s)),
                &[(s, 200), (w, 100)],
            )
        }
        "vietnam-160" => {
            // 0-phan ron: 2 + 1 + 1 = 4
            (
                ref_input(r, e, "123m 456p 789s 234m 55p", ron(s)),
                &[(s, 2), (w, 1), (n, 1)],
            )
        }
        other => panic!("missing reference win fixture for preset {other}"),
    };

    let score = r
        .score_win(&input)
        .unwrap_or_else(|e| panic!("{} reference win failed to score: {e:?}", r.id));
    assert_eq!(
        score.native_gain,
        NativeAmount(expected_gain),
        "{}: expected native gain {expected_gain}, got {score:?}",
        r.id
    );
    assert_eq!(
        score.gold_beans,
        ExactRatio::from_int(100),
        "{}: reference win must earn 100 gold beans",
        r.id
    );
    let transfers = compute_win_transfers(r, &input, &score);
    assert!(
        !transfers.is_empty(),
        "{}: expected non-empty transfers",
        r.id
    );
    for t in &transfers {
        assert_eq!(t.to, Account::Seat(input.context.winner), "{}", r.id);
        assert_ne!(t.from, Account::Seat(input.context.winner), "{}", r.id);
    }
    assert_eq!(transfers.len(), payers.len(), "{}: payer count", r.id);
    for &(payer, share) in payers {
        let payment = transfers
            .iter()
            .find(|t| t.from == Account::Seat(payer))
            .unwrap_or_else(|| panic!("{}: missing payment from {payer}", r.id));
        assert_eq!(
            payment.native,
            ExactRatio::from_int(share),
            "{}: native share from {payer}",
            r.id
        );
        assert_eq!(
            payment.beans,
            ExactRatio::new(100 * share, expected_gain).unwrap(),
            "{}: bean share from {payer}",
            r.id
        );
    }
    let total_native: ExactRatio = transfers.iter().map(|t| t.native).sum();
    let total_beans: ExactRatio = transfers.iter().map(|t| t.beans).sum();
    assert_eq!(
        total_native,
        ExactRatio::from_int(expected_gain),
        "{}: transfer native sum mismatch",
        r.id
    );
    assert_eq!(
        total_beans,
        ExactRatio::from_int(100),
        "{}: transfer beans sum mismatch",
        r.id
    );
}

// One test per preset keeps failures in one family from hiding the others.
macro_rules! matrix {
    ($($case:ident, $id:literal, $stacks:expr, $size:literal, $gain:literal;)*) => {
        const IDS: &[&str] = &[$($id),*];
        $(
            #[test]
            fn $case() {
                let r = rules($id);
                let stacks: &[u8] = &$stacks;
                assert_eq!(r.seat_count().as_usize(), stacks.len());
                assert_eq!(r.setup.wall_procedure.seat_stacks, stacks);
                assert_eq!(r.setup.starting_hand_size, $size);
                assert_eq!(expand_inventory(&r.setup.tile_inventory).len(),
                    2 * stacks.iter().map(|&s| usize::from(s)).sum::<usize>());
                assert!(r.reference_rate.is_positive());
                assert_eq!(r.reference_rate, ExactRatio::new(100, $gain).unwrap());
                verify_reference_win(&r, $gain);
                play(&r, 17, false);
                play(&r, 42, false);
                play(&r, 2025, true);
            }
        )*
    };
}

matrix! {
    // Test, slug, stacks by seat, ordinary hand size, reference native gain.
    mcr_144, "mcr-144", [18, 18, 18, 18], 13, 32;
    mcr_botzone_136, "mcr-botzone-136", [17, 17, 17, 17], 13, 32;
    hong_kong_qingzhang, "hong-kong-qingzhang", [18, 18, 18, 18], 13, 16;
    taiwan_16, "taiwan-16", [18, 18, 18, 18], 16, 30;
    riichi_wrc_2025, "riichi-wrc-2025", [17, 17, 17, 17], 13, 1000;
    riichi_red_five, "riichi-red-five", [17, 17, 17, 17], 13, 1000;
    sanma_nuki, "sanma-nuki", [18, 18, 18], 13, 800;
    sanma_kita, "sanma-kita", [18, 18, 18], 13, 800;
    sichuan_xuezhan, "sichuan-xuezhan", [14, 13, 14, 13], 13, 1;
    sichuan_xueliu, "sichuan-xueliu", [14, 13, 14, 13], 13, 1;
    sichuan_hongzhong, "sichuan-hongzhong", [14, 14, 14, 14], 13, 1;
    guangdong_jipinghu, "guangdong-jipinghu", [17, 17, 17, 17], 13, 1;
    guangdong_tuidaohu, "guangdong-tuidaohu", [17, 17, 17, 17], 13, 3;
    guangdong_100, "guangdong-100", [13, 12, 13, 12], 13, 3;
    guangdong_huizhou, "guangdong-huizhou", [18, 18, 18, 18], 13, 3;
    guangdong_hongzhong_wang, "guangdong-hongzhong-wang", [17, 17, 17, 17], 13, 3;
    wuhan_kaikoufan, "wuhan-kaikoufan", [17, 17, 17, 17], 13, 2;
    wuhan_qipi_silai, "wuhan-qipi-silai", [17, 17, 17, 17], 13, 2;
    wuhan_hongzhong_gang, "wuhan-hongzhong-gang", [17, 17, 17, 17], 13, 2;
    wuhan_hongzhong_facai_gang, "wuhan-hongzhong-facai-gang", [17, 17, 17, 17], 13, 2;
    hubei_kawuxing, "hubei-kawuxing", [14, 14, 14], 13, 2;
    kawuxing_xiaogan, "kawuxing-xiaogan", [14, 14, 14], 13, 2;
    kawuxing_suizhou, "kawuxing-suizhou", [14, 14, 14], 13, 2;
    kawuxing_shiyan, "kawuxing-shiyan", [14, 14, 14], 13, 2;
    kawuxing_yicheng, "kawuxing-yicheng", [14, 14, 14], 13, 2;
    changsha, "changsha", [14, 13, 14, 13], 13, 1;
    hunan_hongzhong, "hunan-hongzhong", [14, 14, 14, 14], 13, 6;
    hunan_zhuanzhuan, "hunan-zhuanzhuan", [14, 13, 14, 13], 13, 1;
    dazhong_jj, "dazhong-jj", [14, 13, 14, 13], 13, 6;
    jilin, "jilin", [17, 17, 17, 17], 13, 1;
    shanghai_qiaoma, "shanghai-qiaoma", [18, 18, 18, 18], 13, 1;
    shanghai_baida, "shanghai-baida", [18, 18, 18, 18], 13, 3;
    shanghai_qinghunpeng, "shanghai-qinghunpeng", [18, 18, 18, 18], 13, 1;
    guiyang_shangji, "guiyang-shangji", [14, 13, 14, 13], 13, 1;
    guiyang_shangxiaji, "guiyang-shangxiaji", [14, 13, 14, 13], 13, 1;
    hangzhou_white, "hangzhou-white", [17, 17, 17, 17], 13, 4;
    hangzhou_flip, "hangzhou-flip", [17, 17, 17, 17], 13, 4;
    shenyang, "shenyang", [17, 17, 17, 17], 13, 1;
    nanjing, "nanjing", [18, 18, 18, 18], 13, 18;
    nanchang, "nanchang", [17, 17, 17, 17], 13, 4;
    fuzhou, "fuzhou", [18, 18, 18, 18], 16, 9;
    ningbo_three, "ningbo-three", [18, 18, 18, 18], 13, 1;
    ningbo_seven, "ningbo-seven", [18, 18, 18, 18], 13, 1;
    ningbo_xueliu_seven, "ningbo-xueliu-seven", [18, 18, 18, 18], 13, 1;
    harbin, "harbin", [14, 14, 14, 14], 13, 1;
    singapore, "singapore", [19, 18, 19, 18], 13, 2;
    malaysia_3p, "malaysia-3p", [14, 14, 14], 13, 300;
    vietnam_160, "vietnam-160", [20, 20, 20, 20], 13, 4;
}

#[test]
fn catalog_matches_all_48_presets() {
    let presets = all_presets();
    assert_eq!(presets.len(), 48);
    let mut ids = BTreeSet::new();
    for preset in &presets {
        assert!(ids.insert(preset.id.0.as_str()), "duplicate {}", preset.id);
        let resolved =
            resolve_ruleset(preset, &[]).unwrap_or_else(|e| panic!("{}: {e}", preset.id));
        assert_eq!(resolved.id, preset.id);
    }
    assert_eq!(ids, IDS.iter().copied().collect());
}

const EAST: SeatId = SeatId::EAST;
const RED: TileKind = TileKind::Dragon(Dragon::Red);

fn dots(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tong, rank)
}
fn bamboo(rank: u8) -> TileKind {
    TileKind::suited(Suit::Tiao, rank)
}

// Four runs and a pair. Exactly one 4p and one 6p for the Guiyang comparison.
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

#[test]
fn hongzhong_substitutes_but_never_exchanges() {
    let table = Table::fixed("sichuan-hongzhong", &[RED], &[]);
    let d = table.decision(EAST);
    let input = d.tree_search_input();
    assert_eq!(input.scoring_context.wildcards, [RED]);
    let red = input.hand.iter().find(|t| t.kind == RED).unwrap().handle;
    assert!(input.legal.iter().any(|a| matches!(a, Action::Exchange(_))));
    assert!(!input
        .legal
        .iter()
        .any(|a| matches!(a, Action::Exchange(h) if h.contains(&red))));
    let hand = complete();
    let solves = |r: &ResolvedRuleset| {
        !mahjong_rules_core::find_decompositions(r, &hand[..13], RED, &[], &[]).is_empty()
    };
    assert!(solves(table.game.ruleset()));
    assert!(!solves(&rules("sichuan-xuezhan")));
}

#[test]
fn sixteen_tile_deals_and_fuzhou_replacements() {
    let east = TileKind::Wind(Wind::East);
    for id in ["taiwan-16", "fuzhou"] {
        let table = Table::fixed(id, &[east, RED, TileKind::Flower(Flower::Spring)], &[]);
        let snap = table.game.snapshot();
        let EventKind::HandStarted(deal) = &snap.events[0].kind else {
            panic!("no deal")
        };
        for seat in &snap.seat_states {
            let size = if seat.seat == EAST { 17 } else { 16 };
            assert_eq!(deal.hands.get(seat.seat).unwrap().len(), size);
            assert_eq!(seat.hand.len(), size);
        }
        let inventory = expand_inventory(&snap.ruleset.setup.tile_inventory);
        let mut bonuses = 0;
        for (_, kind) in inventory {
            let auto = snap
                .ruleset
                .setup
                .bonuses
                .iter()
                .any(|b| b.auto_replace && b.bonus_tiles.contains(&kind));
            assert_eq!(
                auto,
                kind.is_flower() || (id == "fuzhou" && kind.is_honor())
            );
            bonuses += usize::from(auto);
        }
        assert_eq!(bonuses, if id == "fuzhou" { 36 } else { 8 });
        for &(tile, kind) in deal.hands.get(EAST).unwrap() {
            let exposed = snap.events.iter().any(|e| matches!(&e.kind, EventKind::FlowerExposed(f) if f.seat == EAST && f.tile == tile));
            assert_eq!(
                exposed,
                kind.is_flower() || (id == "fuzhou" && kind.is_honor())
            );
        }
    }
}

#[test]
fn nanchang_chong_guan_counts_retained_jing_even_on_a_draw() {
    // Keep the remaining copies of both faces in the reserve. Only East
    // scores, with two primary and one secondary, all held since the deal.
    let mut table = Table::fixed(
        "nanchang",
        &[dots(7), dots(7), dots(8)],
        &[
            (134, dots(7)),
            (132, dots(7)),
            (130, dots(8)),
            (128, dots(8)),
            (126, dots(8)),
        ],
    );
    let scores = table.exhaust();
    let held = &table.game.snapshot().seat_states[0].hand;
    assert_eq!(held.iter().filter(|t| t.2 == dots(7)).count(), 2);
    assert_eq!(held.iter().filter(|t| t.2 == dots(8)).count(), 1);
    assert_eq!(
        scores,
        [30, -10, -10, -10],
        "runtime enforcement gap: five jing points trigger 冲关"
    );
}

#[test]
fn wuhan_must_extract_a_forced_red_before_discarding() {
    let table = Table::fixed("wuhan-hongzhong-gang", &[RED], &[]);
    let d = table.decision(EAST);
    let red = d.view().hand.iter().find(|t| t.kind == RED).unwrap();
    assert!(d
        .legal_actions()
        .contains(&Action::Kong(Kong::SpecialSingle(red.handle))));
    assert!(
        !d.legal_actions()
            .iter()
            .any(|a| matches!(a, Action::Discard(_))),
        "runtime enforcement gap: red single kong is optional"
    );
}

#[test]
fn suizhou_unready_player_must_avoid_an_exposed_wait() {
    let south = SeatId(1);
    let hand = [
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
    let mut slots = vec![(40, dots(9))];
    slots.extend(
        [4, 5, 6, 7, 16, 17, 18, 19, 28, 29, 30, 31, 37]
            .into_iter()
            .zip(hand),
    );
    let mut table = Table::fixed("kawuxing-suizhou", &complete(), &slots);
    table.liang_dao();
    table.pass_window();
    table.act(south, Action::Draw);
    let d = table.decision(south);
    let tiles: Vec<_> = d.view().hand.iter().map(|t| t.kind).collect();
    assert!(mahjong_rules_core::shanten(table.game.ruleset(), &tiles, &[], None) > 0);
    let drawn = d.view().drawn.unwrap();
    assert!(d
        .view()
        .hand
        .iter()
        .any(|t| t.handle == drawn && t.kind == dots(9)));
    assert!(d
        .view()
        .hand
        .iter()
        .any(|t| t.kind != dots(9) && d.legal_actions().contains(&Action::Discard(t.handle))));
    assert!(
        !d.legal_actions().contains(&Action::Discard(drawn)),
        "runtime enforcement gap: South may discard 9p into East's exposed pair wait"
    );
}

#[test]
fn harbin_only_the_accepted_chi_ting_declarer_learns_the_treasure() {
    let west = SeatId(2);
    let views = |tail, other| {
        // West can call 3p from opposite with 12p and discard 4p,
        // leaving 123s 789s 中中中 9p ready on 9p.
        let west_hand = [
            dots(1),
            dots(2),
            dots(4),
            bamboo(1),
            bamboo(2),
            bamboo(3),
            bamboo(7),
            bamboo(8),
            bamboo(9),
            RED,
            RED,
            RED,
            dots(9),
        ];
        let mut slots = vec![(110, other), (111, tail)];
        slots.extend(
            [8, 9, 10, 11, 24, 25, 26, 27, 40, 41, 42, 43, 50]
                .into_iter()
                .zip(west_hand),
        );
        let mut table = Table::fixed("harbin", &[dots(3)], &slots);
        let east = table.decision(EAST);
        let discard = east.view().hand.iter().find(|t| t.kind == dots(3)).unwrap();
        table.act(EAST, Action::Discard(discard.handle));
        let d = table.decision(west);
        let four = d
            .view()
            .hand
            .iter()
            .find(|t| t.kind == dots(4))
            .unwrap()
            .handle;
        let chi = d
            .legal_actions()
            .iter()
            .find(|a| {
                matches!(a, Action::Declare(decl)
            if decl.kind == DeclarationKind::ChiTing && decl.discard == Some(four))
            })
            .unwrap();
        table.act(west, chi.clone());
        table.pass_window();
        let between_views = table
            .access
            .iter()
            .map(|(_, a)| table.game.view(a).unwrap())
            .collect::<Vec<_>>();
        let bao_faces = |seat_views: &[SeatView]| -> Vec<(SeatId, Vec<TileKind>)> {
            seat_views
                .iter()
                .map(|v| {
                    let faces = v
                        .table
                        .iter()
                        .flat_map(|s| s.revealed.iter())
                        .filter(|r| r.reason == "bao")
                        .map(|r| r.kind)
                        .collect();
                    (v.seat, faces)
                })
                .collect()
        };
        assert!(
            bao_faces(&between_views)
                .iter()
                .all(|(_, faces)| faces.is_empty()),
            "no seat may see private 宝 while the declaration discard awaits responses"
        );
        table.pass_window();
        let views = table
            .access
            .iter()
            .map(|(_, a)| table.game.view(a).unwrap())
            .collect::<Vec<_>>();
        assert!(views[west.index()]
            .own
            .declared
            .contains(&DeclarationKind::ChiTing));
        for (seat, faces) in bao_faces(&views) {
            if seat == west {
                assert_eq!(
                    faces,
                    vec![tail],
                    "West must privately see the exact tail 宝 face"
                );
            } else {
                assert!(faces.is_empty(), "{seat:?} must not see private 宝");
            }
        }
        (d, views)
    };
    let (before_a, a) = views(dots(6), dots(7));
    let (before_b, b) = views(dots(7), dots(6));
    assert_eq!(before_a, before_b);
    let changed: Vec<_> = a
        .iter()
        .zip(&b)
        .filter_map(|(x, y)| (x != y).then_some(x.seat))
        .collect();
    assert_eq!(
        changed,
        [west],
        "runtime enforcement gap: swapping 宝 must change only West's view"
    );
}

#[test]
fn fuzhou_gold_is_not_discardable() {
    // Arrange for 7p even if the engine uses the successor of the head.
    let mut table = Table::fixed("fuzhou", &[dots(7)], &[(143, dots(7)), (65, dots(6))]);
    if table.decision(EAST).view().phase == Phase::Setup {
        table.pass_window();
    }
    let input = table.decision(EAST).tree_search_input();
    assert_eq!(input.scoring_context.wildcards, [dots(7)]);
    let gold = input.hand.iter().find(|t| t.kind == dots(7)).unwrap();
    assert!(
        !input.legal.contains(&Action::Discard(gold.handle)),
        "runtime enforcement gap: gold is discardable"
    );
}

#[test]
fn fuzhou_nondealer_can_claim_opening_gold() {
    // South has five sets and one 7p. The 7p marker completes its pair.
    let mut south = complete()[..12].to_vec();
    south.extend([bamboo(4), bamboo(5), bamboo(6), dots(7)]);
    let mut slots = vec![(143, dots(7)), (65, dots(6))];
    slots.extend(
        south
            .into_iter()
            .enumerate()
            .map(|(i, k)| (4 + i / 4 * 16 + i % 4, k)),
    );
    let table = Table::fixed("fuzhou", &[], &slots);
    let d = table.decision(SeatId(1));
    assert_eq!(d.tree_search_input().scoring_context.wildcards, [dots(7)]);
    assert!(
        d.legal_actions().contains(&Action::OpeningWin),
        "runtime enforcement gap: no 抢金 for ready nondealer"
    );
}

#[test]
fn shanghai_dragon_or_flower_indicator_makes_east_wild() {
    let mut observed = vec![];
    for kind in [RED, TileKind::Flower(Flower::Spring)] {
        // Repeat the dragon at the head to isolate its fallback rule.
        let mut positions = vec![(143, kind)];
        if kind == RED {
            positions.push((53, RED));
        }
        let table = Table::fixed("shanghai-baida", &[], &positions);
        let wild = table
            .decision(EAST)
            .tree_search_input()
            .scoring_context
            .wildcards;
        observed.push(wild);
    }
    assert_eq!(
        observed,
        vec![vec![TileKind::Wind(Wind::East)]; 2],
        "runtime enforcement gap: dragon and flower tail indicators must yield East"
    );
}

#[test]
fn hangzhou_records_a_separate_post_deal_die() {
    let (game, _) = Game::start(config(&rules("hangzhou-flip"), 17)).unwrap();
    let wall = game.snapshot().wall;
    let rolls: Vec<_> = wall.dice_rolls.iter().map(|r| r.dice().len()).collect();
    assert_eq!(
        rolls,
        [2, 1],
        "runtime enforcement gap: missing post-deal d6 for Hangzhou"
    );
}

#[test]
fn nanchang_uses_both_jing_faces_inside_the_reserve() {
    let table = Table::fixed("nanchang", &[], &[(134, dots(7)), (53, dots(4))]);
    let input = table.decision(EAST).tree_search_input();
    let mut wild = input.scoring_context.wildcards;
    wild.sort();
    assert_eq!(
        (wild, table.game.snapshot().wall.cursor.live_remaining),
        (vec![dots(7), dots(8)], 136 - 53 - 34),
        "runtime enforcement gap: 正精 and 副精 should not consume a live tile"
    );
}

#[test]
fn nanjing_dragon_quartet_pays_immediately() {
    let table = Table::fixed(
        "nanjing",
        &[RED; 4],
        &[
            (143, dots(1)),
            (142, dots(2)),
            (141, dots(3)),
            (140, dots(4)),
        ],
    );
    let snap = table.game.snapshot();
    assert_eq!(snap.seat_states[0].revealed.len(), 4);
    assert_eq!(snap.wall.cursor.replacements_drawn, 4);
    let scores: Vec<_> = snap.seat_states.iter().map(|s| s.score.0).collect();
    assert_eq!(
        scores,
        [18, -6, -6, -6],
        "runtime enforcement gap: 花杠 pays six per opponent"
    );
}

#[test]
fn wuhan_qipi_includes_the_predecessor() {
    let table = Table::fixed("wuhan-qipi-silai", &[dots(4), dots(5)], &[(53, dots(5))]);
    let d = table.decision(EAST);
    assert_eq!(d.tree_search_input().scoring_context.wildcards, [dots(6)]);
    for kind in [dots(5), dots(4)] {
        let h = d
            .view()
            .hand
            .iter()
            .find(|t| t.kind == kind)
            .unwrap()
            .handle;
        assert!(
            d.legal_actions()
                .contains(&Action::Kong(Kong::SpecialSingle(h))),
            "runtime enforcement gap: {kind:?} must be 皮 after 5p flip"
        );
    }
}

#[test]
fn first_liang_dao_pays_on_a_draw_in_xiangyang_only() {
    for (id, liability) in [("kawuxing-yicheng", 0), ("hubei-kawuxing", 1)] {
        let mut table = Table::fixed(id, &complete(), &[]);
        table.liang_dao();
        let scores = table.exhaust();
        assert_eq!(
            scores,
            [-2 * liability, liability, liability],
            "runtime enforcement gap: {id} 亮倒 draw liability"
        );
    }
}

#[test]
fn singapore_animal_pair_pays_once_before_replacement() {
    let cat = TileKind::Animal(Animal::Cat);
    let rat = TileKind::Animal(Animal::Rat);
    let table = Table::fixed("singapore", &[cat, rat], &[]);
    let snap = table.game.snapshot();
    assert_eq!(snap.wall.wall_order.len(), 148);
    let animals: BTreeSet<_> = snap
        .wall
        .wall_order
        .iter()
        .filter_map(|&(_, k)| {
            if let TileKind::Animal(a) = k {
                Some(a)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(animals, Animal::ALL.into_iter().collect());
    let rat_pos = snap
        .events
        .iter()
        .position(|e| {
            matches!(&e.kind,
        EventKind::FlowerExposed(f) if f.kind == rat && f.seat == EAST)
        })
        .unwrap();
    let replacement = snap
        .events
        .iter()
        .enumerate()
        .skip(rat_pos + 1)
        .find(|(_, e)| matches!(e.kind, EventKind::Drawn(_)))
        .unwrap()
        .0;
    let mut payers = vec![];
    for (i, e) in snap.events.iter().enumerate() {
        if let EventKind::Paid(t) = &e.kind {
            assert!((rat_pos + 1..replacement).contains(&i));
            assert_eq!(t.reason, PaymentReason::AnimalPairBonus);
            assert_eq!(t.to, Account::Seat(EAST));
            assert_eq!(t.native, ExactRatio::from_int(1));
            payers.push(t.from);
        }
    }
    assert_eq!(payers.len(), 3);
    for seat in 1..4 {
        assert!(payers.contains(&Account::Seat(SeatId(seat))));
    }
}

#[test]
fn malaysia_three_seats_and_four_fly_opening_win() {
    let fly = TileKind::Joker(JokerSlot::General);
    let mut table = Table::fixed("malaysia-3p", &[fly; 4], &[]);
    let snap = table.game.snapshot();
    assert_eq!(snap.seat_states.len(), 3);
    assert_eq!(snap.wall.wall_order.len(), 84);
    assert_eq!(
        snap.wall.wall_order.iter().filter(|t| t.1 == fly).count(),
        4
    );
    let bot = DrawDiscardBot::new();
    if let GameStatus::Waiting(keys) = table.game.status() {
        for key in keys {
            let access = table.access.get(key.seat).unwrap();
            let decision = table.game.decision(access, key).unwrap();
            assert_eq!(decision.view().phase, Phase::Setup);
            let action = bot.choose(&decision.draw_discard_input()).unwrap();
            table
                .game
                .submit(
                    access,
                    Command::Attempt {
                        key: decision.key,
                        action,
                    },
                )
                .unwrap();
        }
    }
    conserved(&table.game);
    let GameStatus::Finished(result) = table.game.status() else {
        panic!("four dealt Fly should settle at opening before any discard")
    };
    // Two opponents paying two shares each at 20 × 10 fan.
    assert_eq!(result.final_scores.get(EAST), Some(&NativeScore(800)));
    assert_eq!(
        result.final_scores.get(SeatId::SOUTH),
        Some(&NativeScore(-400))
    );
    assert_eq!(
        result.final_scores.get(SeatId::WEST),
        Some(&NativeScore(-400))
    );
}

#[test]
fn vietnam_all_eight_joker_domains_on_pair_waits() {
    let r = rules("vietnam-160");
    let inventory = expand_inventory(&r.setup.tile_inventory);
    assert_eq!(inventory.len(), 160);
    assert_eq!(inventory.iter().filter(|t| t.1.is_flower()).count(), 16);
    let joker = |slot| TileKind::Joker(JokerSlot::Specific(slot));
    // Four complete sets plus one isolated tile. Only a matching pair can finish.
    let mut hand = complete();
    for (target, allowed) in [
        (dots(9), &[0, 1, 4][..]),
        (bamboo(5), &[0, 2, 4][..]),
        (TileKind::suited(Suit::Wan, 9), &[0, 3, 4][..]),
        (RED, &[0, 5][..]),
        (TileKind::Wind(Wind::East), &[0, 6][..]),
    ] {
        hand[12] = target;
        for slot in 0..8 {
            assert_eq!(inventory.iter().filter(|t| t.1 == joker(slot)).count(), 1);
            let solutions =
                mahjong_rules_core::find_decompositions(&r, &hand[..13], joker(slot), &[], &[]);
            assert_eq!(
                !solutions.is_empty(),
                allowed.contains(&slot),
                "slot {slot} with {target:?}"
            );
        }
    }
    let mut table = Table::fixed(
        "vietnam-160",
        &[joker(7), joker(6)],
        &[(159, dots(1)), (158, dots(2))],
    );
    let snap = table.game.snapshot();
    assert_eq!(snap.seat_states[0].revealed[0].kind, joker(7));
    let d = table.decision(EAST);
    let handle = d
        .view()
        .hand
        .iter()
        .find(|t| t.kind == joker(6))
        .unwrap()
        .handle;
    table.act(EAST, Action::ExtractBonus(handle));
    assert_eq!(table.game.snapshot().wall.cursor.replacements_drawn, 2);
}

#[test]
fn mcr_editions_have_distinct_inventory_dice_and_pattern_catalogs() {
    for (id, tiles, rolls, patterns, flowers) in [
        ("mcr-144", 144, 2, 81, 8),
        ("mcr-botzone-136", 136, 0, 80, 0),
    ] {
        let r = rules(id);
        let (game, _) = Game::start(config(&r, 17)).unwrap();
        let wall = game.snapshot().wall;
        assert_eq!(wall.wall_order.len(), tiles);
        assert_eq!(wall.dice_rolls.len(), rolls);
        assert_eq!(
            wall.wall_order.iter().filter(|t| t.1.is_flower()).count(),
            flowers
        );
        assert_eq!(r.scoring.patterns.len(), patterns);
        assert_eq!(r.winning.min_score_points, 8);
    }
}

#[test]
fn botzone_deals_from_four_private_reverse_segments() {
    let (game, _) = Game::start(config(&rules("mcr-botzone-136"), 17)).unwrap();
    let snap = game.snapshot();
    let EventKind::HandStarted(deal) = &snap.events[0].kind else {
        panic!("no deal")
    };
    for (seat, hand) in deal.hands.iter() {
        let start = 34 * seat.index();
        let first = if seat == EAST { 20 } else { 21 };
        let expected: Vec<_> = (first..34)
            .rev()
            .map(|i| deal.wall.wall_order[start + i].0)
            .collect();
        assert_eq!(
            hand.iter().map(|t| t.0).collect::<Vec<_>>(),
            expected,
            "runtime enforcement gap: {seat:?} must draw down its own segment"
        );
    }
}

#[test]
fn ningbo_tail_face_and_successor_are_both_wild_only_in_seven() {
    let mut observed = vec![];
    for id in ["ningbo-three", "ningbo-seven", "ningbo-xueliu-seven"] {
        let table = Table::fixed(id, &[], &[(143, bamboo(9)), (53, dots(4))]);
        let mut wild = table
            .decision(EAST)
            .tree_search_input()
            .scoring_context
            .wildcards;
        wild.sort();
        observed.push(wild);
    }
    let seven = vec![bamboo(1), bamboo(9)];
    assert_eq!(
        observed,
        [vec![bamboo(9)], seven.clone(), seven],
        "runtime enforcement gap: Ningbo tail indicator and seven-wild scope"
    );
}

#[test]
fn fuzhou_repeats_bonus_flips_and_protects_the_suited_gold() {
    let spring = TileKind::Flower(Flower::Spring);
    let mut table = Table::fixed(
        "fuzhou",
        &[dots(7)],
        &[(143, spring), (142, dots(7)), (65, dots(4))],
    );
    if table.decision(EAST).view().phase == Phase::Setup {
        table.pass_window();
    }
    let input = table.decision(EAST).tree_search_input();
    assert_eq!(
        (
            input.scoring_context.flowers,
            input.scoring_context.wildcards
        ),
        (vec![spring], vec![dots(7)]),
        "runtime enforcement gap: East keeps bonus marker and repeats to suited gold"
    );
    let gold = input.hand.iter().find(|t| t.kind == dots(7)).unwrap();
    assert!(
        !input.legal.contains(&Action::Discard(gold.handle)),
        "suited gold must remain protected from discard"
    );
    let cursor = table.game.snapshot().wall.cursor;
    assert_eq!(cursor.dead_wall_end - cursor.dead_wall_start, 1);
}

#[test]
fn sanma_north_extraction_uses_a_replacement_without_new_dora() {
    let north = TileKind::Wind(Wind::North);
    for id in ["sanma-kita", "sanma-nuki"] {
        let mut table = Table::fixed(id, &[north], &[]);
        let d = table.decision(EAST);
        let handle = d
            .view()
            .hand
            .iter()
            .find(|t| t.kind == north)
            .unwrap()
            .handle;
        let action = Action::ExtractBonus(handle);
        assert_eq!(d.legal_actions().contains(&action), id == "sanma-nuki");
        if id == "sanma-nuki" {
            let before = table.game.snapshot().wall;
            table.act(EAST, action);
            let after = table.game.snapshot();
            assert_eq!(after.wall.cursor.replacements_drawn, 1);
            assert_eq!(
                after.wall.cursor.live_remaining + 1,
                before.cursor.live_remaining
            );
            assert_eq!(after.wall.revealed_indicators, before.revealed_indicators);
            assert_eq!(after.seat_states[0].revealed[0].kind, north);
            assert_eq!(after.seat_states[0].hand.len(), 14);
        }
    }
}

#[test]
fn kawuxing_exposes_the_ready_hand_on_liang_dao() {
    let mut table = Table::fixed("hubei-kawuxing", &complete(), &[]);
    let snap = table.game.snapshot();
    assert_eq!(snap.wall.wall_order.len(), 84);
    assert_eq!(snap.seat_states.len(), 3);
    table.liang_dao();
    let view = table
        .game
        .view(table.access.get(SeatId(1)).unwrap())
        .unwrap();
    let dealer = view.table.iter().find(|s| s.seat == EAST).unwrap();
    assert!(dealer.declared.contains(&DeclarationKind::LiangDao));
    assert_eq!(dealer.revealed.len(), 13);
}

#[test]
fn shanghai_needs_qiao_before_winning_on_the_same_wait() {
    for declare in [false, true] {
        let mut table = Table::fixed("shanghai-qiaoma", &complete(), &[(53, dots(9))]);
        let d = table.decision(EAST);
        assert!(!d.legal_actions().contains(&Action::Win));
        let discard = d.view().drawn.unwrap();
        let action = if declare {
            d.legal_actions()
                .iter()
                .find(|a| {
                    matches!(a, Action::Declare(decl)
                if decl.kind == DeclarationKind::Qiao && decl.discard == Some(discard))
                })
                .unwrap()
                .clone()
        } else {
            Action::Discard(discard)
        };
        table.act(EAST, action);
        table.pass_window();
        let south = SeatId(1);
        table.act(south, Action::Draw);
        let drawn = table.decision(south).view().drawn.unwrap();
        table.act(south, Action::Discard(drawn));
        assert_eq!(
            table.decision(EAST).legal_actions().contains(&Action::Win),
            declare
        );
    }
}

#[test]
fn guiyang_head_flip_changes_each_payers_share() {
    for (id, share) in [("guiyang-shangji", 2), ("guiyang-shangxiaji", 3)] {
        let mut table = Table::fixed(id, &complete(), &[(53, dots(5))]);
        let head = table.game.snapshot().wall.wall_order[53];
        let t = table.act(EAST, Action::Win);
        assert_eq!(table.game.snapshot().wall.post_win_flips, [head]);
        let GameStatus::Finished(result) = t.status else {
            panic!("win did not end hand")
        };
        for (seat, score) in result.final_scores.iter() {
            assert_eq!(
                score.0,
                if seat == EAST { 3 * share } else { -share },
                "{id}"
            );
        }
    }
}

#[test]
fn ningbo_xueliu_keeps_the_first_winner_active_and_the_win_tile_visible() {
    for id in ["ningbo-seven", "ningbo-xueliu-seven"] {
        let mut table = Table::fixed(id, &complete(), &[(143, bamboo(4))]);
        let repeat = id == "ningbo-xueliu-seven";
        assert_eq!(
            matches!(
                table.game.ruleset().continuation.continuation,
                ContinuationMode::XueLiuChengHe {
                    keep_win_area: true
                }
            ),
            repeat
        );
        let t = table.act(EAST, Action::Win);
        assert_eq!(matches!(t.status, GameStatus::Waiting(_)), repeat);
        if repeat {
            let snap = table.game.snapshot();
            let east = &snap.seat_states[0];
            assert!(east.active);
            assert_eq!(east.hand.len(), 13);
            assert!(east
                .revealed
                .iter()
                .any(|t| t.reason == "win" && t.kind == dots(9)));
        }
    }
}
