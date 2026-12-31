//! Deterministic wall shuffling, dice rolls (掷筛子), wall geometry, draw order,
//! dead-wall reservation, indicator reveals, post-win flips, and lossless snapshots.

use std::collections::BTreeSet;

use mahjong_types::{
    DeterministicRng, DiceRoll, DrawWalkDirection, EngineError, PhysicalTileId, PostWinFlipRule,
    PostWinFlipSpec, ReplacementOrigin, SeatCountRule, SeatId, StackReadOrder, StackSkipRule,
    TileKind, WallBreakPolicy, WallCursor, WallProcedure, WallStateSnapshot,
};

/// Physical position of a tile slot in the table's four-sided (or three-sided) wall ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WallSlotPosition {
    /// Seat whose side of the table this stack sits in front of.
    pub seat: SeatId,
    /// Zero-based stack index counted from this seat's right (e.g. `5` = 6th stack from right).
    pub stack_from_right: u8,
    /// `true` for the upper tile of the stack, `false` for the lower tile.
    pub is_upper: bool,
}

/// Authoritative fixed wall for one hand.
///
/// Private to the engine core and trusted replay; never exposed to bots or seat views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wall {
    procedure: WallProcedure,
    /// Wall tiles ordered in draw sequence: index `0` is the first ordinary draw after the break,
    /// and the last `dead_wall.reserved_tiles` indices form the initial dead wall.
    wall_order: Vec<(PhysicalTileId, TileKind)>,
    dice_rolls: Vec<DiceRoll>,
    /// Canonical ring tile index where the break occurred (`start_stack * 2`).
    break_index: usize,
    protected_slot: Option<usize>,
    cursor: WallCursor,
    revealed_indicators: Vec<(PhysicalTileId, TileKind)>,
    revealed_ura_dora: Vec<(PhysicalTileId, TileKind)>,
    post_win_flips: Vec<(PhysicalTileId, TileKind)>,
    /// Number of kan-dora indicators already revealed (beyond initial `dora_indicators`).
    kan_doras_revealed: u8,
    /// Ordered ring tile indices corresponding to each consumed dead-wall replacement slot.
    consumed_dead_slots: Vec<usize>,
}

impl Wall {
    /// Shuffle `tiles` deterministically using `rng`, roll dice per `procedure.dice`,
    /// compute the break point, and initialize live/dead wall cursors and initial indicators.
    pub fn build(
        procedure: WallProcedure,
        mut tiles: Vec<(PhysicalTileId, TileKind)>,
        dealer: SeatId,
        rng: &mut DeterministicRng,
    ) -> Result<Self, EngineError> {
        validate_procedure_and_tiles(&procedure, &tiles, dealer)?;

        rng.shuffle(&mut tiles);

        let mut dice_rolls = Vec::with_capacity(procedure.dice.rolls_per_hand as usize);
        if procedure.dice.rolls_per_hand > 0 {
            if procedure.dice.num_dice == 0 || procedure.dice.sides == 0 {
                return Err(EngineError::InvalidConfig);
            }
            for _ in 0..procedure.dice.rolls_per_hand {
                let mut dice = Vec::with_capacity(procedure.dice.num_dice as usize);
                for _ in 0..procedure.dice.num_dice {
                    dice.push(rng.roll_die(procedure.dice.sides));
                }
                dice_rolls.push(DiceRoll::new(dice));
            }
        }

        Self::build_with_fixed_dice(procedure, tiles, dealer, dice_rolls)
    }

    /// Build a wall from already-ordered `ring_tiles` (in canonical clockwise ring order:
    /// seat `0` stacks `0..`, then clockwise-next seat `N-1` stacks `0..`, etc., each stack
    /// stored `[upper, lower]`) using explicit `dice_rolls` without shuffling.
    ///
    /// Useful for deterministic fixture tests (e.g., Sichuan `4 + 3` wall verification).
    pub fn build_with_fixed_dice(
        procedure: WallProcedure,
        ring_tiles: Vec<(PhysicalTileId, TileKind)>,
        dealer: SeatId,
        dice_rolls: Vec<DiceRoll>,
    ) -> Result<Self, EngineError> {
        validate_procedure_and_tiles(&procedure, &ring_tiles, dealer)?;

        let total_tiles = ring_tiles.len();
        let total_stacks = total_tiles / 2;

        let start_stack = compute_start_stack(&procedure, dealer, &dice_rolls, total_stacks)?;
        let break_index = start_stack * 2;

        // Materialize draw-order sequence from the canonical clockwise ring.
        let mut wall_order = Vec::with_capacity(total_tiles);
        for step in 0..total_stacks {
            let stack_idx = match procedure.draw_direction {
                DrawWalkDirection::Clockwise => (start_stack + step) % total_stacks,
                DrawWalkDirection::CounterClockwise => {
                    (start_stack + total_stacks - (step % total_stacks)) % total_stacks
                }
            };
            let upper = ring_tiles[stack_idx * 2];
            let lower = ring_tiles[stack_idx * 2 + 1];
            match procedure.stack_order {
                StackReadOrder::UpperThenLower => {
                    wall_order.push(upper);
                    wall_order.push(lower);
                }
                StackReadOrder::LowerThenUpper => {
                    wall_order.push(lower);
                    wall_order.push(upper);
                }
            }
        }

        let reserved = procedure.dead_wall.reserved_tiles as usize;
        let dead_wall_start = total_tiles - reserved;
        let dead_wall_end = total_tiles;
        let live_remaining = dead_wall_start as u16;

        let cursor = WallCursor {
            head: 0,
            tail: dead_wall_start,
            dead_wall_start,
            dead_wall_end,
            live_remaining,
            replacements_drawn: 0,
        };

        let mut wall = Self {
            procedure,
            wall_order,
            dice_rolls,
            break_index,
            protected_slot: None,
            cursor,
            revealed_indicators: Vec::new(),
            revealed_ura_dora: Vec::new(),
            post_win_flips: Vec::new(),
            kan_doras_revealed: 0,
            consumed_dead_slots: Vec::new(),
        };

        // Reveal initial dora indicators if configured (e.g., WRC Riichi reveals 1st dora indicator).
        if wall.procedure.dead_wall.reveal_first_indicator
            && wall.procedure.dead_wall.dora_indicators > 0
        {
            for idx in 0..wall.procedure.dead_wall.dora_indicators {
                if let Some(slot) = wall.dora_indicator_slot(usize::from(idx)) {
                    wall.revealed_indicators.push(wall.wall_order[slot]);
                }
            }
        }

        Ok(wall)
    }

