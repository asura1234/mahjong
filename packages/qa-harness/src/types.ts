export type QaTarget = 'web' | 'electron';
export type LogPlatform = 'web' | 'electron' | 'rn';
export type LogLevel = 'debug' | 'info' | 'warn' | 'error';
export type LogSource =
  | 'renderer'
  | 'worker'
  | 'main'
  | 'preload'
  | 'utility'
  | 'engine'
  | 'browser-console'
  | 'pageerror'
  | 'cli';

export interface NdjsonLogRecord {
  readonly ts: string;
  readonly seq: number;
  readonly sessionId: string;
  readonly platform: LogPlatform;
  readonly source: LogSource;
  readonly level: LogLevel;
  readonly category: string;
  readonly msg: string;
  readonly data?: Readonly<Record<string, unknown>>;
}

/** Platform-agnostic log adapter contract (ready for future React Native adapter). */
export interface LogAdapter {
  emit(record: NdjsonLogRecord): void;
  flush?(): Promise<void> | void;
}

export interface LogFilterOptions {
  readonly level?: LogLevel;
  readonly minLevel?: LogLevel;
  readonly sources?: readonly LogSource[];
  readonly category?: string;
  readonly grep?: string;
  readonly since?: string;
  readonly tail?: number;
  readonly limit?: number;
  readonly nowMs?: number;
}

export interface ViewportSize {
  readonly width: number;
  readonly height: number;
}

export interface SessionRecord {
  readonly session_id: string;
  readonly target: QaTarget;
  readonly commit_sha: string;
  readonly pid: number;
  readonly app_pid: number | null;
  readonly control_port: number;
  readonly app_port: number | null;
  readonly profile_dir: string;
  readonly log_path: string;
  readonly viewport: ViewportSize;
  readonly dpr: number;
  readonly keep_profile: boolean;
  readonly started_at: string;
}

export interface RectBox {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface HitTileInfo {
  readonly index: number;
  readonly handle: number;
  readonly tile_kind: unknown;
  readonly row: 0 | 1;
  readonly slot: number;
  readonly is_drawn: boolean;
  readonly selected: boolean;
  readonly raised: boolean;
  readonly bbox: RectBox;
  readonly viewport_bbox: RectBox;
}

export interface HitGapInfo {
  readonly row: 0 | 1;
  readonly gap: number;
  readonly kind: 'insert' | 'split' | 'merge' | 'promote_upper';
  readonly after_handle?: number;
  readonly bbox: RectBox;
  readonly viewport_bbox: RectBox;
}

export interface HitLayoutInfo {
  readonly canvas_frame_seq: number;
  readonly canvas_bounds: RectBox;
  readonly dpr: number;
  readonly hand_rows: readonly (readonly HitTileInfo[])[];
  readonly drawn_tile: HitTileInfo | null;
  readonly gap_targets: readonly HitGapInfo[];
  readonly visible_texts: readonly string[];
}

export interface SeatPublicInspect {
  readonly seat: number;
  readonly active: boolean;
  readonly score: number;
  readonly concealed_count: number;
  readonly concealed_tiles: readonly unknown[] | null;
  readonly missing_suit: string | null;
  readonly discards_count: number;
  readonly melds_count: number;
}

export interface QaInspectResult {
  readonly session_id: string;
  readonly target: QaTarget;
  readonly commit_sha: string;
  readonly screen: string;
  readonly phase: string | null;
  readonly game_id: string | null;
  readonly preset_id: string | null;
  readonly branch: number | null;
  readonly locale: string;
  readonly offline: boolean;
  readonly modal_kind: string | null;
  readonly viewport: ViewportSize;
  readonly dpr: number;
  readonly canvas_frame_seq: number;
  readonly practice_god_view_used: boolean;
  readonly god_view_open: boolean;
  readonly timers: {
    readonly discard_remaining_ms: number | null;
    readonly response_remaining_ms: number | null;
    readonly paused: boolean;
  };
  readonly hand_rows: readonly (readonly HitTileInfo[])[];
  readonly drawn_tile: HitTileInfo | null;
  readonly gap_targets: readonly HitGapInfo[];
  readonly seats: readonly SeatPublicInspect[];
  readonly action_buttons: readonly string[];
  readonly pending_claim_choices: readonly unknown[];
  readonly last_notice: string | null;
  readonly settlement: unknown;
  readonly gesture_diagnostics: {
    readonly committed_commands_count: number;
    readonly rejected_commands_count?: number;
    readonly cancelled_gestures_count: number;
    readonly active_pointer_owners: readonly number[];
  };
  readonly visible_text?: readonly string[];
}

export type CommandStatus = 'ok' | 'rejected' | 'unsupported' | 'target_changed';

export interface QaCommandArtifacts {
  readonly screenshot?: string;
  readonly log_path?: string;
  readonly log_line_offset?: number;
  readonly recent_warnings_or_errors?: readonly NdjsonLogRecord[];
}

export interface QaCommandResponse {
  readonly status: CommandStatus;
  readonly command_dispatched: string;
  readonly reason?: string;
  readonly before: QaInspectResult | null;
  readonly after: QaInspectResult | null;
  readonly artifacts: QaCommandArtifacts;
}

export interface ShardStepRecord {
  readonly step: string;
  readonly command: string;
  readonly expected: string;
  readonly observed: string;
  readonly status: 'PASS' | 'FAIL' | 'BLOCKED' | 'NOT TESTED';
  readonly screenshot?: string;
  readonly trace?: string;
  readonly log_ref?: string;
}

export interface ShardFinding {
  readonly severity: 'info' | 'warn' | 'error';
  readonly title: string;
  readonly detail: string;
}

export interface QaShardReport {
  readonly run_id: string;
  readonly target: QaTarget;
  readonly commit_sha: string;
  readonly fixture: string;
  readonly seed: number | null;
  readonly ruleset: string;
  readonly settings: Readonly<Record<string, unknown>>;
  readonly log_path: string;
  readonly steps: readonly ShardStepRecord[];
  readonly findings: readonly ShardFinding[];
}
