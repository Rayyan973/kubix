/**
 * Runs the domino solver off the main thread.
 *
 * DominoSolverHandle.fromBytes loads a table pair cube-cli dump-tables built
 * once, ahead of time (see web/scripts/ensure-tables.ts, wired into `npm run
 * dev`/`build`) — just reading bytes into hash maps, no search, so it's fast
 * regardless of platform. That replaces building from scratch here, which
 * measured at ~137s through wasm (far more than the ~30s a native release
 * build takes; see DominoSolverHandle's own doc comment) and would have
 * meant every visitor's browser paying that cost itself on every load.
 *
 * Still worth running in a worker rather than on the main thread: fetching
 * and parsing a ~48MB file, and the search itself (a few seconds per solve),
 * would otherwise stall rendering and input for their duration.
 *
 * The wasm module is loaded independently in this worker; it does not share
 * memory or an instance with the one the main thread uses for rendering.
 */
import { DominoSolverHandle, initCube } from '../core/cube.js';
import type { WorkerRequest, WorkerResponse } from './solverMessages.js';

let solver: DominoSolverHandle | null = null;
let ready: Promise<void> | null = null;

function post(message: WorkerResponse): void {
  postMessage(message);
}

async function loadSolver(id: number): Promise<DominoSolverHandle> {
  if (solver) return solver;

  post({ type: 'status', id, text: 'Loading solver tables…' });
  const response = await fetch('/tables/domino.bin');
  if (!response.ok) {
    throw new Error(`failed to fetch solver tables: ${response.status} ${response.statusText}`);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());

  solver = DominoSolverHandle.fromBytes(bytes);
  return solver;
}

self.onmessage = async (event: MessageEvent<WorkerRequest>) => {
  const { data } = event;
  if (data.type !== 'solve') return;

  ready ??= initCube().then(() => undefined);
  await ready;

  const handle = await loadSolver(data.id);
  post({ type: 'status', id: data.id, text: 'Solving…' });

  const [edgesLow, edgesHigh, cornersLow, cornersHigh] = data.packed;
  const moves = Array.from(handle.solve(edgesLow, edgesHigh, cornersLow, cornersHigh));

  post({ type: 'result', id: data.id, moves });
};
