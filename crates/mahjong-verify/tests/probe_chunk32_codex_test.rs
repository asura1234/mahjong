//! TreeSearchBot regression cases. Fixed-wall setup adapted from all_rulesets_matrix.
use mahjong_bots::{SearchEval, TreeSearchBot, TreeSearchConfig};
use mahjong_core::Game;
use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn rules(id: &str) -> ResolvedRuleset {
    let preset = preset_by_id(id).unwrap_or_else(|| panic!("missing {id}"));
    resolve_ruleset(&preset, &[]).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn config(r: &ResolvedRuleset, seed: u64) -> GameConfig {
    let n = r.seat_count();
    GameConfig {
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
        dealer_streak: 0,
        honba: 0,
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
}

fn east_table(id: &str, extra: &[(usize, TileKind)]) -> Table {
    let east = [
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
        TileKind::suited(Suit::Wan, 9),
    ];
    Table::fixed(id, &east, extra)
}

fn east_input(id: &str, extra: &[(usize, TileKind)]) -> (ResolvedRuleset, TreeSearchInput) {
    let table = east_table(id, extra);
    (
        table.game.ruleset().clone(),
        table.decision(EAST).tree_search_input(),
    )
}

fn play_until_next_draw(table: &mut Table, action: Action) -> TreeSearchInput {
    table.act(EAST, action);
    for seat in [SeatId(1), SeatId(2), SeatId(3), EAST] {
        let GameStatus::Waiting(keys) = table.game.status() else {
            panic!("missing response window")
        };
        for key in keys {
            table.act(key.seat, Action::Pass);
        }
        table.act(seat, Action::Draw);
        if seat == EAST {
            return table.decision(seat).tree_search_input();
        }
        let drawn = table.decision(seat).view().drawn.unwrap();
        table.act(seat, Action::Discard(drawn));
    }
    unreachable!()
}

fn rank(r: &ResolvedRuleset, input: &TreeSearchInput, depth: u8) -> Vec<SearchEval> {
    let bot = TreeSearchBot::with_config(
        r.clone(),
        TreeSearchConfig {
            max_depth: depth,
            node_budget: 100_000,
            ..Default::default()
        },
    );
    bot.evaluate_actions(input).unwrap()
}

#[test]
fn search_qiao_applies_its_discard_before_the_next_draw() {
    let mut table = east_table("shanghai-qiaoma", &[(56, dots(9))]);
    let input = table.decision(EAST).tree_search_input();
    let evals = rank(table.game.ruleset(), &input, 1);
    let qiao = evals
        .iter()
        .find(|e| {
            matches!(&e.action, Action::Declare(d)
        if d.kind == DeclarationKind::Qiao && d.discard == input.drawn)
        })
        .unwrap();
    let after = play_until_next_draw(&mut table, qiao.action.clone());
    assert!(after
        .hand
        .iter()
        .any(|t| Some(t.handle) == after.drawn && t.kind == dots(9)));
    assert!(after.legal.contains(&Action::Win));
    assert_eq!(
        qiao.waits,
        [dots(9)],
        "four runs and a lone nine of dots after 敲"
    );
    assert!(matches!(&evals[0].action, Action::Declare(_)));
}

#[test]
fn search_without_required_qiao_does_not_credit_an_ineligible_completion() {
    let (r, input) = east_input("shanghai-qiaoma", &[]);
    let evals = rank(&r, &input, 1);
    let ordinary = evals
        .iter()
        .find(|e| e.action == Action::Discard(input.drawn.unwrap()))
        .unwrap();
    assert!(ordinary.waits.is_empty());
    assert_eq!(ordinary.win_prob, ExactRatio::ZERO);
    assert!(
        ordinary.expected_shanten_x100 >= 0,
        "a hand forbidden to win was scored as complete: {ordinary:?}"
    );
}

#[test]
fn search_dynamic_wildcard_can_complete_the_pair() {
    let east = TileKind::Wind(Wind::East);
    let mut table = east_table("shanghai-baida", &[(143, RED), (56, east)]);
    let input = table.decision(EAST).tree_search_input();
    assert_eq!(input.scoring_context.wildcards, [east]);
    let evals = rank(table.game.ruleset(), &input, 1);
    let ordinary = evals
        .iter()
        .find(|e| e.action == Action::Discard(input.drawn.unwrap()))
        .unwrap();
    let after = play_until_next_draw(&mut table, ordinary.action.clone());
    assert!(after
        .hand
        .iter()
        .any(|t| Some(t.handle) == after.drawn && t.kind == east));
    assert!(after.legal.contains(&Action::Win));
    assert!(
        ordinary.waits.contains(&east),
        "the indicator makes East wild: {ordinary:?}"
    );
}

#[test]
fn search_riichi_keeps_the_locked_wait_for_two_draws() {
    let (r, input) = east_input("riichi-wrc-2025", &[]);
    let riichi = Action::Riichi(input.drawn.unwrap());
    let one = rank(&r, &input, 1);
    let first = one.iter().find(|e| e.action == riichi).unwrap();
    assert_eq!(first.waits, [dots(9)]);
    assert_eq!(first.win_prob, ExactRatio::new(3, 122).unwrap());
    let two = rank(&r, &input, 2);
    let second = two.iter().find(|e| e.action == riichi).unwrap();
    // No triplets for a kong. Every miss must be discarded unchanged.
    assert_eq!(
        second.win_prob,
        ExactRatio::new(3 * 121 + 119 * 3, 122 * 121).unwrap()
    );
}

#[test]
fn search_pong_compares_the_best_discard_among_ready_hands() {
    let south = SeatId(1);
    let hand = [
        dots(2),
        dots(9),
        dots(2),
        dots(3),
        dots(4),
        bamboo(1),
        bamboo(2),
        bamboo(3),
        bamboo(7),
        bamboo(8),
        bamboo(9),
        RED,
        RED,
    ];
    let extra: Vec<_> = [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49]
        .into_iter()
        .zip(hand)
        .collect();
    let mut table = Table::fixed("riichi-wrc-2025", &[RED], &extra);
    let h = table
        .decision(EAST)
        .view()
        .hand
        .iter()
        .find(|t| t.kind == RED)
        .unwrap()
        .handle;
    table.act(EAST, Action::Discard(h));
    let input = table.decision(south).tree_search_input();
    let evals = rank(table.game.ruleset(), &input, 1);
    let pong = evals
        .iter()
        .find(|e| matches!(e.action, Action::Pong(_)))
        .unwrap();
    table.act(south, pong.action.clone());
    let GameStatus::Waiting(keys) = table.game.status() else {
        panic!("missing claims")
    };
    for key in keys {
        table.act(key.seat, Action::Pass);
    }
    let post = table.decision(south).tree_search_input();
    let nine = post.hand.iter().find(|t| t.kind == dots(9)).unwrap().handle;
    assert!(post.legal.contains(&Action::Discard(nine)));
    let next = rank(table.game.ruleset(), &post, 1);
    assert_eq!(next[0].action, Action::Discard(nine));
    assert_eq!(next[0].waits, [dots(2), dots(5)]);
    // Red dragon provides yaku. Keeping 2234p wins on either 2p or 5p.
    assert_eq!(pong.waits, [dots(2), dots(5)]);
    assert_eq!(pong.win_prob, ExactRatio::new(6, 122).unwrap());
}

fn taiwan_input(last: TileKind, extra: &[(usize, TileKind)]) -> (ResolvedRuleset, TreeSearchInput) {
    let mut east = Vec::new();
    for wind in Wind::ALL {
        east.extend([TileKind::Wind(wind); 3]);
    }
    east.extend([TileKind::Dragon(Dragon::White); 3]);
    east.extend([TileKind::Dragon(Dragon::Green), last]);
    let table = Table::fixed("taiwan-16", &east, extra);
    (
        table.game.ruleset().clone(),
        table.decision(EAST).tree_search_input(),
    )
}

#[test]
fn search_excludes_own_already_exposed_flower_from_the_draw_pool() {
    let spring = TileKind::Flower(Flower::Spring);
    let (r, input) = taiwan_input(spring, &[(127, RED)]);
    assert_eq!(input.scoring_context.flowers, [spring]);
    let red = input.hand.iter().find(|t| t.kind == RED).unwrap().handle;
    let evals = rank(&r, &input, 1);
    let ordinary = evals
        .iter()
        .find(|e| e.action == Action::Discard(red))
        .unwrap();
    assert_eq!(ordinary.waits, [TileKind::Dragon(Dragon::Green)]);
    assert_eq!(ordinary.win_prob, ExactRatio::new(3, 144 - 17 - 1).unwrap());
}

#[test]
fn search_first_draw_flower_still_leaves_a_replacement_draw_at_depth_two() {
    let (r, input) = taiwan_input(RED, &[]);
    assert!(input.scoring_context.flowers.is_empty());
    let red = input.hand.iter().find(|t| t.kind == RED).unwrap().handle;
    let evals = rank(&r, &input, 2);
    let ordinary = evals
        .iter()
        .find(|e| e.action == Action::Discard(red))
        .unwrap();
    assert_eq!(ordinary.waits, [TileKind::Dragon(Dragon::Green)]);
    // After any miss we may keep the three green dragons as outs, including
    // after each of the eight flowers when the second draw is a replacement.
    let keep_wait = ExactRatio::new(3 * 126 + 124 * 3, 127 * 126).unwrap();
    assert!(
        ordinary.win_prob >= keep_wait,
        "{:?} is below {keep_wait:?}",
        ordinary.win_prob
    );
}

#[test]
fn shanten_allows_revealed_shanghai_wildcard_to_complete_the_pair() {
    use mahjong_rules_core::{score_win, shanten_with_wildcards};

    let r = rules("shanghai-baida");
    let east = TileKind::Wind(Wind::East);
    let active = vec![SeatId::EAST, SeatId::SOUTH, SeatId::WEST, SeatId::NORTH];
    let concealed: Vec<TileKind> = Suit::ALL
        .into_iter()
        .zip(["123456", "1235", "789"])
        .flat_map(|(suit, ranks)| {
            ranks
                .bytes()
                .map(move |rank| TileKind::suited(suit, rank - b'0'))
        })
        .collect();
    let win = WinInput {
        hand: CompletedHand {
            concealed: concealed.clone(),
            winning_tile: east,
            melds: vec![],
            flowers: vec![],
            animals: vec![],
        },
        source: WinSource::SelfDraw {
            draw: EventId(20),
            cause: DrawCause::Ordinary,
        },
        context: ScoringContext {
            ippatsu_eligible: false,
            dealer_opening_hand: false,
            first_uninterrupted_draw: false,
            nine_gates_true_wait: false,
            direct_kong_supplier: None,
            visible_copies_of_winning_tile: 0,
            wait_count: 0,
            drawable_tiles_remaining: None,
            dealer_streak: 0,
            honba: 0,
            winner: SeatId::EAST,
            dealer: SeatId::EAST,
            active_seats: active.clone(),
            starting_seat_count: SeatCount::Four,
            seat_wind: Wind::East,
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
            wildcards: vec![east],
            post_win_flips: vec![],
        },
    };
    assert!(score_win(&r, &win).is_ok());
    let hand: Vec<_> = concealed
        .iter()
        .copied()
        .chain([TileKind::Wind(Wind::North)])
        .enumerate()
        .map(|(i, kind)| TileRef {
            handle: SeatTileId(i as u32),
            kind,
        })
        .collect();
    let discard = Action::Discard(SeatTileId(13));
    let input = TreeSearchInput {
        legal: hand.iter().map(|t| Action::Discard(t.handle)).collect(),
        hand,
        drawn: Some(SeatTileId(13)),
        melds: vec![],
        own: Default::default(),
        scoring_context: SeatScoringContext {
            seat: SeatId::EAST,
            dealer: SeatId::EAST,
            active_seats: active,
            seat_wind: Wind::East,
            round_wind: Wind::East,
            is_last_wall_tile: false,
            dora_indicators: vec![],
            wildcards: vec![east],
            flowers: vec![],
        },
        rule_features: r.features(),
        phase: Phase::Discard,
        offered: None,
    };
    let bot = TreeSearchBot::with_config(
        r.clone(),
        TreeSearchConfig {
            max_depth: 1,
            ..Default::default()
        },
    );
    let evals = bot.evaluate_actions(&input).unwrap();
    let root = evals.iter().find(|e| e.action == discard).unwrap();
    assert!(root.waits.contains(&TileKind::suited(Suit::Tong, 5)));
    let mut after = concealed.clone();
    after.push(east);
    assert!(
        root.waits.contains(&east),
        "waits {:?}, shanten before/after {:?}",
        root.waits,
        (
            shanten_with_wildcards(&r, &concealed, &[], None, &[east]),
            shanten_with_wildcards(&r, &after, &[], None, &[east])
        )
    );
}

#[test]
fn search_accepts_a_winning_changsha_kong_candidate() {
    use mahjong_bots::Bot;

    let mut hand = vec![TileKind::suited(Suit::Wan, 1); 4];
    hand.extend((1..=6).map(dots));
    hand.extend([bamboo(7), bamboo(8), bamboo(9), bamboo(2)]);
    let mut table = Table::fixed("changsha", &hand, &[(107, dots(8)), (106, bamboo(2))]);
    if table.game.snapshot().phase == Phase::Setup {
        let GameStatus::Waiting(keys) = table.game.status() else {
            panic!("expected opening decisions")
        };
        for key in keys {
            table.act(key.seat, Action::Pass);
        }
    }
    let kong = table
        .decision(EAST)
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .unwrap()
        .clone();
    table.act(EAST, kong);
    table.act(
        EAST,
        Action::ChooseKongReplacement(KongReplacementChoice::ExposeTwo),
    );
    let input = table.decision(EAST).tree_search_input();
    let win = Action::WinKongCandidate(KongCandidate::Second);
    assert!(input.legal.contains(&win) && input.legal.contains(&Action::Pass));
    let bot = TreeSearchBot::new(table.game.ruleset().clone());
    table.act(EAST, win.clone());
    assert!(table
        .game
        .full_record()
        .events
        .iter()
        .any(|event| { matches!(event.kind, EventKind::Won { seat: EAST, .. }) }));
    assert_eq!(bot.choose(&input), Ok(win));
}

#[test]
fn search_liang_dao_keeps_the_revealed_hand_for_the_next_draw() {
    let mut hand: Vec<_> = (1..=6).map(dots).collect();
    hand.extend((1..=3).map(bamboo));
    hand.extend((7..=9).map(bamboo));
    hand.extend([dots(9), RED]);
    let mut table = Table::fixed(
        "hubei-kawuxing",
        &hand,
        &[(40, RED), (41, RED), (42, dots(9))],
    );
    let input = table.decision(EAST).tree_search_input();
    assert!(input.offered.is_none());
    let declaration = rank(table.game.ruleset(), &input, 1)
        .into_iter()
        .find(|e| {
            matches!(&e.action, Action::Declare(d)
            if d.kind == DeclarationKind::LiangDao && d.discard == input.drawn
                && d.exposed_tiles.len() == 13)
        })
        .unwrap();
    table.act(EAST, declaration.action.clone());
    for seat in [SeatId::SOUTH, SeatId::WEST, EAST] {
        let GameStatus::Waiting(keys) = table.game.status() else {
            panic!("expected response window")
        };
        for key in keys {
            table.act(key.seat, Action::Pass);
        }
        table.act(seat, Action::Draw);
        if seat != EAST {
            let drawn = table.decision(seat).view().drawn.unwrap();
            table.act(seat, Action::Discard(drawn));
        }
    }
    let after = table.decision(EAST).tree_search_input();
    assert!(after.legal.contains(&Action::Win));
    assert!(after
        .hand
        .iter()
        .any(|t| Some(t.handle) == after.drawn && t.kind == dots(9)));
    assert_eq!(declaration.waits, [dots(9)]);
}

#[test]
fn search_chi_ranks_only_discards_allowed_after_the_call() {
    let south = SeatId::SOUTH;
    let hand = [
        dots(2),
        dots(2),
        dots(3),
        dots(4),
        dots(7),
        dots(8),
        dots(9),
        bamboo(1),
        bamboo(2),
        bamboo(3),
        RED,
        RED,
        RED,
    ];
    let extra: Vec<_> = [4, 5, 6, 7, 20, 21, 22, 23, 36, 37, 38, 39, 49]
        .into_iter()
        .zip(hand)
        .collect();
    let mut table = Table::fixed("riichi-wrc-2025", &[dots(7)], &extra);
    let offer = table
        .decision(EAST)
        .view()
        .hand
        .iter()
        .find(|t| t.kind == dots(7))
        .unwrap()
        .handle;
    table.act(EAST, Action::Discard(offer));
    let input = table.decision(south).tree_search_input();
    let chi = rank(table.game.ruleset(), &input, 1)
        .into_iter()
        .find(|e| matches!(e.action, Action::Chi(_)))
        .unwrap();
    table.act(south, chi.action.clone());
    let GameStatus::Waiting(keys) = table.game.status() else {
        panic!("expected remaining responses")
    };
    for key in keys {
        table.act(key.seat, Action::Pass);
    }
    let post = table.decision(south).tree_search_input();
    let seven = post.hand.iter().find(|t| t.kind == dots(7)).unwrap().handle;
    assert!(!post.legal.contains(&Action::Discard(seven)));
    // Keeping 234p + 7p waits on two remaining sevens. Only the forbidden
    // discard of 7p would leave 2234p waiting on six copies of 2p and 5p.
    let legal = rank(table.game.ruleset(), &post, 1);
    assert_eq!(legal[0].waits, [dots(7)]);
    assert_eq!(legal[0].win_prob, ExactRatio::new(2, 122).unwrap());
    assert_eq!(
        chi.win_prob, legal[0].win_prob,
        "predicted waits {:?}",
        chi.waits
    );
}
