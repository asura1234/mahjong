import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

import {
  _electron as electronLauncher,
  chromium,
  type BrowserContext,
  type ConsoleMessage,
  type ElectronApplication,
  type Page,
} from 'playwright';

import { STOP_EXIT_DELAY_MS } from './constants.js';
import { DAEMON_COMMAND_HANDLERS, dispatchDaemonCommand } from './daemon-dispatch.js';
import {
  applyCdpDeviceMetrics,
  parseDaemonCommandBody,
  startWebServerWithProfilePort,
} from './daemon-helpers.js';
import {
  createNdjsonFileAdapter,
  createSessionLogWriter,
  type SessionLogWriter,
} from './logs.js';
import {
  allocateFreePort,
  cleanupSessionMetadata,
  readGitCommitSha,
  sessionDirPath,
  writeSessionRecord,
} from './session-store.js';
import type { LogLevel, NdjsonLogRecord, QaTarget, SessionRecord, ViewportSize } from './types.js';

export interface DaemonLaunchConfig {
  readonly repoRoot: string;
  readonly sessionId: string;
  readonly target: QaTarget;
  readonly profileDir?: string;
  readonly keepProfile: boolean;
  readonly viewport: ViewportSize;
  readonly dpr: number;
  readonly headless: boolean;
  readonly onExit?: () => void;
}

export function resolveElectronExecutable(repoRoot: string): string | undefined {
  const appElectronBin = path.join(repoRoot, 'apps', 'electron', 'node_modules', '.bin', 'electron');
  if (fs.existsSync(appElectronBin)) {
    return appElectronBin;
  }
  const rootElectronBin = path.join(repoRoot, 'node_modules', '.bin', 'electron');
  if (fs.existsSync(rootElectronBin)) {
    return rootElectronBin;
  }
  return undefined;
}

export function mapConsoleLevel(type: string): LogLevel {
  if (type === 'error') {
    return 'error';
  }
  if (type === 'warning') {
    return 'warn';
  }
  if (type === 'debug') {
    return 'debug';
  }
  return 'info';
}

export function wirePageLogging(page: Page, target: QaTarget, logWriter: SessionLogWriter): void {
  const onConsole = (msg: ConsoleMessage): void => {
    const text = msg.text();
    const prefix = '[MAHJONG_NDJSON]';
    if (text.startsWith(prefix)) {
      try {
        const parsed = JSON.parse(text.slice(prefix.length)) as NdjsonLogRecord;
        if (target === 'web') {
          logWriter.appendRaw(parsed);
        }
      } catch {
        logWriter.write('browser-console', 'warn', 'ndjson-parse', text);
      }
      return;
    }
    logWriter.write('browser-console', mapConsoleLevel(msg.type()), 'console', text);
  };

  page.on('console', onConsole);
  page.on('pageerror', (error: Error) => {
    logWriter.write('pageerror', 'error', 'uncaught', error.message, {
      stack: error.stack ?? '',
    });
  });
  page.on('worker', (worker) => {
    logWriter.write('worker', 'info', 'lifecycle', `Web worker attached: ${worker.url()}`);
  });
}

async function waitForQaBridge(page: Page): Promise<void> {
  await page.waitForFunction('typeof window.__MAHJONG_QA__ === "object"', undefined, {
    timeout: 15_000,
  });
}

function buildElectronLaunchArgs(
  config: DaemonLaunchConfig,
  profileDir: string,
  logPath: string,
): string[] {
  const electronMain = path.join(config.repoRoot, 'apps', 'electron', 'dist', 'main.mjs');
  const args = [
    electronMain,
    '--profile',
    profileDir,
    '--viewport',
    `${String(config.viewport.width)}x${String(config.viewport.height)}`,
    '--dpr',
    String(config.dpr),
    '--log-file',
    logPath,
    '--session-id',
    config.sessionId,
  ];
  if (config.headless) {
    args.push('--background');
  }
  return args;
}

