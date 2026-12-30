//load the shipped tables and replay each solution in both models
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Cube, DominoSolverHandle, initCube, scramble } from '../src/core/cube.ts';
import { PhysicalCube } from '../src/render/physicalCube.ts';
import { TurnAnimator } from '../src/render/turnAnimation.ts';
import { assertModelsAgree } from '../src/render/modelCheck.ts';

const wasmPath = fileURLToPath(new URL('../src/wasm/cube_bg.wasm', import.meta.url));
await initCube(readFileSync(wasmPath));

const tablesPath = fileURLToPath(new URL('../public/tables/domino.bin', import.meta.url));
console.log('loading precomputed solver tables...');
const start = performance.now();
const solver = DominoSolverHandle.fromBytes(readFileSync(tablesPath));
console.log(`  loaded in ${((performance.now() - start) / 1000).toFixed(2)}s`);

const model = new PhysicalCube();
const animator = new TurnAnimator(model);
const seeds = [1, 2, 3, 42, 99];
for (const seed of seeds) {
    const cube = new Cube();
    animator.reset();
    const sequence = scramble(seed, 20, 30);
    cube.applySequence(sequence);
    animator.enqueueAll(sequence);
    animator.finishAll();
    assertModelsAgree(model, cube, `scramble ${seed}`);
    if (cube.isSolved) throw new Error(`seed ${seed}: scramble left the cube solved`);

    const packed = cube.packed();
    const solveStart = performance.now();
    const solution = solver.solve(packed[0]!, packed[1]!, packed[2]!, packed[3]!);
    const elapsed = performance.now() - solveStart;

    if (solution.length === 0) throw new Error(`seed ${seed}: solver returned no solution`);

    cube.applySequence(solution);
    animator.enqueueAll(solution);
    animator.finishAll();
    assertModelsAgree(model, cube, `solution ${seed}`);
    for (const sticker of model.facelets) {
        const normal = sticker.localAxis.clone().applyQuaternion(sticker.cubelet.group.quaternion);
        if (normal.distanceTo(sticker.localAxis) > 1e-6) {
            throw new Error(`seed ${seed}: a sticker faces the wrong way`);
        }
    }
    if (!cube.isSolved) throw new Error(`seed ${seed}: returned solution did not solve the cube`);

    cube.free();
    console.log(`  ok  seed ${seed}: solved in ${solution.length} moves (${elapsed.toFixed(0)}ms)`);
}

console.log(`${seeds.length} scrambles solved`);
