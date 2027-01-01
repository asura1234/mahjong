//! Hand layout validation, voluntary/automatic layout edits, observable movement projection,
//! and deterministic seat-local sorting (`SortPlan`).

use std::collections::{BTreeMap, BTreeSet};

use mahjong_types::{
    Animal, Dragon, EngineError, Flower, HandLayout, JokerSlot, LayoutEdit, MovementKind, SeatId,
    SeatTileId, Suit, TileKind, TileRef, VisibleMovement, Wind,
};

/// Validate that `layout` obeys all engine invariants against `expected_handles`:
/// - At most 2 rows.
/// - Every row is non-empty (except when `expected_handles` is empty, where `[]` or `[[]]` is valid).
/// - Every handle in `expected_handles` appears in `layout` **exactly once** (no missing, duplicate,
///   or foreign handles).
pub(crate) fn validate_layout(
    layout: &HandLayout,
    expected_handles: &[SeatTileId],
) -> Result<(), EngineError> {
    if layout.rows.len() > 2 {
        return Err(EngineError::InvalidArgument);
    }

    if expected_handles.is_empty() {
        let all_empty = layout.rows.iter().all(Vec::is_empty);
        if all_empty && layout.rows.len() <= 1 {
            return Ok(());
        }
        return Err(EngineError::InvalidArgument);
    }

    if layout.rows.is_empty() || layout.rows.iter().any(Vec::is_empty) {
        return Err(EngineError::InvalidArgument);
    }

    let expected_set: BTreeSet<SeatTileId> = expected_handles.iter().copied().collect();
    if expected_set.len() != expected_handles.len() {
        // Duplicate in expected handles itself is invalid.
        return Err(EngineError::InvalidArgument);
    }

    let mut seen = BTreeSet::new();
    for row in &layout.rows {
        for &handle in row {
            if !expected_set.contains(&handle) || !seen.insert(handle) {
                return Err(EngineError::InvalidArgument);
            }
        }
    }

    if seen.len() != expected_set.len() {
        return Err(EngineError::InvalidArgument);
    }

    Ok(())
}

/// Validate and atomically apply `edit` to `layout`.
///
/// Rejects no-ops, a 3rd row, invalid gaps, and foreign handles with `Err(EngineError::InvalidArgument)`
/// without mutating `layout`.
pub(crate) fn apply_edit(
    layout: &mut HandLayout,
    edit: &LayoutEdit,
    expected_handles: &[SeatTileId],
) -> Result<(), EngineError> {
    validate_layout(layout, expected_handles)?;
    let next = layout.apply(*edit).ok_or(EngineError::InvalidArgument)?;
    validate_layout(&next, expected_handles)?;
    *layout = next;
    Ok(())
}

// Layout and discard events have always stored the low byte of each coordinate.
pub(crate) fn layout_index(index: usize) -> u8 {
    index.to_le_bytes()[0]
}

/// Project a committed [`LayoutEdit`] into an opponent-observable [`VisibleMovement`]
/// (strips private tile handles, hidden faces, and edit origin).
pub(crate) fn describe_visible_movement(
    seat: SeatId,
    before: &HandLayout,
    edit: &LayoutEdit,
) -> Option<VisibleMovement> {
    let next = before.apply(*edit)?;
    match *edit {
        LayoutEdit::Move { tile, .. } => {
            let (from_row, from_slot) = before.find_tile(tile)?;
            let (to_row, to_slot) = next.find_tile(tile)?;
            Some(VisibleMovement {
                seat,
                kind: MovementKind::Move,
                from_row: Some(layout_index(from_row)),
                from_slot: Some(layout_index(from_slot)),
                to_row: Some(layout_index(to_row)),
                to_slot: Some(layout_index(to_slot)),
            })
        }
        LayoutEdit::Split { after } => {
            let (from_row, from_slot) = before.find_tile(after)?;
            Some(VisibleMovement {
                seat,
                kind: MovementKind::Split,
                from_row: Some(layout_index(from_row)),
                from_slot: Some(layout_index(from_slot)),
                to_row: Some(1),
                to_slot: Some(0),
            })
        }
        LayoutEdit::Merge => Some(VisibleMovement {
            seat,
            kind: MovementKind::Merge,
            from_row: Some(1),
            from_slot: Some(0),
            to_row: Some(0),
            to_slot: before.rows.first().map(|r| layout_index(r.len())),
        }),
    }
}

