/**
 * Headless check that the browser-facing solver plumbing actually works:
 * loading the precomputed table file via fromBytes, the packed-array round
 * trip into wasm, and the returned move sequence actually solving the cube.
 * cube-solve's own Rust test suite covers the algorithm; this only needs to
 * prove the JS-side wiring agrees with it.
 *
 * Fast now that it loads cube-cli dump-tables' output instead of building
 * from scratch (previously ~137s single-threaded through wasm) — run this
 * after `npm run tables` (or `npm run build`/`dev`, which already run it).
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Cube, DominoSolverHandle, initCube, scramble } from '../src/core/cube.ts';

const wasmPath = fileURLToPath(new URL('../src/wasm/cube_bg.wasm', import.meta.url));
await initCube(readFileSync(wasmPath));

const tablesPath = fileURLToPath(new URL('../public/tables/domino.bin', import.meta.url));
console.log('loading precomputed solver tables...');
const start = performance.now();
const solver = DominoSolverHandle.fromBytes(readFileSync(tablesPath));
console.log(`  loaded in ${((performance.now() - start) / 1000).toFixed(2)}s`);

const seeds = [1, 2, 3, 42, 99];
for (const seed of seeds) {
  const cube = new Cube();
  cube.applySequence(scramble(seed, 20, 30));
  if (cube.isSolved) throw new Error(`seed ${seed}: scramble left the cube solved`);

  const packed = cube.packed();
  const solveStart = performance.now();
  const solution = solver.solve(packed[0]!, packed[1]!, packed[2]!, packed[3]!);
  const elapsed = performance.now() - solveStart;

  if (solution.length === 0) throw new Error(`seed ${seed}: solver returned no solution`);

  cube.applySequence(solution);
  if (!cube.isSolved) throw new Error(`seed ${seed}: returned solution did not solve the cube`);

  console.log(`  ok  seed ${seed}: solved in ${solution.length} moves (${elapsed.toFixed(0)}ms)`);
}

console.log(`${seeds.length} scrambles solved`);
