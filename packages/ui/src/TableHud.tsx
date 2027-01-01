import { getPresetDisplayName, getTileDisplayName } from '@mahjong/i18n';
import type {
  Action,
  LocaleCode,
  PresetCatalogEntry,
  SeatProjectionResponse,
  Suit,
} from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import { EXCHANGE_REQUIRED_COUNT } from './constants.js';
import { getSeatNameKey, getSeatVisualPosition } from './seat-labels.js';

export type HudCallKind = 'chi' | 'pong' | 'kong' | 'win' | 'pass';

export interface TableHudProps {
  readonly projection: SeatProjectionResponse;
  readonly preset: PresetCatalogEntry | null;
  readonly locale: LocaleCode;
  readonly promptsEnabled: boolean;
  readonly godViewOpen: boolean;
  readonly offline: boolean;
  readonly exchangeSelectedCount: number;
  readonly toastMessage: string | null;
  readonly hasAnimation: boolean;
  readonly onCall: (kind: HudCallKind) => void;
  readonly onDraw: () => void;
  readonly onConfirmExchange: () => void;
  readonly onChooseMissingSuit: (suit: Suit) => void;
  readonly onUndo: () => void;
  readonly onToggleGodView: () => void;
  readonly onOpenTableSettings: () => void;
  readonly onOpenRules: () => void;
  readonly onReturnHome: () => void;
  readonly onSkipAnimation: () => void;
}

function hasLegalKind(actions: readonly Action[], kind: HudCallKind): boolean {
  return actions.some((action) => {
    if (kind === 'win') {
      return action === 'Win' || action === 'FlowerWin' || action === 'OpeningWin';
    }
    if (kind === 'pass') {
      return action === 'Pass';
    }
    if (typeof action !== 'object') {
      return false;
    }
    if (kind === 'chi') {
      return 'Chi' in action;
    }
    if (kind === 'pong') {
      return 'Pong' in action;
    }
    return 'Kong' in action;
  });
}

function suitLabelKey(suit: Suit): 'table.suitWan' | 'table.suitTong' | 'table.suitTiao' {
  if (suit === 'Wan') {
    return 'table.suitWan';
  }
  if (suit === 'Tong') {
    return 'table.suitTong';
  }
  return 'table.suitTiao';
}

function HudTopBar(props: Pick<
  TableHudProps,
  | 'projection'
  | 'locale'
  | 'godViewOpen'
  | 'onUndo'
  | 'onToggleGodView'
  | 'onOpenTableSettings'
  | 'onOpenRules'
  | 'onReturnHome'
>) {
  const { t } = useTranslation();
  const canUndo = props.projection.undo_points.length > 1;
  const presetLabel = getPresetDisplayName(
    props.projection.preset_id,
    props.projection.preset_name,
    props.locale,
  );
  return (
    <header className="mj-hud-topbar">
      <div className="mj-hud-group">
        <button type="button" className="mj-glass-btn" data-testid="hud-rules-btn" onClick={props.onOpenRules}>
          {presetLabel}
        </button>
        <span className="mj-hud-chip" data-testid="hud-remaining">
          {t('table.remaining')} {props.projection.seat_view.remaining}
        </span>
        {props.projection.practice_god_view_used ? (
          <span className="mj-practice-badge" data-testid="god-view-practice-badge">
            {t('table.godViewPracticeBadge')}
          </span>
        ) : null}
      </div>
      <div className="mj-hud-group">
        <button type="button" className="mj-glass-btn" data-testid="hud-undo-btn" disabled={!canUndo} onClick={props.onUndo}>
          {t('table.undo')}
        </button>
        <button
          type="button"
          className={`mj-glass-btn${props.godViewOpen ? ' active' : ''}`}
          data-testid="hud-god-view-btn"
          aria-pressed={props.godViewOpen}
          onClick={props.onToggleGodView}
        >
          {props.godViewOpen ? t('table.godViewExit') : t('table.godView')}
        </button>
        <button type="button" className="mj-glass-btn" data-testid="hud-settings-btn" onClick={props.onOpenTableSettings}>
          {t('table.tableSettings')}
        </button>
        <button type="button" className="mj-glass-btn" data-testid="hud-home-btn" onClick={props.onReturnHome}>
          {t('table.home')}
        </button>
      </div>
    </header>
  );
}