    pub fn procedure(&self) -> &WallProcedure {
        &self.procedure
    }

    pub fn dice_rolls(&self) -> &[DiceRoll] {
        &self.dice_rolls
    }

    pub fn break_index(&self) -> usize {
        self.break_index
    }

    pub fn cursor(&self) -> &WallCursor {
        &self.cursor
    }

    pub fn revealed_indicators(&self) -> &[(PhysicalTileId, TileKind)] {
        &self.revealed_indicators
    }

    pub fn revealed_ura_dora(&self) -> &[(PhysicalTileId, TileKind)] {
        &self.revealed_ura_dora
    }

    pub fn post_win_flips(&self) -> &[(PhysicalTileId, TileKind)] {
        &self.post_win_flips
    }

    pub fn peek_remaining_count(&self) -> u16 {
        self.cursor.live_remaining
    }

    pub fn total_tile_count(&self) -> usize {
        self.wall_order.len()
    }

    pub(crate) fn record_post_deal_die(&mut self, die: DiceRoll) {
        self.dice_rolls.push(die);
    }

    /// Read a protected tile without moving it to another ownership zone.
    pub(crate) fn reserved(&self, offset_from_end: usize) -> Option<(PhysicalTileId, TileKind)> {
        let slot = self.cursor.dead_wall_end.checked_sub(offset_from_end + 1)?;
        (slot >= self.cursor.dead_wall_start).then(|| self.wall_order[slot])
    }

    /// Before a tail indicator is fixed, consume its current candidate and
    /// protect the next tile. Bonus flips do not count as replacement draws.
    pub(crate) fn advance_tail_marker(
        &mut self,
        replacement: bool,
    ) -> Option<(PhysicalTileId, TileKind)> {
        let tile = self.reserved(0)?;
        let c = &mut self.cursor;
        if c.live_remaining == 0 || c.dead_wall_end != c.tail + 1 {
            return None;
        }
        c.dead_wall_start -= 1;
        c.dead_wall_end -= 1;
        c.tail -= 1;
        c.live_remaining -= 1;
        c.replacements_drawn += u16::from(replacement);
        Some(tile)
    }

    /// Upper tile of a one-based stack counted from the tail.
    fn upper_slot(end: usize, stack: usize, order: StackReadOrder) -> Option<usize> {
        if stack == 0 {
            return None;
        }
        Some(
            end.checked_sub(stack.checked_mul(2)?)?
                + usize::from(order == StackReadOrder::LowerThenUpper),
        )
    }

    /// Move a buried marker into the reserved slot, keeping the other
    /// tiles in draw order. The deal event retains the original stack order.
    pub(crate) fn protect_stack(&mut self, stack: usize) -> Option<(PhysicalTileId, TileKind)> {
        let end = self.cursor.dead_wall_end;
        let slot = Self::upper_slot(end, stack, self.procedure.stack_order)?;
        if slot < self.cursor.head || end != self.cursor.tail + 1 || self.protected_slot.is_some() {
            return None;
        }
        self.protected_slot = Some(slot);
        self.wall_order[slot..end].rotate_left(1);
        self.reserved(0)
    }

    /// Botzone keeps the unused parts of each segment contiguous in seat
    /// order. Move only the requested segment's last tile to the consumed
    /// prefix so the shared cursor and snapshot still describe all live tiles.
    pub(crate) fn draw_segment(
        &mut self,
        remaining: &mut [usize],
        seat: SeatId,
        replacement: bool,
    ) -> Option<(PhysicalTileId, TileKind)> {
        let i = seat.index();
        if *remaining.get(i)? == 0 {
            return None;
        }
        let end = self.cursor.head + remaining[..=i].iter().sum::<usize>();
        self.wall_order
            .get_mut(self.cursor.head..end)?
            .rotate_right(1);
        remaining[i] -= 1;
        self.cursor.replacements_drawn += u16::from(replacement);
        self.draw_head()
    }

    /// Remaining drawable tiles in the live wall in head-to-tail order.
    pub fn remaining_physical_tiles(&self) -> Vec<(PhysicalTileId, TileKind)> {
        self.wall_order[self.cursor.head..self.cursor.tail].to_vec()
    }

    /// Physical wall slot of the next ordinary head draw, if any tiles remain.
    pub fn next_head_position(&self) -> Option<WallSlotPosition> {
        if self.cursor.live_remaining == 0 {
            return None;
        }
        self.position_of_draw_index(self.cursor.head)
    }

