import { createWebHostBindings } from './web-host.js';

declare global {
  interface Window {
    __MAHJONG_WEB_HOST_FACTORY__?: typeof createWebHostBindings;
  }
}

window.__MAHJONG_WEB_HOST_FACTORY__ = createWebHostBindings;
