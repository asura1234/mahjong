import { getPresetDisplayName } from '@mahjong/i18n';
import type { DifficultyId, PresetCatalogEntry } from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import {
  OPPONENT_SEATS_3,
  OPPONENT_SEATS_4,
  SEAT_COUNT_3,
  SEAT_COUNT_4,
  type OpponentSeat,
} from './constants.js';
import { resolveUiLocale } from './seat-labels.js';

const DIFFICULTIES: readonly DifficultyId[] = [
  'beginner',
  'zhuji',
  'xinzhuan',
  'shangceng',
  'guishen',
];

export interface MatchSetupScreenProps {
  readonly presets: readonly PresetCatalogEntry[];
  readonly selectedPresetId: string;
  readonly searchQuery: string;
  readonly expandedPresetId: string | null;
  readonly seatDifficulties: Readonly<Record<OpponentSeat, DifficultyId>>;
  readonly loading: boolean;
  readonly onSelectPreset: (presetId: string) => void;
  readonly onSearchChange: (query: string) => void;
  readonly onToggleExpand: (presetId: string) => void;
  readonly onSetDifficulty: (seat: OpponentSeat, difficulty: DifficultyId) => void;
  readonly onBack: () => void;
  readonly onStart: () => void;
}

interface PresetCardProps {
  readonly preset: PresetCatalogEntry;
  readonly isSelected: boolean;
  readonly isExpanded: boolean;
  readonly onSelect: (presetId: string) => void;
  readonly onToggleExpand: (presetId: string) => void;
}

function PresetCardItem({
  preset,
  isSelected,
  isExpanded,
  onSelect,
  onToggleExpand,
}: PresetCardProps) {
  const { t, i18n } = useTranslation();
  const locale = resolveUiLocale(i18n.language);
  const displayName = getPresetDisplayName(preset.id, preset.name, locale);
  const localizedCalls = preset.rules_summary.capabilities.supported_calls
    .map((call) => t(`table.actions.${call}`, { defaultValue: call }))
    .join(' / ');
  return (
    <article
      className={`mj-preset-card${isSelected ? ' selected' : ''}`}
      data-preset-id={preset.id}
    >
      <div className="mj-preset-bar">
        <button
          type="button"
          className="mj-preset-select"
          data-testid={`preset-card-${preset.id}`}
          aria-pressed={isSelected}
          onClick={() => { onSelect(preset.id); }}
        >
          <strong>{displayName}</strong>
          <span className="mj-preset-meta">
            {preset.seat_count === SEAT_COUNT_3 ? t('setup.seatCount3') : t('setup.seatCount4')} ·{' '}
            {t('setup.tilesCount', { count: preset.rules_summary.total_tiles })}
          </span>
        </button>
        <button
          type="button"
          className="mj-preset-expand"
          data-testid={`preset-expand-${preset.id}`}
          aria-expanded={isExpanded}
          onClick={() => { onToggleExpand(preset.id); }}
        >
          {isExpanded ? '▲' : '▼'}
        </button>
      </div>
      {isExpanded ? (
        <ul className="mj-rule-bullets">
          <li>
            <b>{t('rules.startingHand')}:</b> {preset.rules_summary.starting_hand_size}
          </li>
          <li>
            <b>{t('rules.exchange')}:</b>{' '}
            {preset.rules_summary.capabilities.exchange_direction !== null
              ? t('rules.enabled')
              : t('rules.disabled')}
          </li>
          <li>
            <b>{t('rules.missingSuit')}:</b>{' '}
            {preset.rules_summary.capabilities.missing_suit
              ? t('rules.enabled')
              : t('rules.disabled')}
          </li>
          <li>
            <b>{t('rules.calls')}:</b> {localizedCalls}
          </li>
        </ul>
      ) : null}
    </article>
  );
}

interface OpponentCardProps {
  readonly seat: OpponentSeat;
  readonly activeDifficulty: DifficultyId;
  readonly onSetDifficulty: (seat: OpponentSeat, difficulty: DifficultyId) => void;
}

