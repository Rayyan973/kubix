import { PerspectiveCamera, Quaternion, Vector3 } from 'three';

const FACE_DIRECTIONS: readonly Vector3[] = [
    new Vector3(1, 0, 0),
    new Vector3(-1, 0, 0),
    new Vector3(0, 1, 0),
    new Vector3(0, -1, 0),
    new Vector3(0, 0, 1),
    new Vector3(0, 0, -1),
];

/**
 * Right-drag to orbit, middle-click to reset.
 *
 * Yaw turns about whichever world face direction the camera's own up vector is
 * most aligned with, rather than a fixed global Y. That axis is only recomputed
 * between drags, so the cube never rolls unexpectedly mid-gesture, and dragging
 * sideways always feels like spinning the cube about its visual vertical.
 */
export class OrbitCamera {
    private dragging = false;
    private previous = { x: 0, y: 0 };
    private upAxis = new Vector3(0, 1, 0);
    private readonly startPosition: Vector3;
    private readonly startQuaternion: Quaternion;

    private readonly camera: PerspectiveCamera;
    private readonly element: HTMLElement;
    distance: number;
    sensitivity: number;

    constructor(
        camera: PerspectiveCamera,
        element: HTMLElement,
        distance = 9,
        sensitivity = 0.35,
    ) {
        this.camera = camera;
        this.element = element;
        this.distance = distance;
        this.sensitivity = sensitivity;
        this.applyDistance();
        this.startPosition = camera.position.clone();
        this.startQuaternion = camera.quaternion.clone();
        this.updateAxes();

        element.addEventListener('contextmenu', (event) => event.preventDefault());
        element.addEventListener('pointerdown', this.onPointerDown);
        element.addEventListener('pointermove', this.onPointerMove);
        element.addEventListener('pointerup', this.onPointerUp);
        element.addEventListener('pointercancel', this.onPointerUp);
        element.addEventListener('wheel', this.onWheel, { passive: false });
    }

    private onPointerDown = (event: PointerEvent): void => {
        if (event.button === 1) {
            this.distance = this.startPosition.length();
            this.camera.position.copy(this.startPosition);
            this.camera.quaternion.copy(this.startQuaternion);
            this.updateAxes();
            event.preventDefault();
            return;
        }
        if (event.button !== 2) return;

        this.dragging = true;
        this.previous = { x: event.clientX, y: event.clientY };
        this.element.setPointerCapture(event.pointerId);
    };

    private onPointerMove = (event: PointerEvent): void => {
        if (!this.dragging) return;

        const dx = event.clientX - this.previous.x;
        const dy = event.clientY - this.previous.y;
        this.previous = { x: event.clientX, y: event.clientY };

        const right = new Vector3(1, 0, 0).applyQuaternion(this.camera.quaternion);
        this.rotateAround(this.upAxis, -dx * this.sensitivity);
        this.rotateAround(right, -dy * this.sensitivity);
        this.applyDistance();
    };

    private onPointerUp = (event: PointerEvent): void => {
        if (!this.dragging) return;
        this.dragging = false;
        if (this.element.hasPointerCapture(event.pointerId)) {
            this.element.releasePointerCapture(event.pointerId);
        }
        this.updateAxes();
    };

    private onWheel = (event: WheelEvent): void => {
        event.preventDefault();
        this.distance = Math.min(20, Math.max(5, this.distance + event.deltaY * 0.004));
        this.applyDistance();
    };

    private rotateAround(axis: Vector3, degrees: number): void {
        const rotation = new Quaternion().setFromAxisAngle(
            axis.clone().normalize(),
            (degrees * Math.PI) / 180,
        );
        this.camera.position.applyQuaternion(rotation);
        this.camera.quaternion.premultiply(rotation);
    }

    private applyDistance(): void {
        this.camera.position.setLength(this.distance);
    }

    /** Snap the yaw axis to the world face direction closest to camera up. */
    private updateAxes(): void {
        const up = new Vector3(0, 1, 0).applyQuaternion(this.camera.quaternion);
        let best = FACE_DIRECTIONS[0];
        let bestDot = -Infinity;
        for (const direction of FACE_DIRECTIONS) {
            const dot = up.dot(direction);
            if (dot > bestDot) {
                bestDot = dot;
                best = direction;
            }
        }
        this.upAxis = best.clone();
    }

    dispose(): void {
        this.element.removeEventListener('pointerdown', this.onPointerDown);
        this.element.removeEventListener('pointermove', this.onPointerMove);
        this.element.removeEventListener('pointerup', this.onPointerUp);
        this.element.removeEventListener('pointercancel', this.onPointerUp);
        this.element.removeEventListener('wheel', this.onWheel);
    }
}
