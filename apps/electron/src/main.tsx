import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { createElectronHostBindings } from './host/electron-host.js';
import { AppRoot } from './renderer/AppRoot.js';

async function mount(): Promise<void> {
  const container = document.getElementById('root');
  if (container === null) {
    return;
  }
  const { host, getRecordedLogs } = await createElectronHostBindings();
  createRoot(container).render(
    <StrictMode>
      <AppRoot host={host} getRecordedLogs={getRecordedLogs} />
    </StrictMode>,
  );
}

void mount();