/// Deterministic opening sorter (`SortPlan::OpeningOnly`, `Automatic`, `PolicyWithFallback`).
///
/// Rules (from `docs/engineering/game-engine.md#runner-and-bot-interface`):
/// - Deals into one row.
/// - Preserves the **first-seen order** of suit/honor/bonus groups (never imposes a universal
///   万/条/筒 order).
/// - Sorts tiles by rank/order within each group, keeping equal copies stable.
pub(crate) fn sort_opening(hand: &[TileRef]) -> HandLayout {
    if hand.is_empty() {
        return HandLayout { rows: Vec::new() };
    }

    let mut group_order: Vec<TileGroup> = Vec::new();
    let mut buckets: BTreeMap<TileGroup, Vec<(usize, TileRef)>> = BTreeMap::new();

    for (idx, &tile) in hand.iter().enumerate() {
        let group = tile_group(tile.kind);
        if !buckets.contains_key(&group) {
            group_order.push(group);
        }
        buckets.entry(group).or_default().push((idx, tile));
    }

    let mut row = Vec::with_capacity(hand.len());
    for group in group_order {
        if let Some(mut items) = buckets.remove(&group) {
            // Stable sort by intra-group key, breaking ties by original index.
            items.sort_by_key(|&(orig_idx, tile)| (intra_group_key(tile.kind), orig_idx));
            row.extend(items.into_iter().map(|(_, tile)| tile.handle));
        }
    }

    HandLayout { rows: vec![row] }
}

