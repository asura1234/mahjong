//! Fixed-wall deterministic QA fixtures (`response-window-legal-peng`,
//! `response-window-no-legal-call`, and `sichuan-multi-win-settlement`).

use mahjong_core::Game;
use mahjong_rules_core::expand_inventory;
use mahjong_types::{
    Action, Command, DiceRoll, DrawWalkDirection, EngineError, GameConfig, GameId, GameStatus,
    NativeScore, Phase, PhysicalTileId, ResolvedRuleset, SeatCountRule, SeatId, SeatMap,
    ShuffleSeed, SortPlan, StackReadOrder, StackSkipRule, StartingSeat, Suit, TileKind,
    WallBreakPolicy, WallProcedure,
};

use crate::catalog::{resolve_preset, DEFAULT_PRESET_ID};
use crate::error::BindingError;
use crate::session::MahjongSession;
use crate::wire::BotProfile;

pub(crate) fn fixture_response_window_legal_peng() -> Result<MahjongSession, BindingError> {
    let (_preset, resolved) = resolve_preset(DEFAULT_PRESET_ID, &[])?;
    let w = |r: u8| TileKind::suited(Suit::Wan, r);
    let p = |r: u8| TileKind::suited(Suit::Tong, r);

    // Zero Tiao tiles anywhere -> after exchanging 3 Tong tiles and choosing 定缺(Tiao),
    // every seat is missing-suit-free. East keeps pair (5 Wan, 5 Wan); South discards 5 Wan.
    let east_hand = vec![
        p(1),
        p(2),
        p(3), // exchanged to South
        w(5),
        w(5), // pair for legal 碰!
        w(1),
        w(2),
        w(3),
        w(7),
        w(8),
        w(9),
        p(4),
        p(6),
        p(8),
    ];
    let south_hand = vec![
        p(4),
        p(5),
        p(6), // exchanged to West
        w(5), // South discards 5 Wan!
        w(1),
        w(2),
        w(3),
        w(4),
        w(6),
        w(7),
        w(8),
        w(9),
        p(7),
    ];
    let west_hand = vec![
        p(7),
        p(8),
        p(9), // exchanged to North
        w(1),
        w(2),
        w(3),
        w(4),
        w(6),
        w(7),
        w(8),
        w(9),
        p(2),
        p(4),
    ];
    let north_hand = vec![
        p(1),
        p(2),
        p(3), // exchanged to East (CounterClockwise: North -> East)
        w(1),
        w(2),
        w(3),
        w(4),
        w(6),
        w(7),
        w(8),
        w(9),
        p(5),
        p(9),
    ];

    let mut game = start_fixed_sichuan_game(
        &resolved,
        "fixture-response-window-legal-peng",
        [east_hand, south_hand, west_hand, north_hand],
        vec![p(9)],
    )?;
    run_sichuan_setup_tong_exchange_tiao_missing(&mut game)?;
    submit_discard_by_kind(&mut game, SeatId::EAST, p(8))?;
    pass_all_claimants(&mut game)?;
    submit_draw(&mut game, SeatId::SOUTH)?;
    submit_discard_by_kind(&mut game, SeatId::SOUTH, w(5))?;

    MahjongSession::from_live_game(
        game,
        "四川血战到底".to_owned(),
        SeatId::EAST,
        BotProfile::BeginnerTreeSearch,
        false,
    )
}

