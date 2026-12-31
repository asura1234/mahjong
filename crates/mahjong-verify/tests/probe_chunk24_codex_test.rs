use mahjong_core::{
    wall::{Wall, WallSlotPosition},
    Game,
};
use mahjong_rules_core::{expand_inventory, RulesetExt};
use mahjong_rules_presets::preset_by_id;
use mahjong_types::*;

fn config(id: &str) -> GameConfig {
    let ruleset = preset_by_id(id).unwrap().resolve(&[]).unwrap();
    GameConfig {
        id: id.into(),
        seats: ruleset
            .seat_count()
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: seat.to_string(),
                starting_score: NativeScore(25000),
                is_bot_placeholder: false,
            })
            .collect(),
        sorting: SeatMap::new(),
        ruleset,
        dealer_streak: 0,
        honba: 0,
        dealer: SeatId::EAST,
        seed: ShuffleSeed(1),
    }
}

fn wrc() -> Wall {
    Wall::build_with_fixed_dice(
        WallProcedure::riichi_wrc_136(),
        expand_inventory(&TileInventorySpec::Standard136),
        SeatId::EAST,
        vec![DiceRoll::new(vec![4, 3])],
    )
    .unwrap()
}

#[test]
fn restore_keeps_wrc_reserve_out_of_live_draws() {
    let wall = wrc();
    let mut snap = wall.snapshot();
    snap.cursor.tail = 131;
    snap.cursor.dead_wall_start = 131;
    snap.cursor.live_remaining = 131;
    let mut restored = match Wall::restore(wall.procedure().clone(), snap) {
        Err(EngineError::InvalidRecord) => return,
        other => other.unwrap(),
    };
    restored.verify_conservation(&[]).unwrap();
    let indicator = restored.revealed_indicators()[0];
    while let Some(tile) = restored.draw_head() {
        assert_ne!(
            tile,
            indicator,
            "draw at index {} consumed the protected dora",
            restored.cursor().head - 1
        );
    }
}

#[test]
fn restore_rejects_live_tile_as_wrc_dora() {
    let wall = wrc();
    let mut snap = wall.snapshot();
    snap.revealed_indicators[0] = snap.wall_order[0];
    let result = Wall::restore(wall.procedure().clone(), snap)
        .map(|mut w| (w.revealed_indicators()[0], w.draw_head().unwrap()));
    assert_eq!(result, Err(EngineError::InvalidRecord));
}

#[test]
fn hangzhou_last_draw_is_below_the_protected_first_stack_marker() {
    let cfg = config("hangzhou-flip");
    let ring = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    let procedure = cfg.ruleset.setup.wall_procedure.clone();
    let (game, _) = Game::start_with_fixed_dice(
        cfg,
        ring.clone(),
        vec![DiceRoll::new(vec![4, 3]), DiceRoll::new(vec![1])],
    )
    .unwrap();
    let mut wall = Wall::restore(procedure, game.snapshot().wall).unwrap();
    while wall.peek_remaining_count() > 1 {
        wall.draw_head().unwrap();
    }
    // The break skips seven stacks on West. Its seventh stack is the tail.
    // The post-deal one protects that stack's upper tile (ring index 80).
    let pos = wall.next_head_position().unwrap();
    assert_eq!(wall.draw_head(), Some(ring[81]));
    assert_eq!(
        pos,
        WallSlotPosition {
            seat: SeatId::WEST,
            stack_from_right: 6,
            is_upper: false,
        }
    );
}

#[test]
fn mcr_two_throws_cross_west_in_clockwise_ring_order() {
    let cfg = config("mcr-144");
    let ring = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    let mut wall = Wall::build_with_fixed_dice(
        cfg.ruleset.setup.wall_procedure,
        ring.clone(),
        SeatId::EAST,
        vec![DiceRoll::new(vec![4, 3]), DiceRoll::new(vec![6, 6])],
    )
    .unwrap();
    // E-N-W-S. Skipping all 18 West stacks and one South stack leaves South 2.
    assert_eq!(
        wall.next_head_position(),
        Some(WallSlotPosition {
            seat: SeatId::SOUTH,
            stack_from_right: 1,
            is_upper: true,
        })
    );
    assert_eq!(wall.draw_head(), Some(ring[110]));
}

