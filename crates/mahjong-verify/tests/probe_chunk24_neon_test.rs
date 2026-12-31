use mahjong_core::wall::Wall;
use mahjong_types::{
    DeterministicRng, Dragon, EngineError, PhysicalTileId, SeatId, ShuffleSeed, Suit, TileKind,
    WallProcedure, Wind,
};

fn make_136_tiles() -> Vec<(PhysicalTileId, TileKind)> {
    let mut tiles = Vec::with_capacity(136);
    let mut id = 0u16;
    for suit in Suit::ALL {
        for rank in 1..=9 {
            for _ in 0..4 {
                tiles.push((PhysicalTileId(id), TileKind::suited(suit, rank)));
                id += 1;
            }
        }
    }
    for wind in Wind::ALL {
        for _ in 0..4 {
            tiles.push((PhysicalTileId(id), TileKind::Wind(wind)));
            id += 1;
        }
    }
    for dragon in Dragon::ALL {
        for _ in 0..4 {
            tiles.push((PhysicalTileId(id), TileKind::Dragon(dragon)));
            id += 1;
        }
    }
    tiles
}

#[test]
fn restore_rejects_corrupted_revealed_indicators() {
    let proc = WallProcedure::riichi_wrc_136();
    let tiles = make_136_tiles();
    let mut rng = DeterministicRng::from_seed(ShuffleSeed(99), 0);
    let wall = Wall::build(proc.clone(), tiles, SeatId::EAST, &mut rng).unwrap();

    for count in [0, 6, 257] {
        let mut bad = wall.snapshot();
        bad.revealed_indicators.resize(count, bad.wall_order[130]);
        assert_eq!(
            Wall::restore(proc.clone(), bad),
            Err(EngineError::InvalidRecord)
        );
    }
    let mut bad = wall.snapshot();
    bad.revealed_indicators[0].1 = TileKind::Wind(Wind::East);
    if bad.wall_order[130].1 == TileKind::Wind(Wind::East) {
        bad.revealed_indicators[0].1 = TileKind::Wind(Wind::North);
    }
    assert_eq!(
        Wall::restore(proc.clone(), bad),
        Err(EngineError::InvalidRecord)
    );

    let mut bad = wall.snapshot();
    bad.revealed_indicators[0].0 = PhysicalTileId(u16::MAX);

    assert_eq!(
        Wall::restore(proc, bad),
        Err(EngineError::InvalidRecord),
        "Wall::restore must reject revealed_indicators that do not match dora_indicator_slot"
    );
}
