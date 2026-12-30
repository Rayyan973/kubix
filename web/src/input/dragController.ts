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
    readonly pointerId: number;
    readonly normal: Vector3;
    readonly candidateAxes: Vector3[];
    axis: Vector3 | null;
    readonly cubelets: Cubelet[];
    readonly startPositions: Vector3[];
    readonly startRotations: Quaternion[];
    angleDegrees: number;
    readonly startScreen: Vector2;
}

//the other stickers on the picked piece give us the possible turn axes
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
        element.addEventListener('pointercancel', this.onPointerCancel);
        element.addEventListener('lostpointercapture', this.onPointerCancel);
    }

    get isDragging(): boolean {
        return this.drag !== null;
    }

    private onPointerDown = (event: PointerEvent): void => {
        if (this.drag || event.button !== 0) return;
        if (this.canStartDrag && !this.canStartDrag()) return;

        const facelet = this.pickFacelet(event);
        if (!facelet) return;

        const candidateAxes = facelet.cubelet.facelets
            .filter((f) => f !== facelet)
            .map((f) => f.localAxis.clone().applyQuaternion(facelet.cubelet.group.quaternion));
        if (candidateAxes.length === 0) return; //a centre sticker has no partner to turn against

        this.drag = {
            pointerId: event.pointerId,
            normal: facelet.localAxis.clone().applyQuaternion(facelet.cubelet.group.quaternion).round(),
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
        if (!drag || event.pointerId !== drag.pointerId) return;

        const dx = event.clientX - drag.startScreen.x;
        const dy = event.clientY - drag.startScreen.y;

        if (!drag.axis) {
            //ignore the first few pixels of jitter
            if (dx * dx + dy * dy < 16) return;
            drag.axis = this.chooseAxis(drag, dx, dy).clone().round();
            drag.cubelets.push(...this.cube.cubeletsOnFace(drag.axis));
            for (const cubelet of drag.cubelets) {
                drag.startPositions.push(cubelet.group.position.clone());
                drag.startRotations.push(cubelet.group.quaternion.clone());
            }
        }

        const direction = this.turnDirection(drag.axis, drag.normal);
        drag.angleDegrees = (dx * direction.x + dy * direction.y) * DEGREES_PER_PIXEL;
        this.applyLiveRotation(drag);
    };

    cancel(): void {
        const drag = this.drag;
        if (!drag) return;
        this.drag = null;
        this.settleRotation(drag, 0);
        if (this.element.hasPointerCapture(drag.pointerId)) this.element.releasePointerCapture(drag.pointerId);
    }

    private onPointerCancel = (event: PointerEvent): void => {
        if (event.pointerId === this.drag?.pointerId) this.cancel();
    };

    private onPointerUp = (event: PointerEvent): void => {
        const drag = this.drag;
        if (!drag || event.pointerId !== drag.pointerId) return;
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

        if (quarterTurns === 0) return; //cancelled: settled back to the start transform

        //three quarter turns have the same effect as one in the other direction
        const turns = (4 + sign * quarterTurns) % 4;
        const turnType: TurnType = turns === 2 ? 'half' : turns === 1 ? 'clockwise' : 'counterClockwise';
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

    private chooseAxis(drag: DragState, dx: number, dy: number): Vector3 {
        let best = drag.candidateAxes[0];
        let maxDistance = -1;
        for (const axis of drag.candidateAxes) {
            const direction = this.turnDirection(axis, drag.normal);
            const distance = Math.abs(dx * direction.x + dy * direction.y);
            if (distance > maxDistance) {
                maxDistance = distance;
                best = axis;
            }
        }
        return best;
    }

    private turnDirection(axis: Vector3, normal: Vector3): Vector2 {
        //axis x sticker normal gives the direction of a positive turn
        const tangent = new Vector3().crossVectors(axis, normal);
        const start = normal.clone().project(this.camera);
        const end = tangent.add(normal).project(this.camera);
        const rect = this.element.getBoundingClientRect();
        return new Vector2((end.x - start.x) * rect.width, (start.y - end.y) * rect.height).normalize();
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
        this.element.removeEventListener('pointercancel', this.onPointerCancel);
        this.element.removeEventListener('lostpointercapture', this.onPointerCancel);
        this.cancel();
    }
}
