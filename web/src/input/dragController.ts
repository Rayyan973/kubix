import { Camera, Quaternion, Raycaster, Vector2, Vector3 } from 'three';
import { moveIndexFor, type TurnType } from '../core/cube.js';
import {
  snapToLattice,
  type Cubelet,
  type Facelet,
  type PhysicalCube,
} from '../render/physicalCube.js';

const CANCEL_THRESHOLD = 0.35;
const DEGREES_PER_PIXEL = 0.5;

interface DragState {
  readonly facelet: Facelet;
  readonly candidateAxes: Vector3[];
  axis: Vector3 | null;
  readonly cubelets: Cubelet[];
  readonly startPositions: Vector3[];
  readonly startRotations: Quaternion[];
  angleDegrees: number;
  readonly startScreen: Vector2;
}

/**
 * Drag a facelet to turn its face, mirroring `PhysicalCubeController`.
 *
 * The axis to turn around isn't chosen until the pointer has moved: it's
 * whichever candidate axis (the *other* stickers on the clicked cubelet)
 * projects most perpendicular to the drag, in screen space — you rotate
 * around an axis by dragging across it, not along it.
 */
export class DragController {
  private readonly raycaster = new Raycaster();
  private drag: DragState | null = null;

  onTurnCommitted: ((moveIndex: number) => void) | null = null;
  /** Checked before a drag may start, e.g. to block it while another turn is animating. */
  canStartDrag: (() => boolean) | null = null;

  constructor(
    private readonly cube: PhysicalCube,
    private readonly camera: Camera,
    private readonly element: HTMLElement,
  ) {
    element.addEventListener('pointerdown', this.onPointerDown);
    element.addEventListener('pointermove', this.onPointerMove);
    element.addEventListener('pointerup', this.onPointerUp);
    element.addEventListener('pointercancel', this.onPointerUp);
  }

  get isDragging(): boolean {
    return this.drag !== null;
  }

  private onPointerDown = (event: PointerEvent): void => {
    if (event.button !== 0) return;
    if (this.canStartDrag && !this.canStartDrag()) return;

    const facelet = this.pickFacelet(event);
    if (!facelet) return;

    const candidateAxes = facelet.cubelet.facelets
      .filter((f) => f !== facelet)
      .map((f) => f.localAxis.clone().applyQuaternion(facelet.cubelet.group.quaternion));
    if (candidateAxes.length === 0) return; // a centre sticker has no partner to turn against

    this.drag = {
      facelet,
      candidateAxes,
      axis: null,
      cubelets: [],
      startPositions: [],
      startRotations: [],
      angleDegrees: 0,
      startScreen: new Vector2(event.clientX, event.clientY),
    };
    this.element.setPointerCapture(event.pointerId);
    event.preventDefault();
  };

  private onPointerMove = (event: PointerEvent): void => {
    const drag = this.drag;
    if (!drag) return;

    const dx = event.clientX - drag.startScreen.x;
    const dy = event.clientY - drag.startScreen.y;

    if (!drag.axis) {
      // Wait for a deliberate drag before committing to an axis; a couple of
      // jittery pixels on click shouldn't decide the turn.
      if (dx * dx + dy * dy < 16) return;
      // Every cubelet sits at an exact 90-degree-snapped orientation between
      // drags, so the true axis is always exactly -1, 0, or 1 per component —
      // but it's derived here via applyQuaternion, which leaves tiny float
      // error (e.g. 0.9999999999999998). moveIndexFor() below does an exact
      // === match against Rust's integer axis values, so without rounding
      // this essentially never matches: the visual turn happens, but the
      // logical state silently never gets the move applied.
      drag.axis = this.chooseAxis(drag.candidateAxes, dx, dy).clone().round();
      drag.cubelets.push(...this.cube.cubeletsOnFace(drag.axis));
      for (const cubelet of drag.cubelets) {
        drag.startPositions.push(cubelet.group.position.clone());
        drag.startRotations.push(cubelet.group.quaternion.clone());
      }
      drag.startScreen.set(event.clientX, event.clientY);
      return;
    }

    const perp = this.screenPerpendicular(drag.axis);
    drag.angleDegrees = -(dx * perp.x + dy * perp.y) * DEGREES_PER_PIXEL;
    this.applyLiveRotation(drag);
  };

