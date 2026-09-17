use crate::fxhash::FxHashMap;
use crate::pruning::allowed_after;
use cube_core::{make_move, moves, CubeState, Move};

/// Bits kept from `edges ^ corners` for the fuzzy-rejection table: matches
/// the original's `TableMask` exactly (22 usable bits, ~4M entries).
const FUZZY_TABLE_MASK: u64 = 0b0011_1111_1111_1111_1111_1111;
const FUZZY_TABLE_SIZE: usize = (FUZZY_TABLE_MASK + 1) as usize;

#[inline]
fn fuzzy_key(state: &CubeState) -> usize {
    ((state.edges ^ state.corners) & FUZZY_TABLE_MASK) as usize
}

/// How many moves it takes to solve a state, for every state within
/// `max_depth` moves of solved — built by breadth-first search *forward*
/// from solved. That stands in for a true backward search because the move
/// set is symmetric: if move `m` reaches `S` from predecessor `P`, then
/// `inverse(m)` reaches `P` from `S`, so "moves from solved to S" and
/// "moves from S to solved" are the same number.
///
/// A plain `HashMap<CubeState, u8>` lookup would dominate a search that
/// probes it at every node, so a small fuzzy-rejection table sits in front
/// of it: one array index, no false negatives, and only a real hit ever
/// pays for a hash lookup.
pub struct LookupTable {
    pub max_depth: u8,
    depths: FxHashMap<CubeState, u8>,
    fuzzy: Box<[bool]>,
    /// The moves this table was built (and must be reconstructed) with.
    /// Domino's phase 2 needs a table restricted to the 10 domino moves;
    /// everything else uses the full 18.
    allowed_moves: Vec<Move>,
}

impl LookupTable {
    pub fn build(max_depth: u8) -> Self {
        Self::build_with_moves(max_depth, moves().to_vec())
    }

    pub fn build_with_moves(max_depth: u8, allowed_moves: Vec<Move>) -> Self {
        let mut depths = FxHashMap::default();
        depths.insert(CubeState::SOLVED, 0u8);

        let mut frontier: Vec<(CubeState, Option<u8>)> = vec![(CubeState::SOLVED, None)];
        for depth in 1..=max_depth {
            let mut next_frontier = Vec::new();
            for (state, prev_index) in frontier {
                // `prev_index` is a global move index (0-17), but
                // `allowed_moves` may be a restricted subset in a different
                // order (domino's phase 2 uses 10 of the 18), so this can't
                // be a direct index — find the move by its `index` field.
                let prev_move: Option<&Move> =
                    prev_index.and_then(|i| allowed_moves.iter().find(|m| m.index == i));
                for mv in &allowed_moves {
                    if !allowed_after(mv, prev_move) {
                        continue;
                    }
                    let next_state = make_move(mv, state);
                    if depths.contains_key(&next_state) {
                        continue;
                    }
                    depths.insert(next_state, depth);
                    next_frontier.push((next_state, Some(mv.index)));
                }
            }
            frontier = next_frontier;
        }

        Self::from_depths(max_depth, allowed_moves, depths)
    }

    /// Builds a table directly from an already-known state -> depth map,
    /// skipping the BFS entirely. Used to reconstruct a table from a
    /// serialized file (`persist::deserialize_domino_solver`) — the map
    /// itself is exactly what a from-scratch build computes, so nothing
    /// downstream (fuzzy table, `depth_of`, `moves_to_solve`) needs to know
    /// which path produced it.
    pub(crate) fn from_depths(max_depth: u8, allowed_moves: Vec<Move>, depths: FxHashMap<CubeState, u8>) -> Self {
        let mut fuzzy = vec![false; FUZZY_TABLE_SIZE].into_boxed_slice();
        for state in depths.keys() {
            fuzzy[fuzzy_key(state)] = true;
        }

        LookupTable {
            max_depth,
            depths,
            fuzzy,
            allowed_moves,
        }
    }

