import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import fs from 'fs';
import path from 'path';
import {defineConfig, type ProxyOptions} from 'vite';

function createProxyErrorHandler(label: string): NonNullable<ProxyOptions['configure']> {
  return (proxy) => {
    proxy.on('error', (_err, _req, res) => {
      if (!res) return;
      if ('writeHead' in res && typeof res.writeHead === 'function') {
        if (!res.headersSent) {
          res.writeHead(503, {'Content-Type': 'application/json'});
        }
        res.end(
          JSON.stringify({
            code: 'ENDPOINT_NOT_CONFIGURED',
            message: `${label} is not reachable on the configured proxy target.`,
            retryable: true,
          }),
        );
      } else if ('end' in res && typeof res.end === 'function') {
        res.end();
      }
    });
  };
}

export default defineConfig(() => {
  return {
    plugins: [
      react(),
      tailwindcss(),
      // Copies src/assets into dist/ so root-relative URLs like
      // "/src/assets/images/..." (e.g. generate_image output) still resolve
      // in production builds. Do not remove.
      {
        name: 'copy-unbundled-src-assets',
        apply: 'build',
        closeBundle(error?: Error): void {
          if (error) {
            return;
          }
          const distDir = path.resolve(__dirname, 'dist');
          const srcAssets = path.resolve(__dirname, 'src/assets');
          const distAssets = path.resolve(distDir, 'src/assets');
          if (fs.existsSync(distDir) && fs.existsSync(srcAssets)) {
            fs.cpSync(srcAssets, distAssets, {recursive: true, force: true});
          }
        },
      },
    ],
    // Pre-bundle pre-installed React hook libraries at boot so lazy discovery
    // with HMR disabled cannot split React across mismatched .vite/deps hashes.
    optimizeDeps: {
      include: ['react', 'react-dom', 'react-dom/client', 'lucide-react'],
    },
    resolve: {
      dedupe: ['react', 'react-dom'],
      alias: {
        '@': path.resolve(__dirname, '.'),
      },
    },
    server: {
      // HMR is disabled in AI Studio via DISABLE_HMR env var.
      // Do not modify—file watching is disabled to prevent flickering during agent edits.
      hmr: process.env.DISABLE_HMR !== 'true',
      // Disable file watching when DISABLE_HMR is true to save CPU during agent edits.
      watch: process.env.DISABLE_HMR === 'true' ? null : {},
      proxy: {
        '/api/v1/insurer/': {
          target: process.env.INSURER_API_TARGET || 'http://127.0.0.1:8082',
          changeOrigin: true,
          rewrite: (reqPath) => reqPath.replace(/^\/api\/v1\/insurer/, '/api/v1'),
          configure: createProxyErrorHandler('Insurance Agent'),
        },
        '/api/v1/ws': {
          target: process.env.HOSPITAL_API_TARGET || 'http://127.0.0.1:8081',
          ws: true,
          changeOrigin: true,
          configure: createProxyErrorHandler('Hospital Agent WebSocket'),
        },
        '/api/v1': {
          target: process.env.HOSPITAL_API_TARGET || 'http://127.0.0.1:8081',
          changeOrigin: true,
          configure: createProxyErrorHandler('Hospital Agent'),
        },
      },
    },
  };
});
