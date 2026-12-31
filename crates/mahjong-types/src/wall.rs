//! Dice, wall-break procedures, dead-wall specs, indicators, post-win flips, and wall snapshots.

use serde::{Deserialize, Serialize};

use crate::tile::{PhysicalTileId, TileKind};

/// How dice rolls select the starting wall side relative to the dealer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SeatCountRule {
    /// Count `(dice_sum - 1) % seat_count` counter-clockwise from the dealer (standard Mahjong).
    FromDealerCounterClockwise,
    /// Count `(dice_sum - 1) % seat_count` clockwise from the dealer.
    FromDealerClockwise,
    /// Always break at a fixed seat offset from the dealer.
    FixedSeatOffset(u8),
}

/// How many stacks to skip from the right end of the selected wall side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackSkipRule {
    MinDie,
    MaxDie,
    Sum,
    SumModStacks,
    Fixed(u8),
}

/// Direction to walk around the wall when drawing ordinary tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawWalkDirection {
    Clockwise,
    CounterClockwise,
}

/// Order in which the two tiles of a stack are consumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackReadOrder {
    UpperThenLower,
    LowerThenUpper,
}

/// Policy for locating the initial wall break from dice rolls.
///
/// Example (Sichuan practice wall, `docs/product/rulesets.md`):
/// - 108 tiles arranged as 14/13/14/13 stacks (East/South/West/North).
/// - With a `4 + 3` roll (`sum = 7`), count 7 counter-clockwise from East → West,
///   skip `min(4, 3) = 3` stacks from West's right, and walk clockwise upper tile then lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WallBreakPolicy {
    SequentialFromIndex,
    #[serde(alias = "SichuanDice")]
    StandardDiceSum {
        seat_count_rule: SeatCountRule,
        skip_rule: StackSkipRule,
    },
    FixedBreak {
        seat_offset: u8,
        skip_stacks: u8,
    },
}

/// Dice configuration for opening wall break.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DiceSpec {
    pub num_dice: u8,
    pub sides: u8,
    pub rolls_per_hand: u8,
    pub break_policy: WallBreakPolicy,
}

/// Recorded dice roll outcome. Faces and total cannot change independently.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct DiceRoll {
    dice: Vec<u8>,
    sum: u16,
}

impl DiceRoll {
    /// For rolls generated from DiceSpec (at most 255 dice with 255 sides).
    pub fn new(dice: Vec<u8>) -> Self {
        Self::try_new(dice).expect("dice sum exceeds u16")
    }

    pub fn try_new(dice: Vec<u8>) -> Result<Self, &'static str> {
        let sum = dice
            .iter()
            .try_fold(0u16, |sum, &die| sum.checked_add(u16::from(die)))
            .ok_or("dice sum exceeds u16")?;
        Ok(Self { dice, sum })
    }

    pub fn dice(&self) -> &[u8] {
        &self.dice
    }
    pub fn sum(&self) -> u16 {
        self.sum
    }
}

impl<'de> Deserialize<'de> for DiceRoll {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Roll {
            dice: Vec<u8>,
            sum: u16,
        }
        let raw = Roll::deserialize(d)?;
        let roll = Self::try_new(raw.dice).map_err(serde::de::Error::custom)?;
        if raw.sum != roll.sum {
            return Err(serde::de::Error::custom("dice sum disagrees with faces"));
        }
        Ok(roll)
    }
}

/// Where replacement draws (杠后补牌 / 补花) are drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReplacementOrigin {
    /// Drawn from the same head end as ordinary draws (e.g. Sichuan practice wall).
    SameEndAsHead,
    /// Drawn from the tail of the live wall.
    WallTail,
    /// Drawn from the reserved dead wall (e.g. Riichi 岭上牌).
    DeadWallTail,
}

/// Reserved dead wall and indicator configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeadWallSpec {
    pub reserved_tiles: u16,
    pub dora_indicators: u8,
    pub ura_dora_indicators: u8,
    pub kan_dora_indicators: u8,
    pub shift_live_boundary_on_kan: bool,
    pub reveal_first_indicator: bool,
}

/// Post-win tile flip mechanic (e.g. 贵阳捉鸡, 湖南转转抓鸟, 惠州买马).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PostWinFlipRule {
    None,
    ShangJi,
    ShangXiaJi,
    ZhuaNiao,
    MaiMa,
}

