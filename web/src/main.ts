import { Cube, initCube, moveIndexForName, moveInfo, scramble } from './core/cube.js';
import { PhysicalCube } from './render/physicalCube.js';
import { TurnAnimator } from './render/turnAnimation.js';
import { createViewport } from './render/scene.js';
import { OrbitCamera } from './input/orbitCamera.js';
import { DragController } from './input/dragController.js';
import { TurnSfx } from './audio/turnSfx.js';
import { createHud } from './app/hud.js';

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

  const orbitCamera = new OrbitCamera(viewport.camera, canvas);
  void orbitCamera; // keeps the reference alive; it wires itself to DOM events

  const state = new Cube();
  const animator = new TurnAnimator(physicalCube);
  animator.onTurnComplete = (moveIndex) => state.apply(moveIndex);

  // The drag controller animates the turn live as the pointer moves and
  // snaps it on release, so by the time a move is "committed" the visuals
  // are already done — only the logical state still needs the move applied.
  const dragController = new DragController(physicalCube, viewport.camera, canvas);
  dragController.canStartDrag = () => !animator.isAnimating;

  const sfx = new TurnSfx();
  canvas.addEventListener('pointerdown', () => void sfx.unlock());
  const hud = createHud(document.body);
  let moveCount = 0;

  const playTurnSfx = (moveIndex: number): void => {
    if (moveInfo(moveIndex).turnType === 'half') sfx.playHalfTurn();
    else sfx.playQuarterTurn();
  };
  const countMove = (): void => hud.setMoveCount(++moveCount);

  animator.onTurnComplete = (moveIndex) => state.apply(moveIndex);
  animator.onTurnCounted = (moveIndex) => {
    countMove();
    playTurnSfx(moveIndex);
  };

  dragController.onTurnCommitted = (moveIndex) => {
    state.apply(moveIndex);
    countMove();
    playTurnSfx(moveIndex);
  };

  function resetCube(): void {
    animator.clearQueue();
    physicalCube.reset();
    state.reset();
    moveCount = 0;
    hud.setMoveCount(0);
  }

  hud.resetButton.addEventListener('click', () => {
    void sfx.unlock();
    resetCube();
  });

  hud.scrambleButton.addEventListener('click', () => {
    void sfx.unlock();
    resetCube();
    const seed = Math.floor(Math.random() * 0x7fffffff);
    hud.setSeed(seed);
    // Demo-length scramble (20-30 moves): enough to look thoroughly mixed
    // without turning a manual solve into a chore.
    animator.enqueueAll(scramble(seed, 20, 30));
  });

  window.addEventListener('keydown', (event) => {
    void sfx.unlock();
    const face = KEY_TO_FACE[event.code];
    if (!face || event.repeat || dragController.isDragging) return;
    const notation = event.shiftKey ? `${face}'` : face;
    animator.enqueue(moveIndexForName(notation));
  });

  let lastTime = performance.now();
  function frame(now: number): void {
    const deltaSeconds = (now - lastTime) / 1000;
    lastTime = now;
    animator.update(deltaSeconds);
    viewport.render();
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}

main().catch((error: unknown) => {
  console.error(error);
});
