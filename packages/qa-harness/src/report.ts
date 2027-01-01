import fs from 'node:fs';
import path from 'node:path';

import type { QaShardReport, QaTarget, ShardStepRecord } from './types.js';

function escapeHtml(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

const LINE_FRAGMENT_RE = /(#L\d+(?:-L\d+)?)$/;

function relLink(
  outDir: string,
  rawPath: string | undefined,
  allowLineFragment = false,
): string | null {
  if (rawPath === undefined || rawPath.length === 0) {
    return null;
  }
  let pathPart = rawPath;
  let fragment = '';
  if (allowLineFragment) {
    const match = LINE_FRAGMENT_RE.exec(rawPath);
    if (match !== null) {
      fragment = rawPath.slice(match.index);
      pathPart = rawPath.slice(0, match.index);
    }
  }
  const resolved = path.resolve(pathPart);
  const rel = path.relative(outDir, resolved).split(path.sep).join('/');
  const raw = rel.length > 0 ? rel : path.basename(resolved);
  const encoded = raw
    .split('/')
    .map((seg) => encodeURIComponent(seg))
    .join('/');
  return `${encoded}${fragment}`;
}

const BADGE_CLASSES: Readonly<Record<string, string>> = {
  PASS: 'pass',
  FAIL: 'fail',
  BLOCKED: 'blocked',
  'NOT TESTED': 'not-tested',
};

export interface TargetCounts {
  PASS: number;
  FAIL: number;
  BLOCKED: number;
  'NOT TESTED': number;
}

function summarizeCountsByTarget(
  shards: readonly QaShardReport[],
): Record<QaTarget, TargetCounts> {
  const summary: Record<QaTarget, TargetCounts> = {
    web: { PASS: 0, FAIL: 0, BLOCKED: 0, 'NOT TESTED': 0 },
    electron: { PASS: 0, FAIL: 0, BLOCKED: 0, 'NOT TESTED': 0 },
  };
  for (const shard of shards) {
    const bucket = summary[shard.target];
    for (const step of shard.steps) {
      if (Object.hasOwn(bucket, step.status)) {
        bucket[step.status] += 1;
      }
    }
  }
  return summary;
}

function renderStepRow(step: ShardStepRecord, outDir: string): string {
  const links: string[] = [];
  const shot = relLink(outDir, step.screenshot);
  if (shot !== null) {
    links.push(`<a href="${escapeHtml(shot)}">screenshot</a>`);
  }
  const trace = relLink(outDir, step.trace);
  if (trace !== null) {
    links.push(`<a href="${escapeHtml(trace)}">trace</a>`);
  }
  const logRef = relLink(outDir, step.log_ref, true);
  if (logRef !== null) {
    links.push(`<a href="${escapeHtml(logRef)}">logs</a>`);
  }
  const badgeClass = Object.hasOwn(BADGE_CLASSES, step.status)
    ? (BADGE_CLASSES[step.status] ?? 'not-tested')
    : 'not-tested';
  return [
    '<tr>',
    `<td><span class="badge ${badgeClass}">${escapeHtml(step.status)}</span></td>`,
    `<td>${escapeHtml(step.step)}</td>`,
    `<td><code>${escapeHtml(step.command)}</code></td>`,
    `<td>${escapeHtml(step.expected)}</td>`,
    `<td>${escapeHtml(step.observed)}</td>`,
    `<td>${links.length > 0 ? links.join(' · ') : '—'}</td>`,
    '</tr>',
  ].join('');
}

function renderShardSection(shard: QaShardReport, outDir: string): string {
  const logHref = relLink(outDir, shard.log_path);
  const findingsHtml =
    shard.findings.length === 0
      ? '<p class="muted">No findings recorded.</p>'
      : `<ul>${shard.findings
          .map(
            (f) =>
              `<li class="finding-${escapeHtml(f.severity)}"><strong>[${escapeHtml(f.severity.toUpperCase())}] ${escapeHtml(f.title)}:</strong> ${escapeHtml(f.detail)}</li>`,
          )
          .join('')}</ul>`;

  return [
    `<section class="shard">`,
    `<h2>Target: ${escapeHtml(shard.target)} · Fixture: ${escapeHtml(shard.fixture)}</h2>`,
    `<p class="meta">run_id=<code>${escapeHtml(shard.run_id)}</code> · commit=<code>${escapeHtml(shard.commit_sha)}</code> · ruleset=<code>${escapeHtml(shard.ruleset)}</code> · seed=<code>${escapeHtml(String(shard.seed ?? 'default'))}</code> · settings=<code>${escapeHtml(JSON.stringify(shard.settings))}</code>${logHref !== null ? ` · <a href="${escapeHtml(logHref)}">events.ndjson</a>` : ''}</p>`,
    `<table><thead><tr><th>Status</th><th>Step</th><th>Command</th><th>Expected</th><th>Observed</th><th>Media</th></tr></thead><tbody>`,
    shard.steps.map((s) => renderStepRow(s, outDir)).join('\n'),
    `</tbody></table>`,
    `<h3>Findings</h3>`,
    findingsHtml,
    `</section>`,
  ].join('\n');
}

function renderMergedHtmlReport(
  shards: readonly QaShardReport[],
  outPath: string,
): string {
  const outDir = path.dirname(path.resolve(outPath));
  const counts = summarizeCountsByTarget(shards);
  const commitList = [...new Set(shards.map((s) => s.commit_sha))].join(', ');
  const commits = commitList.length > 0 ? commitList : 'unknown';

  const summaryRows = (['web', 'electron'] as const)
    .map((target) => {
      const c = counts[target];
      return `<tr><td><strong>${target}</strong></td><td>${String(c.PASS)}</td><td>${String(c.FAIL)}</td><td>${String(c.BLOCKED)}</td><td>${String(c['NOT TESTED'])}</td></tr>`;
    })
    .join('\n');

  return [
    '<!doctype html>',
    '<html lang="en"><head><meta charset="utf-8">',
    '<title>Mahjong QA Report</title>',
    '<style>',
    'body{font-family:system-ui,sans-serif;background:#0e1f1c;color:#f4eedc;margin:24px;line-height:1.45}',
    'h1,h2,h3{color:#f5d58d}table{border-collapse:collapse;width:100%;margin:12px 0;background:#132a25}',
    'th,td{border:1px solid #2a4c44;padding:8px 10px;text-align:left;vertical-align:top}',
    'th{background:#183730}code{background:#091714;padding:2px 5px;border-radius:4px;font-size:12px}',
    'a{color:#8be3c8}.badge{padding:2px 7px;border-radius:4px;font-weight:700;font-size:12px}',
    '.pass{background:#1b6b48;color:#eafff3}.fail{background:#8c2323;color:#ffecec}',
    '.blocked{background:#825a18;color:#fff7e3}.not-tested{background:#3a4a47;color:#dbe4e2}',
    '.shard{border:1px solid #2a4c44;border-radius:10px;padding:16px;margin:20px 0;background:#102520}',
    '.meta,.muted{color:#b7c9c2;font-size:13px}.finding-error{color:#ff9b9b}.finding-warn{color:#ffd27a}',
    '</style></head><body>',
    `<h1>Mahjong QA Verification Report</h1>`,
    `<p class="meta">Commits: <code>${escapeHtml(commits)}</code> · Shards merged: ${String(shards.length)}</p>`,
    '<h2>Per-Target Summary</h2>',
    '<table><thead><tr><th>Target</th><th>PASS</th><th>FAIL</th><th>BLOCKED</th><th>NOT TESTED</th></tr></thead><tbody>',
    summaryRows,
    '</tbody></table>',
    shards.map((s) => renderShardSection(s, outDir)).join('\n'),
    '</body></html>',
  ].join('\n');
}

export function generateReportFromFiles(
  inputPaths: readonly string[],
  outPath: string,
): { readonly out_path: string; readonly shard_count: number; readonly counts: Record<QaTarget, TargetCounts> } {
  const shards: QaShardReport[] = inputPaths.map((p) => {
    const raw = fs.readFileSync(path.resolve(p), 'utf8');
    return JSON.parse(raw) as QaShardReport;
  });
  const html = renderMergedHtmlReport(shards, outPath);
  const resolvedOut = path.resolve(outPath);
  fs.mkdirSync(path.dirname(resolvedOut), { recursive: true });
  fs.writeFileSync(resolvedOut, html, 'utf8');
  return {
    out_path: resolvedOut,
    shard_count: shards.length,
    counts: summarizeCountsByTarget(shards),
  };
}
