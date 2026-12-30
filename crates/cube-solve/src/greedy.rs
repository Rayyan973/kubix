use crate::pruning::allowed_after;
use crate::Solver;
use cube_core::{make_move, moves, CubeState, Move};

/// Piece-count hill climbing: the naive baseline that actually finishes.
///
/// Each step searches a handful of plies deep, scores every state visited
/// (not just the leaves) by `correct_pieces * 1000 - moves_used`, and commits
/// only the *first* move of whichever path scored best — then repeats from
/// there. If a depth finds nothing better than staying put, the depth is
/// raised (6 -> 7 -> 8); if depth 8 still can't improve, the solver gives up.
/// This plateaus badly once only a few pieces are left, since fixing the
/// last handful can't be done one piece at a time — hence Sandwich and CFOP.
pub struct GreedySolver {
    pub min_depth: u8,
    pub max_depth: u8,
    /// Safety cap distinct from the original: without it, a pathological
    /// state that keeps barely improving could run indefinitely.
    pub max_total_moves: usize,
}

impl Default for GreedySolver {
    fn default() -> Self {
        GreedySolver {
            min_depth: 6,
            max_depth: 8,
            max_total_moves: 400,
        }
    }
}

impl Solver for GreedySolver {
    fn solve(&mut self, mut state: CubeState) -> Option<Vec<u8>> {
        let table = moves();
        let mut solution = Vec::new();

        while !state.is_solved() {
            if solution.len() >= self.max_total_moves {
                return None;
            }

            let root_score = correct_count(&state) as i64 * 1000;
            let mut committed = None;

            for depth in self.min_depth.max(1)..=self.max_depth {
                let (mv_index, best_score) = best_first_move(state, depth, table);
                if best_score > root_score {
                    committed = Some(mv_index);
                    break;
                }
            }

            let mv_index = committed?;
            solution.push(mv_index);
            state = make_move(&table[mv_index as usize], state);
        }

        Some(solution)
    }
}

/// Number of edge/corner slots holding their solved piece in the solved
/// orientation. A slot's raw 5-bit entry equals its own index exactly when
/// both the id and the orientation are correct, so this is a single compare
/// per slot rather than two.
fn correct_count(state: &CubeState) -> u32 {
    let mut count = 0;
    for slot in 0..12 {
        if state.edge(slot) == slot as u64 {
            count += 1;
        }
    }
    for slot in 0..8 {
        if state.corner(slot) == slot as u64 {
            count += 1;
        }
    }
    count
}

fn score(state: &CubeState, moves_used: u8) -> i64 {
    correct_count(state) as i64 * 1000 - moves_used as i64
}

/// Best score reachable from `state`, searching `depth_remaining` more plies.
fn search(
    state: CubeState,
    depth_remaining: u8,
    moves_used: u8,
    prev: Option<&Move>,
    table: &[Move; 18],
) -> i64 {
    let mut best = score(&state, moves_used);
    if depth_remaining == 0 {
        return best;
    }
    for mv in table {
        if !allowed_after(mv, prev) {
            continue;
        }
        let candidate = search(
            make_move(mv, state),
            depth_remaining - 1,
            moves_used + 1,
            Some(mv),
            table,
        );
        if candidate > best {
            best = candidate;
        }
    }
    best
}

/// Which of the 18 root moves leads to the best-scoring state within `depth`,
/// and what that score is.
fn best_first_move(state: CubeState, depth: u8, table: &[Move; 18]) -> (u8, i64) {
    let mut best_move = table[0].index;
    let mut best_score = i64::MIN;
    for mv in table {
        let candidate = search(make_move(mv, state), depth - 1, 1, Some(mv), table);
        if candidate > best_score {
            best_score = candidate;
            best_move = mv.index;
        }
    }
    (best_move, best_score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cube_core::parse_moves;

    fn apply_sequence(sequence: &[u8]) -> CubeState {
        let table = moves();
        let mut state = CubeState::SOLVED;
        for &index in sequence {
            state = make_move(&table[index as usize], state);
        }
        state
    }

    #[test]
    fn solved_state_needs_no_moves() {
        let mut solver = GreedySolver::default();
        assert_eq!(solver.solve(CubeState::SOLVED), Some(vec![]));
    }

    #[test]
    fn correct_count_is_twenty_when_solved() {
        assert_eq!(correct_count(&CubeState::SOLVED), 20);
    }

    #[test]
    fn correct_count_drops_after_a_turn() {
        let state = apply_sequence(&parse_moves("R").unwrap());
        assert!(correct_count(&state) < 20);
    }

    #[test]
    fn solves_a_six_move_scramble() {
        //min_depth must cover the true remaining distance, or the search
        //commits to whatever shallower, shorter-sighted improvement it
        //finds first and can walk itself into an unrelated plateau — this
        //is exactly why the original always starts at depth 6, never lower.
        let state = apply_sequence(&parse_moves("R U F L D B").unwrap());
        let mut solver = GreedySolver {
            min_depth: 6,
            max_depth: 6,
            max_total_moves: 30,
        };
        let solution = solver.solve(state).expect("should solve a 6-move scramble");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
    }

    #[test]
    fn solves_a_short_scramble() {
        //small depths keep this fast; a 3-move scramble is well within reach
        //even for a solver this myopic.
        let state = apply_sequence(&parse_moves("R U F").unwrap());
        let mut solver = GreedySolver {
            min_depth: 3,
            max_depth: 5,
            max_total_moves: 50,
        };
        let solution = solver.solve(state).expect("should solve a 3-move scramble");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
    }

    #[test]
    fn zero_depth_does_not_expand_the_root() {
        let mut solver = GreedySolver {
            min_depth: 0,
            max_depth: 0,
            ..GreedySolver::default()
        };
        let state = make_move(&moves()[3], CubeState::SOLVED);
        assert_eq!(solver.solve(state), None);
    }
}
