import path from 'node:path';
import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const appDir = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(appDir, '..', '..');

export default defineConfig({
  root: appDir,
  plugins: [react()],
  resolve: {
    alias: {
      '@mahjong/ui-contract': path.join(rootDir, 'packages/ui-contract/src/index.ts'),
      '@mahjong/i18n': path.join(rootDir, 'packages/i18n/src/index.ts'),
      '@mahjong/engine-bridge': path.join(rootDir, 'packages/engine-bridge/src/index.ts'),
      '@mahjong/game-storage': path.join(rootDir, 'packages/game-storage/src/index.ts'),
      '@mahjong/game-store': path.join(rootDir, 'packages/game-store/src/index.ts'),
      '@mahjong/table-renderer': path.join(rootDir, 'packages/table-renderer/src/index.ts'),
      '@mahjong/table-gestures': path.join(rootDir, 'packages/table-gestures/src/index.ts'),
      '@mahjong/ui/styles.css': path.join(rootDir, 'packages/ui/src/styles.css'),
      '@mahjong/ui': path.join(rootDir, 'packages/ui/src/index.ts'),
      '@mahjong/mahjong-app': path.join(rootDir, 'packages/mahjong-app/src/index.ts'),
      '@mahjong/wasm-web': path.join(rootDir, 'packages/engine-bridge/wasm/web/mahjong_bindings.js'),
    },
  },
  worker: {
    format: 'es',
  },
  build: {
    outDir: path.join(appDir, 'dist'),
    emptyOutDir: true,
    target: 'es2022',
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: false,
  },
});
