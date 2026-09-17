/**
 * Makes sure the domino solver's precomputed table file exists before the
 * dev server or a build starts, generating it if not.
 *
 * This is the fix for the tables being rebuilt from scratch on every run:
 * cube-cli dump-tables builds them once natively (~30s) and writes a binary
 * file the frontend fetches and loads near-instantly, instead of every
 * visitor's browser paying the ~137s WASM cost itself (see
 * DominoSolverHandle's doc comment in crates/cube-wasm/src/lib.rs).
 *
 * Only regenerates when the file is missing — this runs on every `npm run
 * dev`/`build`, and re-running the ~30s build every time would defeat the
 * point. Delete public/tables/domino.bin (or pass --force) to regenerate
 * after an algorithm change.
 */
import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const outPath = fileURLToPath(new URL('../public/tables/domino.bin', import.meta.url));
const workspaceRoot = fileURLToPath(new URL('../..', import.meta.url));
const force = process.argv.includes('--force');

if (!force && existsSync(outPath)) {
  console.log(`solver tables already present at ${outPath}`);
  process.exit(0);
}

console.log('building solver tables (cube-cli dump-tables, ~30s)...');
const result = spawnSync(
  'cargo',
  ['run', '-p', 'cube-cli', '--release', '--', 'dump-tables', '--out', outPath],
  { cwd: workspaceRoot, stdio: 'inherit' },
);

if (result.status !== 0) {
  console.error('failed to build solver tables');
  process.exit(result.status ?? 1);
}
