import { Vector3 } from 'three';
import type { Cube } from '../core/cube.js';
import { PhysicalCube, type Cubelet } from './physicalCube.js';

const coordKey = (coord: Vector3): string => `${coord.x},${coord.y},${coord.z}`;

/**
 * Read the piece permutation straight off the rendered transforms.
 *
 * The visual cube and the packed state are deliberately independent: turns are
 * animated geometrically, and the packed state is advanced separately when each
 * turn lands. That only stays safe if the two are checked against each other.
 */
export function permutationFromTransforms(cube: PhysicalCube): {
    edgeIds: number[];
    cornerIds: number[];
} {
    const slotOfCoord = new Map<string, { type: string; id: number }>();
    for (const cubelet of cube.cubelets) {
        slotOfCoord.set(coordKey(cubelet.startCoord), { type: cubelet.type, id: cubelet.id });
    }

    const edgeIds = new Array<number>(12).fill(-1);
    const cornerIds = new Array<number>(8).fill(-1);

    for (const cubelet of cube.cubelets) {
        if (cubelet.type === 'centre') continue;
        const slot = slotOfCoord.get(coordKey(PhysicalCube.coordOf(cubelet)));
        if (!slot || slot.type !== cubelet.type) {
            throw new Error(`${cubelet.type} ${cubelet.id} is not on a valid ${cubelet.type} slot`);
        }
        if (cubelet.type === 'edge') edgeIds[slot.id] = cubelet.id;
        else cornerIds[slot.id] = cubelet.id;
    }

    return { edgeIds, cornerIds };
}

/** Throw if the rendered cube and the packed state disagree. */
export function assertModelsAgree(cube: PhysicalCube, state: Cube, context: string): void {
    const visual = permutationFromTransforms(cube);
    const logical = { edgeIds: [...state.edgeIds()], cornerIds: [...state.cornerIds()] };

    for (const key of ['edgeIds', 'cornerIds'] as const) {
        const a = visual[key];
        const b = logical[key];
        for (let slot = 0; slot < a.length; slot++) {
            if (a[slot] !== b[slot]) {
                throw new Error(
                    `${context}: ${key} disagree at slot ${slot} — ` +
                        `rendered ${a[slot]}, packed ${b[slot]}\n` +
                        `  rendered: ${a.join(' ')}\n  packed:   ${b.join(' ')}`,
                );
            }
        }
    }
}

/** True when every cubelet sits exactly on its home transform. */
export function isVisuallySolved(cube: PhysicalCube): boolean {
    return cube.cubelets.every(
        (cubelet: Cubelet) =>
            cubelet.group.position.distanceTo(cubelet.startCoord) < 1e-6 &&
            Math.abs(cubelet.group.quaternion.w) > 1 - 1e-6,
    );
}