pub(crate) fn fixture_response_window_no_legal_call() -> Result<MahjongSession, BindingError> {
    let (_preset, resolved) = resolve_preset(DEFAULT_PRESET_ID, &[])?;
    let w = |r: u8| TileKind::suited(Suit::Wan, r);
    let p = |r: u8| TileKind::suited(Suit::Tong, r);

    // Zero Tiao tiles anywhere. East holds zero copies of 9 Wan; South discards 9 Wan.
    let east_hand = vec![
        p(1),
        p(2),
        p(3), // exchanged to South
        w(1),
        w(2),
        w(3),
        w(4),
        w(6),
        w(7),
        p(4),
        p(5),
        p(6),
        p(7),
        p(8),
    ];
    let south_hand = vec![
        p(4),
        p(5),
        p(6), // exchanged to West
        w(9), // South discards 9 Wan; East has no legal 碰/杠/胡!
        w(1),
        w(2),
        w(3),
        w(4),
        w(5),
        w(6),
        w(7),
        w(8),
        p(9),
    ];
    let west_hand = vec![
        p(7),
        p(8),
        p(9), // exchanged to North
        w(1),
        w(2),
        w(3),
        w(4),
        w(5),
        w(6),
        w(7),
        w(8),
        p(2),
        p(4),
    ];
    let north_hand = vec![
        p(1),
        p(2),
        p(3), // exchanged to East
        w(1),
        w(2),
        w(3),
        w(4),
        w(5),
        w(6),
        w(7),
        w(8),
        p(5),
        p(8),
    ];

    let mut game = start_fixed_sichuan_game(
        &resolved,
        "fixture-response-window-no-legal-call",
        [east_hand, south_hand, west_hand, north_hand],
        vec![p(9)],
    )?;
    run_sichuan_setup_tong_exchange_tiao_missing(&mut game)?;
    submit_discard_by_kind(&mut game, SeatId::EAST, p(8))?;
    pass_all_claimants(&mut game)?;
    submit_draw(&mut game, SeatId::SOUTH)?;
    submit_discard_by_kind(&mut game, SeatId::SOUTH, w(9))?;

    MahjongSession::from_live_game(
        game,
        "四川血战到底".to_owned(),
        SeatId::EAST,
        BotProfile::BeginnerTreeSearch,
        false,
    )
}

pub(crate) fn fixture_sichuan_multi_win_settlement() -> Result<MahjongSession, BindingError> {
    let (_preset, resolved) = resolve_preset(DEFAULT_PRESET_ID, &[])?;
    let w = |r: u8| TileKind::suited(Suit::Wan, r);
    let p = |r: u8| TileKind::suited(Suit::Tong, r);
    let s = |r: u8| TileKind::suited(Suit::Tiao, r);

    // Sichuan practice exchange direction is CounterClockwise:
    // North -> East, East -> South, South -> West, West -> North.
    // North sends [3 Tong, 4 Tong, 5 Tong] to East -> East holds 1-9 Wan + 3-5 Tong + 2 Tong pair => 自摸!
    let east_hand = vec![
        s(1),
        s(2),
        s(3), // sent to South
        w(1),
        w(2),
        w(3),
        w(4),
        w(5),
        w(6),
        w(7),
        w(8),
        w(9),
        p(2),
        p(2),
    ];
    let south_hand = vec![
        s(4),
        s(5),
        s(6), // sent to West
        w(1),
        w(2),
        w(3),
        w(4),
        w(5),
        w(6),
        p(7),
        p(8),
        p(9),
        p(9),
    ];
    let west_hand = vec![
        w(7),
        w(8),
        w(9), // sent to North
        p(1),
        p(1),
        p(2),
        p(2),
        p(6),
        p(6),
        p(7),
        p(7),
        p(8),
        p(8),
    ];
    let north_hand = vec![
        p(3),
        p(4),
        p(5), // sent to East -> completes East's hand!
        w(1),
        w(1),
        w(2),
        w(2),
        w(3),
        w(3),
        w(4),
        w(4),
        w(5),
        w(5),
    ];

    let mut game = start_fixed_sichuan_game(
        &resolved,
        "fixture-sichuan-multi-win-settlement",
        [east_hand, south_hand, west_hand, north_hand],
        vec![p(9), p(1), w(6), p(6)],
    )?;
    submit_exact_exchange(
        &mut game,
        [
            (SeatId::EAST, [s(1), s(2), s(3)]),
            (SeatId::SOUTH, [s(4), s(5), s(6)]),
            (SeatId::WEST, [w(7), w(8), w(9)]),
            (SeatId::NORTH, [p(3), p(4), p(5)]),
        ],
    )?;
    submit_exact_missing_suits(
        &mut game,
        [
            (SeatId::EAST, Suit::Tiao),
            (SeatId::SOUTH, Suit::Tiao),
            (SeatId::WEST, Suit::Tiao),
            (SeatId::NORTH, Suit::Tong),
        ],
    )?;

    MahjongSession::from_live_game(
        game,
        "四川血战到底".to_owned(),
        SeatId::EAST,
        BotProfile::BeginnerTreeSearch,
        false,
    )
}

