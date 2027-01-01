//! Tile vocabulary, physical/seat-local handles, melds, kongs, tile counts, and tile roles.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ids::SeatId;

/// Numbered suits: 万 (Wan/Characters), 筒 (Tong/Dots), 条 (Tiao/Bamboo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Suit {
    Wan,
    Tong,
    Tiao,
}

impl Suit {
    pub const ALL: [Suit; 3] = [Suit::Wan, Suit::Tong, Suit::Tiao];
}

/// Four winds: 东、南、西、北.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Wind {
    East,
    South,
    West,
    North,
}

impl Wind {
    pub const ALL: [Wind; 4] = [Wind::East, Wind::South, Wind::West, Wind::North];

    pub const fn next(self) -> Wind {
        match self {
            Wind::East => Wind::South,
            Wind::South => Wind::West,
            Wind::West => Wind::North,
            Wind::North => Wind::East,
        }
    }
}

/// Three dragons: 中、发、白.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Dragon {
    Red,
    Green,
    White,
}

impl Dragon {
    pub const ALL: [Dragon; 3] = [Dragon::Red, Dragon::Green, Dragon::White];

    pub const fn next(self) -> Dragon {
        match self {
            Dragon::White => Dragon::Green,
            Dragon::Green => Dragon::Red,
            Dragon::Red => Dragon::White,
        }
    }
}

/// Standard 8 flower/season tiles plus up to 8 extra indexed flowers (e.g. Vietnamese 16-flower set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Flower {
    Spring,
    Summer,
    Autumn,
    Winter,
    Plum,
    Orchid,
    Bamboo,
    Chrysanthemum,
    /// Extra flower indices `0..8` for 16-flower variants such as Vietnamese Mahjong.
    Extra(u8),
}

impl Flower {
    pub const STANDARD_EIGHT: [Flower; 8] = [
        Flower::Spring,
        Flower::Summer,
        Flower::Autumn,
        Flower::Winter,
        Flower::Plum,
        Flower::Orchid,
        Flower::Bamboo,
        Flower::Chrysanthemum,
    ];
}

/// Four animal bonus tiles used in Singapore Mahjong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Animal {
    Cat,
    Rat,
    Rooster,
    Centipede,
}

impl Animal {
    pub const ALL: [Animal; 4] = [Animal::Cat, Animal::Rat, Animal::Rooster, Animal::Centipede];
}

/// Joker substitution slot for variants with dedicated joker tiles (Vietnamese 8 jokers, Fly jokers, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JokerSlot {
    General,
    SuitRestricted(Suit),
    HonorRestricted,
    Specific(u8),
}

/// Canonical tile face type, preserving physical distinctions such as red fives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TileKind {
    Suited {
        suit: Suit,
        rank: u8,
        #[serde(default)]
        red: bool,
    },
    Wind(Wind),
    Dragon(Dragon),
    Flower(Flower),
    Animal(Animal),
    Joker(JokerSlot),
}

impl TileKind {
    pub const fn suited(suit: Suit, rank: u8) -> Self {
        Self::Suited {
            suit,
            rank,
            red: false,
        }
    }

    pub const fn red_five(suit: Suit) -> Self {
        Self::Suited {
            suit,
            rank: 5,
            red: true,
        }
    }

    /// Strip physical copy markers (such as `red: true`) when matching sequences/triplets.
    pub const fn base_kind(self) -> Self {
        match self {
            Self::Suited { suit, rank, .. } => Self::Suited {
                suit,
                rank,
                red: false,
            },
            other @ Self::Wind(_)
            | other @ Self::Dragon(_)
            | other @ Self::Flower(_)
            | other @ Self::Animal(_)
            | other @ Self::Joker(_) => other,
        }
    }

    pub const fn suit(self) -> Option<Suit> {
        match self {
            Self::Suited { suit, .. } => Some(suit),
            Self::Wind(_)
            | Self::Dragon(_)
            | Self::Flower(_)
            | Self::Animal(_)
            | Self::Joker(_) => None,
        }
    }

    pub const fn rank(self) -> Option<u8> {
        match self {
            Self::Suited { rank, .. } => Some(rank),
            Self::Wind(_)
            | Self::Dragon(_)
            | Self::Flower(_)
            | Self::Animal(_)
            | Self::Joker(_) => None,
        }
    }

    pub const fn is_red(self) -> bool {
        matches!(self, Self::Suited { red: true, .. })
    }

