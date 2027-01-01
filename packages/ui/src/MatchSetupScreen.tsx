import type { DifficultyId, PresetCatalogEntry } from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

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
  readonly seatDifficulties: Readonly<Record<1 | 2 | 3, DifficultyId>>;
  readonly loading: boolean;
  readonly onSelectPreset: (presetId: string) => void;
  readonly onSearchChange: (query: string) => void;
  readonly onToggleExpand: (presetId: string) => void;
  readonly onSetDifficulty: (seat: 1 | 2 | 3, difficulty: DifficultyId) => void;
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
  const { t } = useTranslation();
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
          onClick={() => onSelect(preset.id)}
        >
          <strong>{preset.name}</strong>
          <span className="mj-preset-meta">
            {preset.seat_count === 3 ? t('setup.seatCount3') : t('setup.seatCount4')} ·{' '}
            {t('setup.tilesCount', { count: preset.rules_summary.total_tiles })}
          </span>
        </button>
        <button
          type="button"
          className="mj-preset-expand"
          data-testid={`preset-expand-${preset.id}`}
          aria-expanded={isExpanded}
          onClick={() => onToggleExpand(preset.id)}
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
            <b>{t('rules.calls')}:</b>{' '}
            {preset.rules_summary.capabilities.supported_calls.join(' / ')}
          </li>
        </ul>
      ) : null}
    </article>
  );
}

interface OpponentCardProps {
  readonly seat: 1 | 2 | 3;
  readonly activeDifficulty: DifficultyId;
  readonly onSetDifficulty: (seat: 1 | 2 | 3, difficulty: DifficultyId) => void;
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
              onClick={() => onSetDifficulty(seat, diff)}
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
  const { t } = useTranslation();
  const needle = searchQuery.trim().toLowerCase();
  const filtered =
    needle.length === 0
      ? presets
      : presets.filter(
          (p) =>
            p.name.toLowerCase().includes(needle) ||
            p.id.toLowerCase().includes(needle) ||
            p.family.toLowerCase().includes(needle),
        );

  const selectedPreset = presets.find((p) => p.id === selectedPresetId) ?? presets[0] ?? null;
  const seatCount = selectedPreset?.seat_count ?? 4;
  const opponentSeats: readonly (1 | 2 | 3)[] = seatCount === 3 ? [1, 3] : [1, 2, 3];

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
              onChange={(event) => onSearchChange(event.target.value)}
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
