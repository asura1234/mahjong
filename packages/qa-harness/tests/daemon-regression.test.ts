import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

import {
  httpJsonRequest,
  runQaCli,
  runRegressionSuite,
  startSessionDaemon,
  type QaCommandResponse,
  type QaInspectResult,
} from '../src/index.js';

const tempDirs: string[] = [];

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('qa-harness live daemon, CLI lifecycle, and regression runner', () => {
  it(
    'runs Web & Electron daemons, CLI start/stop/regression, and verifies inspect/gestures/error RPCs',
    async () => {
      const repoRoot = process.cwd();
      const webSessId = `vitest-web-${String(Date.now())}`;
      const { record, stop } = await startSessionDaemon({
        repoRoot,
        sessionId: webSessId,
        target: 'web',
        keepProfile: false,
        viewport: { width: 1440, height: 900 },
        dpr: 2,
        headless: true,
      });

      try {
        const health = await httpJsonRequest<{ readonly ok: boolean }>(
          record.control_port,
          'GET',
          '/health',
        );
        expect(health.ok).toBe(true);

        const loaded = await httpJsonRequest<QaCommandResponse>(
          record.control_port,
          'POST',
          '/cmd',
          { command: 'load', args: { fixture: 'manual-sorting' } },
        );
        expect(loaded.status).toBe('ok');

        const insp = await httpJsonRequest<QaInspectResult>(
          record.control_port,
          'POST',
          '/cmd',
          { command: 'inspect', args: { includeText: true } },
        );
        expect(insp.screen).toBe('table');
        expect(insp.hand_rows).toHaveLength(1);
        expect(insp.drawn_tile?.row).toBe(0);

        await expect(
          httpJsonRequest(record.control_port, 'POST', '/cmd', {
            command: 'no-such-cmd',
            args: {},
          }),
        ).rejects.toThrow(/Unknown command/);
        await expect(httpJsonRequest(record.control_port, 'GET', '/404')).rejects.toThrow(/Not found/);
      } finally {
        await stop();
      }

      // Exercise Electron target launch through startSessionDaemon cleanly!
      const elSessId = `vitest-el-${String(Date.now())}`;
      const elDaemon = await startSessionDaemon({
        repoRoot,
        sessionId: elSessId,
        target: 'electron',
        keepProfile: false,
        viewport: { width: 1440, height: 900 },
        dpr: 2,
        headless: true,
      });
      try {
        const elInsp = await httpJsonRequest<QaInspectResult>(
          elDaemon.record.control_port,
          'POST',
          '/cmd',
          { command: 'inspect', args: { includeText: false } },
        );
        expect(elInsp.target).toBe('electron');
        expect(elInsp.screen).toBe('home');
      } finally {
        await elDaemon.stop();
      }

      // Exercise CLI start (incl. duplicate rejection) + stop + regression!
      const cliOut: string[] = [];
      const cliSess = `vitest-cli-${String(Date.now())}`;
      await runQaCli(['start', 'web', '--session', cliSess, '--json'], repoRoot, (s) => cliOut.push(s));
      expect(cliOut.join('')).toContain(cliSess);
      await expect(
        runQaCli(['start', 'web', '--session', cliSess, '--json'], repoRoot, () => undefined),
      ).rejects.toThrow(/already running/);
      await runQaCli(['stop', cliSess, '--json'], repoRoot, (s) => cliOut.push(s));
      expect(cliOut.join('')).toContain(`"stopped": "${cliSess}"`);

      const outDir = fs.mkdtempSync(path.join(os.tmpdir(), 'qa-reg-'));
      tempDirs.push(outDir);
      const regOut: string[] = [];
      await runQaCli(
        ['regression', '--target', 'web', '--case', 'manual-sorting', '--out-dir', outDir, '--json'],
        repoRoot,
        (s) => regOut.push(s),
      );
      const reg = JSON.parse(regOut.join('')) as Awaited<ReturnType<typeof runRegressionSuite>>;
      expect(reg.ok).toBe(true);
      expect(reg.pass_count).toBeGreaterThanOrEqual(3);
      expect(fs.existsSync(reg.report_path)).toBe(true);
    },
    90_000,
  );
});
