import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { createStructuredLogger, type LoggerPort, type LogRecord } from '@mahjong/ui-contract';
import { app, BrowserWindow, ipcMain, utilityProcess } from 'electron';

import { parseElectronCliArgs, type ElectronLaunchOptions } from './cli-args.js';
import { createNdjsonFileLogSink } from './log-sink.js';

interface PendingUtilityCall {
  readonly resolve: (value: unknown) => void;
  readonly reject: (reason: Error) => void;
}

interface UtilityWorkerHandle {
  readonly child: Electron.UtilityProcess;
  readonly isExited: () => boolean;
}

const currentDir = path.dirname(fileURLToPath(import.meta.url));
const ALLOWED_LOOPBACK_HOSTS: ReadonlySet<string> = new Set([
  '127.0.0.1',
  'localhost',
  '[::1]',
  '::1',
]);

function assertLoopbackRendererUrl(rawUrl: string): string {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new Error(`Invalid renderer URL: ${rawUrl}`);
  }
  if (parsed.protocol !== 'http:' || !ALLOWED_LOOPBACK_HOSTS.has(parsed.hostname)) {
    throw new Error(`Disallowed renderer origin: ${rawUrl}`);
  }
  return rawUrl;
}

function resolveProfileDir(launch: ElectronLaunchOptions): string {
  return path.resolve(launch.profileDir ?? app.getPath('userData'));
}

function startUtilityWorker(
  launch: ElectronLaunchOptions,
  profileDir: string,
  logSink: ReturnType<typeof createNdjsonFileLogSink>,
  logger: LoggerPort,
  pendingCalls: Map<number, PendingUtilityCall>,
): UtilityWorkerHandle {
  const utilityScript = path.resolve(currentDir, 'utility.mjs');
  const workspaceRoot = path.resolve(currentDir, '..', '..', '..');
  const wasmPath = path.join(
    workspaceRoot,
    'packages',
    'engine-bridge',
    'wasm',
    'nodejs',
    'mahjong_bindings.js',
  );
  const args: string[] = [
    '--wasm-path',
    wasmPath,
    '--session-id',
    launch.sessionId,
    '--profile',
    profileDir,
  ];
  let exited = false;
  const child = utilityProcess.fork(utilityScript, args);
  child.on('exit', (code: number) => {
    exited = true;
    logger.error('electron-main', 'Utility worker exited', { exitCode: code });
    const err = new Error(`Utility process exited with code ${String(code)}`);
    for (const pending of pendingCalls.values()) {
      pending.reject(err);
    }
    pendingCalls.clear();
  });
  child.on('message', (message: unknown) => {
    if (message !== null && typeof message === 'object' && '__mahjong_log__' in message) {
      logSink.emit((message as { readonly __mahjong_log__: LogRecord }).__mahjong_log__);
      return;
    }
    if (message === null || typeof message !== 'object' || !('id' in message)) {
      return;
    }
    const resp = message as {
      readonly id: number;
      readonly ok: boolean;
      readonly result?: unknown;
      readonly error?: { readonly code?: string; readonly message: string; readonly block_reason?: string };
    };
    const pending = pendingCalls.get(resp.id);
    if (pending === undefined) {
      return;
    }
    pendingCalls.delete(resp.id);
    if (resp.ok) {
      pending.resolve(resp.result);
    } else {
      const errMsg = resp.error?.message ?? 'Utility process error';
      pending.reject(
        resp.error !== undefined ? new Error(errMsg, { cause: resp.error }) : new Error(errMsg),
      );
    }
  });
  return { child, isExited: () => exited };
}

function attachWindowNavigationGuards(win: Electron.BrowserWindow): void {
  const contents = (win as { readonly webContents?: Electron.WebContents }).webContents;
  contents?.setWindowOpenHandler(() => ({ action: 'deny' }));
}

