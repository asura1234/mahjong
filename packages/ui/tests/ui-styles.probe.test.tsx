import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { createNodeWasmEngineBridge } from '@mahjong/engine-bridge/host';
import { createMahjongI18n } from '@mahjong/i18n';
import { createNoopLogger } from '@mahjong/ui-contract';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { I18nextProvider } from 'react-i18next';
import { afterEach, describe, expect, it, vi } from 'vitest';

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { TableHud } from '../src/index.js';

const stylesCss = readFileSync(resolve(import.meta.dirname, '../src/styles.css'), 'utf8');

const cleanups: (() => void)[] = [];

afterEach(() => {
  while (cleanups.length > 0) {
    cleanups.pop()?.();
  }
});

function mountTableHudWithStyles(element: React.ReactElement): HTMLDivElement {
  const style = document.createElement('style');
  style.textContent = stylesCss;
  document.head.appendChild(style);

  const container = document.createElement('div');
  container.className = 'mj-root';
  document.body.appendChild(container);

  const i18n = createMahjongI18n('zh-Hans');
  const root = createRoot(container);
  act(() => {
    root.render(<I18nextProvider i18n={i18n}>{element}</I18nextProvider>);
  });

  cleanups.push(() => {
    act(() => {
      root.unmount();
    });
    container.remove();
    style.remove();
  });

  return container;
}

function hasVisibleBackground(style: CSSStyleDeclaration): boolean {
  const bgColor = style.backgroundColor.trim();
  const hasColor = bgColor !== '' && bgColor !== 'transparent' && bgColor !== 'rgba(0, 0, 0, 0)';
  const bgImage = style.backgroundImage.trim();
  const hasImage = bgImage !== '' && bgImage !== 'none';
  return hasColor || hasImage;
}

