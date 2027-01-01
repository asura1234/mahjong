import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const appDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const rootDir = path.resolve(appDir, '..', '..');

const alias = {
  '@mahjong/ui-contract': path.join(rootDir, 'packages/ui-contract/src/index.ts'),
  '@mahjong/engine-bridge/host': path.join(rootDir, 'packages/engine-bridge/src/host/index.ts'),
  '@mahjong/engine-bridge': path.join(rootDir, 'packages/engine-bridge/src/index.ts'),
  '@mahjong/game-storage/host': path.join(rootDir, 'packages/game-storage/src/host/index.ts'),
  '@mahjong/game-storage': path.join(rootDir, 'packages/game-storage/src/index.ts'),
};

await Promise.all([
  build({
    entryPoints: [path.join(appDir, 'src/main/main.ts')],
    outfile: path.join(appDir, 'dist/main.mjs'),
    bundle: true,
    platform: 'node',
    format: 'esm',
    target: 'node22',
    external: ['electron'],
    alias,
  }),
  build({
    entryPoints: [path.join(appDir, 'src/utility/utility.ts')],
    outfile: path.join(appDir, 'dist/utility.mjs'),
    bundle: true,
    platform: 'node',
    format: 'esm',
    target: 'node22',
    external: ['electron'],
    alias,
  }),
  build({
    entryPoints: [path.join(appDir, 'src/preload/preload.ts')],
    outfile: path.join(appDir, 'dist/preload.cjs'),
    bundle: true,
    platform: 'node',
    format: 'cjs',
    target: 'node22',
    external: ['electron'],
    alias,
  }),
]);