export async function bootElectronApp(argv: readonly string[] = process.argv): Promise<void> {
  const launch = parseElectronCliArgs(argv);
  const validatedRendererUrl =
    launch.rendererUrl !== null ? assertLoopbackRendererUrl(launch.rendererUrl) : null;
  if (launch.profileDir !== null) {
    app.setPath('userData', path.resolve(launch.profileDir));
  }
  if (launch.dpr !== null) {
    app.commandLine.appendSwitch('force-device-scale-factor', String(launch.dpr));
  }

  const logSink = createNdjsonFileLogSink(launch.logFilePath);
  const logger = createStructuredLogger({
    sessionId: launch.sessionId,
    platform: 'electron',
    source: 'main',
    nowIso: () => new Date().toISOString(),
    adapter: logSink,
  });

  let nextRpcId = 0;
  const pendingCalls = new Map<number, PendingUtilityCall>();
  const invokeUtility = (
    workerHandle: UtilityWorkerHandle,
    channel: 'engine' | 'storage',
    method: string,
    payload: unknown,
  ): Promise<unknown> => {
    if (workerHandle.isExited()) {
      return Promise.reject(new Error('Utility process has exited'));
    }
    nextRpcId += 1;
    const id = nextRpcId;
    return new Promise((resolve, reject) => {
      pendingCalls.set(id, { resolve, reject });
      try {
        workerHandle.child.postMessage({ id, channel, method, payload });
      } catch (err: unknown) {
        pendingCalls.delete(id);
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    });
  };

  await app.whenReady();
  const profileDir = resolveProfileDir(launch);
  const workerHandle = startUtilityWorker(launch, profileDir, logSink, logger, pendingCalls);
  let workerKilled = false;
  const killWorkerOnce = (): void => {
    if (!workerKilled) {
      workerKilled = true;
      workerHandle.child.kill();
    }
  };
  app.on('window-all-closed', () => {
    killWorkerOnce();
    app.quit();
  });

  ipcMain.handle('mahjong:engine', (_event, method: string, payload: unknown) =>
    invokeUtility(workerHandle, 'engine', method, payload),
  );
  ipcMain.handle('mahjong:storage', (_event, method: string, payload: unknown) =>
    invokeUtility(workerHandle, 'storage', method, payload),
  );
  ipcMain.handle('mahjong:launch-info', () => ({
    sessionId: launch.sessionId,
    fixtureId: launch.fixtureId,
    seed: launch.seed,
  }));
  ipcMain.on('mahjong:log', (_event, record: unknown) => {
    if (record !== null && typeof record === 'object' && !Array.isArray(record)) {
      logSink.emit(record as LogRecord);
    }
  });

  if (launch.background && process.platform === 'darwin') {
    app.dock?.hide();
  }

  const preloadPath = path.resolve(currentDir, 'preload.cjs');
  const win = new BrowserWindow({
    width: launch.viewportWidth,
    height: launch.viewportHeight,
    useContentSize: true,
    show: !launch.background,
    backgroundColor: '#14634b',
    webPreferences: {
      preload: preloadPath,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  attachWindowNavigationGuards(win);

  if (launch.background) {
    win.once('ready-to-show', () => {
      win.showInactive();
    });
  }

  logger.info('electron-main', 'BrowserWindow initialized', {
    viewportWidth: launch.viewportWidth,
    viewportHeight: launch.viewportHeight,
    background: launch.background,
  });

  try {
    if (validatedRendererUrl !== null) {
      await win.loadURL(validatedRendererUrl);
    } else {
      const rendererIndex = path.resolve(currentDir, 'renderer', 'index.html');
      await win.loadFile(rendererIndex);
    }
  } catch (err: unknown) {
    killWorkerOnce();
    throw err;
  }
}

/* v8 ignore start -- Electron main runtime bootstrap */
if (Object.hasOwn(process.versions, 'electron')) {
  void bootElectronApp().catch(() => {
    app.quit();
  });
}
/* v8 ignore stop */
