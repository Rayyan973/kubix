//compare the scene graph with the packed cube after each turn
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { PerspectiveCamera, Vector3 } from 'three';
import { DragController } from '../src/input/dragController.ts';
import { allMoves, Cube, initCube, moveIndexFor, scramble } from '../src/core/cube.ts';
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
    //middle-layer edges must be ids 4-7: the domino solver depends on it.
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
        //this is the orientation check: a cubelet back in its slot but rotated
        //would pass a permutation test and fail here.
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

    animator.enqueue(0); //L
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

check('moveIndexFor tolerates the float noise a dragged axis actually has', () => {
    //a snapped quaternion can still give us 0.9999999999999998 instead of 1
    const epsilon = 2.22e-16;
    for (const move of allMoves()) {
        const noisy = move.axis.map((component) => component + (component === 0 ? epsilon : -epsilon * component)) as [
            number,
            number,
            number,
        ];
        const resolved = moveIndexFor(noisy, move.turnType);
        if (resolved !== move.index) {
            throw new Error(`${move.name}: noisy axis ${noisy.join(',')} resolved to move ${resolved}, expected ${move.index}`);
        }
    }

    let threw = false;
    try {
        moveIndexFor([0.5, 0.5, 0], 'clockwise');
    } catch {
        threw = true;
    }
    if (!threw) throw new Error('moveIndexFor should reject an axis matching no move');
});

check('reset drops both the active turn and the rest of the queue', () => {
    animator.enqueueAll([1, 3, 4]);
    animator.update(0.2);
    animator.reset();
    state.reset();
    animator.update(1);
    assert.equal(animator.pending, 0);
    assert.ok(state.isSolved && isVisuallySolved(cube));
});

check('drag direction, long turns and cancellation agree with the move table', () => {
    const canvas = Object.assign(new EventTarget(), {
        getBoundingClientRect: () => ({ left: 0, top: 0, width: 800, height: 800 }),
        setPointerCapture: () => {},
        hasPointerCapture: () => false,
    });
    const camera = new PerspectiveCamera(45, 1, 0.1, 100);
    const controller = new DragController(cube, camera, canvas as unknown as HTMLElement);
    const committed: number[] = [];
    controller.onTurnCommitted = (index) => {
        committed.push(index);
        state.apply(index);
    };

    for (const move of allMoves()) {
        if (move.turnType !== 'clockwise') continue;
        const axis = new Vector3(...move.axis);
        const normal = axis.z ? new Vector3(1, 0, 0) : new Vector3(0, 0, 1);
        const tangent = axis.clone().cross(normal);
        camera.position.copy(normal).multiplyScalar(9);
        camera.lookAt(0, 0, 0);
        camera.updateMatrixWorld();

        //look straight at an edge sticker and drag across it
        const start = axis.clone().addScaledVector(normal, 1.56).project(camera);
        const end = tangent.add(normal).project(camera);

        function pointer(type: string, distance: number, pointerId = 1): void {
            canvas.dispatchEvent(Object.assign(new Event(type), {
                button: 0, pointerId,
                clientX: (1 + start.x) * 400 + distance * Math.sign(end.x),
                clientY: (1 - start.y) * 400 - distance * Math.sign(end.y),
            }));
        }

        for (const distance of [60, 160, -160, 350, 530, -530, 720]) {
            cube.reset();
            state.reset();
            cube.root.updateMatrixWorld(true);
            committed.length = 0;
            pointer('pointerdown', 0);
            pointer('pointermove', distance);
            pointer('pointerup', 0, 2);
            assert.ok(controller.isDragging);
            pointer('pointerup', distance);

            const turns = (4 + Math.round(distance / 180)) % 4;
            const index = [0, move.index, move.index + 2, move.inverse][turns];
            assert.deepEqual(committed, turns ? [index] : [], `${move.name} drag ${distance}`);
            assertModelsAgree(cube, state, move.name);
        }

        pointer('pointerdown', 0);
        pointer('pointermove', 180);
        pointer('pointercancel', 180);
        assert.ok(state.isSolved && isVisuallySolved(cube));
    }
    controller.dispose();
});

console.log(`\n${checks.length} checks passed`);
