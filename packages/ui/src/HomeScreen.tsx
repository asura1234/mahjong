import { getPresetDisplayName } from '@mahjong/i18n';
import type { PresetCatalogEntry } from '@mahjong/ui-contract';
import { useTranslation } from 'react-i18next';

import { resolveUiLocale } from './seat-labels.js';

export interface HomeScreenProps {
  readonly defaultPreset: PresetCatalogEntry | null;
  readonly offline: boolean;
  readonly onStartMatch: () => void;
  readonly onOpenReplay: () => void;
  readonly onOpenSettings: () => void;
  readonly onOpenRules: () => void;
}

export function HomeScreen({
  defaultPreset,
  offline,
  onStartMatch,
  onOpenReplay,
  onOpenSettings,
  onOpenRules,
}: HomeScreenProps) {
  const { t, i18n } = useTranslation();
  const locale = resolveUiLocale(i18n.language);
  const presetLabel =
    defaultPreset !== null
      ? getPresetDisplayName(defaultPreset.id, defaultPreset.name, locale)
      : getPresetDisplayName('sichuan-xuezhan', '四川血战到底', locale);

  return (
    <main className="mj-home" data-screen="home">
      {offline ? (
        <div className="mj-offline-banner" role="status">
          {t('app.offlineBanner')}
        </div>
      ) : null}

      <header className="mj-home-topbar">
        <div className="mj-profile-chip">
          <span className="mj-avatar-badge" aria-hidden="true">
            雀
          </span>
          <div>
            <div className="mj-player-name">{t('home.playerName')}</div>
            <div className="mj-player-sub">{presetLabel}</div>
          </div>
        </div>

        <button
          type="button"
          className="mj-glass-btn"
          data-testid="home-settings-btn"
          onClick={onOpenSettings}
        >
          {t('home.settings')}
        </button>
      </header>

      <section className="mj-home-hero">
        <h1 className="mj-home-title">{t('app.title')}</h1>

        <button
          type="button"
          className="mj-link-btn"
          data-testid="home-rules-btn"
          onClick={onOpenRules}
        >
          {defaultPreset !== null ? `${presetLabel} · ${t('home.viewRules')}` : t('home.viewRules')}
        </button>

        <button
          type="button"
          className="mj-primary-cta"
          data-testid="home-start-match-btn"
          onClick={onStartMatch}
        >
          {t('home.startMatch')}
        </button>

        <nav className="mj-home-nav" aria-label={t('app.title')}>
          <button
            type="button"
            className="mj-glass-btn mj-nav-card"
            data-testid="home-replay-btn"
            onClick={onOpenReplay}
          >
            {t('home.replayHistory')}
          </button>

          <button
            type="button"
            className="mj-glass-btn mj-nav-card"
            data-testid="home-practice-btn"
            disabled
            aria-disabled="true"
          >
            <span>{t('home.handPractice')}</span>
            <small>{t('home.handPracticeSoon')}</small>
          </button>
        </nav>
      </section>
    </main>
  );
}