/// Specification for flipping tiles after a win.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PostWinFlipSpec {
    pub label: String,
    pub count: u8,
    pub from_tail: bool,
    pub rule: PostWinFlipRule,
}

/// Indicator reveal mechanic (dora, dynamic wildcards, pi/laizi).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IndicatorSpec {
    None,
    Dora,
    /// Indicator determines wildcard as next tile in cycle (上海百搭, 杭州财神, 南昌精).
    WildcardNextRank {
        flower_fallback: Option<TileKind>,
    },
    FixedWildcard(TileKind),
    /// 武汉 七皮四赖: indicator defines both 皮 and 赖子.
    PiAndLaiZi,
}

/// Order in which opening flowers are replaced before the first discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OpeningFlowerPolicy {
    None,
    /// Hong Kong style: East replaces once, then South, West, North; repeat passes if new flowers drawn.
    RoundRobinFromDealer,
    /// Dealer replaces all opening flowers before South begins.
    DealerAllThenNext,
    Simultaneous,
}

/// What happens when the last drawable tile in the wall is a flower/bonus tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LastTileFlowerPolicy {
    ExhaustImmediately,
    AllowDeclareOrDiscardThenExhaust,
    ForbidReplace,
}

/// Whether each seat deals and draws from its own reversed wall segment.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DealOrder {
    #[default]
    SharedHead,
    PrivateReverseSegments,
}

/// Complete declarative wall and draw procedure for a ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct WallProcedure {
    pub deal_order: DealOrder,
    pub seat_stacks: Vec<u8>,
    pub dice: DiceSpec,
    pub draw_direction: DrawWalkDirection,
    pub stack_order: StackReadOrder,
    pub replacement_origin: ReplacementOrigin,
    pub dead_wall: DeadWallSpec,
    pub indicators: Vec<IndicatorSpec>,
    pub post_win_flips: Vec<PostWinFlipSpec>,
    pub opening_flower_policy: OpeningFlowerPolicy,
    pub allow_discard_unreplaced_flower: bool,
    pub last_tile_flower_policy: LastTileFlowerPolicy,
    pub reveal_wall_break_seed_in_full_record: bool,
}

impl<'de> Deserialize<'de> for WallProcedure {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Only an omitted field is legacy. An explicit null is still invalid.
        fn present_order<'de, D: serde::Deserializer<'de>>(
            d: D,
        ) -> Result<Option<DealOrder>, D::Error> {
            DealOrder::deserialize(d).map(Some)
        }

        #[derive(Deserialize)]
        struct SavedWall {
            #[serde(default, deserialize_with = "present_order")]
            deal_order: Option<DealOrder>,
            seat_stacks: Vec<u8>,
            dice: DiceSpec,
            draw_direction: DrawWalkDirection,
            stack_order: StackReadOrder,
            replacement_origin: ReplacementOrigin,
            dead_wall: DeadWallSpec,
            indicators: Vec<IndicatorSpec>,
            post_win_flips: Vec<PostWinFlipSpec>,
            opening_flower_policy: OpeningFlowerPolicy,
            allow_discard_unreplaced_flower: bool,
            last_tile_flower_policy: LastTileFlowerPolicy,
            reveal_wall_break_seed_in_full_record: bool,
        }

        let saved = SavedWall::deserialize(d)?;
        let mut wall = Self {
            deal_order: saved.deal_order.unwrap_or_default(),
            seat_stacks: saved.seat_stacks,
            dice: saved.dice,
            draw_direction: saved.draw_direction,
            stack_order: saved.stack_order,
            replacement_origin: saved.replacement_origin,
            dead_wall: saved.dead_wall,
            indicators: saved.indicators,
            post_win_flips: saved.post_win_flips,
            opening_flower_policy: saved.opening_flower_policy,
            allow_discard_unreplaced_flower: saved.allow_discard_unreplaced_flower,
            last_tile_flower_policy: saved.last_tile_flower_policy,
            reveal_wall_break_seed_in_full_record: saved.reveal_wall_break_seed_in_full_record,
        };
        if saved.deal_order.is_none() {
            // The v1 Botzone preset was the only private wall. Match its full
            // definition in both setup and SetWallProcedure in stored rules.
            let mut botzone = Self::standard_136();
            botzone.dice.num_dice = 0;
            botzone.dice.rolls_per_hand = 0;
            botzone.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
            botzone.replacement_origin = ReplacementOrigin::SameEndAsHead;
            if wall == botzone {
                wall.deal_order = DealOrder::PrivateReverseSegments;
            }
        }
        Ok(wall)
    }
}

