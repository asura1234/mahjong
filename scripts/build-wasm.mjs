import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const crateDir = path.join(rootDir, 'crates', 'mahjong-bindings');
const wasmRoot = path.join(rootDir, 'packages', 'engine-bridge', 'wasm');
const webOut = path.join(wasmRoot, 'web');
const nodeOut = path.join(wasmRoot, 'nodejs');

fs.mkdirSync(webOut, { recursive: true });
fs.mkdirSync(nodeOut, { recursive: true });

execFileSync('wasm-pack', ['build', crateDir, '--target', 'web', '--out-dir', webOut], {
  cwd: rootDir,
  stdio: 'inherit',
});

execFileSync('wasm-pack', ['build', crateDir, '--target', 'nodejs', '--out-dir', nodeOut], {
  cwd: rootDir,
  stdio: 'inherit',
});