    /// Map a zero-based draw index (`0..total_tile_count()`) back to its physical seat,
    /// stack-from-right, and upper/lower position in the table wall.
    pub fn position_of_draw_index(&self, draw_idx: usize) -> Option<WallSlotPosition> {
        let total_tiles = self.wall_order.len();
        if draw_idx >= total_tiles || self.procedure.seat_stacks.is_empty() {
            return None;
        }
        let total_stacks = total_tiles / 2;
        let start_stack = self.break_index / 2;
        // Undo precisely the rotation made by protect_stack.
        let draw_idx = match self.protected_slot {
            Some(slot) if draw_idx == total_tiles - 1 => slot,
            Some(slot) if draw_idx >= slot => draw_idx + 1,
            _ => draw_idx,
        };
        let step = draw_idx / 2;
        let ring_stack = match self.procedure.draw_direction {
            DrawWalkDirection::Clockwise => (start_stack + step) % total_stacks,
            DrawWalkDirection::CounterClockwise => {
                (start_stack + total_stacks - (step % total_stacks)) % total_stacks
            }
        };
        let is_upper = match self.procedure.stack_order {
            StackReadOrder::UpperThenLower => draw_idx.is_multiple_of(2),
            StackReadOrder::LowerThenUpper => !draw_idx.is_multiple_of(2),
        };

        let (seat, stack_from_right) =
            ring_stack_to_seat_stack(&self.procedure.seat_stacks, ring_stack)?;

        Some(WallSlotPosition {
            seat,
            stack_from_right,
            is_upper,
        })
    }

    /// Draw the next ordinary tile from the head of the live wall.
    pub fn draw_head(&mut self) -> Option<(PhysicalTileId, TileKind)> {
        if self.cursor.live_remaining == 0 || self.cursor.head >= self.cursor.tail {
            return None;
        }
        let tile = self.wall_order[self.cursor.head];
        self.cursor.head += 1;
        self.cursor.live_remaining -= 1;
        Some(tile)
    }

    /// Draw one replacement tile (杠后补牌 / 补花) according to `procedure.replacement_origin`.
    ///
    /// - `SameEndAsHead`: draws from the live head (e.g. Sichuan practice wall).
    /// - `WallTail`: draws from the live tail (`tail - 1`).
    /// - `DeadWallTail`: draws from the reserved dead wall rinshan slots. If
    ///   `dead_wall.shift_live_boundary_on_kan` is enabled (WRC Riichi), also shifts the
    ///   live/dead boundary by 1 tile so the dead wall keeps `reserved_tiles` unconsumed tiles.
    pub fn draw_replacement(&mut self) -> Option<(PhysicalTileId, TileKind)> {
        match self.procedure.replacement_origin {
            ReplacementOrigin::SameEndAsHead => {
                let tile = self.draw_head()?;
                self.cursor.replacements_drawn += 1;
                Some(tile)
            }
            ReplacementOrigin::WallTail => {
                if self.cursor.live_remaining == 0 || self.cursor.head >= self.cursor.tail {
                    return None;
                }
                self.cursor.tail -= 1;
                self.cursor.live_remaining -= 1;
                self.cursor.replacements_drawn += 1;
                Some(self.wall_order[self.cursor.tail])
            }
            ReplacementOrigin::DeadWallTail => {
                // Must have a live tile to shift into dead wall if boundary shift is required.
                if self.procedure.dead_wall.shift_live_boundary_on_kan
                    && (self.cursor.live_remaining == 0 || self.cursor.head >= self.cursor.tail)
                {
                    return None;
                }
                let slot = self.rinshan_slot(self.cursor.replacements_drawn)?;
                if self.consumed_dead_slots.contains(&slot) {
                    return None;
                }
                let tile = self.wall_order[slot];
                self.consumed_dead_slots.push(slot);
                self.cursor.replacements_drawn += 1;

                if self.procedure.dead_wall.shift_live_boundary_on_kan {
                    self.cursor.tail -= 1;
                    self.cursor.dead_wall_start -= 1;
                    self.cursor.live_remaining -= 1;
                }

                Some(tile)
            }
        }
    }

    /// Reveal the next kan-dora indicator in the dead wall (up to `dead_wall.kan_dora_indicators`).
    pub fn reveal_next_kan_dora(&mut self) -> Option<(PhysicalTileId, TileKind)> {
        if self.kan_doras_revealed >= self.procedure.dead_wall.kan_dora_indicators {
            return None;
        }
        let indicator_index = usize::from(self.procedure.dead_wall.dora_indicators)
            + usize::from(self.kan_doras_revealed);
        let slot = self.dora_indicator_slot(indicator_index)?;
        let tile = self.wall_order[slot];
        self.kan_doras_revealed += 1;
        self.revealed_indicators.push(tile);
        Some(tile)
    }

    /// Reveal ura-dora indicators corresponding to all currently revealed dora + kan-dora indicators.
    ///
    /// Idempotent if called again without additional kan-doras being revealed: returns all
    /// revealed ura-dora tiles.
    pub fn reveal_ura_dora(&mut self) -> Vec<(PhysicalTileId, TileKind)> {
        if self.procedure.dead_wall.ura_dora_indicators == 0 {
            return Vec::new();
        }
        let target_count = self.revealed_indicators.len();
        while self.revealed_ura_dora.len() < target_count {
            let mut idx = self.revealed_ura_dora.len();
            if !self.procedure.dead_wall.reveal_first_indicator {
                idx += usize::from(self.procedure.dead_wall.dora_indicators);
            }
            match self.ura_dora_indicator_slot(idx) {
                Some(slot) => self.revealed_ura_dora.push(self.wall_order[slot]),
                None => break,
            }
        }
        self.revealed_ura_dora.clone()
    }

