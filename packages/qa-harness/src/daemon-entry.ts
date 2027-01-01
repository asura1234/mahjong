import { startSessionDaemon, type DaemonLaunchConfig } from './daemon.js';

const encoded = process.argv[2];
if (encoded === undefined) {
  process.stderr.write('Missing daemon launch config payload\n');
  process.exit(2);
}

const config = JSON.parse(Buffer.from(encoded, 'base64').toString('utf8')) as DaemonLaunchConfig;

void startSessionDaemon(config)
  .then(({ stop }) => {
    const onSignal = (): void => {
      void stop().finally(() => process.exit(0));
    };
    process.on('SIGTERM', onSignal);
    process.on('SIGINT', onSignal);
  })
  .catch((error: unknown) => {
    const message = error instanceof Error ? error.stack ?? error.message : String(error);
    process.stderr.write(`${message}\n`);
    process.exit(1);
  });
