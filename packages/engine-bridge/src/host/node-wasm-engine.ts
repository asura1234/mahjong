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

function isWasmBindingsModule(value: unknown): value is WasmBindingsModuleLike {
  if (value === null || typeof value !== 'object') {
    return false;
  }
  const mod = value as Readonly<Record<string, unknown>>;
  if (
    typeof mod['engine_version'] !== 'function' ||
    typeof mod['list_presets_json'] !== 'function' ||
    typeof mod['preset_summary_json'] !== 'function' ||
    typeof mod['list_fixtures_json'] !== 'function' ||
    typeof mod['WasmSession'] !== 'function'
  ) {
    return false;
  }
  const sessionCtor = mod['WasmSession'] as unknown as Readonly<Record<string, unknown>>;
  return (
    typeof sessionCtor['load_replay'] === 'function' &&
    typeof sessionCtor['load_position'] === 'function' &&
    typeof sessionCtor['load_fixture'] === 'function'
  );
}

export function loadNodeWasmModule(modulePath: string = defaultNodeWasmPath): WasmBindingsModuleLike {
  const requireFn = createRequire(import.meta.url);
  const loaded: unknown = requireFn(modulePath);
  if (!isWasmBindingsModule(loaded)) {
    throw new Error(`Invalid mahjong-bindings Node WASM module at ${modulePath}`);
  }
  return loaded;
}

export function createNodeWasmEngineBridge(
  logger: LoggerPort,
  modulePath: string = defaultNodeWasmPath,
): EngineBridge {
  const wasm = loadNodeWasmModule(modulePath);
  return createWasmEngineBridge(wasm, logger);
}