    /// Flip post-win bonus tiles (e.g. 贵阳捉鸡 `ShangJi`/`ShangXiaJi`, 湖南 `ZhuaNiao`, 惠州 `MaiMa`).
    ///
    /// Never consumes past live wall exhaustion or touches protected dead-wall indicators.
    pub fn flip_post_win(&mut self, spec: &PostWinFlipSpec) -> Vec<(PhysicalTileId, TileKind)> {
        if matches!(spec.rule, PostWinFlipRule::None) || spec.count == 0 {
            return Vec::new();
        }
        let mut flipped = Vec::new();
        for _ in 0..spec.count {
            if self.cursor.live_remaining == 0 || self.cursor.head >= self.cursor.tail {
                break;
            }
            let tile = if spec.from_tail {
                self.cursor.tail -= 1;
                self.cursor.live_remaining -= 1;
                self.wall_order[self.cursor.tail]
            } else {
                let t = self.wall_order[self.cursor.head];
                self.cursor.head += 1;
                self.cursor.live_remaining -= 1;
                t
            };
            self.post_win_flips.push(tile);
            flipped.push(tile);
        }
        flipped
    }

    /// Number of unconsumed tiles currently in the reserved dead wall.
    pub fn dead_wall_unconsumed_count(&self) -> usize {
        let span = self
            .cursor
            .dead_wall_end
            .saturating_sub(self.cursor.dead_wall_start);
        span.saturating_sub(self.consumed_dead_slots.len())
    }

    /// Capture a lossless serializable snapshot of this wall.
    pub fn snapshot(&self) -> WallStateSnapshot {
        WallStateSnapshot {
            wall_order: self.wall_order.clone(),
            dice_rolls: self.dice_rolls.clone(),
            break_index: self.break_index,
            protected_slot: self.protected_slot,
            cursor: self.cursor.clone(),
            revealed_indicators: self.revealed_indicators.clone(),
            revealed_ura_dora: self.revealed_ura_dora.clone(),
            post_win_flips: self.post_win_flips.clone(),
        }
    }

    /// Restore a [`Wall`] losslessly from a [`WallProcedure`] and [`WallStateSnapshot`].
    pub fn restore(procedure: WallProcedure, snap: WallStateSnapshot) -> Result<Self, EngineError> {
        let total_tiles = snap.wall_order.len();
        if total_tiles == 0 || !total_tiles.is_multiple_of(2) {
            return Err(EngineError::InvalidRecord);
        }
        validate_procedure_and_tiles(&procedure, &snap.wall_order, SeatId::EAST)
            .map_err(|_| EngineError::InvalidRecord)?;
        if snap.break_index >= total_tiles || !snap.break_index.is_multiple_of(2) {
            return Err(EngineError::InvalidRecord);
        }

        let c = &snap.cursor;
        if c.head > c.tail
            || c.tail > c.dead_wall_start
            || c.dead_wall_start > c.dead_wall_end
            || c.dead_wall_end > total_tiles
            || (c.tail - c.head) != c.live_remaining as usize
        {
            return Err(EngineError::InvalidRecord);
        }

        let dead = &procedure.dead_wall;
        if procedure.replacement_origin == ReplacementOrigin::DeadWallTail
            || dead.dora_indicators > 0
            || dead.kan_dora_indicators > 0
        {
            let shifted = if dead.shift_live_boundary_on_kan
                && procedure.replacement_origin == ReplacementOrigin::DeadWallTail
            {
                usize::from(c.replacements_drawn)
            } else {
                0
            };
            if c.dead_wall_end != total_tiles
                || c.dead_wall_start + usize::from(dead.reserved_tiles) + shifted != total_tiles
            {
                return Err(EngineError::InvalidRecord);
            }
        }
        if let Some(slot) = snap.protected_slot {
            let opening_rolls = usize::from(procedure.dice.rolls_per_hand);
            let Some([roll]) = snap.dice_rolls.get(opening_rolls..) else {
                return Err(EngineError::InvalidRecord);
            };
            if dead.reserved_tiles != 1
                || c.dead_wall_end != total_tiles
                || !matches!(roll.dice(), [1..=6])
                || Self::upper_slot(total_tiles, usize::from(roll.sum()), procedure.stack_order)
                    != Some(slot)
            {
                return Err(EngineError::InvalidRecord);
            }
        }
        let initial_dora = if dead.reveal_first_indicator {
            usize::from(dead.dora_indicators)
        } else {
            0
        };
        let kan_doras_revealed = snap
            .revealed_indicators
            .len()
            .checked_sub(initial_dora)
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&n| n <= dead.kan_dora_indicators)
            .ok_or(EngineError::InvalidRecord)?;

        let mut wall = Self {
            procedure,
            wall_order: snap.wall_order,
            dice_rolls: snap.dice_rolls,
            break_index: snap.break_index,
            protected_slot: snap.protected_slot,
            cursor: snap.cursor,
            revealed_indicators: snap.revealed_indicators,
            revealed_ura_dora: snap.revealed_ura_dora,
            post_win_flips: snap.post_win_flips,
            kan_doras_revealed,
            consumed_dead_slots: Vec::new(),
        };

