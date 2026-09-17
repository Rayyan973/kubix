mod cfop;
mod dfs;
mod domino;
mod fxhash;
mod greedy;
mod lookup;
mod persist;
mod pruning;
mod sandwich;

pub use cfop::CfopSolver;
pub use dfs::{count_nodes_at_depth, solve_naive};
pub use domino::{
    domino_moves, is_domino_reduced, solve_phase1, DominoPruneTables, DominoSolver, DominoSolverMulti,
    DOMINO_MOVE_INDICES,
};
pub use fxhash::{FxBuildHasher, FxHashMap};
pub use greedy::GreedySolver;
pub use lookup::LookupTable;
pub use persist::{deserialize_domino_solver, serialize_domino_solver};
pub use pruning::allowed_after;
pub use sandwich::SandwichSolver;

use cube_core::CubeState;

/// A cube solver: takes a scrambled state, returns a move sequence or gives up.
///
/// Every solver in this crate is synchronous and stateless between calls —
/// the browser-facing async `nextMove()` polling from the plan's interface
/// contract is a `cube-wasm` concern, built by driving one of these to
/// completion off the main thread.
pub trait Solver {
    fn solve(&mut self, state: CubeState) -> Option<Vec<u8>>;
}
