import fs from 'node:fs';

import type { Page } from 'playwright';

import {
  ACTION_SETTLE_MAX_POLLS,
  ACTION_SETTLE_POLL_MS,
  WAIT_ACTION_MS,
  WAIT_DISCARD_MS,
  WAIT_SETTLE_MS,
  WAIT_SHORT_MS,
} from './constants.js';
import { buildLogArtifacts, inspectPage } from './driver-inspect.js';
import type { QaCommandResponse, QaInspectResult, SessionRecord } from './types.js';

export {
  runClockCommand,
  runLocaleCommand,
  runNetworkCommand,
  runSettingCommand,
  runViewModeCommand,
  runViewportCommand,
} from './driver-session-ops.js';

export async function runLoadCommand(
  page: Page,
  session: SessionRecord,
  args: {
    readonly fixture?: string;
    readonly seed?: number;
    readonly preset?: string;
    readonly positionPath?: string;
  },
): Promise<QaCommandResponse> {
  const before = await inspectPage(page, session);
  const cmd = args.positionPath !== undefined
    ? `load --position ${args.positionPath}`
    : `load ${args.fixture ?? 'manual-sorting'}`;

  if (args.positionPath !== undefined) {
    const jsonl = fs.readFileSync(args.positionPath, 'utf8');
    await page.evaluate(async (raw: string) => {
      const qa = (window as unknown as { __MAHJONG_QA__?: { loadPosition: (p: string) => Promise<void> } }).__MAHJONG_QA__;
      if (qa === undefined) {
        throw new Error('__MAHJONG_QA__ not available');
      }
      await qa.loadPosition(raw);
    }, jsonl);
  } else {
    const fixture = args.fixture ?? 'manual-sorting';
    await page.evaluate(
      async (params: { readonly fixture: string; readonly seed?: number; readonly preset?: string }) => {
        const qa = (window as unknown as {
          __MAHJONG_QA__?: { loadFixture: (f: string, s?: number, p?: string) => Promise<void> };
        }).__MAHJONG_QA__;
        if (qa === undefined) {
          throw new Error('__MAHJONG_QA__ not available');
        }
        await qa.loadFixture(params.fixture, params.seed, params.preset);
      },
      {
        fixture,
        ...(args.seed !== undefined ? { seed: args.seed } : {}),
        ...(args.preset !== undefined ? { preset: args.preset } : {}),
      },
    );
  }
  await page.waitForTimeout(WAIT_ACTION_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

function hasWinActionSettled(before: QaInspectResult, after: QaInspectResult): boolean {
  const beforeRej = before.gesture_diagnostics.rejected_commands_count ?? 0;
  const afterRej = after.gesture_diagnostics.rejected_commands_count ?? 0;
  const hasNewNotice = after.last_notice !== null && after.last_notice !== before.last_notice;
  return (
    after.modal_kind === 'settlement' ||
    after.phase === 'settlement' ||
    after.phase === 'finished' ||
    after.settlement !== null ||
    hasNewNotice ||
    afterRej > beforeRej
  );
}

export async function runActionCommand(
  page: Page,
  session: SessionRecord,
  actionId: string,
): Promise<QaCommandResponse> {
  const cmd = `action ${actionId}`;
  const before = await inspectPage(page, session);
  const selectorMap: Readonly<Record<string, string>> = {
    chi: '[data-testid="call-btn-chi"]',
    pong: '[data-testid="call-btn-pong"]',
    kong: '[data-testid="call-btn-kong"]',
    win: '[data-testid="call-btn-win"]',
    pass: '[data-testid="call-btn-pass"]',
    draw: '[data-testid="hud-draw-btn"]',
    'confirm-exchange': '[data-testid="exchange-confirm-btn"]',
    'missing-wan': '[data-testid="missing-suit-Wan"]',
    'missing-tong': '[data-testid="missing-suit-Tong"]',
    'missing-tiao': '[data-testid="missing-suit-Tiao"]',
  };
  const selector = selectorMap[actionId] ?? `[data-testid="${actionId}"]`;
  const loc = page.locator(selector).first();
  if ((await loc.count()) === 0) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Action control "${actionId}" not visible`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  if (typeof loc.isDisabled === 'function' && (await loc.isDisabled())) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Action control "${actionId}" is disabled`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  await loc.click();
  await page.waitForTimeout(WAIT_ACTION_MS);
  let after = await inspectPage(page, session);
  if (actionId === 'win') {
    for (let i = 0; i < ACTION_SETTLE_MAX_POLLS; i += 1) {
      if (hasWinActionSettled(before, after)) {
        break;
      }
      await page.waitForTimeout(ACTION_SETTLE_POLL_MS);
      after = await inspectPage(page, session);
    }
  }
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

async function dismissOpenModals(page: Page): Promise<void> {
  const closeSelectors = [
    '[data-testid="disambiguation-cancel-btn"]',
    '[data-testid="replay-close-btn"]',
    '[data-testid="settings-close-btn"]',
    '[data-testid="rules-close-btn"]',
    '[data-testid="god-view-exit-btn"]',
  ];
  for (const sel of closeSelectors) {
    const loc = page.locator(sel).first();
    if ((await loc.count()) > 0) {
      await loc.click();
      await page.waitForTimeout(WAIT_SHORT_MS);
    }
  }
}

export async function runNavigateCommand(
  page: Page,
  session: SessionRecord,
  route: string,
): Promise<QaCommandResponse> {
  const cmd = `navigate ${route}`;
  const before = await inspectPage(page, session);
  if (route === 'home' && before.modal_kind === 'settlement') {
    const settlementHomeBtn = page.locator('[data-testid="settlement-home-btn"]').first();
    if ((await settlementHomeBtn.count()) > 0) {
      await settlementHomeBtn.click();
      await page.waitForTimeout(WAIT_SETTLE_MS);
      const after = await inspectPage(page, session);
      return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
    }
  }
  if (route === 'home' && (before.modal_kind !== null || before.god_view_open)) {
    await dismissOpenModals(page);
    if (before.screen === 'home') {
      const after = await inspectPage(page, session);
      return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
    }
  }
  const routeSelectors: Readonly<Record<string, string>> = {
    setup: '[data-testid="home-start-match-btn"]',
    replay: '[data-testid="home-replay-btn"]',
    settings: before.screen === 'table' ? '[data-testid="hud-settings-btn"]' : '[data-testid="home-settings-btn"]',
    rules: before.screen === 'table' ? '[data-testid="hud-rules-btn"]' : '[data-testid="home-rules-btn"]',
    home: before.screen === 'setup' ? '[data-testid="setup-back-btn"]' : '[data-testid="hud-home-btn"]',
  };
  const selector = routeSelectors[route];
  if (selector === undefined || (await page.locator(selector).count()) === 0) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Cannot navigate to "${route}" from screen "${before.screen}"`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  await page.locator(selector).first().click();
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runSetupCommand(
  page: Page,
  session: SessionRecord,
  opts: { readonly preset?: string; readonly search?: string; readonly start?: boolean },
): Promise<QaCommandResponse> {
  const cmd = `setup ${JSON.stringify(opts)}`;
  const before = await inspectPage(page, session);
  let mutated = false;
  const reject = async (reason: string): Promise<QaCommandResponse> => ({
    status: 'rejected',
    command_dispatched: cmd,
    reason,
    before,
    after: mutated ? await inspectPage(page, session) : before,
    artifacts: buildLogArtifacts(session),
  });
  if (before.screen !== 'home' && before.screen !== 'setup') {
    return reject(`Setup command requires home or setup screen, got "${before.screen}"`);
  }
  if (before.screen === 'home') {
    const startMatchBtn = page.locator('[data-testid="home-start-match-btn"]').first();
    if ((await startMatchBtn.count()) === 0) {
      return reject('Start match button not visible on home screen');
    }
    await startMatchBtn.click();
    mutated = true;
    await page.waitForTimeout(WAIT_SHORT_MS);
  }
  if (opts.search !== undefined) {
    const searchInput = page.locator('[data-testid="preset-search-input"]').first();
    if ((await searchInput.count()) === 0) {
      return reject('Preset search input not visible');
    }
    await searchInput.fill(opts.search);
    mutated = true;
  }
  if (opts.preset !== undefined) {
    const card = page.locator(`[data-testid="preset-card-${opts.preset}"]`).first();
    if ((await card.count()) === 0) {
      return reject(`Preset card "${opts.preset}" not visible`);
    }
    await card.click();
    mutated = true;
  }
  if (opts.start === true) {
    const startBtn = page.locator('[data-testid="setup-start-btn"]').first();
    if ((await startBtn.count()) === 0 || (typeof startBtn.isDisabled === 'function' && (await startBtn.isDisabled()))) {
      return reject('Setup start button is unavailable or disabled');
    }
    await startBtn.click();
    await page.waitForTimeout(WAIT_DISCARD_MS);
  }
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runUndoCommand(page: Page, session: SessionRecord): Promise<QaCommandResponse> {
  const before = await inspectPage(page, session);
  const selector =
    before.modal_kind === 'settlement'
      ? '[data-testid="settlement-undo-btn"]'
      : '[data-testid="hud-undo-btn"]';
  const btn = page.locator(selector).first();
  if ((await btn.count()) === 0 || (typeof btn.isDisabled === 'function' && (await btn.isDisabled()))) {
    return {
      status: 'rejected',
      command_dispatched: 'undo',
      reason: 'Undo button is disabled or not visible',
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  await btn.click();
  await page.waitForTimeout(WAIT_ACTION_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: 'undo', before, after, artifacts: buildLogArtifacts(session) };
}
