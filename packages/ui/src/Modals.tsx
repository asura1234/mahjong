import { getPresetDisplayName, getTileDisplayName } from '@mahjong/i18n';
import type {
  Action,
  ExactRatio,
  GodViewResponse,
  LocaleCode,
  SavedGameSummary,
  SeatProjectionResponse,
  TileKind,
  TileRef,
  Transfer,
} from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import { formatDisambiguationOption } from './disambiguation.js';
import { getSeatNameKey, resolveUiLocale } from './seat-labels.js';

function formatRatio(ratio: ExactRatio): string {
  return ratio.den === 1 ? String(ratio.num) : `${String(ratio.num)}/${String(ratio.den)}`;
}

const KNOWN_OTHER_REASONS: ReadonlySet<string> = new Set([
  'noten',
  'bao_ting',
  'chi_reversal',
  'jing',
  'liang_dao',
]);

function formatTransferReasonKey(reason: Transfer['reason']): string {
  if (typeof reason === 'string') {
    return reason;
  }
  const otherReason = reason['Other'];
  if (typeof otherReason === 'string' && KNOWN_OTHER_REASONS.has(otherReason)) {
    return otherReason;
  }
  const [key] = Object.keys(reason);
  return key ?? 'Transfer';
}

export interface ReplayModalProps {
  readonly savedGames: readonly SavedGameSummary[];
  readonly onResume: (gameId: string) => void;
  readonly onClose: () => void;
}

