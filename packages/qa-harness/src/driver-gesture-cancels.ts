import type { Page } from 'playwright';

import {
  DRAG_ABOVE_HAND_MIN_Y,
  DRAG_ABOVE_HAND_OFFSET_Y,
  DRAG_INTERRUPT_DX,
  DRAG_INTERRUPT_DY,
  DRAG_STEPS_CANCEL,
  DRAG_STEPS_INTERRUPT,
  EXPIRY_ADVANCE_MS,
  WAIT_SETTLE_MS,
  WAIT_SHORT_MS,
} from './constants.js';
import {
  buildLogArtifacts,
  findInsertGap,
  findTileBySelector,
  inspectPage,
} from './driver-inspect.js';
import { centerOf, parseRowSlot, rejectResponse, timedDrag } from './driver-gestures.js';
import type { QaCommandResponse, SessionRecord } from './types.js';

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
