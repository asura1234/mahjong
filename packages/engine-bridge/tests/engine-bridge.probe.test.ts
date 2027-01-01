import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { createNoopLogger, type LoggerPort } from '@mahjong/ui-contract';
import { describe, expect, it } from 'vitest';

import {
  attachWorkerEngineHost,
  createWebWorkerEngineBridge,
  type MessagePortLike,
  type WasmBindingsModuleLike,
  type WasmSessionLike,
} from '../src/index.js';
import { loadNodeWasmModule } from '../src/host/index.js';

function createStubWasmModule(): WasmBindingsModuleLike {
  class StubSession implements WasmSessionLike {
    public free(): void {
      return;
    }
    public seat_view_json(): string {
      return '{}';
    }
    public god_view_json(): string {
      return '{}';
    }
    public visible_since_json(): string {
      return '{"events":[]}';
    }
    public classify_action_json(): string {
      return '"Legal"';
    }
    public submit_action_json(): string {
      return '{}';
    }
    public rearrange_json(): string {
      return '{}';
    }
    public expire_human_json(): string {
      return '{}';
    }
    public step_bots_json(): string {
      return '{}';
    }
    public undo_json(): string {
      return '{}';
    }
    public export_replay_json(): string {
      return '{}';
    }
    public static load_replay(): WasmSessionLike {
      return new StubSession();
    }
    public static load_position(): WasmSessionLike {
      return new StubSession();
    }
    public static load_fixture(): WasmSessionLike {
      return new StubSession();
    }
  }

  return {
    engine_version: () => '0.1.0-stub',
    list_presets_json: () => '[]',
    preset_summary_json: () => '{}',
    list_fixtures_json: () => '[]',
    WasmSession: StubSession,
  };
}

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

function raceTimeout<T>(promise: Promise<T>, ms = 30): Promise<'settled' | 'timed_out'> {
  return Promise.race([
    promise.then(
      () => 'settled' as const,
      () => 'settled' as const,
    ),
    new Promise<'timed_out'>((resolve) => {
      setTimeout(() => {
        resolve('timed_out');
      }, ms);
    }),
  ]);
}

describe('engine-bridge boundary and lifecycle probes', () => {
  it('does_not_throw_synchronously_on_unknown_or_prototype_worker_methods', () => {
    const [clientPort, hostPort] = createLinkedPorts();
    const detach = attachWorkerEngineHost(createStubWasmModule(), hostPort, createNoopLogger());

    try {
      expect(() => {
        clientPort.postMessage({ id: 1, method: 'unknownMethod', payload: undefined });
      }).not.toThrow();
      expect(() => {
        clientPort.postMessage({ id: 2, method: 'toString', payload: undefined });
      }).not.toThrow();
    } finally {
      detach();
    }
  });

  it('rejects_in_flight_rpc_calls_when_worker_bridge_is_disposed', async () => {
    const listeners = new Set<(event: { readonly data: unknown }) => void>();
    const port: MessagePortLike = {
      postMessage: (message) => {
        const req = message as { readonly id: number; readonly method: string };
        // Respond to dispose, leaving the earlier seatView RPC unresolved before teardown.
        if (req.method === 'dispose') {
          queueMicrotask(() => {
            for (const listener of listeners) {
              listener({ data: { id: req.id, ok: true, result: undefined } });
            }
          });
        }
      },
      addEventListener: (_type, listener) => {
        listeners.add(listener);
      },
      removeEventListener: (_type, listener) => {
        listeners.delete(listener);
      },
      terminate: () => {
        listeners.clear();
      },
    };

    const bridge = createWebWorkerEngineBridge(port, createNoopLogger());
    const inFlight = bridge.seatView();
    await bridge.dispose();

    expect(await raceTimeout(inFlight)).toBe('settled');
  });

  it('handles_repeated_dispose_and_post_dispose_calls_without_hanging', async () => {
    const [clientPort, hostPort] = createLinkedPorts();
    const detach = attachWorkerEngineHost(createStubWasmModule(), hostPort, createNoopLogger());
    const bridge = createWebWorkerEngineBridge(clientPort, createNoopLogger());

    try {
      await bridge.dispose();
      expect(await raceTimeout(bridge.dispose())).toBe('settled');
      expect(await raceTimeout(bridge.seatView())).toBe('settled');
    } finally {
      detach();
    }
  });

  it('cleans_up_listener_and_terminates_port_when_dispose_rpc_fails', async () => {
    let removed = false;
    let terminated = false;
    const listeners = new Set<(event: { readonly data: unknown }) => void>();
    const port: MessagePortLike = {
      postMessage: (message) => {
        const req = message as { readonly id: number };
        queueMicrotask(() => {
          for (const listener of listeners) {
            listener({
              data: {
                id: req.id,
                ok: false,
                error: { code: 'engine_error', message: 'dispose failed' },
              },
            });
          }
        });
      },
      addEventListener: (_type, listener) => {
        listeners.add(listener);
      },
      removeEventListener: (_type, listener) => {
        removed = true;
        listeners.delete(listener);
      },
      terminate: () => {
        terminated = true;
        listeners.clear();
      },
    };

    const bridge = createWebWorkerEngineBridge(port, createNoopLogger());
    await expect(bridge.dispose()).rejects.toThrow('dispose failed');
    expect(removed).toBe(true);
    expect(terminated).toBe(true);
  });

  it('removes_pending_entry_when_postMessage_throws_synchronously', async () => {
    const warnings: string[] = [];
    const logger: LoggerPort = {
      debug: () => undefined,
      info: () => undefined,
      warn: (_cat, msg) => {
        warnings.push(msg);
      },
      error: () => undefined,
    };

    const holder: { listener: ((event: { readonly data: unknown }) => void) | null } = {
      listener: null,
    };
    const port: MessagePortLike = {
      postMessage: () => {
        throw new Error('DataCloneError');
      },
      addEventListener: (_type, listener) => {
        holder.listener = listener;
      },
      removeEventListener: () => {
        holder.listener = null;
      },
    };

    const bridge = createWebWorkerEngineBridge(port, logger);
    await expect(bridge.engineVersion()).rejects.toThrow('DataCloneError');

    // A later message carrying the failed request ID must not match a leaked pending entry.
    holder.listener?.({
      data: { id: 1, ok: false, error: { code: 'stale', message: 'late error' } },
    });
    expect(warnings).toHaveLength(0);
  });

  it('rejects_node_wasm_module_missing_required_exports_or_non_function_members', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'probe-wasm-'));
    try {
      const nonFnFile = path.join(tmpDir, 'non-fn.cjs');
      fs.writeFileSync(
        nonFnFile,
        'module.exports = { WasmSession: "bad", list_presets_json: 123 };\n',
        'utf8',
      );
      expect(() => loadNodeWasmModule(nonFnFile)).toThrow(/Invalid mahjong-bindings/);

      const partialFile = path.join(tmpDir, 'partial.cjs');
      fs.writeFileSync(
        partialFile,
        'module.exports = { WasmSession: function() {}, list_presets_json: function() { return "[]"; } };\n',
        'utf8',
      );
      expect(() => loadNodeWasmModule(partialFile)).toThrow(/Invalid mahjong-bindings/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
