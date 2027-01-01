import type { Page } from 'playwright';

import {
  DRAG_STEPS_DEFAULT,
  DRAG_STEPS_REORDER,
  SWIPE_DISCARD_TARGET_Y_RATIO,
  WAIT_DISCARD_MS,
  WAIT_SETTLE_MS,
  WAIT_STEP_MS,
} from './constants.js';
import {
  buildLogArtifacts,
  findInsertGap,
  findTileBySelector,
  inspectPage,
} from './driver-inspect.js';
import type {
  HitTileInfo,
  QaCommandResponse,
  QaInspectResult,
  RectBox,
  SessionRecord,
} from './types.js';

export function centerOf(box: RectBox): { readonly x: number; readonly y: number } {
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

export async function timedDrag(
  page: Page,
  from: { readonly x: number; readonly y: number },
  to: { readonly x: number; readonly y: number },
  steps = DRAG_STEPS_DEFAULT,
  release = true,
): Promise<void> {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  for (let i = 1; i <= steps; i += 1) {
    const t = i / steps;
    await page.mouse.move(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    await page.waitForTimeout(WAIT_STEP_MS);
  }
  if (release) {
    await page.mouse.up();
    await page.waitForTimeout(WAIT_SETTLE_MS);
  }
}

export function parseRowSlot(raw: string): { readonly row: 0 | 1; readonly slot: number } | null {
  const m = /^([01]):(\d+)$/.exec(raw.trim());
  if (m === null) {
    return null;
  }
  const row = Number(m[1]) as 0 | 1;
  const slot = Number(m[2]);
  return { row, slot };
}

export function rejectResponse(
  cmd: string,
  reason: string,
  before: QaInspectResult,
  session: SessionRecord,
  status: 'rejected' | 'unsupported' = 'rejected',
  after: QaInspectResult = before,
): QaCommandResponse {
  return {
    status,
    command_dispatched: cmd,
    reason,
    before,
    after,
    artifacts: buildLogArtifacts(session),
  };
}

function finalizeGestureOutcome(
  cmd: string,
  before: QaInspectResult,
  after: QaInspectResult,
  session: SessionRecord,
): QaCommandResponse {
  const beforeRej = before.gesture_diagnostics.rejected_commands_count ?? 0;
  const afterRej = after.gesture_diagnostics.rejected_commands_count ?? 0;
  if (afterRej > beforeRej) {
    return rejectResponse(cmd, after.last_notice ?? 'Engine rejected command', before, session, 'rejected', after);
  }
  return {
    status: 'ok',
    command_dispatched: cmd,
    before,
    after,
    artifacts: buildLogArtifacts(session),
  };
}

export async function runTapGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
): Promise<QaCommandResponse> {
  const cmd = `tap ${tileSel}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile selector "${tileSel}" not found`, before, session);
  }
  const pt = centerOf(tile.viewport_bbox);
  await page.mouse.click(pt.x, pt.y);
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

async function dragTileToGap(
  page: Page,
  inspect: QaInspectResult,
  tile: HitTileInfo,
  row: 0 | 1,
  slot: number,
): Promise<void> {
  const gap = findInsertGap(inspect, row, slot);
  const dest = gap !== null ? centerOf(gap.viewport_bbox) : centerOf(tile.viewport_bbox);
  await timedDrag(page, centerOf(tile.viewport_bbox), dest, DRAG_STEPS_REORDER, true);
}

