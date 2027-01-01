import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { createNoopLogger } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import {
  attachWorkerEngineHost,
  createWebWorkerEngineBridge,
  EngineBridgeError,
  parseBridgeError,
  type MessagePortLike,
} from '../src/index.js';
import { createNodeWasmEngineBridge, loadNodeWasmModule } from '../src/host/index.js';

function createLinkedPorts(): readonly [MessagePortLike, MessagePortLike] {
  const listenersA = new Set<(event: { readonly data: unknown }) => void>();
  const listenersB = new Set<(event: { readonly data: unknown }) => void>();

  const portA: MessagePortLike = {
    postMessage: (data) => {
      for (const listener of listenersB) {
        listener({ data });
      }
    },
    addEventListener: (_type, listener) => {
      listenersA.add(listener);
    },
    removeEventListener: (_type, listener) => {
      listenersA.delete(listener);
    },
    terminate: () => {
      listenersA.clear();
    },
  };

  const portB: MessagePortLike = {
    postMessage: (data) => {
      for (const listener of listenersA) {
        listener({ data });
      }
    },
    addEventListener: (_type, listener) => {
      listenersB.add(listener);
    },
    removeEventListener: (_type, listener) => {
      listenersB.delete(listener);
    },
  };

  return [portA, portB];
}

describe('engine-bridge Node WASM and Worker RPC', () => {
  it('parses structured wire errors and plain errors', () => {
    const parsed = parseBridgeError(
      JSON.stringify({ code: 'unknown_preset', message: 'missing preset' }),
    );
    expect(parsed).toBeInstanceOf(EngineBridgeError);
    expect(parsed.code).toBe('unknown_preset');
    expect(parseBridgeError(parsed)).toBe(parsed);
    expect(parseBridgeError('plain text failure').code).toBe('engine_error');
    expect(parseBridgeError(new Error('js error')).message).toBe('js error');
    expect(parseBridgeError(404).message).toBe('404');
    expect(parseBridgeError('{"other":true}').code).toBe('engine_error');

    const badDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bad-wasm-'));
    const badFile = path.join(badDir, 'invalid.cjs');
    fs.writeFileSync(badFile, 'module.exports = {};\n', 'utf8');
    expect(() => loadNodeWasmModule(badFile)).toThrow(/Invalid mahjong-bindings/);
    fs.rmSync(badDir, { recursive: true, force: true });
  });

  it('runs real Node WASM engine end-to-end and over worker RPC protocol', async () => {
    const logger = createNoopLogger();
    const nodeBridge = createNodeWasmEngineBridge(logger);
    expect((await nodeBridge.engineVersion()).length).toBeGreaterThan(0);

    const presets = await nodeBridge.listPresets();
    expect(presets).toHaveLength(48);
    const summary = await nodeBridge.presetSummary('sichuan-xuezhan');
    expect(summary.is_default).toBe(true);

    const fixtures = await nodeBridge.listFixtures();
    expect(fixtures).toHaveLength(11);

    await expect(nodeBridge.seatView()).rejects.toThrow();

    const loaded = await nodeBridge.loadFixture({ fixture_id: 'manual-sorting' });
    expect(loaded.phase).toBe('discard');
    const god = await nodeBridge.godView();
    expect(god.practice_god_view_used).toBe(true);
    const delta = await nodeBridge.visibleSince(true);
    expect(delta.events.length).toBeGreaterThan(0);
    const ruling = await nodeBridge.classifyAction({ Pong: null });
    expect(typeof ruling).toBe('object');

    const exported = await nodeBridge.exportReplay();
    const reloaded = await nodeBridge.loadReplay({
      meta: exported.meta,
      events_jsonl: exported.events_jsonl,
      human_seat: 0,
    });
    expect(reloaded.game_id).toBe(loaded.game_id);

    if (exported.saved_position_jsonl !== null) {
      const resumed = await nodeBridge.loadPosition({
        position_jsonl: exported.saved_position_jsonl,
        new_game_id: 'bridge-pos-test',
        human_seat: 0,
      });
      expect(resumed.game_id).toBe('bridge-pos-test');
    }
    await nodeBridge.dispose();

    // Exercise Web Worker RPC host + client pair using the real WASM module.
    const wasm = loadNodeWasmModule();
    const [clientPort, hostPort] = createLinkedPorts();
    const detach = attachWorkerEngineHost(wasm, hostPort, logger);
    const rpcBridge = createWebWorkerEngineBridge(clientPort, logger);

    expect((await rpcBridge.listPresets()).length).toBe(48);
    expect((await rpcBridge.listFixtures()).length).toBe(11);
    expect((await rpcBridge.presetSummary('mcr-144')).seat_count).toBe(4);
    expect((await rpcBridge.engineVersion()).length).toBeGreaterThan(0);

    const game = await rpcBridge.newGame({
      preset_id: 'sichuan-xuezhan',
      seed: 19,
      human_seat: 0,
      dealer: 0,
      human_sort_plan: 'Manual',
    });
    expect(game.phase).toBe('exchange');
    const exAction = game.human_decision?.legal_actions[0];
    if (exAction === undefined) {
      throw new Error('Expected exchange legal action');
    }
    const afterEx = await rpcBridge.submitAction({
      action: exAction,
      step_bots_after: true,
      max_bot_steps: 16,
    });
    expect(afterEx.view.phase).toBe('missing_suit');

    const manualFx = await rpcBridge.loadFixture({ fixture_id: 'manual-sorting' });
    const tile0 = manualFx.seat_view.layout.rows[0]?.[0];
    if (tile0 === undefined) {
      throw new Error('Expected initial tile handle');
    }
    const rearranged = await rpcBridge.rearrange({
      operation: { kind: 'move_to_upper_row', tile: tile0 },
    });
    expect(rearranged.view.seat_view.layout.rows).toHaveLength(2);
    await rpcBridge.expireHuman({ step_bots_after: false });

    await rpcBridge.loadFixture({ fixture_id: 'undo-and-branching' });
    const undone = await rpcBridge.undo({ steps: 1 });
    expect(undone.view.branch).toBe(1);
    await rpcBridge.stepBots({ max_steps: 1 });
    expect((await rpcBridge.seatView()).branch).toBe(1);
    expect(typeof (await rpcBridge.classifyAction({ Pong: null }))).toBe('object');
    expect((await rpcBridge.visibleSince(true)).events.length).toBeGreaterThan(0);
    expect((await rpcBridge.godView()).seats).toHaveLength(4);
    // Ignore unrelated messages and stale response IDs cleanly.
    hostPort.postMessage('not-a-response');
    hostPort.postMessage({ id: 99999, ok: true, result: null });
    clientPort.postMessage('not-a-request');
    const rep = await rpcBridge.exportReplay();
    await rpcBridge.loadReplay({ meta: rep.meta, events_jsonl: rep.events_jsonl });
    if (rep.saved_position_jsonl !== null) {
      await rpcBridge.loadPosition({ position_jsonl: rep.saved_position_jsonl });
    }
    await expect(rpcBridge.presetSummary('bad-id')).rejects.toThrow();
    await rpcBridge.dispose();
    detach();
  });
});