fn start_fixed_sichuan_game(
    resolved: &ResolvedRuleset,
    game_id: &str,
    seat_hands: [Vec<TileKind>; 4],
    next_draws: Vec<TileKind>,
) -> Result<Game, BindingError> {
    let mut pool = expand_inventory(&resolved.setup.tile_inventory);
    let mut take_kind = |kind: TileKind| -> Result<(PhysicalTileId, TileKind), BindingError> {
        let pos = pool
            .iter()
            .position(|&(_id, k)| k == kind)
            .ok_or_else(|| BindingError::InvalidConfig(format!("tile {kind:?} unavailable")))?;
        Ok(pool.remove(pos))
    };

    let mut draw_order = Vec::with_capacity(108);
    let mut cursors = [0usize; 4];
    for batch in [4usize, 4, 4, 1] {
        for seat_idx in 0..4 {
            for _ in 0..batch {
                let kind = seat_hands[seat_idx]
                    .get(cursors[seat_idx])
                    .copied()
                    .ok_or_else(|| BindingError::InvalidConfig("short fixture hand".to_owned()))?;
                cursors[seat_idx] += 1;
                draw_order.push(take_kind(kind)?);
            }
        }
    }
    let dealer_extra = seat_hands[0]
        .get(13)
        .copied()
        .ok_or_else(|| BindingError::InvalidConfig("dealer hand needs 14 tiles".to_owned()))?;
    draw_order.push(take_kind(dealer_extra)?);
    for kind in next_draws {
        draw_order.push(take_kind(kind)?);
    }
    draw_order.extend(pool);

    let dice = vec![DiceRoll::new(vec![1, 1])];
    let ring = ring_from_draw_order(
        &resolved.setup.wall_procedure,
        SeatId::EAST,
        &dice,
        &draw_order,
    )?;
    let seats: Vec<StartingSeat> = resolved
        .seat_count()
        .seats()
        .map(|seat| StartingSeat {
            seat,
            id: if seat == SeatId::EAST {
                "human".to_owned()
            } else {
                format!("bot-{}", seat.0)
            },
            starting_score: NativeScore::ZERO,
            is_bot_placeholder: seat != SeatId::EAST,
        })
        .collect();
    let sorting: SeatMap<SortPlan> = resolved
        .seat_count()
        .seats()
        .map(|seat| (seat, SortPlan::Automatic))
        .collect();

    let config = GameConfig {
        id: GameId::new(game_id.to_owned()),
        ruleset: resolved.clone(),
        seats,
        sorting,
        dealer: SeatId::EAST,
        dealer_streak: 0,
        honba: 0,
        seed: ShuffleSeed(0),
    };
    let (game, _t) = Game::start_with_fixed_dice(config, ring, dice)?;
    Ok(game)
}

fn ring_from_draw_order(
    procedure: &WallProcedure,
    dealer: SeatId,
    dice: &[DiceRoll],
    draw_order: &[(PhysicalTileId, TileKind)],
) -> Result<Vec<(PhysicalTileId, TileKind)>, BindingError> {
    let total_stacks = draw_order.len() / 2;
    let start_stack = compute_start_stack(procedure, dealer, dice, total_stacks)?;
    let mut ring = vec![(PhysicalTileId(0), TileKind::suited(Suit::Wan, 1)); draw_order.len()];

    for step in 0..total_stacks {
        let stack_idx = match procedure.draw_direction {
            DrawWalkDirection::Clockwise => (start_stack + step) % total_stacks,
            DrawWalkDirection::CounterClockwise => {
                (start_stack + total_stacks - (step % total_stacks)) % total_stacks
            }
        };
        let first = draw_order[step * 2];
        let second = draw_order[step * 2 + 1];
        match procedure.stack_order {
            StackReadOrder::UpperThenLower => {
                ring[stack_idx * 2] = first;
                ring[stack_idx * 2 + 1] = second;
            }
            StackReadOrder::LowerThenUpper => {
                ring[stack_idx * 2] = second;
                ring[stack_idx * 2 + 1] = first;
            }
        }
    }
    Ok(ring)
}

