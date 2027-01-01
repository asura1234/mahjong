import fs from 'node:fs';
import path from 'node:path';

import type { Page } from 'playwright';

import { RECENT_LOG_TAIL_COUNT } from './constants.js';
import {
  captureCdpPngScreenshot,
  getActiveCdpDeviceMetrics,
  reapplyCdpDeviceMetrics,
} from './daemon-helpers.js';
import { readLogRecords } from './logs.js';
import type {
  HitGapInfo,
  HitLayoutInfo,
  HitTileInfo,
  QaCommandArtifacts,
  QaInspectResult,
  SeatPublicInspect,
  SessionRecord,
} from './types.js';

const FORBIDDEN_COPY_PATTERNS: readonly RegExp[] = [
  /\bAI\b/i,
  /人工智能/,
  /人工智慧/,
  /人工知能/,
  /인공지능/,
  /\b(?:LLM|WASM|IPC|JSONL|GPT|Claude|DeepSeek|Gemini|AlphaGo|Suphx|Mortal|Botzone)\b/i,
  /\{\s*"(?:Chi|Pong|Kong|Exchange|Discard|ChooseMissingSuit|Arrange|Declare|Riichi|Open|Concealed|Added|SpecialSingle|Suited|Wind|Dragon|Flower|Animal|Joker)"\s*:/,
  /\{\s*"[A-Za-z_][A-Za-z0-9_]*"\s*:\s*(?:\[|\{|"|-?\d|true|false|null)/,
  /\b(?:RestrictedBy|RuleId|EngineError|BindingError|SeatTileId)\s*\(/,
];

interface RawQaInspect {
  readonly screen: string;
  readonly phase: string | null;
  readonly game_id: string | null;
  readonly preset_id: string | null;
  readonly branch: number | null;
  readonly offline: boolean;
  readonly modal_kind?: string | null;
  readonly locale?: string;
  readonly last_notice?: string | null;
  readonly practice_god_view_used: boolean;
  readonly god_view_open: boolean;
  readonly canvas_frame_seq: number;
  readonly layout: HitLayoutInfo | null;
  readonly timers: {
    readonly discard_remaining_ms: number | null;
    readonly response_remaining_ms: number | null;
    readonly paused: boolean;
  };
  readonly gesture_diagnostics: {
    readonly committed_commands_count: number;
    readonly rejected_commands_count?: number;
    readonly cancelled_gestures_count: number;
    readonly active_pointer_owners: readonly number[];
  };
  readonly seat_view: {
    readonly seat_view?: {
      readonly table?: readonly {
        readonly seat: number;
        readonly active: boolean;
        readonly score: number;
        readonly concealed_count: number;
        readonly missing_suit: string | null;
        readonly discards: readonly unknown[];
        readonly melds: readonly unknown[];
      }[];
    };
    readonly human_decision?: { readonly legal_actions?: readonly unknown[] } | null;
    readonly settlement?: unknown;
    readonly result?: unknown;
  } | null;
  readonly god_view?: {
    readonly seats?: readonly {
      readonly seat: number;
      readonly hand: readonly unknown[];
    }[];
  } | null;
  readonly visible_text?: readonly string[];
}

interface PageInspectBundle {
  readonly raw: RawQaInspect;
  readonly actionButtons: readonly string[];
  readonly viewportWidth: number;
  readonly viewportHeight: number;
  readonly dpr: number;
}

function mapInspectSeats(raw: RawQaInspect): SeatPublicInspect[] {
  const godSeats = raw.god_view_open ? (raw.god_view?.seats ?? []) : [];
  const tableSeats = raw.seat_view?.seat_view?.table ?? [];
  return tableSeats.map((pub) => {
    const godMatch = raw.god_view_open ? godSeats.find((s) => s.seat === pub.seat) : undefined;
    return {
      seat: pub.seat,
      active: pub.active,
      score: pub.score,
      concealed_count: pub.concealed_count,
      concealed_tiles: godMatch !== undefined ? godMatch.hand : null,
      missing_suit: pub.missing_suit,
      discards_count: pub.discards.length,
      melds_count: pub.melds.length,
    };
  });
}

function extractLayoutFields(layout: HitLayoutInfo | null) {
  if (layout === null) {
    return { hand_rows: [], drawn_tile: null, gap_targets: [] };
  }
  return {
    hand_rows: layout.hand_rows,
    drawn_tile: layout.drawn_tile,
    gap_targets: layout.gap_targets,
  };
}

function extractSeatViewFields(seatView: RawQaInspect['seat_view']) {
  if (seatView === null) {
    return { pending_claim_choices: [], settlement: null };
  }
  return {
    pending_claim_choices: seatView.human_decision?.legal_actions ?? [],
    settlement: seatView.settlement ?? seatView.result ?? null,
  };
}

function assembleInspectResult(
  session: SessionRecord,
  bundle: PageInspectBundle,
  includeText: boolean,
): QaInspectResult {
  const { raw } = bundle;
  return {
    session_id: session.session_id,
    target: session.target,
    commit_sha: session.commit_sha,
    screen: raw.screen,
    phase: raw.phase,
    game_id: raw.game_id,
    preset_id: raw.preset_id,
    branch: raw.branch,
    locale: raw.locale ?? 'zh-Hans',
    offline: raw.offline,
    modal_kind: raw.modal_kind ?? null,
    viewport: { width: bundle.viewportWidth, height: bundle.viewportHeight },
    dpr: bundle.dpr,
    canvas_frame_seq: raw.canvas_frame_seq,
    practice_god_view_used: raw.practice_god_view_used,
    god_view_open: raw.god_view_open,
    timers: raw.timers,
    ...extractLayoutFields(raw.layout),
    seats: mapInspectSeats(raw),
    action_buttons: bundle.actionButtons,
    ...extractSeatViewFields(raw.seat_view),
    last_notice: raw.last_notice ?? null,
    gesture_diagnostics: raw.gesture_diagnostics,
    ...(includeText && raw.visible_text !== undefined ? { visible_text: raw.visible_text } : {}),
  };
}

export async function inspectPage(
  page: Page,
  session: SessionRecord,
  includeText = false,
): Promise<QaInspectResult> {
  const bundle = await page.evaluate((incText: boolean): PageInspectBundle => {
    const win = window as unknown as {
      __MAHJONG_QA__?: { inspect: (opts?: { includeText?: boolean }) => RawQaInspect };
    };
    const qa = win.__MAHJONG_QA__;
    if (qa === undefined) {
      throw new Error('__MAHJONG_QA__ bridge is not ready on page');
    }
    const raw = qa.inspect({ includeText: incText });
    const buttons = Array.from(document.querySelectorAll('[data-call-kind]'))
      .map((el) => el.getAttribute('data-call-kind'))
      .filter((v): v is string => v !== null);
    return {
      raw,
      actionButtons: buttons,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
      dpr: window.devicePixelRatio > 0 ? window.devicePixelRatio : 1,
    };
  }, includeText);

  return assembleInspectResult(session, bundle, includeText);
}

export interface TextAuditResult {
  readonly ok: boolean;
  readonly checked_count: number;
  readonly violations: readonly string[];
  readonly visible_text: readonly string[];
}

export async function auditPageText(page: Page, session: SessionRecord): Promise<TextAuditResult> {
  const snap = await inspectPage(page, session, true);
  const texts = snap.visible_text ?? [];
  const violations: string[] = [];
  for (const text of texts) {
    for (const pattern of FORBIDDEN_COPY_PATTERNS) {
      if (pattern.test(text)) {
        violations.push(`Forbidden copy matched ${String(pattern)} in "${text}"`);
      }
    }
  }
  return {
    ok: violations.length === 0,
    checked_count: texts.length,
    violations,
    visible_text: texts,
  };
}

export function buildLogArtifacts(session: SessionRecord): QaCommandArtifacts {
  const records = readLogRecords(session.log_path);
  const recent = records
    .filter((r) => r.level === 'warn' || r.level === 'error')
    .slice(RECENT_LOG_TAIL_COUNT);
  return {
    log_path: session.log_path,
    log_line_offset: records.length,
    recent_warnings_or_errors: recent,
  };
}

export async function captureScreenshot(
  page: Page,
  session: SessionRecord,
  outPath: string,
): Promise<QaCommandArtifacts> {
  const resolved = path.resolve(outPath);
  fs.mkdirSync(path.dirname(resolved), { recursive: true });
  const useCdp = session.target === 'electron' || getActiveCdpDeviceMetrics(page) !== undefined;
  let capturedViaCdp = false;
  if (useCdp) {
    const png = await captureCdpPngScreenshot(page, session.viewport, session.dpr);
    if (png !== null) {
      fs.writeFileSync(resolved, png);
      capturedViaCdp = true;
    }
  }
  if (!capturedViaCdp) {
    await page.screenshot({ path: resolved, type: 'png' });
  }
  if (useCdp) {
    await reapplyCdpDeviceMetrics(page, session.viewport, session.dpr);
  }
  return {
    ...buildLogArtifacts(session),
    screenshot: resolved,
  };
}

export function findTileBySelector(
  inspect: QaInspectResult,
  selector: string,
): HitTileInfo | null {
  if (selector === 'drawn') {
    return inspect.drawn_tile;
  }
  const index = Number(selector);
  if (!Number.isInteger(index) || index < 1) {
    return null;
  }
  for (const row of inspect.hand_rows) {
    for (const tile of row) {
      if (tile.index === index) {
        return tile;
      }
    }
  }
  return null;
}

export function findInsertGap(
  inspect: QaInspectResult,
  row: 0 | 1,
  slot: number,
): HitGapInfo | null {
  const exact = inspect.gap_targets.find(
    (g) => g.kind === 'insert' && g.row === row && g.gap === slot,
  );
  if (exact !== undefined) {
    return exact;
  }
  if (row === 1 && slot === 0 && inspect.hand_rows.length === 1) {
    return inspect.gap_targets.find((g) => g.kind === 'promote_upper') ?? null;
  }
  return null;
}