impl WallProcedure {
    /// Sichuan 108-tile practice wall (14/13/14/13 stacks, 2d6 break, clockwise upper-then-lower,
    /// replacements from the same end as head).
    pub fn sichuan_practice() -> Self {
        Self {
            deal_order: DealOrder::SharedHead,
            seat_stacks: vec![14, 13, 14, 13],
            dice: DiceSpec {
                num_dice: 2,
                sides: 6,
                rolls_per_hand: 1,
                break_policy: WallBreakPolicy::StandardDiceSum {
                    seat_count_rule: SeatCountRule::FromDealerCounterClockwise,
                    skip_rule: StackSkipRule::MinDie,
                },
            },
            draw_direction: DrawWalkDirection::Clockwise,
            stack_order: StackReadOrder::UpperThenLower,
            replacement_origin: ReplacementOrigin::SameEndAsHead,
            dead_wall: DeadWallSpec::default(),
            indicators: Vec::new(),
            post_win_flips: Vec::new(),
            opening_flower_policy: OpeningFlowerPolicy::None,
            allow_discard_unreplaced_flower: false,
            last_tile_flower_policy: LastTileFlowerPolicy::ExhaustImmediately,
            reveal_wall_break_seed_in_full_record: true,
        }
    }

    /// Standard 136-tile wall (17 stacks per side, tail replacements, no dead wall).
    pub fn standard_136() -> Self {
        Self {
            deal_order: DealOrder::SharedHead,
            seat_stacks: vec![17, 17, 17, 17],
            dice: DiceSpec {
                num_dice: 2,
                sides: 6,
                rolls_per_hand: 1,
                break_policy: WallBreakPolicy::StandardDiceSum {
                    seat_count_rule: SeatCountRule::FromDealerCounterClockwise,
                    skip_rule: StackSkipRule::Sum,
                },
            },
            draw_direction: DrawWalkDirection::Clockwise,
            stack_order: StackReadOrder::UpperThenLower,
            replacement_origin: ReplacementOrigin::WallTail,
            dead_wall: DeadWallSpec::default(),
            indicators: Vec::new(),
            post_win_flips: Vec::new(),
            opening_flower_policy: OpeningFlowerPolicy::None,
            allow_discard_unreplaced_flower: false,
            last_tile_flower_policy: LastTileFlowerPolicy::ExhaustImmediately,
            reveal_wall_break_seed_in_full_record: true,
        }
    }

    /// Standard 144-tile wall with 8 flowers (18 stacks per side, round-robin opening flowers).
    pub fn standard_144() -> Self {
        Self {
            deal_order: DealOrder::SharedHead,
            seat_stacks: vec![18, 18, 18, 18],
            dice: DiceSpec {
                num_dice: 2,
                sides: 6,
                rolls_per_hand: 1,
                break_policy: WallBreakPolicy::StandardDiceSum {
                    seat_count_rule: SeatCountRule::FromDealerCounterClockwise,
                    skip_rule: StackSkipRule::Sum,
                },
            },
            draw_direction: DrawWalkDirection::Clockwise,
            stack_order: StackReadOrder::UpperThenLower,
            replacement_origin: ReplacementOrigin::WallTail,
            dead_wall: DeadWallSpec::default(),
            indicators: Vec::new(),
            post_win_flips: Vec::new(),
            opening_flower_policy: OpeningFlowerPolicy::RoundRobinFromDealer,
            allow_discard_unreplaced_flower: true,
            last_tile_flower_policy: LastTileFlowerPolicy::AllowDeclareOrDiscardThenExhaust,
            reveal_wall_break_seed_in_full_record: true,
        }
    }

