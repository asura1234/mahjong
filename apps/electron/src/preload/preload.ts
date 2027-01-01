import type { ElectronPreloadApi, LogRecord } from '@mahjong/ui-contract';
import { contextBridge, ipcRenderer } from 'electron';

const api: ElectronPreloadApi = {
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
