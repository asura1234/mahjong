import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { createStructuredLogger, type LogRecord } from '@mahjong/ui-contract';
import { app, BrowserWindow, ipcMain, utilityProcess } from 'electron';

import { parseElectronCliArgs } from './cli-args.js';
import { createNdjsonFileLogSink } from './log-sink.js';

interface PendingUtilityCall {
  readonly resolve: (value: unknown) => void;
  readonly reject: (reason: Error) => void;
}

const currentDir = path.dirname(fileURLToPath(import.meta.url));

function startUtilityWorker(
  launch: ReturnType<typeof parseElectronCliArgs>,
  logSink: ReturnType<typeof createNdjsonFileLogSink>,
  pendingCalls: Map<number, PendingUtilityCall>,
): Electron.UtilityProcess {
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
  const args: string[] = ['--wasm-path', wasmPath, '--session-id', launch.sessionId];
  if (launch.profileDir !== null) {
    args.push('--profile', path.resolve(launch.profileDir));
  }
  const child = utilityProcess.fork(utilityScript, args);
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
      readonly error?: { readonly message: string };
    };
    const pending = pendingCalls.get(resp.id);
    if (pending === undefined) {
      return;
    }
    pendingCalls.delete(resp.id);
    if (resp.ok) {
      pending.resolve(resp.result);
    } else {
      pending.reject(new Error(resp.error?.message ?? 'Utility process error'));
    }
  });
  return child;
}

export async function bootElectronApp(argv: readonly string[] = process.argv): Promise<void> {
  const launch = parseElectronCliArgs(argv);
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
    worker: Electron.UtilityProcess,
    channel: 'engine' | 'storage',
    method: string,
    payload: unknown,
  ): Promise<unknown> => {
    nextRpcId += 1;
    const id = nextRpcId;
    return new Promise((resolve, reject) => {
      pendingCalls.set(id, { resolve, reject });
      worker.postMessage({ id, channel, method, payload });
    });
  };

  await app.whenReady();
  const worker = startUtilityWorker(launch, logSink, pendingCalls);

  ipcMain.handle('mahjong:engine', (_event, method: string, payload: unknown) =>
    invokeUtility(worker, 'engine', method, payload),
  );
  ipcMain.handle('mahjong:storage', (_event, method: string, payload: unknown) =>
    invokeUtility(worker, 'storage', method, payload),
  );
  ipcMain.handle('mahjong:launch-info', () => ({
    sessionId: launch.sessionId,
    fixtureId: launch.fixtureId,
    seed: launch.seed,
  }));
  ipcMain.on('mahjong:log', (_event, record: LogRecord) => {
    logSink.emit(record);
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

  if (launch.rendererUrl !== null) {
    await win.loadURL(launch.rendererUrl);
  } else {
    const rendererIndex = path.resolve(currentDir, 'renderer', 'index.html');
    await win.loadFile(rendererIndex);
  }

  app.on('window-all-closed', () => {
    worker.kill();
    app.quit();
  });
}

/* v8 ignore start -- Electron main runtime bootstrap */
if (Object.hasOwn(process.versions, 'electron')) {
  void bootElectronApp();
}
/* v8 ignore stop */