    pub const fn is_suited(self) -> bool {
        matches!(self, Self::Suited { .. })
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Suited { rank: 1 | 9, .. })
    }

    pub const fn is_simple(self) -> bool {
        matches!(self, Self::Suited { rank: 2..=8, .. })
    }

    pub const fn is_honor(self) -> bool {
        matches!(self, Self::Wind(_) | Self::Dragon(_))
    }

    pub const fn is_terminal_or_honor(self) -> bool {
        self.is_terminal() || self.is_honor()
    }

    pub const fn is_flower(self) -> bool {
        matches!(self, Self::Flower(_))
    }

    pub const fn is_animal(self) -> bool {
        matches!(self, Self::Animal(_))
    }

    pub const fn is_joker(self) -> bool {
        matches!(self, Self::Joker(_))
    }

    /// Returns true for inherently non-playable bonus tiles (flowers and animals).
    /// Rulesets can also set [`crate::BonusConfig::auto_replace`] for [`BonusRole::HonorAsBonus`] (福州麻将).
    pub const fn is_bonus(self) -> bool {
        self.is_flower() || self.is_animal()
    }

    /// Next tile in standard indicator cycle (1→2→...→9→1, E→S→W→N→E, White→Green→Red→White).
    pub const fn next_in_cycle(self) -> Option<TileKind> {
        match self {
            Self::Suited { suit, rank, .. } if rank >= 1 && rank <= 9 => {
                let next_rank = if rank == 9 { 1 } else { rank + 1 };
                Some(Self::Suited {
                    suit,
                    rank: next_rank,
                    red: false,
                })
            }
            Self::Wind(w) => Some(Self::Wind(w.next())),
            Self::Dragon(d) => Some(Self::Dragon(d.next())),
            Self::Suited { .. } | Self::Flower(_) | Self::Animal(_) | Self::Joker(_) => None,
        }
    }
}

/// Private physical tile identifier inside the engine and full replay records.
/// Never exposed to bots or seat views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PhysicalTileId(pub u16);

/// Seat-local opaque tile handle. Never reveals wall index or [`PhysicalTileId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeatTileId(pub u32);

/// One tile in a seat's view, pairing its opaque seat-local handle with its visible face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TileRef {
    pub handle: SeatTileId,
    pub kind: TileKind,
}

/// Identifier of an exposed or concealed meld within a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MeldId(pub u16);

/// Kind of meld or exposed bonus group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MeldKind {
    Chi,
    Pong,
    OpenKong,
    ConcealedKong,
    AddedKong,
    /// Single-tile special kong (e.g. 武汉 红中杠 / 发财杠 / 皮子杠).
    SpecialSingleKong,
    BonusExpose,
}

/// A committed meld owned by a seat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Meld {
    pub id: MeldId,
    pub kind: MeldKind,
    pub tiles: Vec<TileKind>,
    pub claimed_tile: Option<TileKind>,
    pub from: Option<SeatId>,
    pub concealed: bool,
}

/// Argument to `Action::Kong`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kong {
    /// Bare kong declaration (used when rules allow a punishable mistake with no valid target).
    Unspecified,
    Open([SeatTileId; 3]),
    Concealed([SeatTileId; 4]),
    Added(MeldId, SeatTileId),
    SpecialSingle(SeatTileId),
}

/// Role assigned to a tile kind by a ruleset (purely data-driven).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TileRole {
    Playable,
    BonusReplace,
    /// Optional extraction bonus (e.g. 日本三麻 北抜きドラ).
    OptionalExtract,
    Wildcard,
    SpecialSingleKong,
    IndicatorOnly,
}

/// Classification of bonus tiles for scoring and replacement.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BonusRole {
    Flower,
    /// Honors treated as bonus tiles (e.g. 福州麻将 28 honors + 8 flowers).
    HonorAsBonus,
    Animal,
    NukiDora,
    Custom(String),
}

/// Deterministic canonical map of tile counts by [`TileKind`].
///
/// Serializes as a sorted list of `(TileKind, u32)` pairs so JSON/JSONL round-trips cleanly
/// without requiring structured enum map keys.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TileCounts {
    inner: BTreeMap<TileKind, u32>,
}

impl TileCounts {
    pub fn new() -> Self {
        Self {
            inner: BTreeMap::new(),
        }
    }

    pub fn from_tiles(tiles: impl IntoIterator<Item = TileKind>) -> Self {
        let mut counts = Self::new();
        for tile in tiles {
            counts.add(tile, 1);
        }
        counts
    }

    pub fn add(&mut self, kind: TileKind, count: u32) {
        if count == 0 {
            return;
        }
        *self.inner.entry(kind).or_insert(0) += count;
    }

    /// Remove `count` copies of `kind`. Returns `false` without mutating if insufficient copies exist.
    pub fn remove(&mut self, kind: TileKind, count: u32) -> bool {
        if count == 0 {
            return true;
        }
        let Some(existing) = self.inner.get_mut(&kind) else {
            return false;
        };
        if *existing < count {
            return false;
        }
        *existing -= count;
        if *existing == 0 {
            self.inner.remove(&kind);
        }
        true
    }

    pub fn get(&self, kind: TileKind) -> u32 {
        self.inner.get(&kind).copied().unwrap_or(0)
    }

    pub fn total(&self) -> u32 {
        self.inner.values().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TileKind, u32)> + '_ {
        self.inner.iter().map(|(&k, &v)| (k, v))
    }

    pub fn as_map(&self) -> &BTreeMap<TileKind, u32> {
        &self.inner
    }
}

impl Serialize for TileCounts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries: Vec<(TileKind, u32)> = self.iter().collect();
        entries.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for TileCounts {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<(TileKind, u32)>::deserialize(deserializer)?;
        let mut counts = Self::new();
        // Bounding the aggregate also bounds every per-face sum, including duplicates.
        let mut total = 0u32;
        for (k, v) in entries {
            total = total
                .checked_add(v)
                .ok_or_else(|| serde::de::Error::custom("tile count overflow"))?;
            counts.add(k, v);
        }
        Ok(counts)
    }
}
