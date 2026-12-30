import { DominoSolverHandle, initCube } from '../core/cube.js';
import type { WorkerRequest, WorkerResponse } from './solverMessages.js';

declare const __TABLE_INTEGRITY__: string;
let solver: Promise<DominoSolverHandle> | null = null;

function post(message: WorkerResponse): void {
    postMessage(message);
}

async function loadSolver(id: number): Promise<DominoSolverHandle> {
    post({ type: 'status', id, text: 'Loading solver tables…' });
    await initCube();

    //the build pins the exact table that goes with this solver
    const integrity = __TABLE_INTEGRITY__;
    if (!integrity) throw new Error('Missing solver tables.');
    const version = encodeURIComponent(integrity);
    const response = await fetch(`/tables/domino.bin?v=${version}`, { integrity });
    if (!response.ok) throw new Error(`Solver tables unavailable (HTTP ${response.status}).`);

    const bytes = new Uint8Array(await response.arrayBuffer());
    return DominoSolverHandle.fromBytes(bytes);
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
    const { id, packed } = event.data;
    try {
        solver ??= loadSolver(id);
        const handle = await solver;
        post({ type: 'status', id, text: 'Solving…' });

        const moves = Array.from(handle.solve(...packed));
        post({ type: 'result', id, moves });
    } catch (error) {
        const message = error instanceof Error ? error.message : 'Solver failed.';
        post({ type: 'error', id, message });
    }
};
