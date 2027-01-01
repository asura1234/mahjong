//! Concealed hand layout, arrangement edits, visibility modes, and observable movements.

use serde::{Deserialize, Serialize};

use crate::ids::SeatId;
use crate::tile::{SeatTileId, TileKind};

/// Automatic sorting plan configured per seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortPlan {
    Manual,
    OpeningOnly,
    Automatic,
    PolicyWithFallback,
}

/// Private origin of a committed layout edit (kept out of opponent observations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditOrigin {
    Automatic,
    Voluntary,
}

/// Ordered concealed hand layout (1 or 2 non-empty rows of seat-local tile handles).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HandLayout {
    pub rows: Vec<Vec<SeatTileId>>,
}

/// One atomic arrangement edit on a [`HandLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutEdit {
    /// Remove `tile` from its current slot and insert it at `gap` (`0..=target_row.len_after_removal`)
    /// in `row` (`0` or `1`, including an empty second row when currently 1 row with >= 2 tiles).
    Move { tile: SeatTileId, row: u8, gap: u8 },
    /// Split a single-row layout into two rows immediately after `after` (must be an interior gap).
    Split { after: SeatTileId },
    /// Merge a two-row layout into a single row in row order.
    Merge,
}

impl HandLayout {
    /// Enumerate all legal non-no-op [`LayoutEdit`]s from this layout.
    ///
    /// Rules (from `docs/engineering/game-engine.md#tile-arrangement`):
    /// - At most 2 rows; never produce a 3rd row.
    /// - `Move`: remove a tile and insert at any gap in row 0 or row 1 (including into an empty
    ///   second row when there is currently 1 row with at least 2 tiles), excluding no-ops.
    /// - `Split`: when there is 1 row of length >= 2, split at any interior gap (after index `0..len-1`).
    /// - `Merge`: when there are 2 rows, merge into 1 row in row order.
    pub fn edits(&self) -> Vec<LayoutEdit> {
        let mut out = Vec::new();
        let row_count = self.rows.len();
        if row_count == 0 || row_count > 2 {
            return out;
        }

        // Single-tile moves
        for (src_row_idx, src_row) in self.rows.iter().enumerate() {
            for (src_slot_idx, &tile) in src_row.iter().enumerate() {
                // Destination rows: existing rows, plus row 1 if currently 1 row with >= 2 tiles
                // (moving the sole tile of a 1-tile row into row 1 would drop the empty row 0 and be a no-op).
                let max_dst_row = if row_count == 1 && src_row.len() >= 2 {
                    2
                } else {
                    row_count
                };

                for row in (0_u8..2).take(max_dst_row) {
                    let dst_row_idx = usize::from(row);
                    let dst_len_after_removal = if dst_row_idx == src_row_idx {
                        src_row.len() - 1
                    } else {
                        self.rows.get(dst_row_idx).map_or(0, Vec::len)
                    };

                    // If moving the sole tile of a row into another existing row, that's valid unless
                    // it leaves the layout identical (e.g., merging a 1-tile row 1 to the end of row 0
                    // is already represented by Move; keep it as a valid Move, only skip exact no-ops).
                    // Preserve the u8 gap numbering even on oversized, deserialized rows.
                    for (slot, gap) in (0..=dst_len_after_removal).zip((0..=u8::MAX).cycle()) {
                        if dst_row_idx == src_row_idx && slot == src_slot_idx {
                            // No-op: tile returns to its exact original slot.
                            continue;
                        }
                        out.push(LayoutEdit::Move { tile, row, gap });
                    }
                }
            }
        }

        // Split (1 row -> 2 rows) at interior gaps
        if row_count == 1 && self.rows[0].len() >= 2 {
            for &tile in &self.rows[0][..self.rows[0].len() - 1] {
                out.push(LayoutEdit::Split { after: tile });
            }
        }

        // Merge (2 rows -> 1 row)
        if row_count == 2 {
            out.push(LayoutEdit::Merge);
        }

        out
    }

    /// Apply a [`LayoutEdit`] to a clone of this layout, returning `None` if invalid or a no-op.
    pub fn apply(&self, edit: LayoutEdit) -> Option<HandLayout> {
        let row_count = self.rows.len();
        if row_count == 0 || row_count > 2 {
            return None;
        }
        let mut next = self.rows.clone();
        match edit {
            LayoutEdit::Move { tile, row, gap } => {
                let dst_row = usize::from(row);
                let dst_gap = usize::from(gap);
                if dst_row >= 2 {
                    return None;
                }
                let (src_row, src_slot) = self.find_tile(tile)?;
                if dst_row > next.len() {
                    return None;
                }
                if dst_row == next.len() {
                    // Moving into an empty second row requires >= 2 tiles in row 0.
                    if next.len() != 1 || next[0].len() < 2 {
                        return None;
                    }
                    next.push(Vec::new());
                }
                next[src_row].remove(src_slot);
                if dst_gap > next[dst_row].len() {
                    return None;
                }
                next[dst_row].insert(dst_gap, tile);
                next.retain(|r| !r.is_empty());
                if next == self.rows {
                    return None;
                }
                Some(HandLayout { rows: next })
            }
            LayoutEdit::Split { after } => {
                if row_count != 1 || next[0].len() < 2 {
                    return None;
                }
                let pos = next[0].iter().position(|&t| t == after)?;
                if pos + 1 >= next[0].len() {
                    return None;
                }
                let second = next[0].split_off(pos + 1);
                next.push(second);
                Some(HandLayout { rows: next })
            }
            LayoutEdit::Merge => {
                if row_count != 2 {
                    return None;
                }
                let second = next.pop()?;
                next[0].extend(second);
                Some(HandLayout { rows: next })
            }
        }
    }

    pub fn find_tile(&self, tile: SeatTileId) -> Option<(usize, usize)> {
        for (r_idx, row) in self.rows.iter().enumerate() {
            if let Some(s_idx) = row.iter().position(|&t| t == tile) {
                return Some((r_idx, s_idx));
            }
        }
        None
    }

    pub fn tile_count(&self) -> usize {
        self.rows.iter().map(Vec::len).sum()
    }
}

/// Level of opponent arrangement evidence projected into observations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArrangementMode {
    Hidden,
    LayoutOnly,
    WithMoves,
}

/// One observable slot in an opponent's concealed hand (never carries private handles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisibleSlot {
    /// `Some(kind)` only when a rule explicitly reveals this tile (e.g., 卡五星 亮倒).
    pub revealed: Option<TileKind>,
}

/// Observable row/slot layout of an opponent's hand.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisibleLayout {
    pub rows: Vec<Vec<VisibleSlot>>,
}

/// Kind of observable tile movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MovementKind {
    Move,
    Split,
    Merge,
}

/// Observable arrangement movement (omits private handles, hidden faces, and edit origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisibleMovement {
    pub seat: SeatId,
    pub kind: MovementKind,
    pub from_row: Option<u8>,
    pub from_slot: Option<u8>,
    pub to_row: Option<u8>,
    pub to_slot: Option<u8>,
}

/// Projected arrangement view for an opponent seat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArrangementView {
    Hidden,
    LayoutOnly(VisibleLayout),
    WithMoves {
        layout: VisibleLayout,
        moves: Vec<VisibleMovement>,
    },
}