fn compute_start_stack(
    procedure: &WallProcedure,
    dealer: SeatId,
    dice: &[DiceRoll],
    total_stacks: usize,
) -> Result<usize, BindingError> {
    let seat_count = procedure.seat_stacks.len();
    let roll = dice
        .first()
        .ok_or_else(|| BindingError::InvalidConfig("missing dice roll".to_owned()))?;
    let sum = usize::from(roll.sum());
    let min_die = usize::from(roll.dice().iter().copied().min().unwrap_or(1));
    let max_die = usize::from(roll.dice().iter().copied().max().unwrap_or(1));
    let (target_seat, skip_stacks) = match procedure.dice.break_policy {
        WallBreakPolicy::SequentialFromIndex => return Ok(0),
        WallBreakPolicy::FixedBreak {
            seat_offset,
            skip_stacks,
        } => (
            (dealer.index() + usize::from(seat_offset)) % seat_count,
            usize::from(skip_stacks),
        ),
        WallBreakPolicy::StandardDiceSum {
            seat_count_rule,
            skip_rule,
        } => {
            let offset = sum.saturating_sub(1) % seat_count;
            let target = match seat_count_rule {
                SeatCountRule::FromDealerCounterClockwise => (dealer.index() + offset) % seat_count,
                SeatCountRule::FromDealerClockwise => {
                    (dealer.index() + seat_count - offset) % seat_count
                }
                SeatCountRule::FixedSeatOffset(fixed) => {
                    (dealer.index() + usize::from(fixed)) % seat_count
                }
            };
            let skip = match skip_rule {
                StackSkipRule::MinDie => min_die,
                StackSkipRule::MaxDie => max_die,
                StackSkipRule::Sum => sum,
                StackSkipRule::SumModStacks => sum % total_stacks,
                StackSkipRule::Fixed(n) => usize::from(n),
            };
            (target, skip)
        }
    };
    let mut ring_offset = 0usize;
    let mut cur = 0usize;
    while cur != target_seat {
        ring_offset += usize::from(procedure.seat_stacks[cur]);
        cur = (cur + seat_count - 1) % seat_count;
    }
    Ok((ring_offset + skip_stacks) % total_stacks)
}

