import {
  createTableGestureController,
  type GestureCommand,
  type TableGestureController,
} from '@mahjong/table-gestures';
import {
  createTableCanvasRenderer,
  EMPTY_PREVIEW,
  type TableCanvasRenderer,
} from '@mahjong/table-renderer';
import {
  LOGICAL_STAGE_HEIGHT,
  LOGICAL_STAGE_WIDTH,
  type GestureDiagnosticsSnapshot,
  type GesturePreviewState,
  type HitLayoutSnapshot,
  type Rect,
  type TableRenderScene,
} from '@mahjong/ui-contract';
import { useEffect, useRef, type RefObject } from 'react';

export interface TableStageProps {
  readonly scene: TableRenderScene;
  readonly overlayBlocked: boolean;
  readonly godViewOpen: boolean;
  readonly cancelRef: RefObject<(() => void) | null>;
  readonly onCommit: (command: GestureCommand) => void;
  readonly onUndoHotkey: () => void;
  readonly onLayoutPublished: (layout: HitLayoutSnapshot | null) => void;
  readonly onDiagnosticsChange: (diagnostics: GestureDiagnosticsSnapshot) => void;
}

function buildDecisionToken(scene: TableRenderScene): string {
  return [
    scene.projection.game_id,
    String(scene.projection.branch),
    scene.projection.phase,
    String(scene.projection.seat_view.turn ?? 'none'),
    String(scene.projection.human_decision?.key.window ?? 'none'),
    String(scene.projection.human_decision?.obligation ?? 'none'),
  ].join(':');
}

function readCanvasBounds(canvas: HTMLCanvasElement): Rect {
  const rect = canvas.getBoundingClientRect();
  if (rect.width > 0 && rect.height > 0) {
    return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
  }
  return { x: 0, y: 0, width: LOGICAL_STAGE_WIDTH, height: LOGICAL_STAGE_HEIGHT };
}

export function TableStage({
  scene,
  overlayBlocked,
  godViewOpen,
  cancelRef,
  onCommit,
  onUndoHotkey,
  onLayoutPublished,
  onDiagnosticsChange,
}: TableStageProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const rendererRef = useRef<TableCanvasRenderer | null>(null);
  const gesturesRef = useRef<TableGestureController | null>(null);
  const sceneRef = useRef<TableRenderScene>(scene);
  const previewRef = useRef<GesturePreviewState>(EMPTY_PREVIEW);
  const prevGodViewRef = useRef<boolean>(godViewOpen);
  const onCommitRef = useRef(onCommit);
  const onUndoHotkeyRef = useRef(onUndoHotkey);
  const onLayoutPublishedRef = useRef(onLayoutPublished);
  const onDiagnosticsChangeRef = useRef(onDiagnosticsChange);

  const decisionToken = buildDecisionToken(scene);
  const prevDecisionTokenRef = useRef<string>(decisionToken);

  sceneRef.current = scene;
  onCommitRef.current = onCommit;
  onUndoHotkeyRef.current = onUndoHotkey;
  onLayoutPublishedRef.current = onLayoutPublished;
  onDiagnosticsChangeRef.current = onDiagnosticsChange;

  const paintNow = (): void => {
    const canvas = canvasRef.current;
    const renderer = rendererRef.current;
    if (canvas === null || renderer === null) {
      return;
    }
    const bounds = readCanvasBounds(canvas);
    const dpr = typeof window !== 'undefined' && window.devicePixelRatio > 0 ? window.devicePixelRatio : 1;
    const layout = renderer.render(sceneRef.current, previewRef.current, bounds, dpr);
    gesturesRef.current?.setLayout(layout);
    onLayoutPublishedRef.current(layout);
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) {
      return;
    }
    const renderer = createTableCanvasRenderer(canvas);
    rendererRef.current = renderer;

    const gestures = createTableGestureController({
      onPreviewChange: (nextPreview) => {
        previewRef.current = nextPreview;
        paintNow();
      },
      onCommit: (command) => {
        onCommitRef.current(command);
      },
      onDiagnosticsChange: (diagnostics) => {
        onDiagnosticsChangeRef.current(diagnostics);
      },
    });
    gesturesRef.current = gestures;
    cancelRef.current = () => {
      gestures.cancelAll();
    };
    paintNow();

    const onKeyDown = (event: KeyboardEvent): void => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'z') {
        event.preventDefault();
        gestures.cancelAll();
        onUndoHotkeyRef.current();
      }
    };
    const onBlur = (): void => {
      gestures.cancelAll();
    };
    const onResize = (): void => {
      paintNow();
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('blur', onBlur);
    window.addEventListener('resize', onResize);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('resize', onResize);
      gestures.cancelAll();
      renderer.dispose();
      rendererRef.current = null;
      gesturesRef.current = null;
      cancelRef.current = null;
      onLayoutPublishedRef.current(null);
    };
  }, []);

  useEffect(() => {
    const gestures = gesturesRef.current;
    if (gestures !== null) {
      gestures.setMode(scene.projection.phase === 'exchange' ? 'exchange' : 'play');
      gestures.setOverlayBlocked(overlayBlocked);
      if (prevDecisionTokenRef.current !== decisionToken) {
        gestures.cancelAll();
        prevDecisionTokenRef.current = decisionToken;
      }
    }
    if (prevGodViewRef.current && !godViewOpen) {
      rendererRef.current?.clear();
      gesturesRef.current?.cancelAll();
    }
    prevGodViewRef.current = godViewOpen;
    paintNow();
  }, [scene, overlayBlocked, godViewOpen, decisionToken]);

  const toSample = (event: React.PointerEvent<HTMLCanvasElement>) => ({
    pointerId: event.pointerId,
    clientX: event.clientX,
    clientY: event.clientY,
    buttons: event.buttons,
    timeMs: event.timeStamp,
  });

  return (
    <canvas
      ref={canvasRef}
      className="mj-table-canvas"
      data-testid="mahjong-table-canvas"
      onPointerDown={(event) => { gesturesRef.current?.pointerDown(toSample(event)); }}
      onPointerMove={(event) => { gesturesRef.current?.pointerMove(toSample(event)); }}
      onPointerUp={(event) => { gesturesRef.current?.pointerUp(toSample(event)); }}
      onPointerCancel={(event) => { gesturesRef.current?.pointerCancel(event.pointerId); }}
    />
  );
}
