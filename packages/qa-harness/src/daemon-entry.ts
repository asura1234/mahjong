import { startSessionDaemon, type DaemonLaunchConfig } from './daemon.js';

export interface DaemonEntryDeps {
  readonly startDaemon: typeof startSessionDaemon;
  readonly exit: (code: number) => void;
  readonly writeErr: (text: string) => void;
  readonly onSignal: (sig: 'SIGTERM' | 'SIGINT', fn: () => void) => void;
}

export async function runDaemonEntry(
  argv: readonly string[],
  deps: DaemonEntryDeps,
): Promise<void> {
  const encoded = argv[2];
  if (encoded === undefined) {
    deps.writeErr('Missing daemon launch config payload\n');
    deps.exit(2);
    return;
  }

  try {
    const config = JSON.parse(Buffer.from(encoded, 'base64').toString('utf8')) as DaemonLaunchConfig;
    const { stop } = await deps.startDaemon(config);
    let shuttingDown = false;
    const handleSignal = (): void => {
      if (shuttingDown) {
        return;
      }
      shuttingDown = true;
      void stop()
        .catch(() => undefined)
        .finally(() => { deps.exit(0); });
    };
    deps.onSignal('SIGTERM', handleSignal);
    deps.onSignal('SIGINT', handleSignal);
  } catch (error: unknown) {
    deps.writeErr(`${String(error)}\n`);
    deps.exit(1);
  }
}

/* v8 ignore start -- CLI entrypoint bootstrap */
if (process.argv[1]?.endsWith('daemon.mjs') === true) {
  void runDaemonEntry(process.argv, {
    startDaemon: startSessionDaemon,
    exit: (code) => process.exit(code),
    writeErr: (text) => { process.stderr.write(text); },
    onSignal: (sig, fn) => { process.on(sig, fn); },
  });
}
/* v8 ignore stop */
