import type { ResultMessage, WorkerResponse } from '../workers/solverMessages.js';

/**
 * Talks to solver.worker.ts so the (long, blocking) table-build and search
 * happen off the main thread — the render loop and camera stay responsive
 * even while the worker itself is fully blocked for minutes.
 */
export class SolverClient {
  private readonly worker: Worker;
  private nextId = 0;
  private readonly pending = new Map<number, (moves: number[]) => void>();

  onStatus: ((text: string) => void) | null = null;

  constructor() {
    this.worker = new Worker(new URL('../workers/solver.worker.js', import.meta.url), {
      type: 'module',
    });
    this.worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const { data } = event;
      if (data.type === 'status') {
        this.onStatus?.(data.text);
      } else {
        this.resolve(data);
      }
    };
  }

  solve(packed: readonly [number, number, number, number]): Promise<number[]> {
    const id = this.nextId++;
    return new Promise((resolve) => {
      this.pending.set(id, resolve);
      this.worker.postMessage({ type: 'solve', id, packed });
    });
  }

  private resolve(message: ResultMessage): void {
    const resolve = this.pending.get(message.id);
    if (!resolve) return; // a stale response, or already handled
    this.pending.delete(message.id);
    resolve(message.moves);
  }

  dispose(): void {
    this.worker.terminate();
  }
}
