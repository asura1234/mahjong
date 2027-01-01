import fs from 'node:fs';
import path from 'node:path';

import { httpJsonRequest, spawnDetachedSession, stopSessionById } from './cli-client.js';
import { detectLogLeaks, readLogRecords } from './logs.js';
import { generateReportFromFiles } from './report.js';
import { normalizeTarget } from './session-store.js';
import type {
  QaCommandResponse,
  QaInspectResult,
  QaShardReport,
  ShardFinding,
  ShardStepRecord,
} from './types.js';

export interface RegressionOptions {
  readonly repoRoot: string;
  readonly targetRaw: string;
  readonly caseId?: string;
  readonly outDir?: string;
}

export interface RegressionSummary {
  readonly ok: boolean;
  readonly shard_path: string;
  readonly report_path: string;
  readonly pass_count: number;
  readonly fail_count: number;
}

export function appendLogHealthCheck(
  logPath: string,
  sessionId: string,
  steps: ShardStepRecord[],
  findings: ShardFinding[],
): void {
  const records = readLogRecords(logPath);
  const leaks = detectLogLeaks(records);
  const pageErrors = records.filter((r) => r.source === 'pageerror');
  const emptyLog = records.length === 0;
  if (emptyLog) {
    findings.push({
      severity: 'error',
      title: 'Missing or empty session log',
      detail: `No valid NDJSON log records found at ${logPath}`,
    });
  }
  if (leaks.length > 0) {
    findings.push({ severity: 'error', title: 'Log privacy leak', detail: leaks.join('; ') });
  }
  if (pageErrors.length > 0) {
    findings.push({
      severity: 'error',
      title: 'Uncaught pageerror',
      detail: pageErrors.map((e) => e.msg).join('; '),
    });
  }
  steps.push({
    step: 'Log privacy & pageerror check',
    command: `./test logs ${sessionId} --json`,
    expected: 'Non-empty session log with zero concealed-tile/wall/seed leaks and zero pageerror events',
    observed: `records=${String(records.length)} leaks=${String(leaks.length)} pageerrors=${String(pageErrors.length)}`,
    status: !emptyLog && leaks.length === 0 && pageErrors.length === 0 ? 'PASS' : 'FAIL',
    log_ref: logPath,
  });
}

export function summarizeRegressionOutcome(
  steps: readonly ShardStepRecord[],
  findings: readonly ShardFinding[],
  shardPath: string,
  reportPath: string,
): RegressionSummary {
  const failCount = steps.filter((s) => s.status === 'FAIL').length;
  const errorFindings = findings.filter((f) => f.severity === 'error').length;
  return {
    ok: failCount === 0 && errorFindings === 0,
    shard_path: shardPath,
    report_path: reportPath,
    pass_count: steps.filter((s) => s.status === 'PASS').length,
    fail_count: failCount,
  };
}

export async function runRegressionSuite(options: RegressionOptions): Promise<RegressionSummary> {
  const target = normalizeTarget(options.targetRaw);
  const runId = `reg-${target}-${String(Date.now())}`;
  const outDir = options.outDir ?? path.join(options.repoRoot, 'temp', 'qa', runId);
  fs.mkdirSync(path.join(outDir, 'screenshots'), { recursive: true });
  const sessionId = `${runId}-sess`;

  const session = await spawnDetachedSession({
    repoRoot: options.repoRoot,
    sessionId,
    target,
    keepProfile: false,
    viewport: { width: 1440, height: 900 },
    dpr: 2,
    headless: true,
  });

  const steps: ShardStepRecord[] = [];
  const findings: ShardFinding[] = [];
  const send = <T>(command: string, args: Record<string, unknown> = {}): Promise<T> =>
    httpJsonRequest<T>(session.control_port, 'POST', '/cmd', { command, args });

  try {
    const cases = options.caseId !== undefined ? [options.caseId] : ['manual-sorting', 'two-row-hand'];
    for (const fixture of cases) {
      const loaded = await send<QaCommandResponse>('load', { fixture });
      const insp = await send<QaInspectResult>('inspect', { includeText: true });
      const shotPath = path.join(outDir, 'screenshots', `${target}-${fixture}.png`);
      await send('screenshot', { out: shotPath });
      const leakedSeat = insp.seats.some((s) => s.concealed_tiles !== null);
      const okLoad =
        loaded.status === 'ok' && insp.screen === 'table' && insp.hand_rows.length >= 1 && !leakedSeat;
      steps.push({
        step: `Load & inspect ${fixture}`,
        command: `./test load ${fixture} && ./test inspect --include-text`,
        expected: 'Table rendered with visible hand_rows and concealed_tiles strictly null',
        observed: `screen=${insp.screen} rows=${String(insp.hand_rows.length)} frame=${String(insp.canvas_frame_seq)} leaked=${String(leakedSeat)}`,
        status: okLoad ? 'PASS' : 'FAIL',
        screenshot: shotPath,
        log_ref: session.log_path,
      });

      const swapped = await send<QaCommandResponse>('swap', { from: '1', to: '2' });
      const cancel = await send<QaCommandResponse>('drag-cancel', { tile: '1', to: 'above-hand' });
      const okGestures = swapped.status === 'ok' && cancel.status === 'ok';
      steps.push({
        step: `Gesture swap & drag-cancel on ${fixture}`,
        command: `./test swap 1 2 && ./test drag-cancel 1 --to above-hand`,
        expected: 'Both gestures complete with status ok',
        observed: `swap=${swapped.status} drag-cancel=${cancel.status}`,
        status: okGestures ? 'PASS' : 'FAIL',
        log_ref: session.log_path,
      });
    }

    appendLogHealthCheck(session.log_path, sessionId, steps, findings);
  } finally {
    await stopSessionById(options.repoRoot, sessionId).catch(() => undefined);
  }

  const shard: QaShardReport = {
    run_id: runId,
    target,
    commit_sha: session.commit_sha,
    fixture: options.caseId ?? 'manual-sorting,two-row-hand',
    seed: null,
    ruleset: 'sichuan-xuezhan',
    settings: { viewport: '1440x900', dpr: 2 },
    log_path: session.log_path,
    steps,
    findings,
  };
  const shardPath = path.join(outDir, `shard-${target}.json`);
  fs.writeFileSync(shardPath, `${JSON.stringify(shard, null, 2)}\n`, 'utf8');
  const reportPath = path.join(outDir, 'report.html');
  generateReportFromFiles([shardPath], reportPath);

  return summarizeRegressionOutcome(steps, findings, shardPath, reportPath);
}
