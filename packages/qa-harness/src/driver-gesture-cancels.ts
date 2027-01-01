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

const SUPPORTED_INTERRUPT_TRIGGERS: ReadonlySet<string> = new Set([
  'menu',
  'settings',
  'backdrop',
  'blur',
  'expiry',
  'undo',
  'escape',
]);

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
  let target: { readonly x: number; readonly y: number };
  if (destination === 'above-hand') {
    target = { x: start.x, y: Math.max(DRAG_ABOVE_HAND_MIN_Y, start.y - DRAG_ABOVE_HAND_OFFSET_Y) };
  } else if (destination === 'outside') {
    target = { x: 8, y: 8 };
  } else {
    const parsed = parseRowSlot(destination);
    const gap = parsed !== null ? findInsertGap(before, parsed.row, parsed.slot) : null;
    if (gap === null) {
      return rejectResponse(cmd, `Invalid drag-cancel target "${destination}"`, before, session);
    }
    target = centerOf(gap.viewport_bbox);
  }
  await timedDrag(page, start, target, DRAG_STEPS_CANCEL, false);
  try {
    await page.keyboard.press('Escape');
    await page.waitForTimeout(WAIT_SHORT_MS);
  } finally {
    await page.mouse.up();
  }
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
  if (!SUPPORTED_INTERRUPT_TRIGGERS.has(by)) {
    return rejectResponse(cmd, `Unsupported drag-interrupt trigger "${by}"`, before, session);
  }
  const tile = findTileBySelector(before, tileSel);
  if (tile === null) {
    return rejectResponse(cmd, `Tile "${tileSel}" not found`, before, session);
  }
  if (by === 'menu' || by === 'settings') {
    const settingsBtn = page.locator('[data-testid="hud-settings-btn"]').first();
    if ((await settingsBtn.count()) === 0) {
      return rejectResponse(cmd, 'Interrupt control "hud-settings-btn" not visible', before, session);
    }
  }
  const start = centerOf(tile.viewport_bbox);
  await timedDrag(
    page,
    start,
    { x: start.x + DRAG_INTERRUPT_DX, y: start.y - DRAG_INTERRUPT_DY },
    DRAG_STEPS_INTERRUPT,
    false,
  );
  try {
    if (by === 'menu' || by === 'settings') {
      await page.locator('[data-testid="hud-settings-btn"]').first().click({ force: true });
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
  } finally {
    await page.mouse.up();
  }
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
  if (tile === null) {
    return rejectResponse(cmd, `Tile "${tileSel}" not found`, before, session);
  }
  const locator = page.locator(`[data-testid="${controlTestId}"]`).first();
  if ((await locator.count()) === 0) {
    return rejectResponse(cmd, `Overlay control "${controlTestId}" not visible`, before, session);
  }
  const box = await locator.boundingBox();
  if (box === null) {
    return rejectResponse(cmd, 'Overlay control has no visible bounding box', before, session);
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
