import type { Page } from 'playwright';

import {
  WAIT_SETTLE_MS,
  WAIT_SHORT_MS,
  WAIT_VIEWPORT_MS,
} from './constants.js';
import { applyCdpDeviceMetrics, getActiveCdpDeviceMetrics } from './daemon-helpers.js';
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

const SUPPORTED_SETTING_KEYS: ReadonlySet<string> = new Set([
  'discardTimerSeconds',
  'responseTimerSeconds',
  'promptsEnabled',
  'tileFaceStyle',
  'feltColor',
  'tileBackColor',
  'locale',
]);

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
  } else if (key === 'feltColor') {
    const swatch = page.locator(`[data-testid="setting-felt-${value.replace('#', '').toLowerCase()}"]`).first();
    if ((await swatch.count()) === 0) {
      throw new Error(`Unsupported feltColor swatch: ${value}`);
    }
    await swatch.click();
  } else if (key === 'tileBackColor') {
    const swatch = page.locator(`[data-testid="setting-back-${value.replace('#', '').toLowerCase()}"]`).first();
    if ((await swatch.count()) === 0) {
      throw new Error(`Unsupported tileBackColor swatch: ${value}`);
    }
    await swatch.click();
  } else {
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
  if (!SUPPORTED_SETTING_KEYS.has(key)) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Unsupported setting key "${key}"`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  const openBtn = panel === 'table' ? '[data-testid="hud-settings-btn"]' : '[data-testid="home-settings-btn"]';
  const hadModal = before.modal_kind === 'settings';
  if (!hadModal) {
    if ((await page.locator(openBtn).count()) === 0) {
      return {
        status: 'rejected',
        command_dispatched: cmd,
        reason: `Settings control is not accessible from screen "${before.screen}"`,
        before,
        after: before,
        artifacts: buildLogArtifacts(session),
      };
    }
    await page.locator(openBtn).click();
    await page.waitForTimeout(WAIT_SHORT_MS);
  }
  try {
    await applySettingControl(page, key, value);
  } finally {
    if (!hadModal && (await page.locator('[data-testid="settings-close-btn"]').count()) > 0) {
      await page.locator('[data-testid="settings-close-btn"]').click();
    }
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
  const cmd = `locale ${rawLocale}`;
  const before = await inspectPage(page, session);
  const mapped = LOCALE_MAP[rawLocale];
  if (mapped === undefined) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Unsupported locale "${rawLocale}"`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  if (before.modal_kind !== 'settings' && before.screen !== 'table' && before.screen !== 'home') {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Locale cannot be changed from screen "${before.screen}" without Settings button`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  const panel = before.screen === 'table' ? 'table' : 'game';
  return runSettingCommand(page, session, 'locale', mapped, panel);
}

export async function runViewportCommand(
  page: Page,
  session: SessionRecord,
  viewportRaw: string,
  dpr?: number,
): Promise<QaCommandResponse> {
  const cmd =
    dpr !== undefined ? `viewport ${viewportRaw} --dpr ${String(dpr)}` : `viewport ${viewportRaw}`;
  const before = await inspectPage(page, session);
  if (dpr !== undefined && (!Number.isFinite(dpr) || dpr <= 0)) {
    return {
      status: 'rejected',
      command_dispatched: cmd,
      reason: `Invalid DPR value: ${String(dpr)}`,
      before,
      after: before,
      artifacts: buildLogArtifacts(session),
    };
  }
  const size = parseViewport(viewportRaw);
  const sameDimensions =
    before.viewport.width === size.width && before.viewport.height === size.height;
  if (!sameDimensions) {
    await page.setViewportSize(size);
  }
  if (dpr !== undefined) {
    await applyCdpDeviceMetrics(page, size, dpr, true);
  } else {
    const active = getActiveCdpDeviceMetrics(page);
    if (active !== undefined) {
      await applyCdpDeviceMetrics(page, size, active.dpr, true);
    }
  }
  await page.waitForTimeout(WAIT_VIEWPORT_MS);
  const after = await inspectPage(page, session);
  return {
    status: 'ok',
    command_dispatched: cmd,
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
    const btn = page.locator('[data-testid="hud-god-view-btn"]').first();
    if ((await btn.count()) === 0) {
      return {
        status: 'rejected',
        command_dispatched: cmd,
        reason: `God view toggle not available on screen "${before.screen}"`,
        before,
        after: before,
        artifacts: buildLogArtifacts(session),
      };
    }
    await btn.click();
  } else if (mode === 'seat' && before.god_view_open) {
    const btn = page.locator('[data-testid="god-view-exit-btn"]').first();
    if ((await btn.count()) === 0) {
      return {
        status: 'rejected',
        command_dispatched: cmd,
        reason: 'God view exit control not visible',
        before,
        after: before,
        artifacts: buildLogArtifacts(session),
      };
    }
    await btn.click();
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