        if wall.revealed_ura_dora.len() > wall.revealed_indicators.len()
            || (!wall.revealed_ura_dora.is_empty()
                && wall.procedure.dead_wall.ura_dora_indicators == 0)
        {
            return Err(EngineError::InvalidRecord);
        }
        for (i, tile) in wall.revealed_indicators.iter().enumerate() {
            // Unrevealed initial slots are still reserved ahead of kan indicators.
            let idx = if i < initial_dora {
                i
            } else {
                usize::from(wall.procedure.dead_wall.dora_indicators) + i - initial_dora
            };
            let upper = wall
                .dora_indicator_slot(idx)
                .ok_or(EngineError::InvalidRecord)?;
            if wall.wall_order[upper] != *tile
                || wall
                    .revealed_ura_dora
                    .get(i)
                    .is_some_and(|ura| wall.wall_order[upper ^ 1] != *ura)
            {
                return Err(EngineError::InvalidRecord);
            }
        }

        // Reconstruct consumed dead-wall replacement slots if replacements were drawn from DeadWallTail.
        if matches!(
            wall.procedure.replacement_origin,
            ReplacementOrigin::DeadWallTail
        ) {
            for i in 0..wall.cursor.replacements_drawn {
                let slot = wall.rinshan_slot(i).ok_or(EngineError::InvalidRecord)?;
                wall.consumed_dead_slots.push(slot);
            }
        }

        Ok(wall)
    }

    /// Verify physical tile conservation: every [`PhysicalTileId`] in the original wall
    /// appears exactly once across remaining live wall, unconsumed dead wall, post-win flips,
    /// and `external_tiles` (hands, melds, discards, exposed flowers, etc.).
    pub fn verify_conservation(
        &self,
        external_tiles: &[PhysicalTileId],
    ) -> Result<(), EngineError> {
        let mut expected = BTreeSet::new();
        for &(id, _) in &self.wall_order {
            if !expected.insert(id) {
                return Err(EngineError::InvalidRecord);
            }
        }

        let mut seen = BTreeSet::new();
        // Live wall remaining
        for &(id, _) in &self.wall_order[self.cursor.head..self.cursor.tail] {
            if !seen.insert(id) {
                return Err(EngineError::InvalidRecord);
            }
        }
        // Unconsumed dead wall tiles
        for idx in self.cursor.dead_wall_start..self.cursor.dead_wall_end {
            if !self.consumed_dead_slots.contains(&idx) {
                let id = self.wall_order[idx].0;
                if !seen.insert(id) {
                    return Err(EngineError::InvalidRecord);
                }
            }
        }
        // Post-win flipped tiles
        for &(id, _) in &self.post_win_flips {
            if !seen.insert(id) {
                return Err(EngineError::InvalidRecord);
            }
        }
        // External tiles (hands, melds, discards, etc.)
        for &id in external_tiles {
            if !seen.insert(id) {
                return Err(EngineError::InvalidRecord);
            }
        }

        if seen == expected {
            Ok(())
        } else {
            Err(EngineError::InvalidRecord)
        }
    }

    /// Index into `wall_order` for the `n`-th (0-based) rinshan replacement tile in the dead wall.
    ///
    /// Offsets below assume upper-first storage. Lower-first reverses each pair.
    /// - `0`: tailmost stack upper (`end - 2`)
    /// - `1`: tailmost stack lower (`end - 1`)
    /// - `2`: 2nd-to-tailmost stack upper (`end - 4`)
    /// - `3`: 2nd-to-tailmost stack lower (`end - 3`)
    fn rinshan_slot(&self, n: u16) -> Option<usize> {
        let end = self.cursor.dead_wall_end;
        let reserved = self.procedure.dead_wall.reserved_tiles as usize;
        if reserved < 2 {
            return None;
        }
        let max_replacements = 4;
        let n = n as usize;
        if n >= max_replacements || n >= reserved {
            return None;
        }
        let stack_from_tail = n / 2;
        let second_slot =
            (n % 2 == 1) ^ (self.procedure.stack_order == StackReadOrder::LowerThenUpper);
        let stack_base = end.checked_sub((stack_from_tail + 1) * 2)?;
        let slot = stack_base + usize::from(second_slot);
        if slot >= self.cursor.dead_wall_start && slot < end {
            Some(slot)
        } else {
            None
        }
    }

    /// Index into `wall_order` for the `idx`-th (0-based) dora/kan-dora indicator (upper tile).
    ///
    /// Placed immediately before the 2 rinshan stacks (3rd stack from dead-wall tail, moving
    /// inward toward the live wall).
    fn dora_indicator_slot(&self, idx: usize) -> Option<usize> {
        let end = self.cursor.dead_wall_end;
        let start = end.checked_sub(usize::from(self.procedure.dead_wall.reserved_tiles))?;
        let base = end.checked_sub(4 + 2 * (idx + 1))?;
        (base >= start).then_some(
            base + usize::from(self.procedure.stack_order == StackReadOrder::LowerThenUpper),
        )
    }

    fn ura_dora_indicator_slot(&self, idx: usize) -> Option<usize> {
        self.dora_indicator_slot(idx).map(|slot| slot ^ 1)
    }
}

fn validate_procedure_and_tiles(
    procedure: &WallProcedure,
    tiles: &[(PhysicalTileId, TileKind)],
    dealer: SeatId,
) -> Result<(), EngineError> {
    if procedure.seat_stacks.is_empty() {
        return Err(EngineError::InvalidConfig);
    }
    if dealer.index() >= procedure.seat_stacks.len() {
        return Err(EngineError::InvalidConfig);
    }
    let expected_tiles: usize = procedure.seat_stacks.iter().map(|&s| s as usize * 2).sum();
    if expected_tiles == 0 || expected_tiles != tiles.len() {
        return Err(EngineError::InvalidConfig);
    }
    let dead = &procedure.dead_wall;
    let pairs = usize::from(dead.dora_indicators) + usize::from(dead.kan_dora_indicators);
    let reserve = usize::from(dead.reserved_tiles);
    if reserve > tiles.len()
        || (pairs > 0 && reserve < 4 + pairs * 2)
        || dead.ura_dora_indicators > dead.dora_indicators
    {
        return Err(EngineError::InvalidConfig);
    }
    check_unique_physical_ids(tiles)
}

