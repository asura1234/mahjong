import {
  LOGICAL_STAGE_HEIGHT,
  LOGICAL_STAGE_WIDTH,
  type GesturePreviewState,
  type HitLayoutSnapshot,
  type Rect,
  type TableRenderScene,
} from '@mahjong/ui-contract';

import { MAX_RENDER_DPR } from './constants.js';
import { drawTableFrame } from './draw-table.js';
import { computeTableHitLayout } from './layout.js';
import { createTileArtCache } from './tile-art.js';

export const EMPTY_PREVIEW: GesturePreviewState = {
  selected_handle: null,
  dragging_handle: null,
  drag_point: null,
  drag_offset: null,
  hover_gap: null,
  swipe_discard_armed: false,
  split_preview_after: null,
  merge_preview_active: false,
};

export interface TableCanvasRenderer {
  render(
    scene: TableRenderScene,
    preview?: GesturePreviewState,
    canvasBounds?: Rect,
    dpr?: number,
  ): HitLayoutSnapshot;
  clear(): void;
  getHitLayout(): HitLayoutSnapshot | null;
  dispose(): void;
}

export function createTableCanvasRenderer(canvas: HTMLCanvasElement): TableCanvasRenderer {
  const tileCache = createTileArtCache();
  let frameSeq = 0;
  let latestLayout: HitLayoutSnapshot | null = null;

  const ensureCanvasSize = (dpr: number): CanvasRenderingContext2D | null => {
    const safeDpr = Math.max(1, Math.min(MAX_RENDER_DPR, dpr));
    const targetW = Math.round(LOGICAL_STAGE_WIDTH * safeDpr);
    const targetH = Math.round(LOGICAL_STAGE_HEIGHT * safeDpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    return canvas.getContext('2d');
  };

  return {
    render: (scene, preview = EMPTY_PREVIEW, canvasBounds, dpr = 1) => {
      const safeDpr = Math.max(1, Math.min(MAX_RENDER_DPR, dpr));
      const rect: Rect = canvasBounds ?? {
        x: 0,
        y: 0,
        width: LOGICAL_STAGE_WIDTH,
        height: LOGICAL_STAGE_HEIGHT,
      };
      frameSeq += 1;
      const layout = computeTableHitLayout(scene, preview, rect, safeDpr, frameSeq);
      latestLayout = layout;
      const ctx = ensureCanvasSize(safeDpr);
      if (ctx !== null) {
        drawTableFrame(ctx, tileCache, scene, layout, preview, safeDpr);
      }
      return layout;
    },
    clear: () => {
      latestLayout = null;
      const ctx = canvas.getContext('2d');
      if (ctx !== null) {
        ctx.clearRect(0, 0, canvas.width, canvas.height);
      }
    },
    getHitLayout: () => latestLayout,
    dispose: () => {
      latestLayout = null;
      tileCache.clear();
    },
  };
}
