import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { createWebHostBindings } from './host/web-host.js';
import { AppRoot } from './renderer/AppRoot.js';

const container = document.getElementById('root');
if (container !== null) {
  const { host, getRecordedLogs } = createWebHostBindings();
  createRoot(container).render(
    <StrictMode>
      <AppRoot host={host} getRecordedLogs={getRecordedLogs} />
    </StrictMode>,
  );
}
