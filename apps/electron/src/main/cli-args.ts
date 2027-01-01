import path from 'node:path';

export interface ElectronLaunchOptions {
  readonly profileDir: string | null;
  readonly viewportWidth: number;
  readonly viewportHeight: number;
  readonly dpr: number | null;
  readonly logFilePath: string | null;
  readonly fixtureId: string | null;
  readonly seed: number | null;
  readonly rendererUrl: string | null;
  readonly sessionId: string;
  readonly background: boolean;
}

function readFlag(argv: readonly string[], name: string): string | null {
  const index = argv.indexOf(name);
  if (index === -1) {
    return null;
  }
  const value = argv[index + 1];
  if (value === undefined || value.startsWith('--')) {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

export function parseElectronCliArgs(argv: readonly string[]): ElectronLaunchOptions {
  const viewportRaw = readFlag(argv, '--viewport') ?? '1440x900';
  const parts = viewportRaw.toLowerCase().split('x');
  const parsedW = Number(parts[0]);
  const parsedH = Number(parts[1]);
  const viewportWidth = Number.isFinite(parsedW) && parsedW >= 320 ? Math.round(parsedW) : 1440;
  const viewportHeight = Number.isFinite(parsedH) && parsedH >= 240 ? Math.round(parsedH) : 900;

  const dprRaw = readFlag(argv, '--dpr');
  const parsedDpr = dprRaw !== null ? Number(dprRaw) : null;
  const dpr = parsedDpr !== null && Number.isFinite(parsedDpr) && parsedDpr > 0 ? parsedDpr : null;

  const seedRaw = readFlag(argv, '--seed');
  const seed =
    seedRaw !== null && /^\d+$/.test(seedRaw) && Number.isSafeInteger(Number(seedRaw))
      ? Number(seedRaw)
      : null;

  const rawProfile = readFlag(argv, '--profile');
  return {
    profileDir: rawProfile !== null ? path.resolve(rawProfile) : null,
    viewportWidth,
    viewportHeight,
    dpr,
    logFilePath: readFlag(argv, '--log-file'),
    fixtureId: readFlag(argv, '--fixture'),
    seed,
    rendererUrl: readFlag(argv, '--url'),
    sessionId: readFlag(argv, '--session-id') ?? `electron-${String(process.pid)}`,
    background: argv.includes('--background'),
  };
}
