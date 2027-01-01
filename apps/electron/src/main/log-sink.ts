import fs from 'node:fs';
import path from 'node:path';

import { formatNdjsonLine, type LogAdapter, type LogRecord } from '@mahjong/ui-contract';

export function createNdjsonFileLogSink(logFilePath: string | null): LogAdapter {
  let dirReady = false;
  return {
    emit: (record: LogRecord) => {
      if (logFilePath === null) {
        return;
      }
      if (!dirReady) {
        fs.mkdirSync(path.dirname(logFilePath), { recursive: true });
        dirReady = true;
      }
      fs.appendFileSync(logFilePath, formatNdjsonLine(record), 'utf8');
    },
  };
}
