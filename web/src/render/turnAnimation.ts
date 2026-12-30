import { Quaternion, Vector3 } from 'three';
import { moveInfo } from '../core/cube.js';
import { snapToLattice, type Cubelet, type PhysicalCube } from './physicalCube.js';

const HALF_PI = Math.PI / 2;

function quadraticEaseInOut(t: number): number {
    const clamped = Math.min(1, Math.max(0, t));
    return clamped < 0.5 ? 2 * clamped * clamped : -1 + (4 - 2 * clamped) * clamped;
}

interface ActiveTurn {
    readonly moveIndex: number;
    readonly axis: Vector3;
    readonly cubelets: Cubelet[];
    readonly startPositions: Vector3[];
    readonly startRotations: Quaternion[];
    readonly speed: number;
    time: number;
    counted: boolean;
}

//start from the saved transform each frame so rotation errors don't add up
export class TurnAnimator {
    private readonly queue: number[] = [];
    private active: ActiveTurn | null = null;

    /** Fired once per turn, when the visuals have settled. */
    onTurnComplete: ((moveIndex: number) => void) | null = null;
    /** Fired near the end of a turn, for a responsive move counter. */
    onTurnCounted: ((moveIndex: number) => void) | null = null;

    private readonly cube: PhysicalCube;
    /** Turns per second at an animation-speed multiplier of 1. */
    speed: number;

    constructor(cube: PhysicalCube, speed = 2.5) {
        this.cube = cube;
        this.speed = speed;
    }

    get isAnimating(): boolean {
        return this.active !== null || this.queue.length > 0;
    }

    get pending(): number {
        return this.queue.length + (this.active ? 1 : 0);
    }

    enqueue(moveIndex: number): void {
        this.queue.push(moveIndex);
    }

    enqueueAll(moveIndices: Iterable<number>): void {
        for (const index of moveIndices) this.queue.push(index);
    }

    /** Drop everything queued; the in-flight turn still finishes cleanly. */
    clearQueue(): void {
        this.queue.length = 0;
    }

    reset(): void {
        this.clearQueue();
        this.active = null;
        this.cube.reset();
    }

    /** Run every queued turn to completion at once, with no animation. */
    finishAll(): void {
        while (this.active || this.queue.length > 0) {
            if (!this.active) this.beginNext();
            if (!this.active) break;
            this.active.time = 1;
            this.applyRotation(this.active);
            this.complete(this.active);
        }
    }

    update(deltaSeconds: number): void {
        if (!this.active) this.beginNext();
        const turn = this.active;
        if (!turn) return;

        turn.time += deltaSeconds * this.speed * turn.speed;
        this.applyRotation(turn);

        if (turn.time > 0.75 && !turn.counted) {
            turn.counted = true;
            this.onTurnCounted?.(turn.moveIndex);
        }

        if (turn.time >= 1) this.complete(turn);
    }

    private beginNext(): void {
        const moveIndex = this.queue.shift();
        if (moveIndex === undefined) return;

        const move = moveInfo(moveIndex);
        const axis = new Vector3(move.axis[0], move.axis[1], move.axis[2]);
        const cubelets = this.cube.cubeletsOnFace(axis);

        if (cubelets.length !== 9) {
            throw new Error(
                `turn ${move.name} selected ${cubelets.length} cubelets, expected 9 — ` +
                    'the visual cube has drifted out of alignment',
            );
        }

        this.active = {
            moveIndex,
            axis,
            cubelets,
            startPositions: cubelets.map((c) => c.group.position.clone()),
            startRotations: cubelets.map((c) => c.group.quaternion.clone()),
            speed: 1,
            time: 0,
            counted: false,
        };
    }

    private applyRotation(turn: ActiveTurn): void {
        const move = moveInfo(turn.moveIndex);
        const angle = quadraticEaseInOut(turn.time) * HALF_PI * move.animationTurns;
        const rotation = new Quaternion().setFromAxisAngle(turn.axis, angle);
        //the face's centre of rotation is one unit out along the turn axis.
        const centre = turn.axis;

        for (let i = 0; i < turn.cubelets.length; i++) {
            const { group } = turn.cubelets[i];
            group.position.copy(turn.startPositions[i]).sub(centre).applyQuaternion(rotation).add(centre);
            group.quaternion.copy(rotation).multiply(turn.startRotations[i]);
        }
    }

    private complete(turn: ActiveTurn): void {
        for (const cubelet of turn.cubelets) snapToLattice(cubelet);
        this.active = null;
        if (!turn.counted) this.onTurnCounted?.(turn.moveIndex);
        this.onTurnComplete?.(turn.moveIndex);
    }
}
