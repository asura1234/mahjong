import fs from 'node:fs';
import path from 'node:path';

import { formatNdjsonLine, type LogAdapter, type LogRecord } from '@mahjong/ui-contract';

function isPlainLogRecord(value: unknown): value is LogRecord {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

export function createNdjsonFileLogSink(logFilePath: string | null): LogAdapter {
  let dirReady = false;
  return {
    emit: (record: LogRecord) => {
      if (logFilePath === null || !isPlainLogRecord(record)) {
        return;
      }
      let line: string;
      try {
        line = formatNdjsonLine(record);
      } catch {
        return;
      }
      if (!dirReady) {
        fs.mkdirSync(path.dirname(logFilePath), { recursive: true });
        dirReady = true;
      }
      fs.appendFileSync(logFilePath, line, 'utf8');
    },
  };
}
