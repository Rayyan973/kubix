use crate::lookup::LookupTable;
use crate::pruning::allowed_after;
use crate::Solver;
use cube_core::{make_move, moves, CubeState, Move};

/// Meet-in-the-middle: search forward from the scramble, meet a precomputed
/// backward table built from solved.
///
/// Unlike `GreedySolver`, this doesn't commit one move at a time and hope —
/// once the forward search reaches any state within `lookup.max_depth` moves
/// of solved, the remaining path is read straight out of the table, so the
/// result is an exact, complete solution in one shot. The tradeoff is reach:
/// total solvable distance is bounded by `lookup.max_depth + max_forward_depth`,
/// so on its own this only handles short scrambles. In the original it's not
/// used standalone — it's CFOP's endgame phase, run only once OLL is already
/// solved and a handful of moves are all that's left.
pub struct SandwichSolver<'a> {
    pub lookup: &'a LookupTable,
    pub max_forward_depth: u8,
}

impl<'a> SandwichSolver<'a> {
    pub fn new(lookup: &'a LookupTable) -> Self {
        SandwichSolver {
            lookup,
            max_forward_depth: 4,
        }
    }
}

impl Solver for SandwichSolver<'_> {
    fn solve(&mut self, state: CubeState) -> Option<Vec<u8>> {
        let table = moves();
        let mut best: Option<(u8, Vec<u8>)> = None; // (total moves, forward path)

        search(
            state,
            self.max_forward_depth,
            None,
            &table[..],
            self.lookup,
            &mut Vec::new(),
            &mut best,
            None,
        );

        let (_, forward_path) = best?;
        let mut end_state = state;
        for &index in &forward_path {
            end_state = make_move(&table[index as usize], end_state);
        }

        let mut solution = forward_path;
        solution.extend(self.lookup.moves_to_solve(end_state));
        Some(solution)
    }
}

/// Explores every pruned forward path (using only moves from `table`, which
/// need not be all 18 — CFOP's endgame phase restricts this) up to
/// `depth_remaining` plies, checking each visited node against the lookup
/// table and keeping the shortest total found.
///
/// `ceiling`, if given, is an externally-known upper bound the caller
/// already has (e.g. domino's multi-solution search knows it can't beat its
/// current best overall solution) — a hit at or past it is worthless to the
/// caller even though it would look like an improvement to this call in
/// isolation, so it's used for pruning without being recorded as `best`.
/// This is what makes trying thousands of phase-1 candidates for phase 2
/// tractable instead of paying full search cost for every one of them.
///
/// `pub(crate)` so `cfop`'s restricted-move-set endgame can reuse it rather
/// than re-implementing the same search.
#[allow(clippy::too_many_arguments)]
pub(crate) fn search(
    state: CubeState,
    depth_remaining: u8,
    prev: Option<&Move>,
    table: &[Move],
    lookup: &LookupTable,
    path: &mut Vec<u8>,
    best: &mut Option<(u8, Vec<u8>)>,
    ceiling: Option<u8>,
) {
    if let Some(back_depth) = lookup.depth_of(&state) {
        let total = path.len() as u8 + back_depth;
        let beats_best = match best {
            Some((best_total, _)) => total < *best_total,
            None => true,
        };
        let beats_ceiling = match ceiling {
            Some(c) => total < c,
            None => true,
        };
        if beats_best && beats_ceiling {
            *best = Some((total, path.clone()));
        }
    }

    if depth_remaining == 0 {
        return;
    }

    for mv in table {
        if !allowed_after(mv, prev) {
            continue;
        }
        //no point taking a move that can't possibly beat the best total
        //already found, or the caller's externally-known ceiling.
        let limit = match (&*best, ceiling) {
            (Some((bt, _)), Some(c)) => Some((*bt).min(c)),
            (Some((bt, _)), None) => Some(*bt),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        };
        if let Some(limit) = limit {
            if path.len() as u8 + 1 >= limit {
                continue;
            }
        }
        path.push(mv.index);
        search(
            make_move(mv, state),
            depth_remaining - 1,
            Some(mv),
            table,
            lookup,
            path,
            best,
            ceiling,
        );
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(notation: &str) -> CubeState {
        let table = moves();
        let mut state = CubeState::SOLVED;
        for &index in &cube_core::parse_moves(notation).unwrap() {
            state = make_move(&table[index as usize], state);
        }
        state
    }

    fn assert_solves(lookup: &LookupTable, state: CubeState) -> Vec<u8> {
        let mut solver = SandwichSolver::new(lookup);
        let solution = solver.solve(state).expect("should find a solution");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
        solution
    }

    #[test]
    fn solves_within_lookup_depth_with_no_forward_search_needed() {
        let lookup = LookupTable::build(5);
        let state = apply("R U R' U'");
        let mut solver = SandwichSolver {
            lookup: &lookup,
            max_forward_depth: 0,
        };
        let solution = solver
            .solve(state)
            .expect("depth 4 scramble is within a depth-5 table");
        assert_eq!(solution.len(), 4);
    }

    #[test]
    fn forward_search_extends_reach_past_the_lookup_table() {
        //"R U2 D' B D'" is 5 moves from solved; a depth-3 table alone can't
        //reach it, but 2 plies of forward search bridges the gap.
        let lookup = LookupTable::build(3);
        let state = apply("R U2 D' B D'");
        assert_eq!(lookup.depth_of(&state), None);

        let solution = assert_solves(&lookup, state);
        assert!(solution.len() <= 5);
    }

    #[test]
    fn finds_the_optimal_solution_when_multiple_are_reachable() {
        let lookup = LookupTable::build(5);
        //A single R turn: the optimal solution is 1 move (R'), well within
        //reach at multiple total lengths, so this also proves the solver
        //doesn't settle for the first hit found.
        let solution = assert_solves(&lookup, apply("R"));
        assert_eq!(solution, vec![4]); // R' is move index 4
    }
}