export function buildElectronLaunchOptions(
  config: DaemonLaunchConfig,
  profileDir: string,
  logPath: string,
): { readonly executablePath?: string; readonly args: string[]; readonly cwd: string } {
  const args = buildElectronLaunchArgs(config, profileDir, logPath);
  const executablePath = resolveElectronExecutable(config.repoRoot);
  return {
    ...(executablePath !== undefined ? { executablePath } : {}),
    args,
    cwd: config.repoRoot,
  };
}

async function closeQuietly(closeFn: () => Promise<unknown>): Promise<void> {
  try {
    await closeFn();
  } catch {
    // Best-effort cleanup during startup rollback or shutdown.
  }
}

async function closeHttpServer(server: http.Server): Promise<void> {
  server.closeAllConnections();
  await new Promise<void>((res) => server.close(() => { res(); }));
}

async function handleCmdRequest(
  req: http.IncomingMessage,
  res: http.ServerResponse,
  page: Page,
  record: SessionRecord,
  logWriter: SessionLogWriter,
): Promise<void> {
  const body = await parseDaemonCommandBody(req);
  if (body === null) {
    res.statusCode = 400;
    res.end(JSON.stringify({ ok: false, error: 'Invalid JSON command payload' }));
    return;
  }
  if (!Object.hasOwn(DAEMON_COMMAND_HANDLERS, body.command)) {
    res.statusCode = 400;
    res.end(JSON.stringify({ ok: false, error: `Unknown command: ${body.command}` }));
    return;
  }
  try {
    const result = await dispatchDaemonCommand(page, record, body.command, body.args);
    res.end(JSON.stringify({ ok: true, result }));
  } catch (error: unknown) {
    const msg = error instanceof Error ? error.message : String(error);
    logWriter.write('cli', 'error', 'command', `${body.command} failed: ${msg}`);
    res.statusCode = 500;
    res.end(JSON.stringify({ ok: false, error: msg }));
  }
}

async function launchTargetPage(
  config: DaemonLaunchConfig,
  profileDir: string,
  logPath: string,
  logWriter: SessionLogWriter,
): Promise<{
  readonly page: Page;
  readonly appPort: number | null;
  readonly appPid: number | null;
  readonly close: () => Promise<void>;
}> {
  if (config.target === 'web') {
    const webDist = path.join(config.repoRoot, 'apps', 'web', 'dist');
    const persistPort = config.keepProfile || config.profileDir !== undefined;
    const server = await startWebServerWithProfilePort(webDist, profileDir, persistPort);
    let context: BrowserContext | null = null;
    try {
      context = await chromium.launchPersistentContext(profileDir, {
        headless: config.headless,
        viewport: config.viewport,
        deviceScaleFactor: config.dpr,
      });
      const page = context.pages()[0] ?? (await context.newPage());
      wirePageLogging(page, 'web', logWriter);
      await page.goto(`${server.url}/?sessionId=${encodeURIComponent(config.sessionId)}`);
      await waitForQaBridge(page);
      const activeContext = context;
      return {
        page,
        appPort: server.port,
        appPid: null,
        close: async () => {
          try {
            await activeContext.close();
          } finally {
            await server.close();
          }
        },
      };
    } catch (error: unknown) {
      if (context !== null) {
        const ctxToClose = context;
        await closeQuietly(() => ctxToClose.close());
      }
      await closeQuietly(() => server.close());
      throw error;
    }
  }

  const electronApp: ElectronApplication = await electronLauncher.launch(
    buildElectronLaunchOptions(config, profileDir, logPath),
  );
  try {
    const page = await electronApp.firstWindow();
    await page.setViewportSize(config.viewport);
    await applyCdpDeviceMetrics(page, config.viewport, config.dpr);
    wirePageLogging(page, 'electron', logWriter);
    await waitForQaBridge(page);
    return {
      page,
      appPort: null,
      appPid: electronApp.process().pid ?? null,
      close: async () => {
        await electronApp.close();
      },
    };
  } catch (error: unknown) {
    await closeQuietly(() => electronApp.close());
    throw error;
  }
}

