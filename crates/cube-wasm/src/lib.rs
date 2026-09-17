//! WebAssembly facade over `cube-core` (and later `cube-solve`).
//!
//! The packed state never crosses into JavaScript. `Cube` owns it and exposes
//! per-slot views, so the frontend deals in plain byte arrays and move indices
//! and there is exactly one source of truth for cube state.

use cube_core::{make_move, move_axis, moves, CubeState, MOVE_COUNT, MOVE_NAMES};
use cube_solve::{deserialize_domino_solver, domino_moves, DominoPruneTables, DominoSolverMulti, LookupTable, Solver};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    #[cfg(feature = "console_error_panic_hook")]
    console_error_panic_hook::set_once();
}

/// A cube, owning its packed state.
#[wasm_bindgen]
pub struct Cube {
    state: CubeState,
}

impl Default for Cube {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Cube {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Cube {
        Cube {
            state: CubeState::SOLVED,
        }
    }

    pub fn reset(&mut self) {
        self.state = CubeState::SOLVED;
    }

    /// Apply one face turn. Panics on an out-of-range index, which surfaces in
    /// the console as a clear error rather than silent corruption.
    pub fn apply(&mut self, move_index: u8) {
        assert!(
            (move_index as usize) < MOVE_COUNT,
            "move index {move_index} out of range"
        );
        self.state = make_move(&moves()[move_index as usize], self.state);
    }

    #[wasm_bindgen(js_name = applySequence)]
    pub fn apply_sequence(&mut self, move_indices: &[u8]) {
        for &index in move_indices {
            self.apply(index);
        }
    }

    #[wasm_bindgen(getter, js_name = isSolved)]
    pub fn is_solved(&self) -> bool {
        self.state.is_solved()
    }

    /// Which edge piece sits in each of the 12 edge slots.
    #[wasm_bindgen(js_name = edgeIds)]
    pub fn edge_ids(&self) -> Vec<u8> {
        (0..12).map(|slot| self.state.edge_id(slot)).collect()
    }

    /// 0 or 1 per edge slot.
    #[wasm_bindgen(js_name = edgeOrientations)]
    pub fn edge_orientations(&self) -> Vec<u8> {
        (0..12)
            .map(|slot| self.state.edge_orientation(slot))
            .collect()
    }

    /// Which corner piece sits in each of the 8 corner slots.
    #[wasm_bindgen(js_name = cornerIds)]
    pub fn corner_ids(&self) -> Vec<u8> {
        (0..8).map(|slot| self.state.corner_id(slot)).collect()
    }

    /// 0, 1 or 2 per corner slot.
    #[wasm_bindgen(js_name = cornerOrientations)]
    pub fn corner_orientations(&self) -> Vec<u8> {
        (0..8)
            .map(|slot| self.state.corner_orientation(slot))
            .collect()
    }