/// Insert a retained, misplaced draw into `layout` using one atomic [`LayoutEdit::Move`],
/// preserving the existing first-seen order of suit blocks and keeping unaffected groups in place.
///
/// Returns `Some(edit)` if `layout` was updated, or `None` if `drawn` is already in place
/// (skipping unchanged layouts) or not present.
pub(crate) fn insert_retained_draw(
    layout: &mut HandLayout,
    hand: &[TileRef],
    drawn: SeatTileId,
) -> Option<LayoutEdit> {
    if hand.len() <= 1 {
        return None;
    }

    let kind_by_handle: BTreeMap<SeatTileId, TileKind> =
        hand.iter().map(|t| (t.handle, t.kind)).collect();
    let drawn_kind = *kind_by_handle.get(&drawn)?;
    let (src_row, src_slot) = layout.find_tile(drawn)?;

    // Build post-removal view of rows (matching LayoutEdit::Move gap semantics).
    let mut remaining_rows = layout.rows.clone();
    remaining_rows[src_row].remove(src_slot);

    let drawn_group = tile_group(drawn_kind);
    let drawn_key = intra_group_key(drawn_kind);

    let (dst_row, dst_gap) =
        find_insertion_slot(&remaining_rows, &kind_by_handle, drawn_group, drawn_key);

    let edit = LayoutEdit::Move {
        tile: drawn,
        row: layout_index(dst_row),
        gap: layout_index(dst_gap),
    };

    let next = layout.apply(edit)?;
    *layout = next;
    Some(edit)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum TileGroup {
    Suited(Suit),
    Winds,
    Dragons,
    Flowers,
    Animals,
    Jokers,
}

impl TileGroup {
    const fn is_suited(self) -> bool {
        matches!(self, TileGroup::Suited(_))
    }

    /// Deterministic ordering rank among non-suited groups when inserting a new group.
    const fn non_suited_rank(self) -> u8 {
        match self {
            TileGroup::Suited(_) => 0,
            TileGroup::Winds => 1,
            TileGroup::Dragons => 2,
            TileGroup::Flowers => 3,
            TileGroup::Animals => 4,
            TileGroup::Jokers => 5,
        }
    }
}

fn tile_group(kind: TileKind) -> TileGroup {
    match kind {
        TileKind::Suited { suit, .. } => TileGroup::Suited(suit),
        TileKind::Wind(_) => TileGroup::Winds,
        TileKind::Dragon(_) => TileGroup::Dragons,
        TileKind::Flower(_) => TileGroup::Flowers,
        TileKind::Animal(_) => TileGroup::Animals,
        TileKind::Joker(_) => TileGroup::Jokers,
    }
}

fn intra_group_key(kind: TileKind) -> (u8, u8) {
    match kind {
        TileKind::Suited { rank, red, .. } => (rank, u8::from(red)),
        TileKind::Wind(w) => (
            match w {
                Wind::East => 0,
                Wind::South => 1,
                Wind::West => 2,
                Wind::North => 3,
            },
            0,
        ),
        TileKind::Dragon(d) => (
            match d {
                Dragon::Red => 0,
                Dragon::Green => 1,
                Dragon::White => 2,
            },
            0,
        ),
        TileKind::Flower(f) => (
            match f {
                Flower::Spring => 0,
                Flower::Summer => 1,
                Flower::Autumn => 2,
                Flower::Winter => 3,
                Flower::Plum => 4,
                Flower::Orchid => 5,
                Flower::Bamboo => 6,
                Flower::Chrysanthemum => 7,
                Flower::Extra(i) => return (8, i),
            },
            0,
        ),
        TileKind::Animal(a) => (
            match a {
                Animal::Cat => 0,
                Animal::Rat => 1,
                Animal::Rooster => 2,
                Animal::Centipede => 3,
            },
            0,
        ),
        TileKind::Joker(j) => match j {
            JokerSlot::General => (0, 0),
            JokerSlot::SuitRestricted(Suit::Wan) => (1, 0),
            JokerSlot::SuitRestricted(Suit::Tong) => (1, 1),
            JokerSlot::SuitRestricted(Suit::Tiao) => (1, 2),
            JokerSlot::HonorRestricted => (2, 0),
            JokerSlot::Specific(i) => (3, i),
        },
    }
}

fn find_insertion_slot(
    remaining_rows: &[Vec<SeatTileId>],
    kind_by_handle: &BTreeMap<SeatTileId, TileKind>,
    drawn_group: TileGroup,
    drawn_key: (u8, u8),
) -> (usize, usize) {
    // Case 1: Group already exists in the remaining hand.
    // Find the first occurrence of `drawn_group` and insert by rank within its block
    // (keeping equal copies stable by inserting after equal keys).
    let mut block_end = None;
    for (row, handles) in remaining_rows.iter().enumerate() {
        for (slot, handle) in handles.iter().enumerate() {
            let kind = kind_by_handle[handle];
            if tile_group(kind) == drawn_group {
                if intra_group_key(kind) > drawn_key {
                    return (row, slot);
                }
                block_end = Some((row, slot + 1));
            } else if let Some(end) = block_end {
                return end;
            }
        }
    }
    if let Some(end) = block_end {
        return end;
    }

    // Case 2: New group not yet present in the remaining hand.
    if drawn_group.is_suited() {
        // Place immediately after the last suited tile in the layout; if none, before non-suited tiles.
        let mut last_suited: Option<(usize, usize)> = None;
        for (r_idx, row) in remaining_rows.iter().enumerate() {
            for (s_idx, &h) in row.iter().enumerate() {
                if let Some(&k) = kind_by_handle.get(&h) {
                    if tile_group(k).is_suited() {
                        last_suited = Some((r_idx, s_idx + 1));
                    }
                }
            }
        }
        if let Some(pos) = last_suited {
            return pos;
        }
        return (0, 0);
    }

    // Insert before the first higher-ranked non-suited group. Existing
    // groups retain first-seen order, so a suit may follow that group.
    let target_rank = drawn_group.non_suited_rank();
    for (r_idx, row) in remaining_rows.iter().enumerate() {
        for (s_idx, &h) in row.iter().enumerate() {
            if let Some(&k) = kind_by_handle.get(&h) {
                let g = tile_group(k);
                if !g.is_suited() && g.non_suited_rank() > target_rank {
                    return (r_idx, s_idx);
                }
            }
        }
    }

    // Otherwise append to the end of the last non-empty row (or row 0).
    remaining_rows
        .iter()
        .enumerate()
        .rev()
        .find(|(_, row)| !row.is_empty())
        .map_or((0, 0), |(i, row)| (i, row.len()))
}

/// Plan automatic sorting edits for `seat` according to `plan` without mutating `seat`.
pub(crate) fn plan_auto_sort_edits(
    plan: mahjong_types::SortPlan,
    edited: bool,
    seat: &mahjong_types::SeatSnapshot,
    retained: Option<SeatTileId>,
) -> Vec<LayoutEdit> {
    if plan == mahjong_types::SortPlan::Manual {
        return Vec::new();
    }
    let refs: Vec<TileRef> = seat
        .hand
        .iter()
        .map(|&(_, handle, kind)| TileRef { handle, kind })
        .collect();
    if let Some(h) = retained {
        if plan != mahjong_types::SortPlan::OpeningOnly && !edited {
            return insert_retained_draw(&mut seat.layout.clone(), &refs, h)
                .into_iter()
                .collect();
        }
        return Vec::new();
    }
    let mut edits = Vec::new();
    let mut layout = seat.layout.clone();
    let target = sort_opening(&refs);
    if layout.rows.len() > 1 {
        if let Some(next) = layout.apply(LayoutEdit::Merge) {
            layout = next;
            edits.push(LayoutEdit::Merge);
        }
    }
    for (i, tile) in target.rows.into_iter().flatten().enumerate() {
        if layout.rows.first().and_then(|r| r.get(i)) != Some(&tile) {
            let mv = LayoutEdit::Move {
                tile,
                row: 0,
                gap: layout_index(i),
            };
            if let Some(next) = layout.apply(mv) {
                layout = next;
                edits.push(mv);
            }
        }
    }
    edits
}

/// Initialize dealer's `drawn` handle if absent and plan a [`LayoutEdit::Move`] placing `drawn`
/// at the trailing slot of the lower row (`rows.last()`), returning `None` when already trailing.
///
/// The caller must commit any returned edit through `Game::edit` so validation, `layout_revision`,
/// and `EventKind::Arranged` stay synchronized.
pub(crate) fn plan_pin_drawn_trailing(
    is_dealer: bool,
    seat: &mut mahjong_types::SeatSnapshot,
) -> Option<LayoutEdit> {
    if is_dealer && seat.drawn.is_none() {
        seat.drawn = seat.hand.last().map(|t| t.1);
    }
    let target = seat.drawn?;
    let (from_row, from_slot) = seat.layout.find_tile(target)?;
    let last_row = seat.layout.rows.len().checked_sub(1)?;
    let last_len = seat.layout.rows.get(last_row)?.len();
    if from_row == last_row && from_slot + 1 == last_len {
        return None;
    }
    let gap = if from_row == last_row {
        last_len.checked_sub(1)?
    } else {
        last_len
    };
    Some(LayoutEdit::Move {
        tile: target,
        row: layout_index(last_row),
        gap: layout_index(gap),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tref(id: u32, kind: TileKind) -> TileRef {
        TileRef {
            handle: SeatTileId(id),
            kind,
        }
    }

    #[test]
    fn layout_edits_move_split_merge_and_rejections() {
        let handles = vec![SeatTileId(1), SeatTileId(2), SeatTileId(3), SeatTileId(4)];
        let mut layout = HandLayout {
            rows: vec![handles.clone()],
        };
        validate_layout(&layout, &handles).unwrap();

        // Move tile 4 to gap 1 in row 0 -> [1, 4, 2, 3]
        apply_edit(
            &mut layout,
            &LayoutEdit::Move {
                tile: SeatTileId(4),
                row: 0,
                gap: 1,
            },
            &handles,
        )
        .unwrap();
        assert_eq!(
            layout.rows,
            vec![vec![
                SeatTileId(1),
                SeatTileId(4),
                SeatTileId(2),
                SeatTileId(3)
            ]]
        );

        // No-op move (tile 4 back to gap 1) is rejected without mutating layout.
        let before = layout.clone();
        assert_eq!(
            apply_edit(
                &mut layout,
                &LayoutEdit::Move {
                    tile: SeatTileId(4),
                    row: 0,
                    gap: 1,
                },
                &handles,
            ),
            Err(EngineError::InvalidArgument)
        );
        assert_eq!(layout, before);

        // Foreign handle rejected.
        assert_eq!(
            apply_edit(
                &mut layout,
                &LayoutEdit::Move {
                    tile: SeatTileId(99),
                    row: 0,
                    gap: 0,
                },
                &handles,
            ),
            Err(EngineError::InvalidArgument)
        );
        assert_eq!(layout, before);

        // 3rd row (row index 2) rejected.
        assert_eq!(
            apply_edit(
                &mut layout,
                &LayoutEdit::Move {
                    tile: SeatTileId(1),
                    row: 2,
                    gap: 0,
                },
                &handles,
            ),
            Err(EngineError::InvalidArgument)
        );
        assert_eq!(layout, before);

        // Split after tile 4 -> [[1, 4], [2, 3]]
        apply_edit(
            &mut layout,
            &LayoutEdit::Split {
                after: SeatTileId(4),
            },
            &handles,
        )
        .unwrap();
        assert_eq!(
            layout.rows,
            vec![
                vec![SeatTileId(1), SeatTileId(4)],
                vec![SeatTileId(2), SeatTileId(3)]
            ]
        );

        // Splitting when already 2 rows is rejected.
        assert_eq!(
            apply_edit(
                &mut layout,
                &LayoutEdit::Split {
                    after: SeatTileId(1),
                },
                &handles,
            ),
            Err(EngineError::InvalidArgument)
        );

        // Merge back to 1 row -> [[1, 4, 2, 3]]
        apply_edit(&mut layout, &LayoutEdit::Merge, &handles).unwrap();
        assert_eq!(
            layout.rows,
            vec![vec![
                SeatTileId(1),
                SeatTileId(4),
                SeatTileId(2),
                SeatTileId(3)
            ]]
        );

        // Move into empty second row -> [[1, 4, 2], [3]]
        apply_edit(
            &mut layout,
            &LayoutEdit::Move {
                tile: SeatTileId(3),
                row: 1,
                gap: 0,
            },
            &handles,
        )
        .unwrap();
        assert_eq!(
            layout.rows,
            vec![
                vec![SeatTileId(1), SeatTileId(4), SeatTileId(2)],
                vec![SeatTileId(3)]
            ]
        );
    }

    #[test]
    fn sort_opening_preserves_first_seen_suit_order_and_stability() {
        // First-seen order: 筒, 万, 条 (NOT universal 万/条/筒!)
        let hand = vec![
            tref(1, TileKind::suited(Suit::Tong, 5)),
            tref(2, TileKind::suited(Suit::Wan, 7)),
            tref(3, TileKind::suited(Suit::Tiao, 4)),
            tref(4, TileKind::suited(Suit::Tong, 2)),
            tref(5, TileKind::suited(Suit::Wan, 2)),
            tref(6, TileKind::suited(Suit::Tong, 5)), // duplicate copy of 5p
        ];

        let layout = sort_opening(&hand);
        assert_eq!(
            layout.rows,
            vec![vec![
                SeatTileId(4), // 2p
                SeatTileId(1), // 5p (first copy stays before second copy)
                SeatTileId(6), // 5p (second copy)
                SeatTileId(5), // 2m
                SeatTileId(2), // 7m
                SeatTileId(3), // 4s
            ]]
        );
    }

    #[test]
    fn insert_retained_draw_keeps_suit_block_order_and_skips_noops() {
        // Existing layout: 筒 (2p, 5p), 万 (2m, 7m), 条 (4s), plus new draw 五万 at right.
        let hand = vec![
            tref(1, TileKind::suited(Suit::Tong, 2)),
            tref(2, TileKind::suited(Suit::Tong, 5)),
            tref(3, TileKind::suited(Suit::Wan, 2)),
            tref(4, TileKind::suited(Suit::Wan, 7)),
            tref(5, TileKind::suited(Suit::Tiao, 4)),
            tref(6, TileKind::suited(Suit::Wan, 5)), // newly drawn 五万
        ];
        let mut layout = HandLayout {
            rows: vec![vec![
                SeatTileId(1),
                SeatTileId(2),
                SeatTileId(3),
                SeatTileId(4),
                SeatTileId(5),
                SeatTileId(6),
            ]],
        };

        let edit = insert_retained_draw(&mut layout, &hand, SeatTileId(6));
        assert_eq!(
            edit,
            Some(LayoutEdit::Move {
                tile: SeatTileId(6),
                row: 0,
                gap: 3,
            })
        );
        // Layout stays 筒、万、条 with 五万 inserted between 二万 and 七万.
        assert_eq!(
            layout.rows,
            vec![vec![
                SeatTileId(1), // 2p
                SeatTileId(2), // 5p
                SeatTileId(3), // 2m
                SeatTileId(6), // 5m
                SeatTileId(4), // 7m
                SeatTileId(5), // 4s
            ]]
        );

        // Calling again on already-placed tile skips unchanged layout.
        assert_eq!(
            insert_retained_draw(&mut layout, &hand, SeatTileId(6)),
            None
        );
    }
    #[test]
    fn insert_retained_draw_appends_new_non_suited_group_to_last_non_empty_row() {
        // 2-row hand after discarding the other tile in row 1, leaving the newly drawn East Wind
        // as the sole tile in row 1: [[2p, 5p], [East]].
        let hand = vec![
            tref(1, TileKind::suited(Suit::Tong, 2)),
            tref(2, TileKind::suited(Suit::Tong, 5)),
            tref(3, TileKind::Wind(Wind::East)),
        ];
        let mut layout = HandLayout {
            rows: vec![vec![SeatTileId(1), SeatTileId(2)], vec![SeatTileId(3)]],
        };

        let edit = insert_retained_draw(&mut layout, &hand, SeatTileId(3));

        assert_eq!(
        edit,
        Some(LayoutEdit::Move {
            tile: SeatTileId(3),
            row: 0,
            gap: 2,
        }),
        "new non-suited tile stranded alone in row 1 should append to the last non-empty row (row 0, gap 2)"
    );
        assert_eq!(
            layout.rows,
            vec![vec![SeatTileId(1), SeatTileId(2), SeatTileId(3)]]
        );
    }

    #[test]
    fn describe_visible_movement_rejects_invalid_and_noop_edits() {
        let single_row = HandLayout {
            rows: vec![vec![SeatTileId(1), SeatTileId(2)]],
        };

        // Merging a 1-row layout is illegal (before.apply(Merge) == None).
        assert_eq!(
            describe_visible_movement(SeatId::EAST, &single_row, &LayoutEdit::Merge),
            None,
            "Merge on a 1-row layout must not fabricate a VisibleMovement from row 1"
        );

        // Splitting after the last tile is illegal.
        assert_eq!(
            describe_visible_movement(
                SeatId::EAST,
                &single_row,
                &LayoutEdit::Split {
                    after: SeatTileId(2),
                },
            ),
            None,
            "Split after trailing tile must return None"
        );

        // No-op move is illegal.
        assert_eq!(
            describe_visible_movement(
                SeatId::EAST,
                &single_row,
                &LayoutEdit::Move {
                    tile: SeatTileId(1),
                    row: 0,
                    gap: 0,
                },
            ),
            None,
            "no-op Move must return None"
        );

        // Out-of-bounds row/gap move is illegal.
        assert_eq!(
            describe_visible_movement(
                SeatId::EAST,
                &single_row,
                &LayoutEdit::Move {
                    tile: SeatTileId(1),
                    row: 5,
                    gap: 99,
                },
            ),
            None,
            "out-of-bounds Move must return None"
        );
    }

    #[test]
    fn sort_opening_preserves_order_for_high_extra_flower_indices() {
        let hand = vec![
            tref(1, TileKind::Flower(Flower::Extra(248))),
            tref(2, TileKind::Flower(Flower::Extra(247))),
        ];

        let layout = sort_opening(&hand);

        assert_eq!(
            layout.rows,
            vec![vec![SeatTileId(2), SeatTileId(1)]],
            "Flower::Extra(247) must sort before Flower::Extra(248) without u8 saturation"
        );
    }
}
