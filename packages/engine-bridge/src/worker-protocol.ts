import type {
  Action,
  ExpireHumanRequest,
  LoadFixtureRequest,
  LoadPositionRequest,
  LoadReplayRequest,
  NewGameRequest,
  RearrangeRequest,
  StepBotsRequest,
  SubmitActionRequest,
  UndoRequest,
  WireError,
} from '@mahjong/ui-contract';

export type WorkerMethodName =
  | 'engineVersion'
  | 'listPresets'
  | 'presetSummary'
  | 'listFixtures'
  | 'newGame'
  | 'loadReplay'
  | 'loadPosition'
  | 'loadFixture'
  | 'seatView'
  | 'godView'
  | 'visibleSince'
  | 'classifyAction'
  | 'submitAction'
  | 'rearrange'
  | 'expireHuman'
  | 'stepBots'
  | 'undo'
  | 'exportReplay'
  | 'dispose';

export interface WorkerPayloadMap {
  readonly engineVersion: undefined;
  readonly listPresets: undefined;
  readonly presetSummary: string;
  readonly listFixtures: undefined;
  readonly newGame: NewGameRequest;
  readonly loadReplay: LoadReplayRequest;
  readonly loadPosition: LoadPositionRequest;
  readonly loadFixture: LoadFixtureRequest;
  readonly seatView: undefined;
  readonly godView: undefined;
  readonly visibleSince: boolean;
  readonly classifyAction: Action;
  readonly submitAction: SubmitActionRequest;
  readonly rearrange: RearrangeRequest;
  readonly expireHuman: ExpireHumanRequest;
  readonly stepBots: StepBotsRequest;
  readonly undo: UndoRequest;
  readonly exportReplay: undefined;
  readonly dispose: undefined;
}

export interface WorkerRequest<M extends WorkerMethodName = WorkerMethodName> {
  readonly id: number;
  readonly method: M;
  readonly payload: WorkerPayloadMap[M];
}

export type WorkerResponse =
  | { readonly id: number; readonly ok: true; readonly result: unknown }
  | { readonly id: number; readonly ok: false; readonly error: WireError };

export interface MessagePortLike {
  postMessage(message: unknown): void;
  addEventListener(type: 'message', listener: (event: { readonly data: unknown }) => void): void;
  removeEventListener?(
    type: 'message',
    listener: (event: { readonly data: unknown }) => void,
  ): void;
  terminate?(): void;
}