function HudPhaseBanner(props: Pick<
  TableHudProps,
  'projection' | 'exchangeSelectedCount' | 'onConfirmExchange' | 'onChooseMissingSuit' | 'onDraw'
>) {
  const { t } = useTranslation();
  if (props.projection.human_decision === null) {
    return null;
  }
  if (props.projection.phase === 'exchange') {
    return (
      <div className="mj-phase-banner" data-testid="exchange-panel">
        <span>{t('table.exchangeHint', { count: props.exchangeSelectedCount })}</span>
        <button
          type="button"
          className="mj-primary-btn"
          data-testid="exchange-confirm-btn"
          disabled={props.exchangeSelectedCount !== EXCHANGE_REQUIRED_COUNT}
          onClick={props.onConfirmExchange}
        >
          {t('table.exchangeConfirm')}
        </button>
      </div>
    );
  }
  if (props.projection.phase === 'missing_suit') {
    return (
      <div className="mj-phase-banner" data-testid="missing-suit-panel">
        <span>{t('table.missingSuitHint')}</span>
        <div className="mj-suit-buttons">
          {(['Wan', 'Tong', 'Tiao'] as const).map((suit) => (
            <button
              key={suit}
              type="button"
              className="mj-primary-btn"
              data-testid={`missing-suit-${suit}`}
              onClick={() => { props.onChooseMissingSuit(suit); }}
            >
              {t(suitLabelKey(suit))}
            </button>
          ))}
        </div>
      </div>
    );
  }
  if (props.projection.phase === 'draw') {
    return (
      <div className="mj-phase-banner" data-testid="draw-panel">
        <span>{t('table.awaitingDraw')}</span>
        <button type="button" className="mj-primary-btn" data-testid="hud-draw-btn" onClick={props.onDraw}>
          {t('table.drawTile')}
        </button>
      </div>
    );
  }
  return null;
}

function HudCallBar(props: {
  readonly projection: SeatProjectionResponse;
  readonly allowsChi: boolean;
  readonly locale: LocaleCode;
  readonly promptsEnabled: boolean;
  readonly seatNames: readonly string[];
  readonly onCall: (kind: HudCallKind) => void;
}) {
  const { t } = useTranslation();
  const decision = props.projection.human_decision;
  const phase = props.projection.phase;
  const showCallBar =
    decision !== null && (phase === 'discard' || phase === 'response' || phase === 'rob_kong');
  if (!showCallBar) {
    return null;
  }
  const callOrder: readonly HudCallKind[] = props.allowsChi
    ? ['chi', 'pong', 'kong', 'win', 'pass']
    : ['pong', 'kong', 'win', 'pass'];
  const offered = decision.offered;
  const offeredText =
    offered?.kind !== null && offered?.kind !== undefined
      ? t('table.responsePrompt', {
          name: props.seatNames[offered.from] ?? '',
          tile: getTileDisplayName(offered.kind, props.locale),
        })
      : null;

  return (
    <div className="mj-call-bar" data-testid="action-bar">
      {offeredText !== null ? <span className="mj-call-source">{offeredText}</span> : null}
      {callOrder.map((kind) => {
        if (kind === 'pass' && phase === 'discard') {
          return null;
        }
        const highlight = props.promptsEnabled && hasLegalKind(decision.legal_actions, kind);
        return (
          <button
            key={kind}
            type="button"
            className={`mj-call-btn${highlight ? ' available' : ''}`}
            data-testid={`call-btn-${kind}`}
            data-call-kind={kind}
            onClick={() => { props.onCall(kind); }}
          >
            {t(`table.actions.${kind}`)}
          </button>
        );
      })}
    </div>
  );
}

export function TableHud(props: TableHudProps) {
  const { t } = useTranslation();
  const allowsChi = props.preset?.rules_summary.capabilities.supported_calls.includes('chi') ?? false;
  const seatCount = props.projection.seat_count;
  const seatNames = props.projection.seat_view.table.map((pub) =>
    t(getSeatNameKey(pub.seat, seatCount)),
  );

  return (
    <div className="mj-hud" data-testid="table-hud">
      {props.offline ? (
        <div className="mj-offline-banner" role="status">
          {t('app.offlineBanner')}
        </div>
      ) : null}

      <HudTopBar {...props} />

      <div className="mj-player-plaques">
        {props.projection.seat_view.table.map((pub) => {
          const isTurn = props.projection.seat_view.turn === pub.seat;
          const pos = getSeatVisualPosition(pub.seat, seatCount);
          const seatLabel = t(getSeatNameKey(pub.seat, seatCount));
          return (
            <div
              key={pub.seat}
              className={`mj-plaque pos-${pos} seat-${String(pub.seat)}${isTurn ? ' active' : ''}${pub.active ? '' : ' retired'}`}
              data-testid={`plaque-seat-${String(pub.seat)}`}
              data-seat-pos={pos}
            >
              <span className="mj-plaque-name">{seatLabel}</span>
              <span className="mj-plaque-score">{pub.score}</span>
              {pub.missing_suit !== null ? (
                <span className="mj-missing-badge">
                  {t('table.missingLabel', { suit: t(suitLabelKey(pub.missing_suit)) })}
                </span>
              ) : null}
            </div>
          );
        })}
      </div>

      <HudPhaseBanner {...props} />

      <HudCallBar
        projection={props.projection}
        allowsChi={allowsChi}
        locale={props.locale}
        promptsEnabled={props.promptsEnabled}
        seatNames={seatNames}
        onCall={props.onCall}
      />

      {props.hasAnimation ? (
        <button
          type="button"
          className="mj-skip-anim-btn"
          data-testid="skip-animation-btn"
          onClick={props.onSkipAnimation}
        >
          {t('table.skipAnimation')}
        </button>
      ) : null}

      {props.toastMessage !== null ? (
        <div className="mj-toast" role="alert" data-testid="hud-toast">
          {props.toastMessage}
        </div>
      ) : null}
    </div>
  );
}