    /// The raw state as `[edgesLow, edgesHigh, cornersLow, cornersHigh]`.
    ///
    /// Split into 32-bit halves so the frontend can compare and log states
    /// without going through BigInt.
    pub fn packed(&self) -> Vec<u32> {
        vec![
            self.state.edges as u32,
            (self.state.edges >> 32) as u32,
            self.state.corners as u32,
            (self.state.corners >> 32) as u32,
        ]
    }
}

/// Generate a scramble, returning the move indices. Apply it with
/// `Cube.applySequence` so state only ever changes through one path.
#[wasm_bindgen]
pub fn scramble(seed: f64, move_count_min: u32, move_count_max: u32) -> Vec<u8> {
    let settings = cube_core::ScrambleSettings {
        seed: seed as u64,
        move_count_min,
        move_count_max,
    };
    cube_core::scramble(settings).0
}

/// Move notation, newline-separated and indexed by move index.
#[wasm_bindgen(js_name = moveNames)]
pub fn move_names() -> String {
    MOVE_NAMES.join("\n")
}

/// Rotation axis of each move, flattened: `[x, y, z]` per move index.
#[wasm_bindgen(js_name = moveAxes)]
pub fn move_axes() -> Vec<i8> {
    (0..MOVE_COUNT as u8).flat_map(move_axis).collect()
}

/// Quarter turns clockwise per move index: 1, 3, or 2 for a half turn.
#[wasm_bindgen(js_name = moveQuarterTurns)]
pub fn move_quarter_turns() -> Vec<u8> {
    moves().iter().map(|mv| mv.quarter_turns()).collect()
}

/// Face index per move index. Three moves share each of the six faces.
#[wasm_bindgen(js_name = moveFaces)]
pub fn move_faces() -> Vec<u8> {
    moves().iter().map(|mv| mv.face).collect()
}

/// The move that undoes each move index.
#[wasm_bindgen(js_name = moveInverses)]
pub fn move_inverses() -> Vec<u8> {
    moves().iter().map(|mv| mv.inverse_index()).collect()
}

/// Parse notation such as `"R U R' U'"`. Returns `undefined` on a bad token.
#[wasm_bindgen(js_name = parseMoves)]
pub fn parse_moves(notation: &str) -> Option<Vec<u8>> {
    cube_core::parse_moves(notation)
}

/// Owns the domino solver's two precomputed tables, built once and reused
/// across many `solve()` calls.
///
/// Prefer `from_bytes` over `new`: building from scratch takes ~30s natively
/// and much longer through WASM (measured at ~137s through this exact
/// binding in Node — HashMap-heavy code pays disproportionate WASM
/// overhead). `cube-cli dump-tables` builds the tables once and serializes
/// them (see `cube_solve::persist`); the frontend fetches that file and
/// calls `from_bytes`, which is just reading bytes into hash maps — no
/// search involved, so it's fast regardless of platform. `new` still exists
/// as a from-scratch fallback (e.g. if the fetch fails) and for native/dev
/// use via cube-cli.
///
/// `new`'s lookup table is intentionally deeper (depth 9) than what
/// `dump-tables` ships by default (depth 7): a from-scratch build pays the
/// cost once regardless of depth, so it uses the depth `DominoSolver`'s own
/// docs recommend for single-solution reliability, which happens to be more
/// margin than `DominoSolverMulti` (what `solve` below actually uses)
/// strictly needs.
#[wasm_bindgen]
pub struct DominoSolverHandle {
    prune: DominoPruneTables,
    lookup: LookupTable,
}

impl Default for DominoSolverHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl DominoSolverHandle {
    #[wasm_bindgen(constructor)]
    pub fn new() -> DominoSolverHandle {
        DominoSolverHandle {
            prune: DominoPruneTables::build(),
            lookup: LookupTable::build_with_moves(9, domino_moves()),
        }
    }

    /// Loads a table pair serialized by `cube-cli dump-tables` (via
    /// `cube_solve::serialize_domino_solver`). Panics on malformed input —
    /// see `cube_solve::deserialize_domino_solver`'s own docs.
    #[wasm_bindgen(js_name = fromBytes)]
    pub fn from_bytes(bytes: &[u8]) -> DominoSolverHandle {
        let (prune, lookup) = deserialize_domino_solver(bytes);
        DominoSolverHandle { prune, lookup }
    }