fn run_sichuan_setup_tong_exchange_tiao_missing(game: &mut Game) -> Result<(), BindingError> {
    let access = game.bind_seats();
    let GameStatus::Waiting(ex_keys) = game.status() else {
        return Err(BindingError::NoPendingDecision);
    };
    for key in ex_keys {
        let seat_access = access
            .get(key.seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let view = game.view(seat_access)?;
        let tong: Vec<_> = view
            .hand
            .iter()
            .filter(|t| t.kind.suit() == Some(Suit::Tong))
            .take(3)
            .map(|t| t.handle)
            .collect();
        if tong.len() != 3 {
            return Err(BindingError::InvalidConfig(
                "fixture seat missing 3 Tong tiles for exchange".to_owned(),
            ));
        }
        let _t = game.submit(
            seat_access,
            Command::Attempt {
                key,
                action: Action::Exchange([tong[0], tong[1], tong[2]]),
            },
        )?;
    }
    submit_exact_missing_suits(
        game,
        [
            (SeatId::EAST, Suit::Tiao),
            (SeatId::SOUTH, Suit::Tiao),
            (SeatId::WEST, Suit::Tiao),
            (SeatId::NORTH, Suit::Tiao),
        ],
    )
}

fn submit_exact_exchange(
    game: &mut Game,
    selections: [(SeatId, [TileKind; 3]); 4],
) -> Result<(), BindingError> {
    let access = game.bind_seats();
    let GameStatus::Waiting(keys) = game.status() else {
        return Err(BindingError::NoPendingDecision);
    };
    for (seat, kinds) in selections {
        let key = keys
            .iter()
            .find(|k| k.seat == seat)
            .cloned()
            .ok_or(BindingError::NoPendingDecision)?;
        let seat_access = access
            .get(seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let view = game.view(seat_access)?;
        let mut used = Vec::new();
        let mut handles = Vec::with_capacity(3);
        for wanted in kinds {
            let found = view
                .hand
                .iter()
                .find(|t| t.kind == wanted && !used.contains(&t.handle))
                .ok_or_else(|| {
                    BindingError::InvalidConfig(format!("seat {seat} missing {wanted:?}"))
                })?;
            used.push(found.handle);
            handles.push(found.handle);
        }
        let _t = game.submit(
            seat_access,
            Command::Attempt {
                key,
                action: Action::Exchange([handles[0], handles[1], handles[2]]),
            },
        )?;
    }
    Ok(())
}

fn submit_exact_missing_suits(
    game: &mut Game,
    suits: [(SeatId, Suit); 4],
) -> Result<(), BindingError> {
    let access = game.bind_seats();
    let GameStatus::Waiting(keys) = game.status() else {
        return Err(BindingError::NoPendingDecision);
    };
    for (seat, suit) in suits {
        let key = keys
            .iter()
            .find(|k| k.seat == seat)
            .cloned()
            .ok_or(BindingError::NoPendingDecision)?;
        let seat_access = access
            .get(seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _t = game.submit(
            seat_access,
            Command::Attempt {
                key,
                action: Action::ChooseMissingSuit(suit),
            },
        )?;
    }
    Ok(())
}

fn submit_discard_by_kind(
    game: &mut Game,
    seat: SeatId,
    kind: TileKind,
) -> Result<(), BindingError> {
    let access = game.bind_seats();
    let GameStatus::Waiting(keys) = game.status() else {
        return Err(BindingError::NoPendingDecision);
    };
    let key = keys
        .into_iter()
        .find(|k| k.seat == seat)
        .ok_or(BindingError::NoPendingDecision)?;
    let seat_access = access
        .get(seat)
        .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
    let view = game.view(seat_access)?;
    let tile = view.hand.iter().find(|t| t.kind == kind).ok_or_else(|| {
        BindingError::InvalidConfig(format!("seat {seat} does not hold {kind:?}"))
    })?;
    let _t = game.submit(
        seat_access,
        Command::Attempt {
            key,
            action: Action::Discard(tile.handle),
        },
    )?;
    Ok(())
}

fn pass_all_claimants(game: &mut Game) -> Result<(), BindingError> {
    let access = game.bind_seats();
    if game.snapshot().phase != Phase::DiscardClaims {
        return Ok(());
    }
    let GameStatus::Waiting(keys) = game.status() else {
        return Ok(());
    };
    for key in keys {
        let seat_access = access
            .get(key.seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _t = game.submit(
            seat_access,
            Command::Attempt {
                key,
                action: Action::Pass,
            },
        )?;
    }
    Ok(())
}

fn submit_draw(game: &mut Game, seat: SeatId) -> Result<(), BindingError> {
    let access = game.bind_seats();
    let GameStatus::Waiting(keys) = game.status() else {
        return Err(BindingError::NoPendingDecision);
    };
    let key = keys
        .into_iter()
        .find(|k| k.seat == seat)
        .ok_or(BindingError::NoPendingDecision)?;
    let seat_access = access
        .get(seat)
        .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
    let _t = game.submit(
        seat_access,
        Command::Attempt {
            key,
            action: Action::Draw,
        },
    )?;
    Ok(())
}
