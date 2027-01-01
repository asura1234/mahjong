import type { LogRecord } from '@mahjong/ui-contract';
import { contextBridge, ipcRenderer } from 'electron';

export interface MahjongElectronPreloadApi {
  readonly invokeEngine: (method: string, payload?: unknown) => Promise<unknown>;
  readonly invokeStorage: (method: string, payload?: unknown) => Promise<unknown>;
  readonly getLaunchInfo: () => Promise<{
    readonly sessionId: string;
    readonly fixtureId: string | null;
    readonly seed: number | null;
  }>;
  readonly emitLog: (record: LogRecord) => void;
}

const api: MahjongElectronPreloadApi = {
  invokeEngine: (method: string, payload?: unknown) =>
    ipcRenderer.invoke('mahjong:engine', method, payload),
  invokeStorage: (method: string, payload?: unknown) =>
    ipcRenderer.invoke('mahjong:storage', method, payload),
  getLaunchInfo: () => ipcRenderer.invoke('mahjong:launch-info'),
  emitLog: (record: LogRecord) => {
    ipcRenderer.send('mahjong:log', record);
  },
};

contextBridge.exposeInMainWorld('mahjongElectron', api);
