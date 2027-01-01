import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const MIME_TYPES: Readonly<Record<string, string>> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
};

export interface StaticWebServer {
  readonly url: string;
  readonly port: number;
  close(): Promise<void>;
}

function resolveFilePath(rootDir: string, urlPath: string): string | null {
  const cleanPath = decodeURIComponent(urlPath.split('?')[0] ?? '/');
  const rel = cleanPath === '/' ? 'index.html' : cleanPath.replace(/^\/+/, '');
  const candidate = path.resolve(rootDir, rel);
  const resolvedRoot = path.resolve(rootDir);
  if (candidate !== resolvedRoot && !candidate.startsWith(`${resolvedRoot}${path.sep}`)) {
    return null;
  }
  if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
    return candidate;
  }
  const fallback = path.join(resolvedRoot, 'index.html');
  return fs.existsSync(fallback) ? fallback : null;
}

export function startStaticWebServer(distDir: string, port: number): Promise<StaticWebServer> {
  if (!fs.existsSync(path.join(distDir, 'index.html'))) {
    return Promise.reject(
      new Error(`Web bundle not found at ${distDir}. Run ./run build web first.`),
    );
  }

  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const target = resolveFilePath(distDir, req.url ?? '/');
      if (target === null) {
        res.statusCode = 404;
        res.end('Not Found');
        return;
      }
      const ext = path.extname(target).toLowerCase();
      res.statusCode = 200;
      res.setHeader('Content-Type', MIME_TYPES[ext] ?? 'application/octet-stream');
      res.setHeader('Cache-Control', 'no-store');
      fs.createReadStream(target).pipe(res);
    });

    server.on('error', reject);
    server.listen(port, '127.0.0.1', () => {
      const addr = server.address();
      const boundPort = typeof addr === 'object' && addr !== null ? addr.port : port;
      resolve({
        port: boundPort,
        url: `http://127.0.0.1:${String(boundPort)}`,
        close: () =>
          new Promise<void>((resClose) => {
            server.close(() => resClose());
          }),
      });
    });
  });
}