function OpponentCardItem({ seat, activeDifficulty, onSetDifficulty }: OpponentCardProps) {
  const { t } = useTranslation();
  let label = `${t('setup.names.left')} · ${t('setup.seatNorth')}`;
  if (seat === 1) {
    label = `${t('setup.names.right')} · ${t('setup.seatSouth')}`;
  } else if (seat === 2) {
    label = `${t('setup.names.across')} · ${t('setup.seatWest')}`;
  }

  return (
    <fieldset className="mj-opponent-card" data-opponent-seat={seat}>
      <legend>{label}</legend>
      <div className="mj-difficulty-grid">
        {DIFFICULTIES.map((diff) => {
          const isTrained = diff === 'beginner';
          const isActive = activeDifficulty === diff;
          return (
            <button
              key={diff}
              type="button"
              className={`mj-diff-btn${isActive ? ' active' : ''}`}
              aria-pressed={isActive}
              disabled={!isTrained}
              aria-disabled={!isTrained}
              data-testid={`seat-${String(seat)}-diff-${diff}`}
              onClick={() => { onSetDifficulty(seat, diff); }}
            >
              {t(`setup.difficulty.${diff}`)}
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}

export function MatchSetupScreen({
  presets,
  selectedPresetId,
  searchQuery,
  expandedPresetId,
  seatDifficulties,
  loading,
  onSelectPreset,
  onSearchChange,
  onToggleExpand,
  onSetDifficulty,
  onBack,
  onStart,
}: MatchSetupScreenProps) {
  const { t, i18n } = useTranslation();
  const locale = resolveUiLocale(i18n.language);
  const needle = searchQuery.trim().toLowerCase();
  const filtered =
    needle.length === 0
      ? presets
      : presets.filter((p) => {
          const localized = getPresetDisplayName(p.id, p.name, locale).toLowerCase();
          return (
            localized.includes(needle) ||
            p.name.toLowerCase().includes(needle) ||
            p.id.toLowerCase().includes(needle) ||
            p.family.toLowerCase().includes(needle)
          );
        });

  const selectedPreset = presets.find((p) => p.id === selectedPresetId) ?? presets[0] ?? null;
  const seatCount = selectedPreset?.seat_count ?? SEAT_COUNT_4;
  const opponentSeats = seatCount === SEAT_COUNT_3 ? OPPONENT_SEATS_3 : OPPONENT_SEATS_4;

  return (
    <main className="mj-setup" data-screen="setup">
      <header className="mj-setup-header">
        <button
          type="button"
          className="mj-glass-btn"
          data-testid="setup-back-btn"
          onClick={onBack}
        >
          {t('app.back')}
        </button>
        <h1>{t('setup.title')}</h1>
      </header>

      <div className="mj-setup-columns">
        <section className="mj-setup-panel">
          <div className="mj-setup-panel-head">
            <h2>{t('setup.presetList')}</h2>
            <input
              type="search"
              className="mj-search-input"
              data-testid="preset-search-input"
              placeholder={t('setup.searchPlaceholder')}
              value={searchQuery}
              onChange={(event) => { onSearchChange(event.target.value); }}
            />
          </div>
          <div className="mj-preset-list" data-testid="preset-list">
            {filtered.length === 0 ? (
              <p className="mj-empty-note">{t('setup.noPresets')}</p>
            ) : (
              filtered.map((preset) => (
                <PresetCardItem
                  key={preset.id}
                  preset={preset}
                  isSelected={preset.id === selectedPresetId}
                  isExpanded={preset.id === expandedPresetId}
                  onSelect={onSelectPreset}
                  onToggleExpand={onToggleExpand}
                />
              ))
            )}
          </div>
        </section>

        <section className="mj-setup-panel">
          <div className="mj-setup-panel-head">
            <h2>{t('setup.opponents')}</h2>
            <small>{t('setup.difficulty.untrainedHint')}</small>
          </div>
          <div className="mj-opponents-list" data-testid="opponents-list" data-seats={seatCount}>
            {opponentSeats.map((seat) => (
              <OpponentCardItem
                key={seat}
                seat={seat}
                activeDifficulty={seatDifficulties[seat]}
                onSetDifficulty={onSetDifficulty}
              />
            ))}
          </div>
        </section>
      </div>

      <footer className="mj-setup-footer">
        <button
          type="button"
          className="mj-primary-cta"
          data-testid="setup-start-btn"
          disabled={loading || selectedPreset === null}
          onClick={onStart}
        >
          {t('setup.startTable')}
        </button>
      </footer>
    </main>
  );
}