export async function startSessionDaemon(config: DaemonLaunchConfig): Promise<{
  readonly record: SessionRecord;
  readonly stop: () => Promise<void>;
}> {
  const sDir = sessionDirPath(config.repoRoot, config.sessionId);
  const profileDir =
    config.profileDir !== undefined
      ? path.resolve(config.repoRoot, config.profileDir)
      : path.join(sDir, 'profile');
  const logPath = path.join(sDir, 'logs', 'events.ndjson');
  const logWriter = createSessionLogWriter(
    config.sessionId,
    config.target,
    createNdjsonFileAdapter(logPath),
  );
  logWriter.write('cli', 'info', 'session', `Starting ${config.target} session`, {
    viewport: config.viewport,
    dpr: config.dpr,
  });

  const targetHandle = await launchTargetPage(config, profileDir, logPath, logWriter);
  const controlPort = await allocateFreePort();
  const record: SessionRecord = {
    session_id: config.sessionId,
    target: config.target,
    commit_sha: readGitCommitSha(config.repoRoot),
    pid: process.pid,
    app_pid: targetHandle.appPid,
    control_port: controlPort,
    app_port: targetHandle.appPort,
    profile_dir: profileDir,
    log_path: logPath,
    viewport: config.viewport,
    dpr: config.dpr,
    keep_profile: config.keepProfile,
    started_at: new Date().toISOString(),
  };

  let stopPromise: Promise<void> | null = null;
  let exitScheduled = false;

  const scheduleStopExit = (): void => {
    if (exitScheduled) {
      return;
    }
    exitScheduled = true;
    setTimeout(() => {
      void closeQuietly(() => stop()).finally(() => {
        if (config.onExit !== undefined) {
          config.onExit();
        } else {
          process.exit(0);
        }
      });
    }, STOP_EXIT_DELAY_MS);
  };

  const server = http.createServer((req, res) => {
    void (async () => {
      res.setHeader('Content-Type', 'application/json; charset=utf-8');
      if (req.method === 'GET' && req.url === '/health') {
        res.end(JSON.stringify({ ok: true, session: record }));
        return;
      }
      if (req.method === 'POST' && req.url === '/stop') {
        res.end(JSON.stringify({ ok: true, stopped: record.session_id }));
        scheduleStopExit();
        return;
      }
      if (req.method === 'POST' && req.url === '/cmd') {
        await handleCmdRequest(req, res, targetHandle.page, record, logWriter);
        return;
      }
      res.statusCode = 404;
      res.end(JSON.stringify({ ok: false, error: 'Not found' }));
    })().catch(() => {
      if (!res.writableEnded) {
        res.statusCode = 500;
        res.end(JSON.stringify({ ok: false, error: 'Internal daemon error' }));
      }
    });
  });

  const stop = (): Promise<void> => {
    if (stopPromise !== null) {
      return stopPromise;
    }
    stopPromise = (async () => {
      logWriter.write('cli', 'info', 'session', 'Stopping session');
      await closeHttpServer(server);
      await closeQuietly(() => targetHandle.close());
      cleanupSessionMetadata(config.repoRoot, record);
    })();
    return stopPromise;
  };

  try {
    await new Promise<void>((resolve, reject) => {
      server.on('error', reject);
      server.listen(controlPort, '127.0.0.1', () => { resolve(); });
    });
    writeSessionRecord(config.repoRoot, record);
  } catch (error: unknown) {
    await closeHttpServer(server);
    await closeQuietly(() => targetHandle.close());
    throw error;
  }
  logWriter.write('cli', 'info', 'session', 'Session ready', {
    control_port: controlPort,
    app_port: targetHandle.appPort,
  });

  return { record, stop };
}
