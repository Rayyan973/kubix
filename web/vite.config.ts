import { existsSync, readFileSync } from 'node:fs';
import { defineConfig } from 'vite';

const cache = new URL('./.domino-cache', import.meta.url);
const integrity = existsSync(cache) ? readFileSync(cache, 'utf8').split(' ')[1] : '';

export default defineConfig({
    define: { __TABLE_INTEGRITY__: JSON.stringify(integrity) },
    server: {
        headers: {
            //allow SharedArrayBuffer during development
            'Cross-Origin-Opener-Policy': 'same-origin',
            'Cross-Origin-Embedder-Policy': 'require-corp',
        },
    },
    build: {
        target: 'es2022',
        sourcemap: true,
    },
    worker: {
        format: 'es',
    },
});
