import type { Page } from 'playwright';

import {
  runActionCommand,
  runClockCommand,
  runLoadCommand,
  runLocaleCommand,
  runNavigateCommand,
  runNetworkCommand,
  runSettingCommand,
  runSetupCommand,
  runUndoCommand,
  runViewModeCommand,
  runViewportCommand,
} from './driver-actions.js';
import {
  runDragCancelGesture,
  runDragInterruptGesture,
  runDrawOrSkipGesture,
  runPressOverOverlay,
} from './driver-gesture-cancels.js';
import {
  runDiscardGesture,
  runMergeGesture,
  runMoveGesture,
  runSplitGesture,
  runSwapGesture,
  runSwipeDiscardGesture,
  runTapGesture,
} from './driver-gestures.js';
import { auditPageText, captureScreenshot, inspectPage } from './driver-inspect.js';
import type { SessionRecord } from './types.js';

export type DaemonCommandHandler = (
  page: Page,
  session: SessionRecord,
  args: Readonly<Record<string, unknown>>,
) => Promise<unknown>;

function asStr(value: unknown, fallback = ''): string {
  if (typeof value === 'string') {
    return value;
  }
  if (typeof value === 'number' || typeof value === 'boolean') {
    return String(value);
  }
  return fallback;
}

export const DAEMON_COMMAND_HANDLERS: Readonly<Record<string, DaemonCommandHandler>> = {
  inspect: (page, session, args) => inspectPage(page, session, args['includeText'] === true),
  'audit-text': (page, session) => auditPageText(page, session),
  screenshot: (page, session, args) =>
    captureScreenshot(page, session, asStr(args['out'], 'temp/qa/screenshot.png')),
  load: (page, session, args) => {
    const req: { fixture?: string; seed?: number; preset?: string; positionPath?: string } = {};
    if (typeof args['fixture'] === 'string') {
      req.fixture = args['fixture'];
    }
    if (typeof args['seed'] === 'number') {
      req.seed = args['seed'];
    }
    if (typeof args['preset'] === 'string') {
      req.preset = args['preset'];
    }
    if (typeof args['position'] === 'string') {
      req.positionPath = args['position'];
    }
    return runLoadCommand(page, session, req);
  },
  tap: (page, session, args) => runTapGesture(page, session, asStr(args['tile'])),
  swap: (page, session, args) => runSwapGesture(page, session, asStr(args['from']), asStr(args['to'])),
  move: (page, session, args) => runMoveGesture(page, session, asStr(args['tile']), asStr(args['target'])),
  split: (page, session, args) => runSplitGesture(page, session, asStr(args['gap'])),
  merge: (page, session) => runMergeGesture(page, session),
  discard: (page, session, args) =>
    runDiscardGesture(
      page,
      session,
      asStr(args['tile']),
      args['gesture'] === 'swipe' ? 'swipe' : 'tap',
    ),
  'swipe-discard': (page, session, args) => runSwipeDiscardGesture(page, session, asStr(args['tile'])),
  'drag-cancel': (page, session, args) =>
    runDragCancelGesture(
      page,
      session,
      asStr(args['tile']),
      typeof args['to'] === 'string' ? args['to'] : 'above-hand',
    ),
  'drag-interrupt': (page, session, args) =>
    runDragInterruptGesture(page, session, asStr(args['tile']), asStr(args['by'], 'escape')),
  'press-over-overlay': (page, session, args) =>
    runPressOverOverlay(page, session, asStr(args['control']), asStr(args['tile'], '1')),
  'draw-gesture': (page, session, args) =>
    runDrawOrSkipGesture(page, session, 'draw-gesture', asStr(args['mode'], 'drag')),
  'skip-animation': (page, session, args) =>
    runDrawOrSkipGesture(page, session, 'skip-animation', asStr(args['mode'], 'click')),
  action: (page, session, args) => runActionCommand(page, session, asStr(args['id'])),
  navigate: (page, session, args) => runNavigateCommand(page, session, asStr(args['route'])),
  setup: (page, session, args) => {
    const opts: { preset?: string; search?: string; start?: boolean } = {};
    if (typeof args['preset'] === 'string') {
      opts.preset = args['preset'];
    }
    if (typeof args['search'] === 'string') {
      opts.search = args['search'];
    }
    if (args['start'] === true) {
      opts.start = true;
    }
    return runSetupCommand(page, session, opts);
  },
  undo: (page, session) => runUndoCommand(page, session),
  setting: (page, session, args) =>
    runSettingCommand(
      page,
      session,
      asStr(args['key']),
      asStr(args['value']),
      args['panel'] === 'table' ? 'table' : 'game',
    ),
  locale: (page, session, args) => runLocaleCommand(page, session, asStr(args['code'])),
  viewport: (page, session, args) =>
    runViewportCommand(
      page,
      session,
      asStr(args['size'], '1440x900'),
      typeof args['dpr'] === 'number' ? args['dpr'] : undefined,
    ),
  'view-mode': (page, session, args) =>
    runViewModeCommand(page, session, args['mode'] === 'god' ? 'god' : 'seat'),
  clock: (page, session, args) =>
    runClockCommand(
      page,
      session,
      args['sub'] === 'wait' ? 'wait' : 'advance',
      Number(args['ms'] ?? 0),
    ),
  network: (page, session, args) =>
    runNetworkCommand(page, session, args['state'] === 'offline' ? 'offline' : 'online'),
};

export async function dispatchDaemonCommand(
  page: Page,
  session: SessionRecord,
  command: string,
  args: Readonly<Record<string, unknown>>,
): Promise<unknown> {
  const handler = Object.hasOwn(DAEMON_COMMAND_HANDLERS, command)
    ? DAEMON_COMMAND_HANDLERS[command]
    : undefined;
  if (handler === undefined) {
    throw new Error(`Unknown command: ${command}`);
  }
  return handler(page, session, args);
}
