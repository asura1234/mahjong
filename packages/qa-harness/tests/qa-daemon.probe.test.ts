import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

import { chromium, type Page } from 'playwright';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { httpJsonRequest } from '../src/cli-client.js';
import { runDaemonEntry } from '../src/daemon-entry.js';
import {
  applyCdpDeviceMetrics,
  captureCdpPngScreenshot,
  getActiveCdpDeviceMetrics,
  reapplyCdpDeviceMetrics,
} from '../src/daemon-helpers.js';
import { startSessionDaemon } from '../src/daemon.js';
import { allocateFreePort, sessionDirPath } from '../src/session-store.js';
import { startStaticWebServer } from '../src/static-server.js';
import type { SessionRecord } from '../src/types.js';

const tempDirs: string[] = [];

function makeTempDir(prefix: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  tempDirs.push(dir);
  return dir;
}

function makeFakeWebRepo(prefix: string): string {
  const repo = makeTempDir(prefix);
  const webDist = path.join(repo, 'apps', 'web', 'dist');
  fs.mkdirSync(webDist, { recursive: true });
  fs.writeFileSync(
    path.join(webDist, 'index.html'),
    `<!doctype html><html><body><script>
      window.__MAHJONG_QA__ = {
        inspect: () => ({
          screen: 'home',
          phase: null,
          game_id: null,
          preset_id: null,
          branch: null,
          offline: false,
          modal_kind: null,
          locale: 'en',
          last_notice: null,
          practice_god_view_used: false,
          god_view_open: false,
          canvas_frame_seq: 1,
          layout: null,
          timers: { discard_remaining_ms: null, response_remaining_ms: null, paused: true },
          gesture_diagnostics: { committed_commands_count: 0, cancelled_gestures_count: 0, active_pointer_owners: [] },
          seat_view: null,
          god_view: null
        })
      };
    </script></body></html>`,
    'utf8',
  );
  return repo;
}

function rawHttpRequest(options: {
  readonly port: number;
  readonly method: string;
  readonly path: string;
  readonly body?: string;
  readonly timeoutMs?: number;
}): Promise<{ readonly statusCode: number | null; readonly body: string; readonly timedOut: boolean }> {
  return new Promise((resolve) => {
    const req = http.request(
      {
        hostname: '127.0.0.1',
        port: options.port,
        path: options.path,
        method: options.method,
        headers:
          options.body !== undefined
            ? {
                'Content-Type': 'application/json; charset=utf-8',
                'Content-Length': Buffer.byteLength(options.body),
              }
            : {},
      },
      (res) => {
        const chunks: Buffer[] = [];
        res.on('data', (c: Buffer) => chunks.push(c));
        res.on('end', () => {
          resolve({
            statusCode: res.statusCode ?? null,
            body: Buffer.concat(chunks).toString('utf8'),
            timedOut: false,
          });
        });
      },
    );
    req.setTimeout(options.timeoutMs ?? 600, () => {
      req.destroy();
      resolve({ statusCode: null, body: '', timedOut: true });
    });
    req.on('error', () => {
      resolve({ statusCode: null, body: '', timedOut: true });
    });
    if (options.body !== undefined) {
      req.write(options.body);
    }
    req.end();
  });
}

