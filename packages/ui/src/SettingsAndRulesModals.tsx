import { getPresetDisplayName, LOCALE_DISPLAY_NAMES, SUPPORTED_LOCALES } from '@mahjong/i18n';
import type {
  LocaleCode,
  PresetCatalogEntry,
  TileFaceStyle,
  UserPreferences,
} from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import { DISCARD_OPTIONS } from './constants.js';
import { resolveUiLocale } from './seat-labels.js';

const FELT_SWATCHES = ['#14634b', '#1b4f5c', '#4a3040', '#2b4734'] as const;
const BACK_SWATCHES = ['#1d806d', '#245885', '#8c3b32', '#6a5232'] as const;

export interface SettingsModalProps {
  readonly scope: 'game' | 'table';
  readonly preferences: UserPreferences;
  readonly onUpdate: (patch: Partial<UserPreferences>) => void;
  readonly onClose: () => void;
}

export function SettingsModal({ scope, preferences, onUpdate, onClose }: SettingsModalProps) {
  const { t } = useTranslation();

  return (
    <div className="mj-modal-backdrop" role="dialog" aria-modal="true" data-testid="settings-modal">
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{scope === 'table' ? t('settings.tableTitle') : t('settings.title')}</h2>
          <button
            type="button"
            className="mj-glass-btn"
            data-testid="settings-close-btn"
            onClick={onClose}
          >
            {t('app.close')}
          </button>
        </header>

        <div className="mj-modal-body">
          <label className="mj-setting-row">
            <span>{t('settings.discardTimer')}</span>
            <select
              data-testid="setting-discard-timer"
              value={preferences.discardTimerSeconds}
              onChange={(event) => { onUpdate({ discardTimerSeconds: Number(event.target.value) }); }}
            >
              {DISCARD_OPTIONS.map((sec) => (
                <option key={sec} value={sec}>
                  {sec === 0 ? t('settings.noLimit') : t('settings.seconds', { count: sec })}
                </option>
              ))}
            </select>
          </label>

          <label className="mj-setting-row">
            <span>
              {t('settings.responseTimer')} (
              {t('settings.seconds', { count: preferences.responseTimerSeconds })})
            </span>
            <input
              type="range"
              min={3}
              max={60}
              step={1}
              data-testid="setting-response-timer"
              value={preferences.responseTimerSeconds}
              onChange={(event) => { onUpdate({ responseTimerSeconds: Number(event.target.value) }); }}
            />
          </label>

          <label className="mj-setting-row">
            <span>
              {t('settings.prompts')}
              <small>{t('settings.promptsDesc')}</small>
            </span>
            <input
              type="checkbox"
              data-testid="setting-prompts"
              checked={preferences.promptsEnabled}
              onChange={(event) => { onUpdate({ promptsEnabled: event.target.checked }); }}
            />
          </label>

          <label className="mj-setting-row">
            <span>{t('settings.tileFaceStyle')}</span>
            <select
              data-testid="setting-tile-face-style"
              value={preferences.tileFaceStyle}
              onChange={(event) => { onUpdate({ tileFaceStyle: event.target.value as TileFaceStyle }); }
              }
            >
              <option value="traditional">{t('settings.styleTraditional')}</option>
              <option value="corner">{t('settings.styleCorner')}</option>
              <option value="numbers">{t('settings.styleNumbers')}</option>
            </select>
          </label>

          <div className="mj-setting-row">
            <span>{t('settings.feltColor')}</span>
            <div className="mj-swatches">
              {FELT_SWATCHES.map((color) => (
                <button
                  key={color}
                  type="button"
                  className={`mj-swatch${preferences.feltColor === color ? ' active' : ''}`}
                  style={{ backgroundColor: color }}
                  data-testid={`setting-felt-${color.replace('#', '')}`}
                  data-color={color}
                  aria-label={color}
                  onClick={() => { onUpdate({ feltColor: color }); }}
                />
              ))}
            </div>
          </div>

          <div className="mj-setting-row">
            <span>{t('settings.tileBackColor')}</span>
            <div className="mj-swatches">
              {BACK_SWATCHES.map((color) => (
                <button
                  key={color}
                  type="button"
                  className={`mj-swatch${preferences.tileBackColor === color ? ' active' : ''}`}
                  style={{ backgroundColor: color }}
                  data-testid={`setting-back-${color.replace('#', '')}`}
                  data-color={color}
                  aria-label={color}
                  onClick={() => { onUpdate({ tileBackColor: color }); }}
                />
              ))}
            </div>
          </div>

          <label className="mj-setting-row">
            <span>{t('settings.language')}</span>
            <select
              data-testid="setting-language"
              value={preferences.locale}
              onChange={(event) => { onUpdate({ locale: event.target.value as LocaleCode }); }}
            >
              {SUPPORTED_LOCALES.map((code) => (
                <option key={code} value={code}>
                  {LOCALE_DISPLAY_NAMES[code]}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
    </div>
  );
}

export interface RulesModalProps {
  readonly preset: PresetCatalogEntry | null;
  readonly onClose: () => void;
}

export function RulesModal({ preset, onClose }: RulesModalProps) {
  const { t, i18n } = useTranslation();
  const locale = resolveUiLocale(i18n.language);
  const presetName =
    preset !== null ? getPresetDisplayName(preset.id, preset.name, locale) : null;

  return (
    <div className="mj-modal-backdrop" role="dialog" aria-modal="true" data-testid="rules-modal">
      <div className="mj-modal-panel">
        <header className="mj-modal-header">
          <h2>{presetName !== null ? `${presetName} · ${t('rules.title')}` : t('rules.title')}</h2>
          <button
            type="button"
            className="mj-glass-btn"
            data-testid="rules-close-btn"
            onClick={onClose}
          >
            {t('app.close')}
          </button>
        </header>
        {preset !== null ? (
          <dl className="mj-rules-grid">
            <dt>{t('rules.seatCount')}</dt>
            <dd>{preset.seat_count}</dd>
            <dt>{t('rules.startingHand')}</dt>
            <dd>{preset.rules_summary.starting_hand_size}</dd>
            <dt>{t('rules.totalTiles')}</dt>
            <dd>{preset.rules_summary.total_tiles}</dd>
            <dt>{t('rules.exchange')}</dt>
            <dd>
              {preset.rules_summary.capabilities.exchange_direction !== null
                ? t('rules.enabled')
                : t('rules.disabled')}
            </dd>
            <dt>{t('rules.missingSuit')}</dt>
            <dd>
              {preset.rules_summary.capabilities.missing_suit
                ? t('rules.enabled')
                : t('rules.disabled')}
            </dd>
            <dt>{t('rules.basePoints')}</dt>
            <dd>{preset.rules_summary.base_points}</dd>
          </dl>
        ) : null}
      </div>
    </div>
  );
}