export function ReplayModal({ savedGames, onResume, onClose }: ReplayModalProps) {
  const { t, i18n } = useTranslation();
  const locale = resolveUiLocale(i18n.language);

  return (
    <div className="mj-modal-backdrop" role="dialog" aria-modal="true" data-testid="replay-modal">
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{t('replay.title')}</h2>
          <button
            type="button"
            className="mj-glass-btn"
            data-testid="replay-close-btn"
            onClick={onClose}
          >
            {t('app.close')}
          </button>
        </header>
        <div className="mj-modal-body">
          {savedGames.length === 0 ? (
            <p className="mj-empty-note">{t('replay.empty')}</p>
          ) : (
            <ul className="mj-replay-list">
              {savedGames.map((entry) => (
                <li key={entry.game_id} className="mj-replay-item">
                  <div>
                    <strong>{getPresetDisplayName(entry.preset_id, entry.preset_name, locale)}</strong>
                    <div className="mj-replay-meta">
                      <span>
                        {entry.status === 'in_progress'
                          ? t('replay.statusInProgress')
                          : t('replay.statusFinished')}
                      </span>
                      <span>{t('replay.branches', { count: entry.branch_count })}</span>
                      {entry.practice_god_view_used ? (
                        <span>{t('replay.godViewFlag')}</span>
                      ) : null}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="mj-primary-btn"
                    data-testid={`resume-game-${entry.game_id}`}
                    onClick={() => { onResume(entry.game_id); }}
                  >
                    {entry.status === 'in_progress'
                      ? t('replay.resumeGame')
                      : t('replay.reviewGame')}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

export interface SettlementModalProps {
  readonly projection: SeatProjectionResponse;
  readonly canUndo?: boolean;
  readonly onUndo?: () => void;
  readonly onPlayAgain: () => void;
  readonly onReturnHome: () => void;
}

export function SettlementModal({
  projection,
  canUndo,
  onUndo,
  onPlayAgain,
  onReturnHome,
}: SettlementModalProps) {
  const { t } = useTranslation();
  const result = projection.result;
  if (result === null) {
    return null;
  }
  const seatCount = projection.seat_count;
  const settlement = projection.settlement ?? null;
  const reasonKey = settlement !== null ? `settlement.reason.${settlement.reason}` : null;
  const transfers = settlement?.transfers ?? [];

  const seatLabel = (account: Transfer['from']): string => {
    if (account === 'DepositPool') {
      return t('settlement.depositPool');
    }
    return t(getSeatNameKey(account.Seat, seatCount));
  };

  return (
    <div
      className="mj-modal-backdrop"
      role="dialog"
      aria-modal="true"
      data-testid="settlement-modal"
    >
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{t('settlement.title')}</h2>
          {reasonKey !== null ? (
            <span className="mj-hud-chip" data-testid="settlement-reason">
              {t('settlement.reasonLabel')}: {t(reasonKey, { defaultValue: settlement?.reason ?? '' })}
            </span>
          ) : null}
        </header>
        <table className="mj-settlement-table">
          <thead>
            <tr>
              <th>{t('settlement.seat')}</th>
              <th>{t('settlement.scoreDelta')}</th>
              <th>{t('settlement.beansDelta')}</th>
            </tr>
          </thead>
          <tbody>
            {result.final_scores.map(([seat, score]) => {
              const beanEntry = result.net_beans.find(([s]) => s === seat);
              const beanText = beanEntry !== undefined ? formatRatio(beanEntry[1]) : '0';
              return (
                <tr key={seat}>
                  <td>{t(getSeatNameKey(seat, seatCount))}</td>
                  <td>{score}</td>
                  <td>{beanText}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {transfers.length > 0 ? (
          <div className="mj-settlement-breakdown" data-testid="settlement-breakdown">
            <h3>{t('settlement.breakdownTitle')}</h3>
            <ul>
              {transfers.map((tr, idx) => (
                <li key={idx}>
                  {seatLabel(tr.from)} → {seatLabel(tr.to)} ·{' '}
                  {t(`settlement.transferReason.${formatTransferReasonKey(tr.reason)}`, {
                    defaultValue: t('settlement.transferReason.Other'),
                  })}{' '}
                  ({formatRatio(tr.native)} / {formatRatio(tr.beans)})
                </li>
              ))}
            </ul>
          </div>
        ) : null}
        <footer className="mj-modal-footer">
          {canUndo === true && onUndo !== undefined ? (
            <button
              type="button"
              className="mj-secondary-btn"
              data-testid="settlement-undo-btn"
              onClick={onUndo}
            >
              {t('table.undo')}
            </button>
          ) : null}
          <button
            type="button"
            className="mj-primary-btn"
            data-testid="settlement-play-again-btn"
            onClick={onPlayAgain}
          >
            {t('settlement.playAgain')}
          </button>
          <button
            type="button"
            className="mj-glass-btn"
            data-testid="settlement-home-btn"
            onClick={onReturnHome}
          >
            {t('settlement.backHome')}
          </button>
        </footer>
      </div>
    </div>
  );
}

export interface DisambiguationModalProps {
  readonly kind: 'chooseChi' | 'chooseKong';
  readonly options: readonly Action[];
  readonly hand?: readonly TileRef[];
  readonly offeredTile?: TileKind | null;
  readonly locale?: LocaleCode;
  readonly onSelect: (action: Action) => void;
  readonly onClose: () => void;
}

export function DisambiguationModal({
  kind,
  options,
  hand = [],
  offeredTile = null,
  locale,
  onSelect,
  onClose,
}: DisambiguationModalProps) {
  const { t, i18n } = useTranslation();
  const activeLocale = locale ?? resolveUiLocale(i18n.language);

  return (
    <div className="mj-modal-backdrop" role="dialog" aria-modal="true" data-testid={`${kind}-modal`}>
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{kind === 'chooseChi' ? t('table.chooseChiTitle') : t('table.chooseKongTitle')}</h2>
          <button
            type="button"
            className="mj-glass-btn"
            data-testid="disambiguation-cancel-btn"
            onClick={onClose}
          >
            {t('app.cancel')}
          </button>
        </header>
        <div className="mj-modal-body">
          {options.map((option, idx) => (
            <button
              key={idx}
              type="button"
              className="mj-primary-btn"
              data-testid={`disambiguation-option-${String(idx)}`}
              onClick={() => { onSelect(option); }}
            >
              {formatDisambiguationOption(kind, option, hand, offeredTile, activeLocale, t)}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

export interface GodViewOverlayProps {
  readonly godView: GodViewResponse;
  readonly locale: LocaleCode;
  readonly onExit: () => void;
}

export function GodViewOverlay({ godView, locale, onExit }: GodViewOverlayProps) {
  const { t } = useTranslation();
  const seatCount = godView.seats.length;

  return (
    <aside className="mj-god-overlay" data-testid="god-view-overlay">
      <header className="mj-modal-header">
        <h2>{t('godView.title')}</h2>
        <button
          type="button"
          className="mj-primary-btn"
          data-testid="god-view-exit-btn"
          onClick={onExit}
        >
          {t('table.godViewExit')}
        </button>
      </header>
      <p className="mj-god-warning">{t('godView.warning')}</p>
      <div className="mj-god-seats">
        {godView.seats.map((seat) => (
          <div key={seat.seat} className="mj-god-seat">
            <strong>
              {t(getSeatNameKey(seat.seat, seatCount))} ({seat.score})
            </strong>
            <div className="mj-god-tiles">
              {seat.hand.map((tile) => (
                <span key={tile.handle} className="mj-tile-pill">
                  {getTileDisplayName(tile.kind, locale)}
                </span>
              ))}
            </div>
          </div>
        ))}
      </div>
      <div className="mj-god-wall" data-testid="god-view-wall-count">
        <strong>{t('godView.wallRemaining', { count: godView.remaining_wall_count })}</strong>
      </div>
    </aside>
  );
}