afterEach(() => {
  vi.restoreAllMocks();
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('qa-harness daemon, helpers, and static server behavioral probes', () => {
  it('returns HTTP 400 or 404 without throwing uncaughtException on malformed percent-encoded URLs', async () => {
    const dist = makeTempDir('qa-static-uri-');
    fs.writeFileSync(path.join(dist, 'index.html'), '<h1>ok</h1>', 'utf8');
    const server = await startStaticWebServer(dist, 0);
    const uncaught: string[] = [];
    const onUncaught = (err: Error): void => {
      uncaught.push(`${err.name}: ${err.message}`);
    };
    process.on('uncaughtException', onUncaught);
    try {
      const res = await rawHttpRequest({
        port: server.port,
        method: 'GET',
        path: '/%ZZ',
        timeoutMs: 500,
      });
      expect(uncaught).toEqual([]);
      expect(res.timedOut).toBe(false);
      expect([400, 404]).toContain(res.statusCode);
    } finally {
      process.off('uncaughtException', onUncaught);
      await server.close();
    }
  });

  it('returns HTTP 404 or 500 without unhandled stream error when index.html disappears after server start', async () => {
    const dist = makeTempDir('qa-static-enoent-');
    const indexPath = path.join(dist, 'index.html');
    fs.writeFileSync(indexPath, '<h1>ok</h1>', 'utf8');
    const server = await startStaticWebServer(dist, 0);
    const uncaught: string[] = [];
    const onUncaught = (err: Error): void => {
      uncaught.push(`${err.name}: ${err.message}`);
    };
    process.on('uncaughtException', onUncaught);
    try {
      fs.unlinkSync(indexPath);
      const res = await rawHttpRequest({
        port: server.port,
        method: 'GET',
        path: '/missing-route',
        timeoutMs: 500,
      });
      expect(uncaught).toEqual([]);
      expect(res.timedOut).toBe(false);
      expect([404, 500]).toContain(res.statusCode);
    } finally {
      process.off('uncaughtException', onUncaught);
      await server.close();
    }
  });

  it('rejects Object.prototype command names on POST /cmd as Unknown command (HTTP 400)', async () => {
    const repo = makeFakeWebRepo('qa-daemon-proto-');
    const daemon = await startSessionDaemon({
      repoRoot: repo,
      sessionId: 'proto-check',
      target: 'web',
      keepProfile: false,
      viewport: { width: 800, height: 600 },
      dpr: 1,
      headless: true,
    });
    try {
      await expect(
        httpJsonRequest(daemon.record.control_port, 'POST', '/cmd', {
          command: 'toString',
          args: {},
        }),
      ).rejects.toThrow(/Unknown command/);
    } finally {
      await daemon.stop();
    }
  }, 20_000);

  it('returns HTTP 400 without unhandledRejection when POST /cmd receives malformed JSON', async () => {
    const repo = makeFakeWebRepo('qa-daemon-badjson-');
    const daemon = await startSessionDaemon({
      repoRoot: repo,
      sessionId: 'bad-json-check',
      target: 'web',
      keepProfile: false,
      viewport: { width: 800, height: 600 },
      dpr: 1,
      headless: true,
    });
    const rejections: string[] = [];
    const onRejection = (reason: unknown): void => {
      rejections.push(reason instanceof Error ? `${reason.name}: ${reason.message}` : String(reason));
    };
    process.on('unhandledRejection', onRejection);
    try {
      const res = await rawHttpRequest({
        port: daemon.record.control_port,
        method: 'POST',
        path: '/cmd',
        body: '{not-valid-json',
        timeoutMs: 500,
      });
      expect(rejections).toEqual([]);
      expect(res.timedOut).toBe(false);
      expect(res.statusCode).toBe(400);
    } finally {
      process.off('unhandledRejection', onRejection);
      await daemon.stop();
    }
  }, 20_000);

  it('ignores duplicate SIGTERM signals while shutdown is still pending in runDaemonEntry', async () => {
    let resolveStop: (() => void) | undefined;
    const stopPromise = new Promise<void>((resolve) => {
      resolveStop = resolve;
    });
    let stopCalls = 0;
    const exits: number[] = [];
    const signals = new Map<string, () => void>();
    const encoded = Buffer.from(JSON.stringify({ sessionId: 'dup-sig' }), 'utf8').toString('base64');
    await runDaemonEntry(['node', 'daemon.mjs', encoded], {
      startDaemon: () =>
        Promise.resolve({
          record: {} as SessionRecord,
          stop: () => {
            stopCalls += 1;
            return stopCalls === 1 ? stopPromise : Promise.resolve();
          },
        }),
      exit: (code) => {
        exits.push(code);
      },
      writeErr: () => undefined,
      onSignal: (sig, fn) => {
        signals.set(sig, fn);
      },
    });
    signals.get('SIGTERM')?.();
    signals.get('SIGTERM')?.();
    await new Promise((r) => setTimeout(r, 20));
    expect(exits).toEqual([]);
    resolveStop?.();
    await new Promise((r) => setTimeout(r, 20));
    expect(exits).toEqual([0]);
  });

  it('awaits in-flight teardown on concurrent daemon.stop() calls instead of resolving early', async () => {
    const repo = makeFakeWebRepo('qa-daemon-stop-race-');
    const daemon = await startSessionDaemon({
      repoRoot: repo,
      sessionId: 'stop-race',
      target: 'web',
      keepProfile: false,
      viewport: { width: 800, height: 600 },
      dpr: 1,
      headless: true,
    });
    const metaPath = path.join(sessionDirPath(repo, 'stop-race'), 'session.json');
    expect(fs.existsSync(metaPath)).toBe(true);
    const first = daemon.stop();
    const second = daemon.stop();
    await second;
    const metaExistsAfterSecondStop = fs.existsSync(metaPath);
    await first;
    expect(metaExistsAfterSecondStop).toBe(false);
  }, 20_000);

  it('closes control server promptly during stop() even while a clock wait RPC is in flight', async () => {
    const repo = makeFakeWebRepo('qa-daemon-inflight-');
    const daemon = await startSessionDaemon({
      repoRoot: repo,
      sessionId: 'inflight-stop',
      target: 'web',
      keepProfile: false,
      viewport: { width: 800, height: 600 },
      dpr: 1,
      headless: true,
    });
    const inFlightCmd = httpJsonRequest(daemon.record.control_port, 'POST', '/cmd', {
      command: 'clock',
      args: { sub: 'wait', ms: 3000 },
    }).catch(() => undefined);
    await new Promise((r) => setTimeout(r, 100));

    let stopCompletedBeforeTimeout = false;
    const stopTask = daemon.stop().then(() => {
      stopCompletedBeforeTimeout = true;
    });
    await Promise.race([
      stopTask,
      new Promise((r) => setTimeout(r, 1000)),
    ]);
    const finishedPromptly = stopCompletedBeforeTimeout;
    await Promise.all([inFlightCmd, stopTask]);
    expect(finishedPromptly).toBe(true);
  }, 20_000);

  it('closes the static web server when Chromium launch fails during startSessionDaemon', async () => {
    const repo = makeFakeWebRepo('qa-daemon-leak-');
    const profileDir = path.join(repo, 'saved-profile');
    fs.mkdirSync(profileDir, { recursive: true });
    const reservedPort = await allocateFreePort();
    fs.writeFileSync(
      path.join(profileDir, '.mahjong-web-port.json'),
      JSON.stringify({ app_port: reservedPort }),
      'utf8',
    );
    vi.spyOn(chromium, 'launchPersistentContext').mockRejectedValueOnce(new Error('browser launch boom'));

    await expect(
      startSessionDaemon({
        repoRoot: repo,
        sessionId: 'leak-check',
        target: 'web',
        profileDir,
        keepProfile: true,
        viewport: { width: 800, height: 600 },
        dpr: 1,
        headless: true,
      }),
    ).rejects.toThrow(/browser launch boom/);

    let stillReachable: boolean;
    try {
      const res = await fetch(`http://127.0.0.1:${String(reservedPort)}/`);
      stillReachable = res.status === 200;
    } catch {
      stillReachable = false;
    }
    expect(stillReachable).toBe(false);
  });

  it('evicts a detached CDP session and recovers on subsequent applyCdpDeviceMetrics calls', async () => {
    let calls = 0;
    const cdp1Send = vi
      .fn<(...args: unknown[]) => Promise<void>>()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValue(new Error('Target closed / Session detached'));
    const cdp2Send = vi.fn<(...args: unknown[]) => Promise<void>>().mockResolvedValue(undefined);
    const newCDPSession = vi.fn(() => {
      calls += 1;
      return Promise.resolve({ send: calls === 1 ? cdp1Send : cdp2Send });
    });
    const fakePage = {
      context: () => ({ newCDPSession }),
    } as unknown as Page;

    await applyCdpDeviceMetrics(fakePage, { width: 1280, height: 720 }, 2);
    expect(cdp1Send).toHaveBeenCalledTimes(1);

    await applyCdpDeviceMetrics(fakePage, { width: 1024, height: 640 }, 1, true);
    await reapplyCdpDeviceMetrics(fakePage);

    expect(newCDPSession).toHaveBeenCalledTimes(2);
    expect(cdp2Send).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1024,
      height: 640,
      deviceScaleFactor: 1,
      mobile: false,
    });

    const unsupportedPage = { context: () => ({}) } as unknown as Page;
    await applyCdpDeviceMetrics(unsupportedPage, { width: 800, height: 600 }, 2);
    expect(getActiveCdpDeviceMetrics(unsupportedPage)).toBeUndefined();
    expect(await captureCdpPngScreenshot(unsupportedPage, { width: 800, height: 600 }, 2)).toBeNull();
  });

  it('captures PNG bytes via CDP at active DPR and retries once on detached session', async () => {
    const samplePng = Buffer.from('89504e470d0a1a0a0000000d', 'hex');
    let sessionCount = 0;
    const staleSend = vi
      .fn<(...args: unknown[]) => Promise<unknown>>()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValue(new Error('Session closed'));
    const freshSend = vi.fn<(...args: unknown[]) => Promise<unknown>>((method: unknown) => {
      if (method === 'Page.captureScreenshot') {
        return Promise.resolve({ data: samplePng.toString('base64') });
      }
      return Promise.resolve({});
    });
    const newCDPSession = vi.fn(() => {
      sessionCount += 1;
      return Promise.resolve({ send: sessionCount === 1 ? staleSend : freshSend });
    });
    const page = { context: () => ({ newCDPSession }) } as unknown as Page;

    // Without active metrics or fallback, returns null cleanly.
    expect(await captureCdpPngScreenshot(page)).toBeNull();

    await applyCdpDeviceMetrics(page, { width: 1440, height: 900 }, 2);
    const png = await captureCdpPngScreenshot(page);
    expect(png).not.toBeNull();
    expect(png?.equals(samplePng)).toBe(true);
    expect(newCDPSession).toHaveBeenCalledTimes(2);
    expect(freshSend).toHaveBeenCalledWith('Page.captureScreenshot', {
      format: 'png',
      fromSurface: true,
    });
  });
});
