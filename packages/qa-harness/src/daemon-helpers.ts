import fs from 'node:fs';
import path from 'node:path';

import type { Page } from 'playwright';

import { allocateFreePort } from './session-store.js';
import { startStaticWebServer, type StaticWebServer } from './static-server.js';
import type { ViewportSize } from './types.js';

function readPersistedWebPort(profileDir: string): number | null {
  const file = path.join(profileDir, '.mahjong-web-port.json');
  if (!fs.existsSync(file)) {
    return null;
  }
  try {
    const parsed = JSON.parse(fs.readFileSync(file, 'utf8')) as { readonly app_port?: unknown };
    return typeof parsed.app_port === 'number' && parsed.app_port > 0 ? parsed.app_port : null;
  } catch {
    return null;
  }
}

function writePersistedWebPort(profileDir: string, port: number): void {
  fs.mkdirSync(profileDir, { recursive: true });
  const file = path.join(profileDir, '.mahjong-web-port.json');
  fs.writeFileSync(file, `${JSON.stringify({ app_port: port })}\n`, 'utf8');
}

export async function startWebServerWithProfilePort(
  webDist: string,
  profileDir: string,
  persistPort: boolean,
): Promise<StaticWebServer> {
  if (persistPort) {
    const savedPort = readPersistedWebPort(profileDir);
    if (savedPort !== null) {
      try {
        return await startStaticWebServer(webDist, savedPort);
      } catch {
        // Saved port busy; fall back to a fresh free port below.
      }
    }
  }
  const appPort = await allocateFreePort();
  const server = await startStaticWebServer(webDist, appPort);
  if (persistPort) {
    writePersistedWebPort(profileDir, server.port);
  }
  return server;
}

interface CdpSessionLike {
  send(method: string, params: Record<string, unknown>): Promise<unknown>;
}

const pageCdpSessions = new WeakMap<Page, CdpSessionLike>();

export async function applyCdpDeviceMetrics(
  page: Page,
  viewport: ViewportSize,
  dpr: number,
): Promise<void> {
  const ctx = page.context() as { newCDPSession?: (p: Page) => Promise<CdpSessionLike> };
  if (typeof ctx.newCDPSession !== 'function') {
    return;
  }
  try {
    let cdp = pageCdpSessions.get(page);
    if (cdp === undefined) {
      cdp = await ctx.newCDPSession(page);
      pageCdpSessions.set(page, cdp);
    }
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: viewport.width,
      height: viewport.height,
      deviceScaleFactor: dpr,
      mobile: false,
    });
  } catch {
    // Best-effort DPR override for environments supporting CDP emulation.
  }
}
