import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import type { Page } from 'playwright';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  runActionCommand,
  runNavigateCommand,
  runSetupCommand,
  runUndoCommand,
} from '../src/driver-actions.js';
import { captureScreenshot, findInsertGap, inspectPage } from '../src/driver-inspect.js';
import {
  runSettingCommand,
  runViewModeCommand,
  runViewportCommand,
} from '../src/driver-session-ops.js';
import type { QaInspectResult, SessionRecord } from '../src/types.js';

const tempDirs: string[] = [];

function makeSession(): SessionRecord {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'qa-drivers-probe-'));
  tempDirs.push(dir);
  return {
    session_id: 'probe-session',
    target: 'web',
    commit_sha: '444aeef',
    pid: process.pid,
    app_pid: null,
    control_port: 1,
    app_port: 2,
    profile_dir: dir,
    log_path: path.join(dir, 'events.ndjson'),
    viewport: { width: 1440, height: 900 },
    dpr: 2,
    keep_profile: false,
    started_at: '2027-01-01T00:00:00.000Z',
  };
}

function makeRawInspect(overrides: Record<string, unknown> = {}) {
  return {
    raw: {
      screen: 'table',
      phase: 'discard',
      game_id: 'g-1',
      preset_id: 'sichuan-xuezhan',
      branch: 0,
      offline: false,
      modal_kind: null,
      locale: 'zh-Hans',
      last_notice: null,
      practice_god_view_used: false,
      god_view_open: false,
      canvas_frame_seq: 1,
      layout: null,
      timers: { discard_remaining_ms: 50000, response_remaining_ms: null, paused: false },
      gesture_diagnostics: {
        committed_commands_count: 1,
        rejected_commands_count: 0,
        cancelled_gestures_count: 0,
        active_pointer_owners: [],
      },
      seat_view: {
        seat_view: { table: [] },
        human_decision: null,
        result: null,
      },
      god_view: null,
      ...overrides,
    },
    actionButtons: [],
    viewportWidth: 1440,
    viewportHeight: 900,
    dpr: 2,
  };
}

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined && fs.existsSync(dir)) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('qa-harness action, inspect, and session-ops driver contracts', () => {
  it('navigates_home_via_settlement_home_button_when_settlement_modal_is_open', async () => {
    const session = makeSession();
    let screen = 'table';
    let modalKind: string | null = 'settlement';
    const clickedSelectors: string[] = [];

    const page = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen, modal_kind: modalKind }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const present =
          (screen === 'table' && selector === '[data-testid="hud-home-btn"]') ||
          (modalKind === 'settlement' && selector === '[data-testid="settlement-home-btn"]');
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(present ? 1 : 0)),
          click: vi.fn(() => {
            clickedSelectors.push(selector);
            if (selector === '[data-testid="hud-home-btn"]' && modalKind === 'settlement') {
              return Promise.reject(
                new Error('<div class="mj-modal-backdrop" data-testid="settlement-modal"> intercepts pointer events'),
              );
            }
            if (selector === '[data-testid="settlement-home-btn"]') {
              screen = 'home';
              modalKind = null;
            }
            return Promise.resolve();
          }),
        };
        return loc;
      }),
    } as unknown as Page;

    const res = await runNavigateCommand(page, session, 'home');
    expect(res.status).toBe('ok');
    expect(res.after?.screen).toBe('home');
    expect(clickedSelectors).toContain('[data-testid="settlement-home-btn"]');
  });

  it('dismisses_settings_modal_before_god_view_overlay_when_navigating_home', async () => {
    const session = makeSession();
    let screen = 'table';
    let modalKind: string | null = 'settings';
    let godViewOpen = true;
    const clickOrder: string[] = [];

    const page = {
      evaluate: vi.fn(() =>
        Promise.resolve(makeRawInspect({ screen, modal_kind: modalKind, god_view_open: godViewOpen })),
      ),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const present =
          (screen === 'table' && selector === '[data-testid="hud-home-btn"]') ||
          (godViewOpen && selector === '[data-testid="god-view-exit-btn"]') ||
          (modalKind === 'settings' && selector === '[data-testid="settings-close-btn"]');
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(present ? 1 : 0)),
          click: vi.fn(() => {
            clickOrder.push(selector);
            if (modalKind === 'settings' && selector !== '[data-testid="settings-close-btn"]') {
              return Promise.reject(
                new Error('<div class="mj-modal-backdrop" data-testid="settings-modal"> intercepts pointer events'),
              );
            }
            if (selector === '[data-testid="settings-close-btn"]') {
              modalKind = null;
            } else if (selector === '[data-testid="god-view-exit-btn"]') {
              godViewOpen = false;
            } else if (selector === '[data-testid="hud-home-btn"]') {
              screen = 'home';
            }
            return Promise.resolve();
          }),
        };
        return loc;
      }),
    } as unknown as Page;

    const res = await runNavigateCommand(page, session, 'home');
    expect(res.status).toBe('ok');
    expect(res.after?.screen).toBe('home');
    expect(clickOrder.indexOf('[data-testid="settings-close-btn"]')).toBeLessThan(
      clickOrder.indexOf('[data-testid="god-view-exit-btn"]'),
    );
  });

  it('continues_polling_win_settlement_when_stale_notice_exists_before_click', async () => {
    const session = makeSession();
    let inspectCalls = 0;

    const page = {
      evaluate: vi.fn(() => {
        inspectCalls += 1;
        if (inspectCalls <= 2) {
          return Promise.resolve(
            makeRawInspect({
              phase: 'discard',
              modal_kind: null,
              last_notice: 'prior violation notice',
              gesture_diagnostics: {
                committed_commands_count: 1,
                rejected_commands_count: 1,
                cancelled_gestures_count: 0,
                active_pointer_owners: [],
              },
            }),
          );
        }
        return Promise.resolve(
          makeRawInspect({
            phase: 'finished',
            modal_kind: 'settlement',
            last_notice: null,
            seat_view: {
              seat_view: { table: [] },
              human_decision: null,
              result: { final_scores: [[0, 10]], net_beans: [], hands_played: 1, abandoned: false },
            },
          }),
        );
      }),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn(() => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(1)),
          isDisabled: vi.fn(() => Promise.resolve(false)),
          click: vi.fn(() => Promise.resolve()),
        };
        return loc;
      }),
    } as unknown as Page;

    const res = await runActionCommand(page, session, 'win');
    expect(res.status).toBe('ok');
    expect(res.after?.modal_kind).toBe('settlement');
    expect(inspectCalls).toBeGreaterThanOrEqual(3);
  });

  it('inspect_preserves_hand_settlement_when_game_result_is_null', async () => {
    const session = makeSession();
    const handSettlement = {
      reason: 'AllWon',
      transfers: [
        {
          from: { Seat: 1 },
          to: { Seat: 0 },
          reason: 'SelfDraw',
          native: { num: 4, den: 1 },
          beans: { num: 4, den: 1 },
        },
      ],
      final_hand_scores: [
        [0, 12],
        [1, -4],
      ],
    };
    const page = {
      evaluate: vi.fn(() =>
        Promise.resolve(
          makeRawInspect({
            phase: 'settlement',
            modal_kind: 'settlement',
            seat_view: {
              seat_view: { table: [] },
              human_decision: null,
              result: null,
              settlement: handSettlement,
            },
          }),
        ),
      ),
    } as unknown as Page;

    const inspected = await inspectPage(page, session);
    expect(inspected.settlement).toEqual(handSettlement);
  });

  it('find_insert_gap_rejects_nonzero_upper_slot_on_single_row_hand', () => {
    const inspect = {
      hand_rows: [
        [
          {
            index: 1,
            handle: 10,
            tile_kind: {},
            row: 0,
            slot: 0,
            is_drawn: false,
            selected: false,
            raised: false,
            bbox: { x: 100, y: 780, width: 64, height: 90 },
            viewport_bbox: { x: 100, y: 780, width: 64, height: 90 },
          },
        ],
      ],
      gap_targets: [
        {
          row: 1,
          gap: 0,
          kind: 'promote_upper',
          bbox: { x: 240, y: 660, width: 960, height: 90 },
          viewport_bbox: { x: 240, y: 660, width: 960, height: 90 },
        },
      ],
    } as unknown as QaInspectResult;

    expect(findInsertGap(inspect, 1, 99)).toBeNull();
  });

  it('setting_command_rejects_unknown_key_without_reporting_ok', async () => {
    const session = makeSession();
    const page = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen: 'table', modal_kind: null }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn(() => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(1)),
          click: vi.fn(() => Promise.resolve()),
        };
        return loc;
      }),
    } as unknown as Page;

    const res = await runSettingCommand(page, session, 'nonExistentSettingKey', '123', 'table');
    expect(res.status).toBe('rejected');
  });

  it('setting_command_closes_opened_modal_when_control_application_fails', async () => {
    const session = makeSession();
    let modalKind: string | null = null;

    const page = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen: 'table', modal_kind: modalKind }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => {
            if (selector === '[data-testid="hud-settings-btn"]') {
              return Promise.resolve(1);
            }
            if (selector === '[data-testid="settings-close-btn"]') {
              return Promise.resolve(modalKind === 'settings' ? 1 : 0);
            }
            return Promise.resolve(0);
          }),
          click: vi.fn(() => {
            if (selector === '[data-testid="hud-settings-btn"]') {
              modalKind = 'settings';
              return Promise.resolve();
            }
            if (selector === '[data-testid="settings-close-btn"]') {
              modalKind = null;
              return Promise.resolve();
            }
            return Promise.reject(new Error(`Locator not found: ${selector}`));
          }),
          selectOption: vi.fn(() => Promise.reject(new Error('Invalid option'))),
        };
        return loc;
      }),
    } as unknown as Page;

    await expect(runSettingCommand(page, session, 'discardTimerSeconds', '999', 'table')).rejects.toThrow();
    expect(modalKind).toBeNull();
  });

  it('setup_command_rejects_when_called_from_table_screen', async () => {
    const session = makeSession();
    const tablePage = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen: 'table' }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(0)),
          click: vi.fn(() => Promise.reject(new Error(`Missing element ${selector}`))),
          fill: vi.fn(() => Promise.reject(new Error(`Missing element ${selector}`))),
        };
        return loc;
      }),
    } as unknown as Page;

    const setupEmptyRes = await runSetupCommand(tablePage, session, {});
    expect(setupEmptyRes.status).toBe('rejected');
  });

  it('view_mode_command_rejects_god_mode_when_called_from_home_screen', async () => {
    const session = makeSession();
    const homePage = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen: 'home', god_view_open: false }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(0)),
          click: vi.fn(() => Promise.reject(new Error(`Missing element ${selector}`))),
        };
        return loc;
      }),
    } as unknown as Page;

    const viewModeRes = await runViewModeCommand(homePage, session, 'god');
    expect(viewModeRes.status).toBe('rejected');
  });

  it('viewport_command_rejects_non_positive_or_non_finite_dpr', async () => {
    const session = makeSession();
    const page = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect())),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      setViewportSize: vi.fn(() => Promise.resolve()),
      context: () => ({}),
    } as unknown as Page;

    const zeroDprRes = await runViewportCommand(page, session, '1280x720', 0);
    expect(zeroDprRes.status).toBe('rejected');
  });

  it('setup_command_reports_post_navigation_after_screen_when_rejected_on_missing_preset', async () => {
    const session = makeSession();
    let screen: 'home' | 'setup' = 'home';

    const page = {
      evaluate: vi.fn(() => Promise.resolve(makeRawInspect({ screen }))),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const present = screen === 'home' && selector === '[data-testid="home-start-match-btn"]';
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(present ? 1 : 0)),
          click: vi.fn(() => {
            if (selector === '[data-testid="home-start-match-btn"]') {
              screen = 'setup';
            }
            return Promise.resolve();
          }),
          fill: vi.fn(() => Promise.resolve()),
          isDisabled: vi.fn(() => Promise.resolve(false)),
        };
        return loc;
      }),
    } as unknown as Page;

    const res = await runSetupCommand(page, session, { preset: 'nonexistent-preset' });
    expect(res.status).toBe('rejected');
    expect(res.before?.screen).toBe('home');
    expect(screen).toBe('setup');
    expect(res.after?.screen).toBe('setup');
  });

  it('captureScreenshot writes CDP PNG bytes directly on Electron sessions without page.screenshot', async () => {
    const session: SessionRecord = { ...makeSession(), target: 'electron', dpr: 2 };
    const samplePng = Buffer.from('89504e470d0a1a0a0000000d', 'hex');
    const cdpSend = vi.fn((method: string) =>
      method === 'Page.captureScreenshot'
        ? Promise.resolve({ data: samplePng.toString('base64') })
        : Promise.resolve({}),
    );
    const pageScreenshot = vi.fn(() => Promise.resolve(Buffer.alloc(0)));
    const page = {
      screenshot: pageScreenshot,
      context: () => ({
        newCDPSession: () => Promise.resolve({ send: cdpSend }),
      }),
    } as unknown as Page;

    const outPath = path.join(session.profile_dir, 'cdp-shot.png');
    const artifacts = await captureScreenshot(page, session, outPath);
    expect(artifacts.screenshot).toBe(outPath);
    expect(pageScreenshot).not.toHaveBeenCalled();
    expect(fs.readFileSync(outPath).equals(samplePng)).toBe(true);
    expect(cdpSend).toHaveBeenCalledWith('Emulation.setDeviceMetricsOverride', {
      width: 1440,
      height: 900,
      deviceScaleFactor: 2,
      mobile: false,
    });
  });

  it('runUndoCommand clicks settlement-undo-btn when settlement modal is open and fast-rejects when absent', async () => {
    const session = makeSession();
    let modalKind: string | null = 'settlement';
    let phase: string | null = 'finished';
    const clicked: string[] = [];
    const page = {
      evaluate: vi.fn(() =>
        Promise.resolve(
          makeRawInspect({
            screen: 'table',
            phase,
            modal_kind: modalKind,
          }),
        ),
      ),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn((selector: string) => {
        const present = selector === '[data-testid="settlement-undo-btn"]' && modalKind === 'settlement';
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(present ? 1 : 0)),
          isDisabled: vi.fn(() => Promise.resolve(false)),
          click: vi.fn(() => {
            clicked.push(selector);
            modalKind = null;
            phase = 'discard';
            return Promise.resolve();
          }),
        };
        return loc;
      }),
    } as unknown as Page;

    const okRes = await runUndoCommand(page, session);
    expect(okRes.status).toBe('ok');
    expect(clicked).toEqual(['[data-testid="settlement-undo-btn"]']);
    expect(okRes.after?.modal_kind).toBeNull();
    expect(okRes.after?.phase).toBe('discard');

    // When settlement modal is open without a settlement-undo-btn, reject cleanly without hanging.
    const missingBtnPage = {
      evaluate: vi.fn(() =>
        Promise.resolve(makeRawInspect({ screen: 'table', phase: 'finished', modal_kind: 'settlement' })),
      ),
      waitForTimeout: vi.fn(() => Promise.resolve()),
      locator: vi.fn(() => {
        const loc = {
          first: () => loc,
          count: vi.fn(() => Promise.resolve(0)),
          isDisabled: vi.fn(() => Promise.resolve(false)),
          click: vi.fn(() => Promise.reject(new Error('Should not click missing button'))),
        };
        return loc;
      }),
    } as unknown as Page;
    const rejRes = await runUndoCommand(missingBtnPage, session);
    expect(rejRes.status).toBe('rejected');
  });
});
