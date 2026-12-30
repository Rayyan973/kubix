import {
    BoxGeometry,
    Group,
    Matrix4,
    Mesh,
    MeshStandardMaterial,
    Object3D,
    Quaternion,
    Vector3,
} from 'three';

export type PieceType = 'corner' | 'edge' | 'centre';

export interface Facelet {
    readonly mesh: Mesh;
    /** Which way this sticker faces in the cubelet's own frame. */
    readonly localAxis: Vector3;
    readonly cubelet: Cubelet;
    readonly faceIndex: number;
}

export interface Cubelet {
    readonly group: Group;
    readonly startCoord: Vector3;
    readonly facelets: Facelet[];
    readonly type: PieceType;
    /** Edge index 0-11 or corner index 0-7; -1 for centres. */
    id: number;
}

export interface CubeAppearance {
    /** Indexed U, D, F, B, L, R — the order `faceIndexForAxis` produces. */
    faceColours: readonly number[];
    cubeletColour: number;
    faceletScale: number;
    faceletThickness: number;
}

export const DEFAULT_APPEARANCE: CubeAppearance = {
    //western scheme: white up, yellow down, green front, blue back,
    //orange left, red right.
    faceColours: [0xf5f5f5, 0xffd500, 0x009b48, 0x0046ad, 0xff5800, 0xc41e3a],
    cubeletColour: 0x0d0d10,
    faceletScale: 0.9,
    faceletThickness: 0.06,
};

/**
 * Map a sticker's axis direction to a face index: U=0, D=1, F=2, B=3, L=4, R=5.
 *
 * This ordering is not arbitrary — it is the one `MoveGenerator.FaceIndices`
 * assumes, so the renderer and the move table agree on what "the L face" means.
 */
export function faceIndexForAxis(axis: Vector3): number {
    if (axis.y > 0) return 0;
    if (axis.y < 0) return 1;
    if (axis.z < 0) return 2;
    if (axis.z > 0) return 3;
    if (axis.x < 0) return 4;
    return 5;
}

/**
 * The 26 visible cubelets and their stickers.
 *
 * Piece numbering is the crux of the whole project: the ids assigned here must
 * match the slot indices the packed state uses, or every move applies to the
 * wrong pieces. Both sides derive from the same ordering rule — sort by layer
 * top to bottom, then by angle around the Y axis.
 */
export class PhysicalCube {
    readonly root = new Group();
    readonly cubelets: Cubelet[] = [];
    readonly facelets: Facelet[] = [];

    private readonly faceMaterials: MeshStandardMaterial[];
    private readonly cubeletMaterial: MeshStandardMaterial;
    private readonly appearance: CubeAppearance;

    constructor(appearance: CubeAppearance = DEFAULT_APPEARANCE) {
        this.appearance = appearance;
        this.cubeletMaterial = new MeshStandardMaterial({
            color: appearance.cubeletColour,
            roughness: 0.85,
            metalness: 0.0,
        });
        this.faceMaterials = appearance.faceColours.map(
            (color) => new MeshStandardMaterial({ color, roughness: 0.35, metalness: 0.0 }),
        );

        this.build();
        this.assignIds();
    }

    private build(): void {
        const bodyGeometry = new BoxGeometry(1, 1, 1);

        for (let x = -1; x <= 1; x++) {
            for (let y = -1; y <= 1; y++) {
                for (let z = -1; z <= 1; z++) {
                    if (x === 0 && y === 0 && z === 0) continue; //the hidden core

                    const group = new Group();
                    group.position.set(x, y, z);
                    group.name = 'cubelet';
                    this.root.add(group);

                    const body = new Mesh(bodyGeometry, this.cubeletMaterial);
                    body.raycast = () => {}; //only stickers are clickable
                    group.add(body);

                    //A cubelet has one sticker per non-zero coordinate, so the piece
                    //type follows directly from where it sits.
                    const stickerCount = (x !== 0 ? 1 : 0) + (y !== 0 ? 1 : 0) + (z !== 0 ? 1 : 0);

                    const cubelet: Cubelet = {
                        group,
                        startCoord: new Vector3(x, y, z),
                        facelets: [],
                        type: pieceTypeFor(stickerCount),
                        id: -1,
                    };

                    if (x !== 0) this.addFacelet(cubelet, new Vector3(x, 0, 0));
                    if (y !== 0) this.addFacelet(cubelet, new Vector3(0, y, 0));
                    if (z !== 0) this.addFacelet(cubelet, new Vector3(0, 0, z));

                    this.cubelets.push(cubelet);
                }
            }
        }
    }

