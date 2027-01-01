import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { createElectronHostBindings } from './electron-host.js';
import { AppRoot } from './AppRoot.js';

export async function mountElectronApp(): Promise<boolean> {
  const container = document.getElementById('root');
  if (container === null) {
    return false;
  }
  const { host, getRecordedLogs } = await createElectronHostBindings();
  createRoot(container).render(
    <StrictMode>
      <AppRoot host={host} getRecordedLogs={getRecordedLogs} />
    </StrictMode>,
  );
  return true;
}

void mountElectronApp();