    /// Solve a state given as the same `[edgesLow, edgesHigh, cornersLow,
    /// cornersHigh]` packing `Cube.packed()` returns, so the frontend never
    /// needs to touch a `u64`/`BigInt` to call this. Returns an empty array
    /// if no solution was found within this solver's search limits.
    pub fn solve(&self, edges_low: u32, edges_high: u32, corners_low: u32, corners_high: u32) -> Vec<u8> {
        let edges = edges_low as u64 | ((edges_high as u64) << 32);
        let corners = corners_low as u64 | ((corners_high as u64) << 32);
        let state = CubeState::new(edges, corners);

        let mut solver = DominoSolverMulti::new(&self.prune, &self.lookup);
        solver.solve(state).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_applies_and_resets() {
        let mut cube = Cube::new();
        assert!(cube.is_solved());

        cube.apply_sequence(&cube_core::parse_moves("R U R' U'").unwrap());
        assert!(!cube.is_solved());

        cube.reset();
        assert!(cube.is_solved());
    }

    #[test]
    fn slot_views_describe_a_solved_cube() {
        let cube = Cube::new();
        assert_eq!(cube.edge_ids(), (0..12).collect::<Vec<u8>>());
        assert_eq!(cube.corner_ids(), (0..8).collect::<Vec<u8>>());
        assert!(cube.edge_orientations().iter().all(|o| *o == 0));
        assert!(cube.corner_orientations().iter().all(|o| *o == 0));
    }

    #[test]
    fn packed_halves_reassemble() {
        let mut cube = Cube::new();
        cube.apply_sequence(&scramble(7.0, 20, 21));
        let packed = cube.packed();
        let edges = packed[0] as u64 | ((packed[1] as u64) << 32);
        let corners = packed[2] as u64 | ((packed[3] as u64) << 32);
        assert_eq!(edges, cube.state.edges);
        assert_eq!(corners, cube.state.corners);
    }

    #[test]
    fn scramble_matches_core_and_is_reproducible() {
        assert_eq!(scramble(99.0, 100, 150), scramble(99.0, 100, 150));

        let mut cube = Cube::new();
        let sequence = scramble(99.0, 100, 150);
        cube.apply_sequence(&sequence);
        assert!(!cube.is_solved());

        let inverses = move_inverses();
        for &index in sequence.iter().rev() {
            cube.apply(inverses[index as usize]);
        }
        assert!(cube.is_solved());
    }

    #[test]
    fn move_tables_are_the_right_shape() {
        assert_eq!(move_names().lines().count(), MOVE_COUNT);
        assert_eq!(move_axes().len(), MOVE_COUNT * 3);
        assert_eq!(move_quarter_turns().len(), MOVE_COUNT);
        assert_eq!(move_faces().len(), MOVE_COUNT);
        assert_eq!(parse_moves("R U"), Some(vec![3, 9]));
        assert_eq!(parse_moves("nope"), None);
    }

    /// Slow (~30s: builds the real prune tables), but this is the one test
    /// exercising the actual wasm-facing plumbing — packed-array round trip
    /// into `CubeState`, and the solver actually being reachable from here.
    /// cube-solve's own test suite covers the algorithm itself thoroughly;
    /// this only needs to prove the wiring works.
    #[test]
    fn domino_solver_handle_solves_a_scrambled_cube() {
        let handle = DominoSolverHandle::new();

        let mut cube = Cube::new();
        cube.apply_sequence(&scramble(1.0, 20, 30));
        assert!(!cube.is_solved());

        let packed = cube.packed();
        let solution = handle.solve(packed[0], packed[1], packed[2], packed[3]);
        assert!(!solution.is_empty());

        cube.apply_sequence(&solution);
        assert!(cube.is_solved());
    }

    /// Fast (loads from bytes, no search) — this is the path the frontend
    /// actually takes, so it's worth its own test rather than relying on
    /// `from_bytes`'s correctness being implied by `new`'s test above.
    #[test]
    fn domino_solver_handle_from_bytes_solves_a_scrambled_cube() {
        let prune = cube_solve::DominoPruneTables::build();
        let lookup = cube_solve::LookupTable::build_with_moves(6, cube_solve::domino_moves());
        let bytes = cube_solve::serialize_domino_solver(&prune, &lookup);

        let handle = DominoSolverHandle::from_bytes(&bytes);

        let mut cube = Cube::new();
        cube.apply_sequence(&scramble(1.0, 15, 20));
        assert!(!cube.is_solved());

        let packed = cube.packed();
        let solution = handle.solve(packed[0], packed[1], packed[2], packed[3]);
        assert!(!solution.is_empty());

        cube.apply_sequence(&solution);
        assert!(cube.is_solved());
    }
}