fn check_unique_physical_ids(tiles: &[(PhysicalTileId, TileKind)]) -> Result<(), EngineError> {
    let mut seen = BTreeSet::new();
    for &(id, _) in tiles {
        if !seen.insert(id) {
            return Err(EngineError::InvalidConfig);
        }
    }
    Ok(())
}

/// Canonical clockwise order of seats starting from seat 0:
/// For 4 seats: `[0 (East), 3 (North), 2 (West), 1 (South)]`.
/// For 3 seats: `[0, 2, 1]`.
fn clockwise_seat_order(seat_count: usize) -> Vec<usize> {
    let mut order = Vec::with_capacity(seat_count);
    for step in 0..seat_count {
        order.push((seat_count - (step % seat_count)) % seat_count);
    }
    order
}

/// Starting stack index of `seat` inside the canonical clockwise stack ring.
fn seat_ring_start_stack(seat_stacks: &[u8], target_seat: usize) -> Option<usize> {
    let mut offset = 0usize;
    for seat in clockwise_seat_order(seat_stacks.len()) {
        if seat == target_seat {
            return Some(offset);
        }
        offset += seat_stacks[seat] as usize;
    }
    None
}

/// Map a canonical clockwise ring stack index back to `(SeatId, stack_from_right)`.
fn ring_stack_to_seat_stack(seat_stacks: &[u8], ring_stack: usize) -> Option<(SeatId, u8)> {
    let mut offset = 0usize;
    for seat in clockwise_seat_order(seat_stacks.len()) {
        let len = seat_stacks[seat] as usize;
        if ring_stack < offset + len {
            return Some((SeatId(seat as u8), (ring_stack - offset) as u8));
        }
        offset += len;
    }
    None
}

