import fs from 'node:fs';
import type http from 'node:http';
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
    try {
      writePersistedWebPort(profileDir, server.port);
    } catch (error: unknown) {
      await server.close().catch(() => undefined);
      throw error;
    }
  }
  return server;
}

interface CdpSessionLike {
  send(method: string, params?: Record<string, unknown>): Promise<unknown>;
}

export interface ActiveDeviceMetrics {
  readonly viewport: ViewportSize;
  readonly dpr: number;
}

const pageCdpSessions = new WeakMap<Page, CdpSessionLike>();
const pageActiveMetrics = new WeakMap<Page, ActiveDeviceMetrics>();

export function getActiveCdpDeviceMetrics(page: Page): ActiveDeviceMetrics | undefined {
  return pageActiveMetrics.get(page);
}

async function sendCdpMetrics(
  cdp: CdpSessionLike,
  viewport: ViewportSize,
  dpr: number,
  forceRefresh: boolean,
): Promise<void> {
  if (forceRefresh) {
    await cdp.send('Emulation.clearDeviceMetricsOverride');
  }
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: viewport.width,
    height: viewport.height,
    deviceScaleFactor: dpr,
    mobile: false,
  });
}

async function withCdpSession<T>(
  page: Page,
  action: (cdp: CdpSessionLike) => Promise<T>,
): Promise<T | null> {
  const ctx = page.context() as { newCDPSession?: (p: Page) => Promise<CdpSessionLike> };
  if (typeof ctx.newCDPSession !== 'function') {
    return null;
  }
  const existing = pageCdpSessions.get(page);
  try {
    const cdp = existing ?? (await ctx.newCDPSession(page));
    pageCdpSessions.set(page, cdp);
    return await action(cdp);
  } catch {
    pageCdpSessions.delete(page);
    if (existing === undefined) {
      return null;
    }
    try {
      const fresh = await ctx.newCDPSession(page);
      pageCdpSessions.set(page, fresh);
      return await action(fresh);
    } catch {
      pageCdpSessions.delete(page);
      return null;
    }
  }
}

export async function applyCdpDeviceMetrics(
  page: Page,
  viewport: ViewportSize,
  dpr: number,
  forceRefresh = false,
): Promise<void> {
  await withCdpSession(page, async (cdp) => {
    await sendCdpMetrics(cdp, viewport, dpr, forceRefresh);
    pageActiveMetrics.set(page, { viewport, dpr });
  });
}

export async function captureCdpPngScreenshot(
  page: Page,
  fallbackViewport?: ViewportSize,
  fallbackDpr?: number,
): Promise<Buffer | null> {
  const target =
    pageActiveMetrics.get(page) ??
    (fallbackViewport !== undefined && fallbackDpr !== undefined
      ? { viewport: fallbackViewport, dpr: fallbackDpr }
      : undefined);
  if (target === undefined) {
    return null;
  }
  return withCdpSession(page, async (cdp) => {
    await sendCdpMetrics(cdp, target.viewport, target.dpr, false);
    pageActiveMetrics.set(page, target);
    const res = (await cdp.send('Page.captureScreenshot', {
      format: 'png',
      fromSurface: true,
    })) as { readonly data?: unknown } | undefined;
    if (typeof res?.data !== 'string' || res.data.length === 0) {
      return null;
    }
    return Buffer.from(res.data, 'base64');
  });
}

export interface ParsedCommandBody {
  readonly command: string;
  readonly args: Readonly<Record<string, unknown>>;
}

function readHttpBody(req: http.IncomingMessage): Promise<string> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    req.on('data', (chunk: Buffer) => chunks.push(chunk));
    req.on('end', () => { resolve(Buffer.concat(chunks).toString('utf8')); });
    req.on('error', reject);
  });
}

export async function parseDaemonCommandBody(
  req: http.IncomingMessage,
): Promise<ParsedCommandBody | null> {
  try {
    const raw: unknown = JSON.parse(await readHttpBody(req));
    if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) {
      return null;
    }
    const rec = raw as { readonly command?: unknown; readonly args?: unknown };
    if (typeof rec.command !== 'string') {
      return null;
    }
    const args =
      rec.args !== null && typeof rec.args === 'object' && !Array.isArray(rec.args)
        ? (rec.args as Readonly<Record<string, unknown>>)
        : {};
    return { command: rec.command, args };
  } catch {
    return null;
  }
}

export async function reapplyCdpDeviceMetrics(
  page: Page,
  fallbackViewport?: ViewportSize,
  fallbackDpr?: number,
): Promise<void> {
  const active = pageActiveMetrics.get(page);
  if (active !== undefined) {
    await applyCdpDeviceMetrics(page, active.viewport, active.dpr, true);
    return;
  }
  if (fallbackViewport !== undefined && fallbackDpr !== undefined) {
    await applyCdpDeviceMetrics(page, fallbackViewport, fallbackDpr, true);
  }
}