  private onPointerUp = (event: PointerEvent): void => {
    const drag = this.drag;
    if (!drag) return;
    this.drag = null;
    if (this.element.hasPointerCapture(event.pointerId)) {
      this.element.releasePointerCapture(event.pointerId);
    }
    if (!drag.axis) return;

    const t = (Math.abs(drag.angleDegrees) % 360) / 90;
    const quarterTurns = Math.ceil(Math.max(0, t - CANCEL_THRESHOLD)) % 4;
    const sign = Math.sign(drag.angleDegrees) || 1;
    const snappedDegrees = quarterTurns * 90 * sign;

    this.settleRotation(drag, snappedDegrees);

    if (quarterTurns === 0) return; // cancelled: settled back to the start transform

    const turnType: TurnType = quarterTurns === 2 ? 'half' : sign > 0 ? 'clockwise' : 'counterClockwise';
    const moveIndex = moveIndexFor([drag.axis.x, drag.axis.y, drag.axis.z] as const, turnType);
    this.onTurnCommitted?.(moveIndex);
  };

  private pickFacelet(event: PointerEvent): Facelet | null {
    const rect = this.element.getBoundingClientRect();
    const ndc = new Vector2(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1,
    );
    this.raycaster.setFromCamera(ndc, this.camera);
    const hits = this.raycaster.intersectObjects(this.cube.root.children, true);
    for (const hit of hits) {
      const facelet = hit.object.userData.facelet as Facelet | undefined;
      if (facelet) return facelet;
    }
    return null;
  }

  /** The candidate axis whose screen-space direction is most perpendicular to the drag. */
  private chooseAxis(candidates: Vector3[], dx: number, dy: number): Vector3 {
    const drag = new Vector2(dx, dy).normalize();
    let best = candidates[0];
    let bestAbsDot = Infinity;
    for (const axis of candidates) {
      const screen = this.screenPerpendicular(axis);
      const absDot = Math.abs(screen.x * drag.x + screen.y * drag.y);
      if (absDot < bestAbsDot) {
        bestAbsDot = absDot;
        best = axis;
      }
    }
    return best;
  }

  /** Project a world axis into screen space, ignoring depth. */
  private screenPerpendicular(axis: Vector3): Vector2 {
    const origin = new Vector3(0, 0, 0).project(this.camera);
    const tip = axis.clone().project(this.camera);
    return new Vector2(tip.x - origin.x, -(tip.y - origin.y)).normalize();
  }

  private applyLiveRotation(drag: DragState): void {
    if (!drag.axis) return;
    const rotation = new Quaternion().setFromAxisAngle(drag.axis, (drag.angleDegrees * Math.PI) / 180);
    for (let i = 0; i < drag.cubelets.length; i++) {
      const { group } = drag.cubelets[i];
      group.position.copy(drag.startPositions[i]).applyQuaternion(rotation);
      group.quaternion.copy(rotation).multiply(drag.startRotations[i]);
    }
  }

  private settleRotation(drag: DragState, snappedDegrees: number): void {
    if (!drag.axis) return;
    drag.angleDegrees = snappedDegrees;
    this.applyLiveRotation(drag);
    for (const cubelet of drag.cubelets) snapToLattice(cubelet);
  }

  dispose(): void {
    this.element.removeEventListener('pointerdown', this.onPointerDown);
    this.element.removeEventListener('pointermove', this.onPointerMove);
    this.element.removeEventListener('pointerup', this.onPointerUp);
    this.element.removeEventListener('pointercancel', this.onPointerUp);
  }
}