describe('UI stylesheet TableHud layout and visual state contracts', () => {
  it('keeps_top_seat_plaque_clear_of_offline_banner_in_four_seat_hud', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const sichuan = presets.find((p) => p.is_default) ?? null;
    const projection = await bridge.loadFixture({ fixture_id: 'response-window-legal-peng' });

    const container = mountTableHudWithStyles(
      <TableHud
        projection={projection}
        preset={sichuan}
        locale="zh-Hans"
        promptsEnabled={false}
        godViewOpen={false}
        offline={true}
        exchangeSelectedCount={0}
        toastMessage={null}
        hasAnimation={false}
        onCall={vi.fn()}
        onDraw={vi.fn()}
        onConfirmExchange={vi.fn()}
        onChooseMissingSuit={vi.fn()}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={vi.fn()}
      />,
    );

    const banner = container.querySelector<HTMLElement>('.mj-offline-banner');
    const topPlaque = container.querySelector<HTMLElement>('.mj-plaque.pos-top');
    if (banner === null || topPlaque === null) {
      await bridge.dispose();
      throw new Error('Expected offline banner and top plaque');
    }

    const bannerStyle = getComputedStyle(banner);
    const plaqueStyle = getComputedStyle(topPlaque);

    await bridge.dispose();

    const sameTopCenterAnchor =
      bannerStyle.left === '50%' &&
      plaqueStyle.left === '50%' &&
      bannerStyle.transform === plaqueStyle.transform &&
      bannerStyle.bottom === '' &&
      plaqueStyle.bottom === '';
    const bannerTopPx = Number.parseFloat(bannerStyle.top);
    const plaqueTopPx = Number.parseFloat(plaqueStyle.top);
    const estimatedBannerHeightPx =
      Number.parseFloat(bannerStyle.fontSize) +
      Number.parseFloat(bannerStyle.paddingTop) +
      Number.parseFloat(bannerStyle.paddingBottom);

    expect(
      sameTopCenterAnchor && plaqueTopPx < bannerTopPx + estimatedBannerHeightPx,
      `Expected .mj-plaque.pos-top (top: ${plaqueStyle.top}, left: ${plaqueStyle.left}) not to overlap .mj-offline-banner (top: ${bannerStyle.top}, left: ${bannerStyle.left}, z-index: ${bannerStyle.zIndex})`,
    ).toBe(false);
  });

  it('gives_call_bar_offered_tile_prompt_a_contrasting_backdrop', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const sichuan = presets.find((p) => p.is_default) ?? null;
    const projection = await bridge.loadFixture({ fixture_id: 'response-window-legal-peng' });

    const container = mountTableHudWithStyles(
      <TableHud
        projection={projection}
        preset={sichuan}
        locale="zh-Hans"
        promptsEnabled={false}
        godViewOpen={false}
        offline={false}
        exchangeSelectedCount={0}
        toastMessage={null}
        hasAnimation={false}
        onCall={vi.fn()}
        onDraw={vi.fn()}
        onConfirmExchange={vi.fn()}
        onChooseMissingSuit={vi.fn()}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={vi.fn()}
      />,
    );

    const callBar = container.querySelector<HTMLElement>('.mj-call-bar');
    const callSource = container.querySelector<HTMLElement>('.mj-call-source');
    if (callBar === null || callSource === null) {
      await bridge.dispose();
      throw new Error('Expected call bar and call source');
    }

    const barStyle = getComputedStyle(callBar);
    const sourceStyle = getComputedStyle(callSource);

    await bridge.dispose();

    expect(
      hasVisibleBackground(barStyle) || hasVisibleBackground(sourceStyle),
      `Expected .mj-call-bar or .mj-call-source to define a contrasting background (got bar bg="${barStyle.backgroundColor}"/"${barStyle.backgroundImage}", source bg="${sourceStyle.backgroundColor}"/"${sourceStyle.backgroundImage}")`,
    ).toBe(true);
  });

  it('distinguishes_retired_seat_plaque_from_active_seat_plaque', async () => {
    const bridge = createNodeWasmEngineBridge(createNoopLogger());
    const presets = await bridge.listPresets();
    const sichuan = presets.find((p) => p.is_default) ?? null;
    const projection = await bridge.loadFixture({ fixture_id: 'response-window-legal-peng' });

    const retiredProjection = {
      ...projection,
      seat_view: {
        ...projection.seat_view,
        turn: 0,
        table: projection.seat_view.table.map((p) => (p.seat === 1 ? { ...p, active: false } : p)),
      },
    };

    const container = mountTableHudWithStyles(
      <TableHud
        projection={retiredProjection}
        preset={sichuan}
        locale="zh-Hans"
        promptsEnabled={false}
        godViewOpen={false}
        offline={false}
        exchangeSelectedCount={0}
        toastMessage={null}
        hasAnimation={false}
        onCall={vi.fn()}
        onDraw={vi.fn()}
        onConfirmExchange={vi.fn()}
        onChooseMissingSuit={vi.fn()}
        onUndo={vi.fn()}
        onToggleGodView={vi.fn()}
        onOpenTableSettings={vi.fn()}
        onOpenRules={vi.fn()}
        onReturnHome={vi.fn()}
        onSkipAnimation={vi.fn()}
      />,
    );

    const retiredPlaque = container.querySelector<HTMLElement>('[data-testid="plaque-seat-1"]');
    const activeNonTurnPlaque = container.querySelector<HTMLElement>('[data-testid="plaque-seat-3"]');
    if (retiredPlaque === null || activeNonTurnPlaque === null) {
      await bridge.dispose();
      throw new Error('Expected retired and active seat plaques');
    }
    expect(retiredPlaque.classList.contains('retired')).toBe(true);
    expect(activeNonTurnPlaque.classList.contains('retired')).toBe(false);

    const retiredStyle = getComputedStyle(retiredPlaque);
    const activeStyle = getComputedStyle(activeNonTurnPlaque);

    await bridge.dispose();

    const visuallyDistinguished =
      retiredStyle.opacity !== activeStyle.opacity ||
      retiredStyle.backgroundColor !== activeStyle.backgroundColor ||
      retiredStyle.borderColor !== activeStyle.borderColor ||
      retiredStyle.color !== activeStyle.color ||
      retiredStyle.filter !== activeStyle.filter;

    expect(
      visuallyDistinguished,
      `Expected .mj-plaque.retired to differ visually from an active non-turn .mj-plaque (both have opacity="${retiredStyle.opacity}", background="${retiredStyle.backgroundColor}", border="${retiredStyle.borderColor}")`,
    ).toBe(true);
  });
});
