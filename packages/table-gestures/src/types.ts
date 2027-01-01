import type {
  GestureDiagnosticsSnapshot,
  GesturePreviewState,
  HitLayoutSnapshot,
  Point,
  RearrangeOperation,
} from '@mahjong/ui-contract';

export interface PointerSample {
  readonly pointerId: number;
  readonly clientX: number;
  readonly clientY: number;
  readonly buttons: number;
  readonly timeMs: number;
}

export type GestureCommand =
  | { readonly kind: 'discard'; readonly handle: number }
  | { readonly kind: 'rearrange'; readonly operation: RearrangeOperation }
  | { readonly kind: 'exchange_toggle'; readonly handle: number };

export interface GestureCallbacks {
  readonly onPreviewChange: (preview: GesturePreviewState) => void;
  readonly onCommit: (command: GestureCommand) => void;
  readonly onDiagnosticsChange?: (diagnostics: GestureDiagnosticsSnapshot) => void;
}

export interface TableGestureController {
  setLayout(layout: HitLayoutSnapshot | null): void;
  setMode(mode: 'play' | 'exchange'): void;
  setOverlayBlocked(blocked: boolean): void;
  pointerDown(sample: PointerSample): void;
  pointerMove(sample: PointerSample): void;
  pointerUp(sample: PointerSample): void;
  pointerCancel(pointerId: number): void;
  cancelAll(): void;
  getPreview(): GesturePreviewState;
  getDiagnostics(): GestureDiagnosticsSnapshot;
}
