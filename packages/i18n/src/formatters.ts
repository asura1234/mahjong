import type { TableNotice } from '@mahjong/ui-contract';
import type { i18n as I18nInstance } from 'i18next';

const VIOLATION_CODE_KEYS: Readonly<Record<string, string>> = {
  wrong_pong: 'table.violations.wrong_pong',
  wrong_kong: 'table.violations.wrong_kong',
  wrong_chi: 'table.violations.wrong_chi',
  false_win: 'table.violations.false_win',
  missed_discard: 'table.violations.missed_discard',
  错碰: 'table.violations.wrong_pong',
  错杠: 'table.violations.wrong_kong',
  错吃: 'table.violations.wrong_chi',
  诈胡: 'table.violations.false_win',
  漏打: 'table.violations.missed_discard',
};

const ERROR_CODE_KEYS: Readonly<Record<string, string>> = {
  ding_que: 'table.errors.ding_que',
  missed_win: 'table.errors.missed_win',
  auto_sort_locked: 'table.errors.auto_sort_locked',
  invalid_argument: 'table.errors.invalid_argument',
  wrong_phase: 'table.errors.wrong_phase',
  stale_decision: 'table.errors.stale_decision',
  nothing_to_undo: 'table.errors.nothing_to_undo',
  no_pending_decision: 'table.errors.no_pending_decision',
  saved_game_not_found: 'table.errors.saved_game_not_found',
};

export function formatTableNotice(notice: TableNotice | null, i18n: I18nInstance): string | null {
  if (notice === null) {
    return null;
  }
  if (notice.kind === 'violation') {
    const key =
      VIOLATION_CODE_KEYS[notice.code] ??
      VIOLATION_CODE_KEYS[notice.code.toLowerCase()] ??
      'table.violations.generic';
    const base = i18n.t(key);
    if (notice.recovery === 'ForfeitClaim') {
      return `${base} ${i18n.t('table.violations.resumeForfeit')}`;
    }
    if (notice.recovery === 'RetrySameObligation') {
      return `${base} ${i18n.t('table.violations.resumeRetry')}`;
    }
    return base;
  }
  if (notice.ruleId !== undefined && ERROR_CODE_KEYS[notice.ruleId] !== undefined) {
    return i18n.t(ERROR_CODE_KEYS[notice.ruleId] ?? 'table.errors.generic');
  }
  const errKey = ERROR_CODE_KEYS[notice.code] ?? 'table.errors.generic';
  return i18n.t(errKey);
}