    /// The state -> depth map, for serialization. Not needed for solving —
    /// use `depth_of`/`moves_to_solve` for that — only for writing this
    /// table out.
    pub(crate) fn entries(&self) -> impl ExactSizeIterator<Item = (CubeState, u8)> + '_ {
        self.depths.iter().map(|(&state, &depth)| (state, depth))
    }

    pub(crate) fn allowed_moves(&self) -> &[Move] {
        &self.allowed_moves
    }

    /// Cheap, false-negative-free pre-check before the real hash lookup.
    #[inline]
    pub fn might_contain(&self, state: &CubeState) -> bool {
        self.fuzzy[fuzzy_key(state)]
    }

    /// Exact moves-to-solve for `state`, or `None` if it's further than
    /// `max_depth` moves away.
    #[inline]
    pub fn depth_of(&self, state: &CubeState) -> Option<u8> {
        if !self.might_contain(state) {
            return None;
        }
        self.depths.get(state).copied()
    }

    pub fn len(&self) -> usize {
        self.depths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.depths.is_empty()
    }

    /// Reconstructs the exact moves from `state` back to solved.
    ///
    /// No path is stored during `build` — just a depth per state — so this
    /// walks downhill: from a state at depth `d`, try every move and take
    /// whichever lands on a state recorded at depth `d - 1`. One must exist,
    /// since `state` was itself discovered that way.
    ///
    /// Panics if `state` isn't in the table; check `depth_of` first.
    pub fn moves_to_solve(&self, mut state: CubeState) -> Vec<u8> {
        let mut depth = *self
            .depths
            .get(&state)
            .expect("state must be in the lookup table");
        let mut path = Vec::with_capacity(depth as usize);

        while depth > 0 {
            let mut stepped = false;
            for mv in &self.allowed_moves {
                let next = make_move(mv, state);
                if self.depths.get(&next) == Some(&(depth - 1)) {
                    path.push(mv.index);
                    state = next;
                    depth -= 1;
                    stepped = true;
                    break;
                }
            }
            assert!(stepped, "lookup table inconsistent: no predecessor found");
        }

        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_counts_match_known_cube_group_growth() {
        // Same published counts cube-core's BFS test and cube-solve's DFS
        // test both check — a third, independent construction landing on the
        // same numbers.
        let table = LookupTable::build(4);
        let expected = [1usize, 18, 243, 3240];
        for (depth, &count) in expected.iter().enumerate() {
            let actual = table
                .depths
                .values()
                .filter(|&&d| d == depth as u8)
                .count();
            assert_eq!(actual, count, "depth {depth}");
        }
    }

    #[test]
    fn fuzzy_table_has_no_false_negatives() {
        let table = LookupTable::build(4);
        for state in table.depths.keys() {
            assert!(table.might_contain(state));
        }
    }

    #[test]
    fn solved_state_is_at_depth_zero() {
        let table = LookupTable::build(3);
        assert_eq!(table.depth_of(&CubeState::SOLVED), Some(0));
        assert_eq!(table.moves_to_solve(CubeState::SOLVED), Vec::<u8>::new());
    }

    #[test]
    fn reconstructed_moves_actually_solve() {
        let table = LookupTable::build(5);
        let scrambles = ["R", "R U", "R U R'", "R U R' U'", "R U2 D' B D'"];
        for notation in scrambles {
            let sequence = cube_core::parse_moves(notation).unwrap();
            let mut state = CubeState::SOLVED;
            for &index in &sequence {
                state = make_move(&moves()[index as usize], state);
            }

            let depth = table
                .depth_of(&state)
                .unwrap_or_else(|| panic!("{notation} should be within lookup depth"));
            let solution = table.moves_to_solve(state);
            assert_eq!(solution.len(), depth as usize);

            for &index in &solution {
                state = make_move(&moves()[index as usize], state);
            }
            assert!(state.is_solved(), "{notation} did not solve");
        }
    }

    #[test]
    fn out_of_range_state_is_not_found() {
        let table = LookupTable::build(2);
        let sequence = cube_core::parse_moves("R U2 D' B D'").unwrap(); // 5 moves, order 1260
        let mut state = CubeState::SOLVED;
        for &index in &sequence {
            state = make_move(&moves()[index as usize], state);
        }
        assert_eq!(table.depth_of(&state), None);
    }

    #[test]
    fn restricted_move_set_reconstructs_using_only_those_moves() {
        // U, U', U2 only (indices 9, 10, 11) — global indices well past the
        // slice's own length, which is exactly what would break a naive
        // `allowed_moves[prev_index]` lookup instead of searching by `.index`.
        let table_full = moves();
        let u_moves = vec![table_full[9], table_full[10], table_full[11]];
        let table = LookupTable::build_with_moves(4, u_moves);

        let state = make_move(&table_full[9], make_move(&table_full[9], CubeState::SOLVED)); // U2
        let depth = table.depth_of(&state).expect("U2 should be within reach of U-only moves");
        let solution = table.moves_to_solve(state);
        assert_eq!(solution.len(), depth as usize);
        for &index in &solution {
            assert!([9u8, 10, 11].contains(&index), "used a non-U move: {index}");
        }

        let mut check = state;
        for &index in &solution {
            check = make_move(&table_full[index as usize], check);
        }
        assert!(check.is_solved());
    }
}
