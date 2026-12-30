/** Shared message shapes between main.ts and solver.worker.ts. */

export interface SolveRequest {
    readonly type: 'solve';
    readonly id: number;
    /** The same [edgesLow, edgesHigh, cornersLow, cornersHigh] shape `Cube.packed()` returns. */
    readonly packed: readonly [number, number, number, number];
}

export type WorkerRequest = SolveRequest;

export interface StatusMessage {
    readonly type: 'status';
    readonly id: number;
    readonly text: string;
}

export interface ResultMessage {
    readonly type: 'result';
    readonly id: number;
    readonly moves: number[];
}

export interface ErrorMessage {
    readonly type: 'error';
    readonly id: number;
    readonly message: string;
}

export type WorkerResponse = StatusMessage | ResultMessage | ErrorMessage;
