import type { GestureDiagnosticsSnapshot } from '@mahjong/ui-contract';

export function createEmptyGestureDiagnostics(): GestureDiagnosticsSnapshot {
  return {
    committed_commands_count: 0,
    rejected_commands_count: 0,
    cancelled_gestures_count: 0,
    active_pointer_owners: [],
  };
}

export interface GestureTracker {
  recordEngineRejection(
    fromGesture: boolean,
    prev: GestureDiagnosticsSnapshot,
  ): GestureDiagnosticsSnapshot;
  reconcile(
    raw: GestureDiagnosticsSnapshot,
    prev: GestureDiagnosticsSnapshot,
  ): GestureDiagnosticsSnapshot;
  reset(tableUnmounted: boolean): GestureDiagnosticsSnapshot;
}

export function createGestureTracker(): GestureTracker {
  let rejectedGestureCount = 0;
  let totalRejectedCount = 0;
  let lastRawCommitted = 0;
  let lastRawCancelled = 0;
  let committedBaseline = 0;
  let cancelledBaseline = 0;

  return {
    recordEngineRejection: (fromGesture, prev) => {
      totalRejectedCount += 1;
      if (fromGesture) {
        rejectedGestureCount += 1;
      }
      return {
        ...prev,
        committed_commands_count: fromGesture
          ? Math.max(0, prev.committed_commands_count - 1)
          : prev.committed_commands_count,
        rejected_commands_count: totalRejectedCount,
      };
    },
    reconcile: (raw) => {
      if (raw.committed_commands_count < lastRawCommitted) {
        committedBaseline = 0;
        rejectedGestureCount = 0;
      }
      if (raw.cancelled_gestures_count < lastRawCancelled) {
        cancelledBaseline = 0;
      }
      lastRawCommitted = raw.committed_commands_count;
      lastRawCancelled = raw.cancelled_gestures_count;
      const sessionRawCommitted = raw.committed_commands_count - committedBaseline;
      const sessionCancelled = raw.cancelled_gestures_count - cancelledBaseline;
      return {
        ...raw,
        committed_commands_count: Math.max(0, sessionRawCommitted - rejectedGestureCount),
        cancelled_gestures_count: Math.max(0, sessionCancelled),
        rejected_commands_count: totalRejectedCount,
      };
    },
    reset: (tableUnmounted) => {
      rejectedGestureCount = 0;
      totalRejectedCount = 0;
      if (tableUnmounted) {
        lastRawCommitted = 0;
        lastRawCancelled = 0;
        committedBaseline = 0;
        cancelledBaseline = 0;
      } else {
        committedBaseline = lastRawCommitted;
        cancelledBaseline = lastRawCancelled;
      }
      return createEmptyGestureDiagnostics();
    },
  };
}
