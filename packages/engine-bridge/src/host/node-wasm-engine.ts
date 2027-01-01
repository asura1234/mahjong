import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import type { LoggerPort } from '@mahjong/ui-contract';

import {
  createWasmEngineBridge,
  type EngineBridge,
  type WasmBindingsModuleLike,
} from '../index.js';

const currentDir = path.dirname(fileURLToPath(import.meta.url));
const defaultNodeWasmPath = path.resolve(
  currentDir,
  '..',
  '..',
  'wasm',
  'nodejs',
  'mahjong_bindings.js',
);

export function loadNodeWasmModule(modulePath: string = defaultNodeWasmPath): WasmBindingsModuleLike {
  const requireFn = createRequire(import.meta.url);
  const loaded: unknown = requireFn(modulePath);
  if (
    loaded === null ||
    typeof loaded !== 'object' ||
    !('WasmSession' in loaded) ||
    !('list_presets_json' in loaded)
  ) {
    throw new Error(`Invalid mahjong-bindings Node WASM module at ${modulePath}`);
  }
  return loaded as WasmBindingsModuleLike;
}

export function createNodeWasmEngineBridge(
  logger: LoggerPort,
  modulePath: string = defaultNodeWasmPath,
): EngineBridge {
  const wasm = loadNodeWasmModule(modulePath);
  return createWasmEngineBridge(wasm, logger);
}