export async function runSwapGesture(
  page: Page,
  session: SessionRecord,
  fromIdx: string,
  toIdx: string,
): Promise<QaCommandResponse> {
  const cmd = `swap ${fromIdx} ${toIdx}`;
  const before = await inspectPage(page, session);
  const src = findTileBySelector(before, fromIdx);
  const dst = findTileBySelector(before, toIdx);
  if (src === null || dst === null) {
    return rejectResponse(cmd, 'Source or destination tile index not found', before, session);
  }
  if (src.handle === dst.handle) {
    const pt = centerOf(src.viewport_bbox);
    await page.mouse.click(pt.x, pt.y);
    await page.waitForTimeout(WAIT_SETTLE_MS);
    return finalizeGestureOutcome(cmd, before, await inspectPage(page, session), session);
  }

  if (src.row === dst.row) {
    const [lo, hi] = src.slot < dst.slot ? [src, dst] : [dst, src];
    await dragTileToGap(page, before, lo, lo.row, hi.slot + 1);
    if (hi.slot - lo.slot > 1) {
      const mid = await inspectPage(page, session);
      const movedHi = mid.hand_rows.flat().find((t) => t.handle === hi.handle);
      if (movedHi !== undefined) {
        await dragTileToGap(page, mid, movedHi, lo.row, lo.slot);
      }
    }
  } else {
    await dragTileToGap(page, before, src, dst.row, dst.slot);
    const mid = await inspectPage(page, session);
    const movedDst = mid.hand_rows.flat().find((t) => t.handle === dst.handle);
    if (movedDst !== undefined) {
      await dragTileToGap(page, mid, movedDst, src.row, src.slot);
    }
  }
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

export async function runMoveGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
  rowSlotRaw: string,
): Promise<QaCommandResponse> {
  const cmd = `move ${tileSel} ${rowSlotRaw}`;
  const before = await inspectPage(page, session);
  const src = findTileBySelector(before, tileSel);
  const parsed = parseRowSlot(rowSlotRaw);
  if (src === null || parsed === null) {
    return rejectResponse(cmd, 'Invalid tile index or row:slot target', before, session);
  }
  const gap = findInsertGap(before, parsed.row, parsed.slot);
  if (gap === null) {
    return rejectResponse(cmd, `No insert/promote gap found for ${rowSlotRaw}`, before, session);
  }
  await timedDrag(page, centerOf(src.viewport_bbox), centerOf(gap.viewport_bbox), DRAG_STEPS_REORDER, true);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

export async function runSplitGesture(
  page: Page,
  session: SessionRecord,
  gapIndexRaw: string,
): Promise<QaCommandResponse> {
  const cmd = `split ${gapIndexRaw}`;
  const before = await inspectPage(page, session);
  const gapIdx = Number(gapIndexRaw);
  const splits = before.gap_targets.filter((g) => g.kind === 'split');
  const chosen =
    Number.isInteger(gapIdx) && gapIdx >= 1
      ? splits.find((g) => g.gap === gapIdx) ?? splits[gapIdx - 1]
      : splits[Math.floor(splits.length / 2)];
  if (chosen === undefined) {
    return rejectResponse(cmd, 'No split seam target available (hand may already be 2 rows)', before, session);
  }
  const pt = centerOf(chosen.viewport_bbox);
  await page.mouse.click(pt.x, pt.y);
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

export async function runMergeGesture(page: Page, session: SessionRecord): Promise<QaCommandResponse> {
  const cmd = 'merge';
  const before = await inspectPage(page, session);
  const mergeGap = before.gap_targets.find((g) => g.kind === 'merge');
  if (mergeGap === undefined) {
    return rejectResponse(cmd, 'No merge target available (hand is already 1 row)', before, session);
  }
  const pt = centerOf(mergeGap.viewport_bbox);
  await page.mouse.click(pt.x, pt.y);
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

export async function runSwipeDiscardGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
): Promise<QaCommandResponse> {
  const cmd = `swipe-discard ${tileSel}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile selector "${tileSel}" not found`, before, session);
  }
  const start = centerOf(tile.viewport_bbox);
  const targetY = Math.round(before.viewport.height * SWIPE_DISCARD_TARGET_Y_RATIO);
  await timedDrag(page, start, { x: start.x, y: targetY }, DRAG_STEPS_REORDER, true);
  await page.waitForTimeout(WAIT_DISCARD_MS);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}

export async function runDiscardGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
  gesture: 'tap' | 'swipe' = 'tap',
): Promise<QaCommandResponse> {
  if (gesture === 'swipe') {
    return runSwipeDiscardGesture(page, session, tileSel);
  }
  const cmd = `discard ${tileSel}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile selector "${tileSel}" not found`, before, session);
  }
  const pt = centerOf(tile.viewport_bbox);
  // Tap to raise, then tap once more to discard. NEVER auto-retry a potentially committed discard.
  await page.mouse.click(pt.x, pt.y);
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const mid = await inspectPage(page, session);
  const midTile = mid.hand_rows.flat().find((t) => t.handle === tile.handle);
  if (midTile === undefined) {
    return {
      status: 'target_changed',
      command_dispatched: cmd,
      reason: 'Target tile disappeared before confirmation tap; refusing blind retry',
      before,
      after: mid,
      artifacts: buildLogArtifacts(session),
    };
  }
  const midPt = centerOf(midTile.viewport_bbox);
  await page.mouse.click(midPt.x, midPt.y);
  await page.waitForTimeout(WAIT_DISCARD_MS);
  const after = await inspectPage(page, session);
  return finalizeGestureOutcome(cmd, before, after, session);
}
