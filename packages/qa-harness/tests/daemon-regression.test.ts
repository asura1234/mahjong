import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

import type {
  runRegressionSuite} from '../src/index.js';
import {
  httpJsonRequest,
  runQaCli,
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
      let exited = false;
      const webProf = fs.mkdtempSync(path.join(os.tmpdir(), 'qa-web-prof-'));
      tempDirs.push(webProf);
      const { record, stop } = await startSessionDaemon({
        repoRoot,
        sessionId: webSessId,
        target: 'web',
        profileDir: webProf,
        keepProfile: false,
        viewport: { width: 1440, height: 900 },
        dpr: 2,
        headless: true,
        onExit: () => {
          exited = true;
        },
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
        // Command throwing inside handler exercises HTTP 500 error logging path.
        await expect(
          httpJsonRequest(record.control_port, 'POST', '/cmd', {
            command: 'load',
            args: { position: '/nonexistent/path/pos.jsonl' },
          }),
        ).rejects.toThrow();
        await expect(httpJsonRequest(record.control_port, 'GET', '/404')).rejects.toThrow(/Not found/);
        // Exercise POST /stop route cleanly via injected onExit callback.
        const stopRes = await httpJsonRequest<{ readonly stopped: string }>(
          record.control_port,
          'POST',
          '/stop',
        );
        expect(stopRes.stopped).toBe(webSessId);
        await new Promise((r) => setTimeout(r, 150));
        expect(exited).toBe(true);
      } finally {
        await stop();
        await stop(); // idempotent second stop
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

      // Exercise CLI start with omitted target/session, --profile, and non-numeric --dpr fallback.
      const autoOut: string[] = [];
      const customProf = fs.mkdtempSync(path.join(os.tmpdir(), 'qa-prof-'));
      tempDirs.push(customProf);
      await runQaCli(['start', '--profile', customProf, '--dpr', 'bad', '--json'], repoRoot, (s) => autoOut.push(s));
      const autoRec = JSON.parse(autoOut.join('')) as {
        readonly session_id: string;
        readonly target: string;
        readonly profile_dir: string;
        readonly dpr: number;
      };
      expect(autoRec.target).toBe('web');
      expect(autoRec.session_id.startsWith('web-')).toBe(true);
      expect(autoRec.profile_dir).toBe(path.resolve(customProf));
      expect(autoRec.dpr).toBe(2);
      const autoStopOut: string[] = [];
      await runQaCli(['stop', autoRec.session_id, '--json'], repoRoot, (s) => autoStopOut.push(s));
      expect(autoStopOut.join('')).toContain(`"stopped": "${autoRec.session_id}"`);

      // Exercise default regression (no --case / no --out-dir) and clean up its temp/qa/reg-* folder.
      const defRegOut: string[] = [];
      await runQaCli(['regression', '--json'], repoRoot, (s) => defRegOut.push(s));
      const defReg = JSON.parse(defRegOut.join('')) as Awaited<ReturnType<typeof runRegressionSuite>>;
      expect(defReg.ok).toBe(true);
      fs.rmSync(path.dirname(defReg.report_path), { recursive: true, force: true });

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
