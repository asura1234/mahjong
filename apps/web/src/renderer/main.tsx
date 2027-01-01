import type { LogRecord, MahjongHostBindings } from '@mahjong/ui-contract';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { AppRoot } from './AppRoot.js';

interface WebHostBundleLike {
  readonly host: MahjongHostBindings;
  readonly getRecordedLogs: () => readonly LogRecord[];
}

declare global {
  interface Window {
    __MAHJONG_WEB_HOST_FACTORY__?: () => WebHostBundleLike;
  }
}

export function mountWebApp(): boolean {
  const container = document.getElementById('root');
  const factory = window.__MAHJONG_WEB_HOST_FACTORY__;
  if (container === null || factory === undefined) {
    return false;
  }
  const { host, getRecordedLogs } = factory();
  createRoot(container).render(
    <StrictMode>
      <AppRoot host={host} getRecordedLogs={getRecordedLogs} />
    </StrictMode>,
  );
  return true;
}

mountWebApp();
