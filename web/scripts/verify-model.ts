/**
 * Headless check that the rendered cube and the packed state stay in step.
 *
 * three.js scene-graph maths runs fine without a GPU, so the whole turn
 * pipeline can be exercised in Node. This catches the failure mode that a
 * browser makes hardest to see: a move table and a piece numbering that are
 * each self-consistent but disagree with one another.
 *
 * Run with: npm run verify
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { allMoves, Cube, initCube, scramble } from '../src/core/cube.ts';
import { PhysicalCube } from '../src/render/physicalCube.ts';
import { TurnAnimator } from '../src/render/turnAnimation.ts';
import { assertModelsAgree, isVisuallySolved } from '../src/render/modelCheck.ts';

const wasmPath = fileURLToPath(new URL('../src/wasm/cube_bg.wasm', import.meta.url));
await initCube(readFileSync(wasmPath));

const checks: string[] = [];
const check = (name: string, run: () => void): void => {
  run();
  checks.push(name);
  console.log(`  ok  ${name}`);
};

const cube = new PhysicalCube();
const state = new Cube();
const animator = new TurnAnimator(cube);
animator.onTurnComplete = (moveIndex) => state.apply(moveIndex);

const applyMove = (moveIndex: number): void => {
  animator.enqueue(moveIndex);
  animator.finishAll();
};

console.log('verifying rendered cube against packed state\n');

check('piece numbering matches the packed solved state', () => {
  assertModelsAgree(cube, state, 'solved');
  const edges = cube.cubelets.filter((c) => c.type === 'edge');
  const corners = cube.cubelets.filter((c) => c.type === 'corner');
  if (edges.length !== 12 || corners.length !== 8) throw new Error('wrong piece counts');
  // Middle-layer edges must be ids 4-7: the domino solver depends on it.
  for (const edge of edges) {
    const isMiddleLayer = edge.startCoord.y === 0;
    const hasMiddleId = edge.id >= 4 && edge.id <= 7;
    if (isMiddleLayer !== hasMiddleId) {
      throw new Error(`edge ${edge.id} at y=${edge.startCoord.y} has the wrong id band`);
    }
  }
});

check('every single move keeps both models in step', () => {
  for (const move of allMoves()) {
    cube.reset();
    state.reset();
    applyMove(move.index);
    assertModelsAgree(cube, state, `after ${move.name}`);
  }
});

check('each quarter turn returns home after four repetitions', () => {
  for (const move of allMoves()) {
    if (move.turnType === 'half') continue;
    cube.reset();
    state.reset();
    for (let i = 0; i < 4; i++) applyMove(move.index);
    if (!isVisuallySolved(cube)) throw new Error(`${move.name} x4 left the cube displaced`);
    if (!state.isSolved) throw new Error(`${move.name} x4 left the packed state unsolved`);
  }
});

check('models agree across a long random walk', () => {
  cube.reset();
  state.reset();
  const moves = allMoves();
  let seed = 12345;
  const nextIndex = (): number => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed % moves.length;
  };
  for (let step = 0; step < 3000; step++) {
    const index = nextIndex();
    applyMove(index);
    assertModelsAgree(cube, state, `random walk step ${step} (${moves[index].name})`);
  }
});

check('a scramble and its inverse restore the exact start transforms', () => {
  const moves = allMoves();
  for (let seed = 0; seed < 25; seed++) {
    cube.reset();
    state.reset();
    const sequence = scramble(seed, 100, 150);
    for (const index of sequence) applyMove(index);

    if (state.isSolved) throw new Error(`scramble seed ${seed} produced a solved cube`);
    if (isVisuallySolved(cube)) throw new Error(`scramble seed ${seed} left the cube visually solved`);

    for (let i = sequence.length - 1; i >= 0; i--) applyMove(moves[sequence[i]].inverse);

    if (!state.isSolved) throw new Error(`seed ${seed}: packed state not solved after inverse`);
    // This is the orientation check: a cubelet back in its slot but rotated
    // would pass a permutation test and fail here.
    if (!isVisuallySolved(cube)) {
      throw new Error(`seed ${seed}: cubelets are home but not correctly oriented`);
    }
  }
});

check('turn animation is continuous and lands exactly on the target', () => {
  cube.reset();
  state.reset();
  const tracked = cube.cubelets.find((c) => c.type === 'corner' && c.id === 0);
  if (!tracked) throw new Error('missing corner 0');

  animator.enqueue(0); // L
  let previous = tracked.group.position.clone();
  let steps = 0;
  while (animator.isAnimating && steps < 10_000) {
    animator.update(1 / 60);
    const travelled = tracked.group.position.distanceTo(previous);
    if (travelled > 0.35) throw new Error(`animation jumped ${travelled.toFixed(3)} in one frame`);
    previous = tracked.group.position.clone();
    steps++;
  }
  if (steps === 0 || steps >= 10_000) throw new Error(`animation ran for ${steps} frames`);

  for (const cubelet of cube.cubelets) {
    for (const axis of ['x', 'y', 'z'] as const) {
      const value = cubelet.group.position[axis];
      if (Math.abs(value - Math.round(value)) > 1e-9) {
        throw new Error(`cubelet came to rest off-lattice at ${axis}=${value}`);
      }
    }
  }
  assertModelsAgree(cube, state, 'after animated L');
});

console.log(`\n${checks.length} checks passed`);
