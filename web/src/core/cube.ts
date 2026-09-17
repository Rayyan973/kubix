import init, {
  Cube,
  DominoSolverHandle,
  moveAxes,
  moveFaces,
  moveInverses,
  moveNames,
  moveQuarterTurns,
  parseMoves,
  scramble,
} from '../wasm/cube.js';

export { Cube, DominoSolverHandle, parseMoves, scramble };

export const MOVE_COUNT = 18;

export type TurnType = 'clockwise' | 'counterClockwise' | 'half';

export interface MoveInfo {
  readonly index: number;
  readonly name: string;
  /** Signed unit rotation axis, e.g. L is (-1, 0, 0). */
  readonly axis: readonly [number, number, number];
  readonly turnType: TurnType;
  /** Clockwise quarter turns for move algebra: 1, 3 or 2. */
  readonly quarterTurns: number;
  /** Quarter turns to animate through, signed: +1, -1 or +2. */
  readonly animationTurns: number;
  readonly face: number;
  /** Index of the move that undoes this one. */
  readonly inverse: number;
}

let moves: readonly MoveInfo[] | null = null;

/**
 * Load the WebAssembly module and cache the move tables it exposes.
 *
 * `wasmInput` overrides where the module comes from. The browser needs nothing
 * here; Node has no `fetch` relative to `import.meta.url`, so the headless
 * verification script hands over the `.wasm` bytes directly.
 */
export async function initCube(wasmInput?: BufferSource): Promise<readonly MoveInfo[]> {
  if (moves) return moves;

  await (wasmInput ? init({ module_or_path: wasmInput }) : init());

  const names = moveNames().split('\n');
  const axes = moveAxes();
  const quarterTurns = moveQuarterTurns();
  const faces = moveFaces();
  const inverses = moveInverses();

  moves = Array.from({ length: MOVE_COUNT }, (_, index): MoveInfo => {
    const turnType: TurnType =
      index % 3 === 0 ? 'clockwise' : index % 3 === 1 ? 'counterClockwise' : 'half';
    return {
      index,
      name: names[index],
      axis: [axes[index * 3], axes[index * 3 + 1], axes[index * 3 + 2]],
      turnType,
      quarterTurns: quarterTurns[index],
      animationTurns: turnType === 'clockwise' ? 1 : turnType === 'counterClockwise' ? -1 : 2,
      face: faces[index],
      inverse: inverses[index],
    };
  });

  return moves;
}

/** The 18 face turns. Throws if `initCube` has not resolved yet. */
export function allMoves(): readonly MoveInfo[] {
  if (!moves) throw new Error('initCube() must resolve before allMoves()');
  return moves;
}

export function moveInfo(index: number): MoveInfo {
  return allMoves()[index];
}

/** Find a move by its notation, e.g. "R", "R'", "U2". */
export function moveIndexForName(name: string): number {
  const found = allMoves().find((m) => m.name === name);
  if (!found) throw new Error(`unknown move ${name}`);
  return found.index;
}

/**
 * Find the move index for a rotation axis and turn type. The renderer works in
 * geometry (an axis the user dragged around), the solver works in move indices.
 *
 * The axis components are rounded before matching: a caller deriving an axis
 * from a rotated vector (as the drag controller does) is working with float
 * error even when the true value is exactly -1, 0, or 1, and this is a
 * reverse lookup against exact integers — an unrounded caller would silently
 * never match here rather than fail loudly.
 */
export function moveIndexFor(
  axis: readonly [number, number, number],
  turnType: TurnType,
): number {
  const rounded = axis.map(Math.round);
  const found = allMoves().find(
    (m) =>
      m.turnType === turnType &&
      m.axis[0] === rounded[0] &&
      m.axis[1] === rounded[1] &&
      m.axis[2] === rounded[2],
  );
  if (!found) throw new Error(`no move for axis ${axis.join(',')} and turn ${turnType}`);
  return found.index;
}
