import { Cube, initCube, moveIndexForName, moveInfo, scramble } from './core/cube.js';
import { assertModelsAgree } from './render/modelCheck.js';
import { PhysicalCube } from './render/physicalCube.js';
import { TurnAnimator } from './render/turnAnimation.js';
import { createViewport } from './render/scene.js';
import { OrbitCamera } from './input/orbitCamera.js';
import { DragController } from './input/dragController.js';
import { TurnSfx } from './audio/turnSfx.js';
import { createHud } from './app/hud.js';
import { SolverClient } from './app/solverClient.js';

const KEY_TO_FACE: Readonly<Record<string, string>> = {
    KeyL: 'L',
    KeyR: 'R',
    KeyU: 'U',
    KeyD: 'D',
    KeyF: 'F',
    KeyB: 'B',
};

async function main(): Promise<void> {
    await initCube();

    const canvas = document.getElementById('view');
    if (!(canvas instanceof HTMLCanvasElement)) throw new Error('missing #view canvas');

    const viewport = createViewport(canvas);
    const physicalCube = new PhysicalCube();
    viewport.scene.add(physicalCube.root);

    new OrbitCamera(viewport.camera, canvas);
    const state = new Cube();
    const animator = new TurnAnimator(physicalCube);
    const dragController = new DragController(physicalCube, viewport.camera, canvas);
    const sfx = new TurnSfx();
    const hud = createHud(document.body);
    const solver = new SolverClient();
    let moveCount = 0;
    let solving = false;
    let remaining = 0;
    let solutionLength = 0;
    let generation = 0;

    function countTurn(index: number): void {
        hud.setMoveCount(++moveCount);
        if (moveInfo(index).turnType === 'half') sfx.playHalfTurn();
        else sfx.playQuarterTurn();
    }

    function applyTurn(index: number): void {
        state.apply(index);
        if (import.meta.env.DEV) assertModelsAgree(physicalCube, state, moveInfo(index).name);
        if (remaining > 0 && --remaining === 0) {
            const unit = solutionLength === 1 ? 'move' : 'moves';
            const result = state.isSolved ? `Solved in ${solutionLength} ${unit}.` : 'Solution did not solve this cube.';
            hud.setStatus(result);
        }
    }

    animator.onTurnComplete = applyTurn;
    animator.onTurnCounted = countTurn;
    dragController.canStartDrag = () => !solving && !animator.isAnimating;
    dragController.onTurnCommitted = (index) => {
        hud.setStatus('');
        applyTurn(index);
        countTurn(index);
    };

    function resetCube(): void {
        generation++;
        if (solving) solver.dispose();
        solving = false;
        remaining = 0;
        dragController.cancel();
        animator.reset();
        state.reset();
        moveCount = 0;
        hud.setMoveCount(0);
        hud.setSeed(null);
        hud.setStatus('');
    }

    canvas.addEventListener('pointerdown', () => void sfx.unlock());
    hud.resetButton.addEventListener('click', resetCube);
    hud.scrambleButton.addEventListener('click', () => {
        void sfx.unlock();
        resetCube();
        const seed = Math.floor(Math.random() * 0x7fffffff);
        hud.setSeed(seed);
        animator.enqueueAll(scramble(seed, 20, 30));
    });

    solver.onStatus = (text) => hud.setStatus(text);
    hud.solveButton.addEventListener('click', async () => {
        if (solving || animator.isAnimating || dragController.isDragging) return;
        if (state.isSolved) {
            hud.setStatus('Solved in 0 moves.');
            return;
        }

        void sfx.unlock();
        solving = true;
        hud.setStatus('Solving…');
        const current = generation;
        const packed = state.packed();
        try {
            const solution = await solver.solve([packed[0], packed[1], packed[2], packed[3]]);
            if (generation !== current) return;
            if (solution.length === 0) {
                hud.setStatus('Could not find a solution for this state.');
                return;
            }
            solutionLength = solution.length;
            remaining = solutionLength;
            hud.setStatus(`Playing ${remaining} moves…`);
            animator.enqueueAll(solution);
        } catch (error) {
            if (generation !== current) return;
            const message = error instanceof Error ? error.message : 'Solver failed.';
            hud.setStatus(`${message} Try Solve again.`);
        } finally {
            if (generation === current) solving = false;
        }
    });

    window.addEventListener('keydown', (event) => {
        const face = KEY_TO_FACE[event.code];
        if (!face || event.repeat || event.ctrlKey || event.altKey || event.metaKey) return;
        if (solving || remaining || dragController.isDragging) return;
        void sfx.unlock();
        hud.setStatus('');
        const notation = event.shiftKey ? `${face}'` : face;
        animator.enqueue(moveIndexForName(notation));
    });

    let lastTime = performance.now();
    function frame(now: number): void {
        const deltaSeconds = (now - lastTime) / 1000;
        lastTime = now;
        animator.update(deltaSeconds);
        hud.solveButton.disabled = solving || animator.isAnimating || dragController.isDragging;
        viewport.render();
        requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
}

main().catch((error: unknown) => {
    console.error(error);
    const message = document.createElement('p');
    message.textContent = 'Could not start Kubix. Check WebGL and WebAssembly support, then reload.';
    message.style.cssText = 'position:fixed;top:12px;left:12px;color:white;font:16px system-ui;';
    document.body.appendChild(message);
});
