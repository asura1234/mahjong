import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const pkgDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

await Promise.all([
  build({
    entryPoints: [path.join(pkgDir, 'src/cli.ts')],
    outfile: path.join(pkgDir, 'dist/cli.mjs'),
    bundle: true,
    platform: 'node',
    format: 'esm',
    target: 'node22',
    external: ['playwright', 'playwright-core', 'electron'],
  }),
  build({
    entryPoints: [path.join(pkgDir, 'src/daemon-entry.ts')],
    outfile: path.join(pkgDir, 'dist/daemon.mjs'),
    bundle: true,
    platform: 'node',
    format: 'esm',
    target: 'node22',
    external: ['playwright', 'playwright-core', 'electron'],
  }),
]);
