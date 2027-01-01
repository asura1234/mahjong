import { MahjongApp } from '@mahjong/mahjong-app';
import type { LogRecord, MahjongHostBindings } from '@mahjong/ui-contract';

export interface AppRootProps {
  readonly host: MahjongHostBindings;
  readonly getRecordedLogs: () => readonly LogRecord[];
}

export function AppRoot({ host, getRecordedLogs }: AppRootProps) {
  return <MahjongApp host={host} getRecordedLogs={getRecordedLogs} />;
}
