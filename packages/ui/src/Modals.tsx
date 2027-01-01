import { getTileDisplayName } from '@mahjong/i18n';
import type {
  Action,
  GodViewResponse,
  LocaleCode,
  SavedGameSummary,
  SeatProjectionResponse,
} from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import { GOD_VIEW_WALL_PREVIEW_LIMIT } from './constants.js';

export interface ReplayModalProps {
  readonly savedGames: readonly SavedGameSummary[];
  readonly onResume: (gameId: string) => void;
  readonly onClose: () => void;
}

export function ReplayModal({ savedGames, onResume, onClose }: ReplayModalProps) {
  const { t } = useTranslation();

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
                    <strong>{entry.preset_name}</strong>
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
  readonly onPlayAgain: () => void;
  readonly onReturnHome: () => void;
}

export function SettlementModal({ projection, onPlayAgain, onReturnHome }: SettlementModalProps) {
  const { t } = useTranslation();
  const result = projection.result;
  if (result === null) {
    return null;
  }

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
              let beanText = '0';
              if (beanEntry !== undefined) {
                beanText =
                  beanEntry[1].den === 1
                    ? String(beanEntry[1].num)
                    : `${String(beanEntry[1].num)}/${String(beanEntry[1].den)}`;
              }
              return (
                <tr key={seat}>
                  <td>{seat}</td>
                  <td>{score}</td>
                  <td>{beanText}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <footer className="mj-modal-footer">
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
  readonly onSelect: (action: Action) => void;
  readonly onClose: () => void;
}

export function DisambiguationModal({
  kind,
  options,
  onSelect,
  onClose,
}: DisambiguationModalProps) {
  const { t } = useTranslation();

  return (
    <div className="mj-modal-backdrop" role="dialog" aria-modal="true" data-testid={`${kind}-modal`}>
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{kind === 'chooseChi' ? t('table.chooseChiTitle') : t('table.chooseKongTitle')}</h2>
          <button type="button" className="mj-glass-btn" onClick={onClose}>
            {t('app.cancel')}
          </button>
        </header>
        <div className="mj-modal-body">
          {options.map((option, idx) => (
            <button
              key={idx}
              type="button"
              className="mj-primary-btn"
              onClick={() => { onSelect(option); }}
            >
              {JSON.stringify(option)}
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
              Seat {seat.seat} ({seat.score})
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
      <div className="mj-god-wall">
        <strong>{t('godView.wallRemaining', { count: godView.wall_remaining.length })}</strong>
        <div className="mj-god-tiles">
          {godView.wall_remaining.slice(0, GOD_VIEW_WALL_PREVIEW_LIMIT).map((kind, idx) => (
            <span key={idx} className="mj-tile-pill">
              {getTileDisplayName(kind, locale)}
            </span>
          ))}
        </div>
      </div>
    </aside>
  );
}
