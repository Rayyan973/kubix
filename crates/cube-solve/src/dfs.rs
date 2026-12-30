use crate::pruning::allowed_after;
use cube_core::{make_move, moves, CubeState, Move};

/// Count pruned paths of exactly `depth` moves. Several can reach the same state.
pub fn count_nodes_at_depth(state: CubeState, depth: u8) -> u64 {
    fn recurse(state: CubeState, depth: u8, prev: Option<&Move>, table: &[Move; 18]) -> u64 {
        if depth == 0 {
            return 1;
        }
        let mut count = 0;
        for mv in table {
            if !allowed_after(mv, prev) {
                continue;
            }
            count += recurse(make_move(mv, state), depth - 1, Some(mv), table);
        }
        count
    }
    recurse(state, depth, None, moves())
}

/// Naive iterative-deepening DFS: try every pruned path up to `max_depth`,
/// stopping at the first solution found. With no heuristic at all this is
/// only practical for a handful of moves — it exists to prove the search
/// scaffolding (and the pruning rules) work before anything smarter is built
/// on top of them.
pub fn solve_naive(state: CubeState, max_depth: u8) -> Option<Vec<u8>> {
    fn recurse(
        state: CubeState,
        depth_remaining: u8,
        prev: Option<&Move>,
        table: &[Move; 18],
        path: &mut Vec<u8>,
    ) -> bool {
        if state.is_solved() {
            return true;
        }
        if depth_remaining == 0 {
            return false;
        }
        for mv in table {
            if !allowed_after(mv, prev) {
                continue;
            }
            path.push(mv.index);
            if recurse(
                make_move(mv, state),
                depth_remaining - 1,
                Some(mv),
                table,
                path,
            ) {
                return true;
            }
            path.pop();
        }
        false
    }

    let table = moves();
    for depth in 0..=max_depth {
        let mut path = Vec::new();
        if recurse(state, depth, None, table, &mut path) {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_counts_match_known_cube_group_growth_up_to_depth_three() {
        //up to depth 3 each pruned path still leads to a different position
        let expected = [1u64, 18, 243, 3240];
        for (depth, &count) in expected.iter().enumerate() {
            assert_eq!(count_nodes_at_depth(CubeState::SOLVED, depth as u8), count);
        }
    }

    #[test]
    fn node_count_at_depth_four_is_a_pinned_regression_value() {
        //43254 paths reach 43239 distinct positions at depth 4
        assert_eq!(count_nodes_at_depth(CubeState::SOLVED, 4), 43_254);
    }

    #[test]
    fn solved_state_solves_at_depth_zero() {
        assert_eq!(solve_naive(CubeState::SOLVED, 0), Some(vec![]));
    }

    #[test]
    fn single_move_scramble_solves_in_one_move() {
        let sequence = cube_core::parse_moves("R").unwrap();
        let mut state = CubeState::SOLVED;
        for &index in &sequence {
            state = make_move(&moves()[index as usize], state);
        }
        let solution = solve_naive(state, 3).expect("should find a 1-move solution");
        assert_eq!(solution.len(), 1);
    }

    #[test]
    fn four_move_scramble_solves_within_naive_depth() {
        //deliberately short: naive DFS's branching factor (~13.3) makes even
        //depth 8 expensive, so this only needs to prove the search finds
        //*a* solution, not push the algorithm's actual limits.
        let sequence = cube_core::parse_moves("R U R' U'").unwrap();
        let mut state = CubeState::SOLVED;
        for &index in &sequence {
            state = make_move(&moves()[index as usize], state);
        }
        let solution = solve_naive(state, 4).expect("naive DFS should manage 4 plies");
        //verify it actually solves, not just that a path of the right length exists.
        let mut check = state;
        for &index in &solution {
            check = make_move(&moves()[index as usize], check);
        }
        assert!(check.is_solved());
    }
}
