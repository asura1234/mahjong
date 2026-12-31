//! Deterministic tile inventory expansion for all supported regional variants.

use mahjong_types::{
    Animal, Dragon, Flower, JokerSlot, PhysicalTileId, Suit, TileInventorySpec, TileKind, Wind,
};

/// Expand a declarative [`TileInventorySpec`] into a deterministic, ordered list of
/// `(PhysicalTileId, TileKind)` pairs with sequential IDs `0..n`.
///
/// # Panics
/// If the inventory exceeds the wall cursor capacity. Resolution rejects such inventories.
pub fn expand_inventory(spec: &TileInventorySpec) -> Vec<(PhysicalTileId, TileKind)> {
    assert!(
        inventory_len(spec) <= u16::MAX as usize,
        "inventory exceeds wall capacity"
    );
    let mut kinds: Vec<TileKind> = Vec::new();

    match spec {
        TileInventorySpec::Standard108 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
        }
        TileInventorySpec::Standard136 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
        }
        TileInventorySpec::Standard144 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
            push_standard_flowers(&mut kinds);
        }
        TileInventorySpec::SichuanHongzhong112 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
            push_copies(&mut kinds, TileKind::Dragon(Dragon::Red), 4);
        }
        TileInventorySpec::Guangdong100 => {
            push_suited(&mut kinds, &[Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
        }
        TileInventorySpec::Kaxing84 => {
            push_suited(&mut kinds, &[Suit::Tong, Suit::Tiao], false);
            for dragon in Dragon::ALL {
                push_copies(&mut kinds, TileKind::Dragon(dragon), 4);
            }
        }
        TileInventorySpec::RiichiRedFives136 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], true);
            push_honors(&mut kinds);
        }
        TileInventorySpec::Sanma108 => {
            push_copies(&mut kinds, TileKind::suited(Suit::Wan, 1), 4);
            push_copies(&mut kinds, TileKind::suited(Suit::Wan, 9), 4);
            push_suited(&mut kinds, &[Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
        }
        TileInventorySpec::Singapore148 => {
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
            push_standard_flowers(&mut kinds);
            push_animals(&mut kinds);
        }
        TileInventorySpec::Malaysian3p84 => {
            // 36 dots + 28 honors + 8 standard flowers + 4 faces + 4 animals + 4 Fly.
            push_suited(&mut kinds, &[Suit::Tong], false);
            push_honors(&mut kinds);
            push_standard_flowers(&mut kinds);
            push_animals(&mut kinds);
            kinds.extend((0..4).map(|index| TileKind::Flower(Flower::Extra(index))));
            push_copies(&mut kinds, TileKind::Joker(JokerSlot::General), 4);
        }
        TileInventorySpec::Vietnamese160 => {
            // 136 standard + 8 standard flowers + 8 extra flowers + 8 constrained jokers = 160 tiles.
            push_suited(&mut kinds, &[Suit::Wan, Suit::Tong, Suit::Tiao], false);
            push_honors(&mut kinds);
            push_standard_flowers(&mut kinds);
            for idx in 0..8u8 {
                kinds.push(TileKind::Flower(Flower::Extra(idx)));
            }
            for idx in 0..8u8 {
                kinds.push(TileKind::Joker(JokerSlot::Specific(idx)));
            }
        }
        TileInventorySpec::Custom(entries) => {
            for &(kind, count) in entries {
                push_copies(&mut kinds, kind, count);
            }
        }
    }

    kinds
        .into_iter()
        .enumerate()
        .map(|(idx, kind)| {
            (
                PhysicalTileId(u16::try_from(idx).expect("checked inventory size")),
                kind,
            )
        })
        .collect()
}

/// Return the total number of physical tiles in the given inventory specification.
pub fn inventory_len(spec: &TileInventorySpec) -> usize {
    match spec {
        TileInventorySpec::Standard108 => 108,
        TileInventorySpec::Standard136 => 136,
        TileInventorySpec::Standard144 => 144,
        TileInventorySpec::SichuanHongzhong112 => 112,
        TileInventorySpec::Guangdong100 => 100,
        TileInventorySpec::Kaxing84 => 84,
        TileInventorySpec::RiichiRedFives136 => 136,
        TileInventorySpec::Sanma108 => 108,
        TileInventorySpec::Singapore148 => 148,
        TileInventorySpec::Malaysian3p84 => 84,
        TileInventorySpec::Vietnamese160 => 160,
        TileInventorySpec::Custom(entries) => entries.iter().map(|&(_, c)| c as usize).sum(),
    }
}

fn push_copies(out: &mut Vec<TileKind>, kind: TileKind, count: u8) {
    for _ in 0..count {
        out.push(kind);
    }
}

fn push_suited(out: &mut Vec<TileKind>, suits: &[Suit], one_red_five: bool) {
    for &suit in suits {
        for rank in 1..=9u8 {
            if one_red_five && rank == 5 {
                push_copies(out, TileKind::suited(suit, 5), 3);
                out.push(TileKind::red_five(suit));
            } else {
                push_copies(out, TileKind::suited(suit, rank), 4);
            }
        }
    }
}

fn push_honors(out: &mut Vec<TileKind>) {
    for wind in Wind::ALL {
        push_copies(out, TileKind::Wind(wind), 4);
    }
    for dragon in Dragon::ALL {
        push_copies(out, TileKind::Dragon(dragon), 4);
    }
}

fn push_standard_flowers(out: &mut Vec<TileKind>) {
    for flower in Flower::STANDARD_EIGHT {
        out.push(TileKind::Flower(flower));
    }
}

fn push_animals(out: &mut Vec<TileKind>) {
    for animal in Animal::ALL {
        out.push(TileKind::Animal(animal));
    }
}