#[test]
fn short_dead_wall_never_deals_the_visible_indicator_as_a_kong_replacement() {
    let id = "riichi-wrc-2025";
    let mut rules = preset_by_id(id).unwrap();
    let wall = rules
        .rules
        .iter_mut()
        .flat_map(|r| &mut r.clauses)
        .find_map(|c| match &mut c.effect {
            Effect::SetWallProcedure(p) => Some(p),
            _ => None,
        })
        .unwrap();
    wall.dead_wall.reserved_tiles = 4;
    wall.dead_wall.kan_dora_indicators = 0;
    let Ok(ruleset) = rules.resolve(&[]) else {
        return;
    };
    let cfg = GameConfig {
        ruleset,
        ..config(id)
    };
    let mut ring = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    // Move the first four identical copies to East's opening draw.
    ring.rotate_right(82);
    let mut game = match Game::start_with_fixed_dice(cfg, ring, vec![DiceRoll::new(vec![4, 3])]) {
        Err(EngineError::InvalidConfig) => return,
        other => other.unwrap().0,
    };
    let indicator = game.snapshot().wall.revealed_indicators[0].0;
    let seats = game.bind_seats();
    let east = seats.get(SeatId::EAST).unwrap();
    let GameStatus::Waiting(keys) = game.status() else {
        panic!("missing first turn")
    };
    let key = keys.into_iter().find(|k| k.seat == SeatId::EAST).unwrap();
    let decision = game.decision(east, key.clone()).unwrap();
    let action = decision
        .legal_actions()
        .iter()
        .find(|a| matches!(a, Action::Kong(Kong::Concealed(_))))
        .unwrap()
        .clone();
    let step = game.submit(east, Command::Attempt { key, action }).unwrap();
    let replacement = step
        .events
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::Drawn(d) if matches!(d.cause, DrawCause::KongReplacement(_)) => Some(d.tile),
            _ => None,
        })
        .unwrap();
    game.verify_tile_conservation().unwrap();
    assert_ne!(replacement, indicator);
}

#[test]
fn lower_first_stacks_keep_dora_above_ura_after_a_boundary_shift() {
    let mut procedure = WallProcedure::riichi_wrc_136();
    procedure.stack_order = StackReadOrder::LowerThenUpper;
    procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
    let ring = expand_inventory(&TileInventorySpec::Standard136);
    let mut wall =
        Wall::build_with_fixed_dice(procedure.clone(), ring.clone(), SeatId::EAST, vec![]).unwrap();
    assert_eq!(wall.revealed_indicators(), [ring[130]]);
    assert_eq!(wall.draw_replacement(), Some(ring[134]));
    assert_eq!(wall.reveal_next_kan_dora(), Some(ring[128]));
    assert_eq!(wall.reveal_ura_dora(), [ring[131], ring[129]]);
    assert_eq!(
        Wall::restore(procedure.clone(), wall.snapshot()).unwrap(),
        wall
    );
    let mut bad = wall.snapshot();
    bad.cursor.replacements_drawn = 0;
    assert_eq!(
        Wall::restore(procedure, bad),
        Err(EngineError::InvalidRecord)
    );
}

#[test]
fn hangzhou_restore_cannot_move_the_marker_against_the_recorded_die() {
    let cfg = config("hangzhou-flip");
    let ring = expand_inventory(&cfg.ruleset.setup.tile_inventory);
    let procedure = cfg.ruleset.setup.wall_procedure.clone();
    let (game, _) = Game::start_with_fixed_dice(
        cfg,
        ring.clone(),
        vec![DiceRoll::new(vec![4, 3]), DiceRoll::new(vec![1])],
    )
    .unwrap();
    let mut snap = game.snapshot().wall;
    assert_eq!(snap.protected_slot, Some(134));
    // The recorded one protects West 7. Only the saved offset now says West 6.
    snap.protected_slot = Some(132);
    let mut wall = match Wall::restore(procedure, snap) {
        Err(EngineError::InvalidRecord) => return,
        other => other.unwrap(),
    };
    while wall.peek_remaining_count() > 3 {
        wall.draw_head().unwrap();
    }
    let pos = wall.next_head_position();
    assert_eq!(wall.draw_head(), Some(ring[78]));
    assert_eq!(
        pos,
        Some(WallSlotPosition {
            seat: SeatId::WEST,
            stack_from_right: 5,
            is_upper: true,
        })
    );
}