fn compute_start_stack(
    procedure: &WallProcedure,
    dealer: SeatId,
    dice_rolls: &[DiceRoll],
    total_stacks: usize,
) -> Result<usize, EngineError> {
    let seat_count = procedure.seat_stacks.len();
    let dealer_idx = dealer.index();

    match procedure.dice.break_policy {
        WallBreakPolicy::SequentialFromIndex => Ok(0),
        WallBreakPolicy::FixedBreak {
            seat_offset,
            skip_stacks,
        } => {
            let break_seat = (dealer_idx + seat_offset as usize) % seat_count;
            let base = seat_ring_start_stack(&procedure.seat_stacks, break_seat)
                .ok_or(EngineError::InvalidConfig)?;
            Ok((base + skip_stacks as usize) % total_stacks)
        }
        WallBreakPolicy::StandardDiceSum {
            seat_count_rule,
            skip_rule,
        } => {
            if dice_rolls.is_empty() {
                return Err(EngineError::InvalidConfig);
            }
            let first_roll = &dice_rolls[0];
            let last_roll = &dice_rolls[dice_rolls.len() - 1];
            let total_sum: u32 = dice_rolls.iter().map(|r| r.sum() as u32).sum();

            let break_seat = match seat_count_rule {
                SeatCountRule::FromDealerCounterClockwise => {
                    let steps = first_roll.sum().saturating_sub(1) as usize;
                    (dealer_idx + steps) % seat_count
                }
                SeatCountRule::FromDealerClockwise => {
                    let steps = (first_roll.sum().saturating_sub(1) as usize) % seat_count;
                    (dealer_idx + seat_count - steps) % seat_count
                }
                SeatCountRule::FixedSeatOffset(off) => (dealer_idx + off as usize) % seat_count,
            };

            let seat_stack_len = procedure.seat_stacks[break_seat] as usize;
            let skip = match skip_rule {
                StackSkipRule::MinDie => *last_roll
                    .dice()
                    .iter()
                    .min()
                    .ok_or(EngineError::InvalidConfig)?
                    as usize,
                StackSkipRule::MaxDie => *last_roll
                    .dice()
                    .iter()
                    .max()
                    .ok_or(EngineError::InvalidConfig)?
                    as usize,
                StackSkipRule::Sum => total_sum as usize,
                StackSkipRule::SumModStacks => {
                    if seat_stack_len == 0 {
                        return Err(EngineError::InvalidConfig);
                    }
                    (total_sum as usize) % seat_stack_len
                }
                StackSkipRule::Fixed(n) => n as usize,
            };

            let base = seat_ring_start_stack(&procedure.seat_stacks, break_seat)
                .ok_or(EngineError::InvalidConfig)?;
            Ok((base + skip) % total_stacks)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::{ShuffleSeed, Suit, Wind};

    fn make_108_tiles() -> Vec<(PhysicalTileId, TileKind)> {
        let mut tiles = Vec::with_capacity(108);
        let mut id = 0u16;
        for suit in Suit::ALL {
            for rank in 1..=9 {
                for _ in 0..4 {
                    tiles.push((PhysicalTileId(id), TileKind::suited(suit, rank)));
                    id += 1;
                }
            }
        }
        tiles
    }

    fn make_136_tiles() -> Vec<(PhysicalTileId, TileKind)> {
        let mut tiles = make_108_tiles();
        let mut id = 108u16;
        for wind in Wind::ALL {
            for _ in 0..4 {
                tiles.push((PhysicalTileId(id), TileKind::Wind(wind)));
                id += 1;
            }
        }
        for dragon in mahjong_types::Dragon::ALL {
            for _ in 0..4 {
                tiles.push((PhysicalTileId(id), TileKind::Dragon(dragon)));
                id += 1;
            }
        }
        tiles
    }

    #[test]
    fn lower_first_marker_requires_a_matching_post_deal_die() {
        let mut proc = WallProcedure::standard_136();
        proc.stack_order = StackReadOrder::LowerThenUpper;
        proc.dead_wall.reserved_tiles = 1;
        let mut wall = Wall::build_with_fixed_dice(
            proc.clone(),
            make_136_tiles(),
            SeatId::EAST,
            vec![DiceRoll::new(vec![4, 3])],
        )
        .unwrap();
        wall.record_post_deal_die(DiceRoll::new(vec![2]));
        let upper = wall.wall_order[133];
        assert_eq!(wall.protect_stack(2), Some(upper));
        let mut snap = wall.snapshot();
        assert_eq!(snap.protected_slot, Some(133));
        assert_eq!(Wall::restore(proc.clone(), snap.clone()), Ok(wall));
        snap.dice_rolls.pop();
        assert_eq!(
            Wall::restore(proc.clone(), snap.clone()),
            Err(EngineError::InvalidRecord)
        );
        snap.dice_rolls.push(DiceRoll::new(vec![1, 1]));
        assert_eq!(Wall::restore(proc, snap), Err(EngineError::InvalidRecord));
    }

    #[test]
    fn sichuan_108_fixed_4_plus_3_exact_geometry() {
        let proc = WallProcedure::sichuan_practice();
        let tiles = make_108_tiles();
        let mut wall = Wall::build_with_fixed_dice(
            proc,
            tiles.clone(),
            SeatId::EAST,
            vec![DiceRoll::new(vec![4, 3])],
        )
        .expect("valid sichuan wall");

        assert_eq!(wall.total_tile_count(), 108);
        assert_eq!(wall.peek_remaining_count(), 108);

        // First draw must be West's 4th stack from right (0-based stack 3), upper tile.
        let first_pos = wall.next_head_position().unwrap();
        assert_eq!(
            first_pos,
            WallSlotPosition {
                seat: SeatId::WEST,
                stack_from_right: 3,
                is_upper: true,
            }
        );

        // Draw 86 tiles so exactly 22 tiles remain.
        let mut drawn = Vec::new();
        for _ in 0..86 {
            drawn.push(wall.draw_head().unwrap().0);
        }
        assert_eq!(wall.peek_remaining_count(), 22);

        // With 22 tiles left, next draw MUST be upper tile of North's 6th stack from the right (0-based 5).
        assert_eq!(
            wall.next_head_position().unwrap(),
            WallSlotPosition {
                seat: SeatId::NORTH,
                stack_from_right: 5,
                is_upper: true,
            }
        );
        let tile_22 = wall.draw_head().unwrap();
        drawn.push(tile_22.0);
        assert_eq!(wall.peek_remaining_count(), 21);

        // With 21 tiles left, next draw MUST be lower tile of North's 6th stack from the right (0-based 5).
        assert_eq!(
            wall.next_head_position().unwrap(),
            WallSlotPosition {
                seat: SeatId::NORTH,
                stack_from_right: 5,
                is_upper: false,
            }
        );
        let tile_21 = wall.draw_head().unwrap();
        drawn.push(tile_21.0);
        assert_eq!(wall.peek_remaining_count(), 20);

        // Sichuan replacements come from the same end as head.
        let rep = wall.draw_replacement().unwrap();
        drawn.push(rep.0);
        assert_eq!(wall.peek_remaining_count(), 19);
        assert_eq!(wall.cursor().replacements_drawn, 1);

        // Verify exact conservation of all 108 physical tiles.
        wall.verify_conservation(&drawn)
            .expect("conservation holds");
    }

    #[test]
    fn private_segments_draw_and_replace_from_the_owners_end() {
        let mut procedure = WallProcedure::standard_136();
        procedure.dice.break_policy = WallBreakPolicy::SequentialFromIndex;
        let tiles = make_136_tiles();
        let mut wall =
            Wall::build_with_fixed_dice(procedure, tiles.clone(), SeatId::EAST, vec![]).unwrap();
        let mut left = [34; 4];
        let mut outside = vec![];
        for i in (0..34).rev() {
            let tile = wall.draw_segment(&mut left, SeatId::EAST, i == 19).unwrap();
            assert_eq!(tile, tiles[i]);
            outside.push(tile.0);
            if i == 20 {
                let south = wall.draw_segment(&mut left, SeatId::SOUTH, false).unwrap();
                assert_eq!(south, tiles[67]);
                outside.push(south.0);
            }
        }
        assert_eq!(wall.draw_segment(&mut left, SeatId::EAST, true), None);
        assert_eq!(left, [0, 33, 34, 34]);
        assert_eq!(wall.cursor().replacements_drawn, 1);
        wall.verify_conservation(&outside).unwrap();
    }

    #[test]
    fn wall_build_determinism_and_divergence() {
        let proc = WallProcedure::sichuan_practice();
        let tiles = make_108_tiles();

        let mut rng_a = DeterministicRng::from_seed(ShuffleSeed(42), 1);
        let mut rng_b = DeterministicRng::from_seed(ShuffleSeed(42), 1);
        let mut rng_c = DeterministicRng::from_seed(ShuffleSeed(43), 1);

        let wall_a = Wall::build(proc.clone(), tiles.clone(), SeatId::EAST, &mut rng_a).unwrap();
        let wall_b = Wall::build(proc.clone(), tiles.clone(), SeatId::EAST, &mut rng_b).unwrap();
        let wall_c = Wall::build(proc, tiles, SeatId::EAST, &mut rng_c).unwrap();

        assert_eq!(wall_a.snapshot(), wall_b.snapshot());
        assert_ne!(wall_a.snapshot(), wall_c.snapshot());
    }

    #[test]
    fn wall_rejects_mismatched_stack_tile_count() {
        let proc = WallProcedure::sichuan_practice(); // expects 108 tiles
        let tiles = make_136_tiles();
        let mut rng = DeterministicRng::from_seed(ShuffleSeed(7), 0);
        let err = Wall::build(proc, tiles, SeatId::EAST, &mut rng).unwrap_err();
        assert_eq!(err, EngineError::InvalidConfig);
    }

    #[test]
    fn wrc_136_dead_wall_kan_boundary_shift_and_indicators() {
        let proc = WallProcedure::riichi_wrc_136();
        let tiles = make_136_tiles();
        let mut rng = DeterministicRng::from_seed(ShuffleSeed(99), 0);
        let mut wall = Wall::build(proc.clone(), tiles, SeatId::EAST, &mut rng).unwrap();

        // 136 - 14 reserved = 122 live tiles, 1 initial dora indicator revealed.
        assert_eq!(wall.peek_remaining_count(), 122);
        assert_eq!(wall.dead_wall_unconsumed_count(), 14);
        assert_eq!(wall.revealed_indicators().len(), 1);

        let mut external = Vec::new();
        // Perform 4 kans: each draws 1 rinshan tile from dead wall, shifts live boundary by 1
        // so dead wall keeps 14 unconsumed tiles, and reveals 1 kan-dora indicator.
        for kan in 1..=4u16 {
            let rinshan = wall.draw_replacement().expect("rinshan draw");
            external.push(rinshan.0);
            assert_eq!(wall.cursor().replacements_drawn, kan);
            assert_eq!(wall.peek_remaining_count(), 122 - kan);
            assert_eq!(wall.dead_wall_unconsumed_count(), 14);

            let kan_dora = wall.reveal_next_kan_dora().expect("kan dora reveal");
            assert_eq!(wall.revealed_indicators().len(), 1 + kan as usize);
            assert_ne!(kan_dora.0, rinshan.0);
        }

        // 5th kan-dora and 5th rinshan must return None.
        assert!(wall.reveal_next_kan_dora().is_none());
        assert!(wall.draw_replacement().is_none());

        // Reveal ura-dora: 1 initial + 4 kan-dora = 5 ura-dora tiles, all distinct from dora indicators.
        let ura = wall.reveal_ura_dora();
        assert_eq!(ura.len(), 5);
        for u in &ura {
            assert!(!wall.revealed_indicators().contains(u));
        }

        // Snapshot/restore lossless parity.
        let snap = wall.snapshot();
        let mut bad = snap.clone();
        bad.revealed_ura_dora[0].0 = PhysicalTileId(u16::MAX);
        assert_eq!(
            Wall::restore(proc.clone(), bad),
            Err(EngineError::InvalidRecord)
        );
        let restored = Wall::restore(proc, snap.clone()).expect("restore succeeds");
        assert_eq!(restored.revealed_ura_dora(), ura);
        assert_eq!(restored.snapshot(), snap);
        assert_eq!(restored.dead_wall_unconsumed_count(), 14);
        restored
            .verify_conservation(&external)
            .expect("conservation after restore");
    }

    #[test]
    fn post_win_flips_and_exhaustion_bounds() {
        let proc = WallProcedure::standard_136();
        let tiles = make_136_tiles();
        let mut rng = DeterministicRng::from_seed(ShuffleSeed(123), 0);
        let mut wall = Wall::build(proc.clone(), tiles, SeatId::EAST, &mut rng).unwrap();

        let mut external = Vec::new();
        // Draw down to 3 tiles remaining.
        for _ in 0..133 {
            external.push(wall.draw_head().unwrap().0);
        }
        assert_eq!(wall.peek_remaining_count(), 3);

        // ShangJi flips 1 tile from head.
        let shangji = wall.flip_post_win(&PostWinFlipSpec {
            label: "上鸡".into(),
            count: 1,
            from_tail: false,
            rule: PostWinFlipRule::ShangJi,
        });
        assert_eq!(shangji.len(), 1);
        assert_eq!(wall.peek_remaining_count(), 2);

        // ZhuaNiao requests 4 tiles from tail, but only 2 remain -> caps cleanly at 2.
        let niao = wall.flip_post_win(&PostWinFlipSpec {
            label: "抓鸟".into(),
            count: 4,
            from_tail: true,
            rule: PostWinFlipRule::ZhuaNiao,
        });
        assert_eq!(niao.len(), 2);
        assert_eq!(wall.peek_remaining_count(), 0);

        // MaiMa on empty wall returns empty without error.
        let ma = wall.flip_post_win(&PostWinFlipSpec {
            label: "买马".into(),
            count: 2,
            from_tail: false,
            rule: PostWinFlipRule::MaiMa,
        });
        assert!(ma.is_empty());

        // Conservation holds across external + post_win_flips.
        wall.verify_conservation(&external)
            .expect("conservation holds");

        // Snapshot/restore preserves post-win flips.
        let snap = wall.snapshot();
        let restored = Wall::restore(proc, snap.clone()).unwrap();
        assert_eq!(restored.post_win_flips().len(), 3);
        assert_eq!(restored.snapshot(), snap);
    }
}
