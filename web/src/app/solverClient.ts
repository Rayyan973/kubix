import type { WorkerResponse } from '../workers/solverMessages.js';

interface PendingSolve {
    resolve(moves: number[]): void;
    reject(error: Error): void;
}

export class SolverClient {
    private worker: Worker | null = null;
    private nextId = 0;
    private readonly pending = new Map<number, PendingSolve>();

    onStatus: ((text: string) => void) | null = null;

    private startWorker(): Worker {
        const worker = new Worker(new URL('../workers/solver.worker.ts', import.meta.url), {
            type: 'module',
        });

        worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
            const { data } = event;
            const request = this.pending.get(data.id);
            if (!request) return;

            if (data.type === 'status') {
                this.onStatus?.(data.text);
            } else if (data.type === 'error') {
                this.dispose(new Error(data.message));
            } else {
                this.pending.delete(data.id);
                request.resolve(data.moves);
            }
        };
        worker.onerror = () => this.dispose(new Error('Solver worker failed.'));
        worker.onmessageerror = () => this.dispose(new Error('Invalid solver response.'));
        return worker;
    }

    solve(packed: readonly [number, number, number, number]): Promise<number[]> {
        const id = this.nextId++;
        return new Promise((resolve, reject) => {
            this.worker ??= this.startWorker();
            this.worker.postMessage({ type: 'solve', id, packed });
            this.pending.set(id, { resolve, reject });
        });
    }

    dispose(error = new Error('Solve cancelled.')): void {
        this.worker?.terminate();
        this.worker = null;
        for (const request of this.pending.values()) request.reject(error);
        this.pending.clear();
    }
}
