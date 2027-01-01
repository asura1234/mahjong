import type { Page } from 'playwright';

import {
  DRAG_ABOVE_HAND_MIN_Y,
  DRAG_ABOVE_HAND_OFFSET_Y,
  DRAG_INTERRUPT_DX,
  DRAG_INTERRUPT_DY,
  DRAG_STEPS_CANCEL,
  DRAG_STEPS_DEFAULT,
  DRAG_STEPS_INTERRUPT,
  DRAG_STEPS_REORDER,
  EXPIRY_ADVANCE_MS,
  WAIT_DISCARD_MS,
  WAIT_SETTLE_MS,
  WAIT_SHORT_MS,
  WAIT_STEP_MS,
} from './constants.js';
import {
  buildLogArtifacts,
  findInsertGap,
  findTileBySelector,
  inspectPage,
} from './driver-inspect.js';
import type {
  QaCommandResponse,
  QaInspectResult,
  RectBox,
  SessionRecord,
} from './types.js';

function centerOf(box: RectBox): { readonly x: number; readonly y: number } {
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

async function timedDrag(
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

function parseRowSlot(raw: string): { readonly row: 0 | 1; readonly slot: number } | null {
  const m = /^([01]):(\d+)$/.exec(raw.trim());
  if (m === null) {
    return null;
  }
  const row = Number(m[1]) as 0 | 1;
  const slot = Number(m[2]);
  return { row, slot };
}

function rejectResponse(
  cmd: string,
  reason: string,
  before: QaInspectResult,
  session: SessionRecord,
  status: 'rejected' | 'unsupported' = 'rejected',
): QaCommandResponse {
  return {
    status,
    command_dispatched: cmd,
    reason,
    before,
    after: before,
    artifacts: buildLogArtifacts(session),
  };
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
  const targetGap = findInsertGap(before, dst.row, dst.slot);
  const destPoint = targetGap !== null ? centerOf(targetGap.viewport_bbox) : centerOf(dst.viewport_bbox);
  await timedDrag(page, centerOf(src.viewport_bbox), destPoint, DRAG_STEPS_REORDER, true);
  const after = await inspectPage(page, session);
  return {
    status: 'ok',
    command_dispatched: cmd,
    before,
    after,
    artifacts: buildLogArtifacts(session),
  };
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
  return {
    status: 'ok',
    command_dispatched: cmd,
    before,
    after,
    artifacts: buildLogArtifacts(session),
  };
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
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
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
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runDiscardGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
): Promise<QaCommandResponse> {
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
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runDragCancelGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
  destination = 'above-hand',
): Promise<QaCommandResponse> {
  const cmd = `drag-cancel ${tileSel} --to ${destination}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile "${tileSel}" not found`, before, session);
  }
  const start = centerOf(tile.viewport_bbox);
  let target = { x: start.x, y: Math.max(DRAG_ABOVE_HAND_MIN_Y, start.y - DRAG_ABOVE_HAND_OFFSET_Y) };
  if (destination === 'outside') {
    target = { x: 8, y: 8 };
  } else {
    const parsed = parseRowSlot(destination);
    const gap = parsed !== null ? findInsertGap(before, parsed.row, parsed.slot) : null;
    if (gap !== null) {
      target = centerOf(gap.viewport_bbox);
    }
  }
  await timedDrag(page, start, target, DRAG_STEPS_CANCEL, false);
  await page.keyboard.press('Escape');
  await page.waitForTimeout(WAIT_SHORT_MS);
  await page.mouse.up();
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runDragInterruptGesture(
  page: Page,
  session: SessionRecord,
  tileSel: string,
  by: string,
): Promise<QaCommandResponse> {
  const cmd = `drag-interrupt ${tileSel} --by ${by}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile "${tileSel}" not found`, before, session);
  }
  const start = centerOf(tile.viewport_bbox);
  await timedDrag(
    page,
    start,
    { x: start.x + DRAG_INTERRUPT_DX, y: start.y - DRAG_INTERRUPT_DY },
    DRAG_STEPS_INTERRUPT,
    false,
  );
  if (by === 'menu' || by === 'settings') {
    await page.locator('[data-testid="hud-settings-btn"]').click({ force: true });
  } else if (by === 'blur') {
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  } else if (by === 'undo') {
    await page.keyboard.press('Control+z');
  } else if (by === 'expiry') {
    await page.evaluate(async (advanceMs: number) => {
      const qa = (window as unknown as { __MAHJONG_QA__?: { advanceClock: (ms: number) => Promise<void> } }).__MAHJONG_QA__;
      await qa?.advanceClock(advanceMs);
    }, EXPIRY_ADVANCE_MS);
  } else {
    await page.keyboard.press('Escape');
  }
  await page.waitForTimeout(WAIT_SETTLE_MS);
  await page.mouse.up();
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runPressOverOverlay(
  page: Page,
  session: SessionRecord,
  controlTestId: string,
  tileSel: string,
): Promise<QaCommandResponse> {
  const cmd = `press-over-overlay ${controlTestId} --release-on-tile ${tileSel}`;
  const before = await inspectPage(page, session);
  const tile = findTileBySelector(before, tileSel);
  const locator = page.locator(`[data-testid="${controlTestId}"]`).first();
  const box = await locator.boundingBox();
  if (tile === null || box === null) {
    return rejectResponse(cmd, 'Overlay control or tile target not visible', before, session);
  }
  await timedDrag(page, centerOf(box), centerOf(tile.viewport_bbox), DRAG_STEPS_CANCEL, true);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runDrawOrSkipGesture(
  page: Page,
  session: SessionRecord,
  kind: 'draw-gesture' | 'skip-animation',
  mode: string,
): Promise<QaCommandResponse> {
  const cmd = `${kind} ${mode}`;
  const before = await inspectPage(page, session);
  if (mode === 'multi-finger' || mode === 'pinch') {
    return rejectResponse(
      cmd,
      `Gesture "${mode}" is non-physical on desktop pointer devices`,
      before,
      session,
      'unsupported',
    );
  }
  if (kind === 'skip-animation') {
    if (mode === 'escape') {
      await page.keyboard.press('Escape');
    } else {
      const btn = page.locator('[data-testid="skip-animation-btn"]');
      if ((await btn.count()) > 0) {
        await btn.click();
      }
    }
  } else if (mode === 'escape' || mode === 'cancel') {
    await page.keyboard.press('Escape');
  } else {
    const drawBtn = page.locator('[data-testid="hud-draw-btn"]');
    if ((await drawBtn.count()) > 0) {
      await drawBtn.click();
    }
  }
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}