    private addFacelet(cubelet: Cubelet, localAxis: Vector3): void {
        const { faceletScale: scale, faceletThickness: thickness } = this.appearance;
        const absolute = new Vector3(
            Math.abs(localAxis.x),
            Math.abs(localAxis.y),
            Math.abs(localAxis.z),
        );

        const size = new Vector3(1, 1, 1)
            .sub(absolute)
            .multiplyScalar(scale)
            .add(absolute.clone().multiplyScalar(thickness));

        const mesh = new Mesh(new BoxGeometry(size.x, size.y, size.z), undefined);
        mesh.position.copy(localAxis).multiplyScalar((1 + thickness) / 2);

        const faceIndex = faceIndexForAxis(localAxis);
        mesh.material = this.faceMaterials[faceIndex];
        cubelet.group.add(mesh);

        const facelet: Facelet = { mesh, localAxis, cubelet, faceIndex };
        mesh.userData.facelet = facelet;
        cubelet.facelets.push(facelet);
        this.facelets.push(facelet);
    }

    /**
     * Number the pieces the way the packed state expects.
     *
     * Sort key is `angle - y * 100` with `angle = atan2(-x, -z)` normalised to
     * [0, 2pi). That orders cubelets by layer (U, then E, then D) and then
     * anticlockwise within each layer, which yields U-layer edges 0-3, middle
     * edges 4-7, D-layer edges 8-11, and correspondingly corners 0-3 and 4-7.
     */
    private assignIds(): void {
        this.cubelets.sort((a, b) => sortScore(a.startCoord) - sortScore(b.startCoord));

        let edgeId = 0;
        let cornerId = 0;
        for (const cubelet of this.cubelets) {
            if (cubelet.type === 'edge') cubelet.id = edgeId++;
            else if (cubelet.type === 'corner') cubelet.id = cornerId++;
            cubelet.group.name = `${cubelet.type} ${cubelet.id}`;
        }

        if (edgeId !== 12 || cornerId !== 8) {
            throw new Error(`expected 12 edges and 8 corners, built ${edgeId} and ${cornerId}`);
        }
    }

    /** Cubelets whose sticker on `axis` currently faces outward along it. */
    cubeletsOnFace(axis: Vector3): Cubelet[] {
        const found: Cubelet[] = [];
        const worldAxis = new Vector3();
        for (const facelet of this.facelets) {
            worldAxis.copy(facelet.localAxis).applyQuaternion(facelet.cubelet.group.quaternion);
            if (worldAxis.dot(axis) > 0.9) found.push(facelet.cubelet);
        }
        return found;
    }

    /** Current lattice coordinate of a cubelet, rounded from its transform. */
    static coordOf(cubelet: Cubelet): Vector3 {
        return new Vector3(
            Math.round(cubelet.group.position.x),
            Math.round(cubelet.group.position.y),
            Math.round(cubelet.group.position.z),
        );
    }

    reset(): void {
        for (const cubelet of this.cubelets) {
            cubelet.group.position.copy(cubelet.startCoord);
            cubelet.group.quaternion.identity();
        }
    }

    dispose(): void {
        this.root.traverse((object: Object3D) => {
            if (object instanceof Mesh) object.geometry.dispose();
        });
        this.cubeletMaterial.dispose();
        for (const material of this.faceMaterials) material.dispose();
    }
}

function pieceTypeFor(faceletCount: number): PieceType {
    switch (faceletCount) {
        case 1:
            return 'centre';
        case 2:
            return 'edge';
        case 3:
            return 'corner';
        default:
            throw new Error(`unexpected facelet count ${faceletCount}`);
    }
}

function sortScore(coord: Vector3): number {
    let angle = Math.atan2(-coord.x, -coord.z);
    if (angle < 0) angle += Math.PI * 2;
    return angle - coord.y * 100;
}

/**
 * Round a cubelet back onto the integer lattice and the nearest 90-degree
 * orientation.
 *
 * Called at the end of every turn. Without it, hundreds of animated rotations
 * accumulate enough floating-point error that the `dot(...) > 0.9` face test
 * eventually picks the wrong pieces.
 */
export function snapToLattice(cubelet: Cubelet): void {
    const { position, quaternion } = cubelet.group;
    position.set(Math.round(position.x), Math.round(position.y), Math.round(position.z));

    const basis = [new Vector3(1, 0, 0), new Vector3(0, 1, 0), new Vector3(0, 0, 1)].map((axis) => {
        const rotated = axis.applyQuaternion(quaternion);
        return new Vector3(Math.round(rotated.x), Math.round(rotated.y), Math.round(rotated.z));
    });

    const snapped = new Quaternion().setFromRotationMatrix(
        new Matrix4().makeBasis(basis[0], basis[1], basis[2]),
    );
    quaternion.copy(snapped);
}
