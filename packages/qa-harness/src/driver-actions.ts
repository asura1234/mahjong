import fs from 'node:fs';

import type { Page } from 'playwright';

import {
  WAIT_ACTION_MS,
  WAIT_DISCARD_MS,
  WAIT_SETTLE_MS,
  WAIT_SHORT_MS,
  WAIT_VIEWPORT_MS,
} from './constants.js';
import { buildLogArtifacts, inspectPage } from './driver-inspect.js';
import { parseViewport } from './session-store.js';
import type { QaCommandResponse, SessionRecord } from './types.js';

const LOCALE_MAP: Readonly<Record<string, string>> = {
  'zh-CN': 'zh-Hans',
  'zh-Hans': 'zh-Hans',
  'zh-TW': 'zh-Hant',
  'zh-Hant': 'zh-Hant',
  en: 'en',
  ja: 'ja',
  ko: 'ko',
};

export async function runLoadCommand(
  page: Page,
  session: SessionRecord,
  args: { readonly fixture?: string; readonly seed?: number; readonly positionPath?: string },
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
      async (params: { readonly fixture: string; readonly seed?: number }) => {
        const qa = (window as unknown as {
          __MAHJONG_QA__?: { loadFixture: (f: string, s?: number) => Promise<void> };
        }).__MAHJONG_QA__;
        if (qa === undefined) {
          throw new Error('__MAHJONG_QA__ not available');
        }
        await qa.loadFixture(params.fixture, params.seed);
      },
      args.seed !== undefined ? { fixture, seed: args.seed } : { fixture },
    );
  }
  await page.waitForTimeout(WAIT_ACTION_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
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
  await loc.click();
  await page.waitForTimeout(WAIT_ACTION_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runNavigateCommand(
  page: Page,
  session: SessionRecord,
  route: string,
): Promise<QaCommandResponse> {
  const cmd = `navigate ${route}`;
  const before = await inspectPage(page, session);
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
  if (before.screen === 'home') {
    await page.locator('[data-testid="home-start-match-btn"]').click();
    await page.waitForTimeout(WAIT_SHORT_MS);
  }
  if (opts.search !== undefined) {
    await page.locator('[data-testid="preset-search-input"]').fill(opts.search);
  }
  if (opts.preset !== undefined) {
    await page.locator(`[data-testid="preset-card-${opts.preset}"]`).first().click();
  }
  if (opts.start === true) {
    await page.locator('[data-testid="setup-start-btn"]').click();
    await page.waitForTimeout(WAIT_DISCARD_MS);
  }
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runUndoCommand(page: Page, session: SessionRecord): Promise<QaCommandResponse> {
  const before = await inspectPage(page, session);
  const btn = page.locator('[data-testid="hud-undo-btn"]');
  if ((await btn.count()) === 0 || (await btn.isDisabled())) {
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

async function applySettingControl(page: Page, key: string, value: string): Promise<void> {
  if (key === 'discardTimerSeconds') {
    await page.locator('[data-testid="setting-discard-timer"]').selectOption(value);
  } else if (key === 'responseTimerSeconds') {
    await page.locator('[data-testid="setting-response-timer"]').fill(value);
  } else if (key === 'promptsEnabled') {
    const box = page.locator('[data-testid="setting-prompts"]');
    const want = value === 'true' || value === '1' || value === 'on';
    if ((await box.isChecked()) !== want) {
      await box.click();
    }
  } else if (key === 'tileFaceStyle') {
    await page.locator('[data-testid="setting-tile-face-style"]').selectOption(value);
  } else if (key === 'locale') {
    await page.locator('[data-testid="setting-language"]').selectOption(LOCALE_MAP[value] ?? value);
  }
}

export async function runSettingCommand(
  page: Page,
  session: SessionRecord,
  key: string,
  value: string,
  panel: 'game' | 'table' = 'game',
): Promise<QaCommandResponse> {
  const cmd = `setting ${key} ${value} --panel ${panel}`;
  const before = await inspectPage(page, session);
  const openBtn = panel === 'table' ? '[data-testid="hud-settings-btn"]' : '[data-testid="home-settings-btn"]';
  const hadModal = before.modal_kind === 'settings';
  if (!hadModal && (await page.locator(openBtn).count()) > 0) {
    await page.locator(openBtn).click();
    await page.waitForTimeout(WAIT_SHORT_MS);
  }
  await applySettingControl(page, key, value);
  if (!hadModal && (await page.locator('[data-testid="settings-close-btn"]').count()) > 0) {
    await page.locator('[data-testid="settings-close-btn"]').click();
  }
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runLocaleCommand(
  page: Page,
  session: SessionRecord,
  rawLocale: string,
): Promise<QaCommandResponse> {
  const mapped = LOCALE_MAP[rawLocale];
  if (mapped === undefined) {
    const before = await inspectPage(page, session);
    return {
      status: 'rejected',
      command_dispatched: `locale ${rawLocale}`,
      reason: `Unsupported locale "${rawLocale}"`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  const before = await inspectPage(page, session);
  const panel = before.screen === 'table' ? 'table' : 'game';
  return runSettingCommand(page, session, 'locale', mapped, panel);
}

export async function runViewportCommand(
  page: Page,
  session: SessionRecord,
  viewportRaw: string,
): Promise<QaCommandResponse> {
  const before = await inspectPage(page, session);
  const size = parseViewport(viewportRaw);
  await page.setViewportSize(size);
  await page.waitForTimeout(WAIT_VIEWPORT_MS);
  const after = await inspectPage(page, session);
  return {
    status: 'ok',
    command_dispatched: `viewport ${viewportRaw}`,
    before,
    after,
    artifacts: buildLogArtifacts(session),
  };
}

export async function runViewModeCommand(
  page: Page,
  session: SessionRecord,
  mode: 'seat' | 'god',
): Promise<QaCommandResponse> {
  const cmd = `view-mode ${mode}`;
  const before = await inspectPage(page, session);
  if (mode === 'god' && !before.god_view_open) {
    await page.locator('[data-testid="hud-god-view-btn"]').click();
  } else if (mode === 'seat' && before.god_view_open) {
    await page.locator('[data-testid="god-view-exit-btn"]').click();
  }
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runClockCommand(
  page: Page,
  session: SessionRecord,
  sub: 'wait' | 'advance',
  ms: number,
): Promise<QaCommandResponse> {
  const cmd = `clock ${sub} ${String(ms)}`;
  const before = await inspectPage(page, session);
  if (sub === 'wait') {
    await page.waitForTimeout(ms);
  } else {
    await page.evaluate(async (delta: number) => {
      const qa = (window as unknown as {
        __MAHJONG_QA__?: { advanceClock: (d: number) => Promise<void> };
      }).__MAHJONG_QA__;
      await qa?.advanceClock(delta);
    }, ms);
  }
  await page.waitForTimeout(WAIT_SETTLE_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}

export async function runNetworkCommand(
  page: Page,
  session: SessionRecord,
  state: 'offline' | 'online',
): Promise<QaCommandResponse> {
  const cmd = `network ${state}`;
  const before = await inspectPage(page, session);
  await page.context().setOffline(state === 'offline');
  await page.evaluate((off: boolean) => {
    const qa = (window as unknown as { __MAHJONG_QA__?: { setOffline: (v: boolean) => void } }).__MAHJONG_QA__;
    qa?.setOffline(off);
  }, state === 'offline');
  await page.waitForTimeout(WAIT_SHORT_MS);
  const after = await inspectPage(page, session);
  return { status: 'ok', command_dispatched: cmd, before, after, artifacts: buildLogArtifacts(session) };
}