    /// WRC 136-tile Riichi wall (14-tile dead wall, dora + kan-dora + ura-dora, live boundary shifts on kan).
    pub fn riichi_wrc_136() -> Self {
        Self {
            deal_order: DealOrder::SharedHead,
            seat_stacks: vec![17, 17, 17, 17],
            dice: DiceSpec {
                num_dice: 2,
                sides: 6,
                rolls_per_hand: 1,
                break_policy: WallBreakPolicy::StandardDiceSum {
                    seat_count_rule: SeatCountRule::FromDealerCounterClockwise,
                    skip_rule: StackSkipRule::Sum,
                },
            },
            draw_direction: DrawWalkDirection::Clockwise,
            stack_order: StackReadOrder::UpperThenLower,
            replacement_origin: ReplacementOrigin::DeadWallTail,
            dead_wall: DeadWallSpec {
                reserved_tiles: 14,
                dora_indicators: 1,
                ura_dora_indicators: 1,
                kan_dora_indicators: 4,
                shift_live_boundary_on_kan: true,
                reveal_first_indicator: true,
            },
            indicators: vec![IndicatorSpec::Dora],
            post_win_flips: Vec::new(),
            opening_flower_policy: OpeningFlowerPolicy::None,
            allow_discard_unreplaced_flower: false,
            last_tile_flower_policy: LastTileFlowerPolicy::ExhaustImmediately,
            reveal_wall_break_seed_in_full_record: true,
        }
    }
}

/// Exact consumption cursor over the fixed wall for snapshots and replay.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WallCursor {
    pub head: usize,
    pub tail: usize,
    pub dead_wall_start: usize,
    pub dead_wall_end: usize,
    pub live_remaining: u16,
    pub replacements_drawn: u16,
}

/// Complete private wall state preserved in full records and snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WallStateSnapshot {
    pub wall_order: Vec<(PhysicalTileId, TileKind)>,
    pub dice_rolls: Vec<DiceRoll>,
    pub break_index: usize,
    /// Original draw index of a buried marker rotated into the final slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_slot: Option<usize>,
    pub cursor: WallCursor,
    pub revealed_indicators: Vec<(PhysicalTileId, TileKind)>,
    #[serde(default)]
    pub revealed_ura_dora: Vec<(PhysicalTileId, TileKind)>,
    pub post_win_flips: Vec<(PhysicalTileId, TileKind)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::Suit;

    #[test]
    fn only_a_missing_order_on_the_legacy_botzone_wall_selects_private_segments() {
        let mut saved = serde_json::to_value(WallProcedure::standard_136()).unwrap();
        saved["dice"] = serde_json::json!({
            "num_dice": 0, "sides": 6, "rolls_per_hand": 0, "break_policy": "SequentialFromIndex"
        });
        saved["replacement_origin"] = "SameEndAsHead".into();
        let decode = |json| {
            serde_json::from_value::<WallProcedure>(json)
                .unwrap()
                .deal_order
        };
        assert_eq!(decode(saved.clone()), DealOrder::SharedHead);
        saved["deal_order"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<WallProcedure>(saved.clone()).is_err());
        saved.as_object_mut().unwrap().remove("deal_order");
        assert_eq!(decode(saved.clone()), DealOrder::PrivateReverseSegments);
        saved["replacement_origin"] = "WallTail".into();
        assert_eq!(decode(saved), DealOrder::SharedHead);
    }

    #[test]
    fn wall_state_snapshot_defaults_revealed_ura_dora() {
        let json = r#"{
            "wall_order": [],
            "dice_rolls": [],
            "break_index": 0,
            "cursor": {
                "head": 0,
                "tail": 0,
                "dead_wall_start": 0,
                "dead_wall_end": 0,
                "live_remaining": 0,
                "replacements_drawn": 0
            },
            "revealed_indicators": [],
            "post_win_flips": []
        }"#;
        let snapshot: WallStateSnapshot = serde_json::from_str(json).expect("deserialize snapshot");
        assert!(snapshot.revealed_ura_dora.is_empty());

        let mut with_ura = snapshot;
        with_ura.revealed_ura_dora.push((
            PhysicalTileId(7),
            TileKind::Suited {
                suit: Suit::Wan,
                rank: 1,
                red: false,
            },
        ));
        let encoded = serde_json::to_string(&with_ura).expect("serialize snapshot");
        let decoded: WallStateSnapshot = serde_json::from_str(&encoded).expect("round-trip");
        assert_eq!(decoded.revealed_ura_dora, with_ura.revealed_ura_dora);
    }
}
