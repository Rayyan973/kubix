use crate::fxhash::FxHashMap;
use crate::lookup::LookupTable;
use crate::pruning::allowed_after;
use crate::sandwich;
use crate::Solver;
use cube_core::{
    make_move, moves, CubeState, Move, CORNER_ORIENTATION_MASK, EDGE_ORIENTATION_MASK,
};

type PruneMap = FxHashMap<(u64, u64), u8>;

/// Move indices making up the domino subgroup G1 = <U, D, L2, R2, F2, B2>.
/// Once reduced into G1, no quarter turn of L/R/F/B is ever needed again.
pub const DOMINO_MOVE_INDICES: [u8; 10] = [6, 7, 8, 9, 10, 11, 2, 5, 14, 17];

pub fn domino_moves() -> Vec<Move> {
    let table = moves();
    DOMINO_MOVE_INDICES
        .iter()
        .map(|&i| table[i as usize])
        .collect()
}

/// True once the cube is inside G1: every edge oriented, every corner
/// oriented, and every middle-home edge (id 4-7) sitting in a middle slot.
pub fn is_domino_reduced(state: &CubeState) -> bool {
    state.edges & EDGE_ORIENTATION_MASK == 0
        && (4..8).all(|slot| (4..8).contains(&state.edge_id(slot)))
        && state.corners & CORNER_ORIENTATION_MASK == 0
}

fn slot_bit(slot: usize) -> u64 {
    1u64 << (slot as u32 * 5 + 4)
}

/// Which slots currently hold a middle-home edge (id 4-7), as one bit per
/// slot at each slot's bit 4 — the same bit position `EDGE_ORIENTATION_MASK`
/// uses, chosen so this value can ride through `BitShift::apply` exactly like
/// a real orientation field does.
fn e_slice_value(state: &CubeState) -> u64 {
    let mut value = 0u64;
    for slot in 0..12 {
        if (4..8).contains(&state.edge_id(slot)) {
            value |= slot_bit(slot);
        }
    }
    value
}

/// How a move permutes+flips the edge-orientation sub-field alone. Identical
/// to the edge half of `make_move`, since that operation only ever reads and
/// writes `EDGE_ORIENTATION_MASK` bits from whatever's fed in — it has no
/// dependency on the id bits, which is what makes tracking this in isolation
/// valid at all.
fn evolve_edge_orientation(mv: &Move, value: u64) -> u64 {
    mv.edge_shift.apply(value ^ mv.edge_flip_mask) & EDGE_ORIENTATION_MASK
}

/// How a move permutes which slot holds an E-slice marker. Pure permutation,
/// no flip — the same `edge_shift` used for orientation, but without the XOR.
fn evolve_e_slice(mv: &Move, value: u64) -> u64 {
    mv.edge_shift.apply(value)
}

/// How a move permutes+twists the corner-orientation sub-field alone.
/// Reuses `make_move` itself on a phantom state with id bits zeroed, since
/// the corner-twist transform reads only `CORNER_ORIENTATION_MASK` bits.
fn evolve_corner_orientation(mv: &Move, value: u64) -> u64 {
    make_move(mv, CubeState::new(0, value)).corners & CORNER_ORIENTATION_MASK
}

/// BFS a reduced feature space (a pair of independently-evolved sub-fields)
/// to exhaustion — not a fixed depth. The reachable combinations are a small
/// fraction of the full state space (on the order of low millions, not
/// billions), so this converges quickly and yields the *exact* minimum moves
/// for every reachable combination, which is what makes each table an
/// admissible heuristic rather than an approximation.
fn build_reduced_table(
    initial: (u64, u64),
    evolve_a: impl Fn(&Move, u64) -> u64,
    evolve_b: impl Fn(&Move, u64) -> u64,
) -> PruneMap {
    let table = moves();
    let mut depths = FxHashMap::default();
    depths.insert(initial, 0u8);

    let mut frontier: Vec<((u64, u64), Option<u8>)> = vec![(initial, None)];
    let mut depth = 0u8;
    while !frontier.is_empty() {
        depth += 1;
        let mut next_frontier = Vec::new();
        for (value, prev_index) in frontier {
            let prev_move: Option<&Move> = prev_index.map(|i| &table[i as usize]);
            for mv in table {
                if !allowed_after(mv, prev_move) {
                    continue;
                }
                let next_value = (evolve_a(mv, value.0), evolve_b(mv, value.1));
                if depths.contains_key(&next_value) {
                    continue;
                }
                depths.insert(next_value, depth);
                next_frontier.push((next_value, Some(mv.index)));
            }
        }
        frontier = next_frontier;
    }

    depths
}

/// Three admissible pattern-database heuristics for phase 1, combined with
/// `max()` — each tracks only part of the state (a relaxation of the real
/// problem), so the tightest lower bound among them is still a valid lower
/// bound, and IDA* stays correct while pruning far more than any one alone.
pub struct DominoPruneTables {
    edge_eslice: PruneMap,
    corner_eslice: PruneMap,
    edge_corner: PruneMap,
}

impl DominoPruneTables {
    pub fn build() -> Self {
        let initial_eslice = slot_bit(4) | slot_bit(5) | slot_bit(6) | slot_bit(7);

        DominoPruneTables {
            edge_eslice: build_reduced_table(
                (0, initial_eslice),
                evolve_edge_orientation,
                evolve_e_slice,
            ),
            corner_eslice: build_reduced_table(
                (0, initial_eslice),
                evolve_corner_orientation,
                evolve_e_slice,
            ),
            edge_corner: build_reduced_table(
                (0, 0),
                evolve_edge_orientation,
                evolve_corner_orientation,
            ),
        }
    }

    fn heuristic(&self, state: &CubeState) -> u8 {
        let eo = state.edges & EDGE_ORIENTATION_MASK;
        let co = state.corners & CORNER_ORIENTATION_MASK;
        let es = e_slice_value(state);

        let h1 = self.edge_eslice.get(&(eo, es)).copied().unwrap_or(0);
        let h2 = self.corner_eslice.get(&(co, es)).copied().unwrap_or(0);
        let h3 = self.edge_corner.get(&(eo, co)).copied().unwrap_or(0);
        h1.max(h2).max(h3)
    }

    /// Builds directly from already-known maps, skipping the BFS — used to
    /// reconstruct from a serialized file. See `LookupTable::from_depths`
    /// for the same idea on the phase-2 table.
    pub(crate) fn from_maps(
        edge_eslice: PruneMap,
        corner_eslice: PruneMap,
        edge_corner: PruneMap,
    ) -> Self {
        DominoPruneTables {
            edge_eslice,
            corner_eslice,
            edge_corner,
        }
    }

    pub(crate) fn maps(&self) -> (&PruneMap, &PruneMap, &PruneMap) {
        (&self.edge_eslice, &self.corner_eslice, &self.edge_corner)
    }
}

fn phase1_search(
    state: CubeState,
    bound: u8,
    moves_used: u8,
    prev: Option<&Move>,
    table: &[Move; 18],
    prune: &DominoPruneTables,
    path: &mut Vec<u8>,
) -> bool {
    if is_domino_reduced(&state) {
        return true;
    }
    if moves_used + prune.heuristic(&state) > bound {
        return false;
    }
    for mv in table {
        if !allowed_after(mv, prev) {
            continue;
        }
        path.push(mv.index);
        if phase1_search(
            make_move(mv, state),
            bound,
            moves_used + 1,
            Some(mv),
            table,
            prune,
            path,
        ) {
            return true;
        }
        path.pop();
    }
    false
}

/// IDA*: try successively larger move budgets until phase 1's reduction goal
/// is reachable within one. The prune tables make each attempt cheap to
/// reject once it can't possibly reach the goal in time, rather than
/// exploring the full pruned tree at every bound.
pub fn solve_phase1(state: CubeState, prune: &DominoPruneTables, max_bound: u8) -> Option<Vec<u8>> {
    if is_domino_reduced(&state) {
        return Some(Vec::new());
    }
    let table = moves();
    for bound in 1..=max_bound {
        let mut path = Vec::new();
        if phase1_search(state, bound, 0, None, table, prune, &mut path) {
            return Some(path);
        }
    }
    None
}

/// Kociemba-style two-phase solver: reduce to the domino subgroup G1, then
/// solve exactly within it. Phase 2 is the same forward-search-meets-lookup
/// technique `SandwichSolver` and CFOP's endgame use, restricted to the 10
/// domino moves — reusing `sandwich::search` rather than a third copy of it.
pub struct DominoSolver<'a> {
    pub prune: &'a DominoPruneTables,
    pub phase2_lookup: &'a LookupTable,
    pub phase1_max_bound: u8,
    pub phase2_forward_depth: u8,
}

impl<'a> DominoSolver<'a> {
    /// `phase2_lookup` should be built to depth >= 9 (`build_with_moves(9,
    /// domino_moves())`) — measured empirically: at depth 6 + forward depth
    /// 4 (reach 10), phase 2 failed on 9 of 9 real scrambles that phase 1
    /// reduced just fine; depth 9 + forward depth 6 (reach 15) solved all 9.
    /// G1's diameter is evidently larger than a shallow reach covers, even
    /// though phase 1 itself only ever needed 8-10 moves for those same
    /// scrambles.
    pub fn new(prune: &'a DominoPruneTables, phase2_lookup: &'a LookupTable) -> Self {
        DominoSolver {
            prune,
            phase2_lookup,
            phase1_max_bound: 12,
            phase2_forward_depth: 6,
        }
    }

    fn solve_phase2(&self, state: CubeState) -> Option<Vec<u8>> {
        solve_phase2(state, self.phase2_lookup, self.phase2_forward_depth, None)
    }
}

impl Solver for DominoSolver<'_> {
    fn solve(&mut self, state: CubeState) -> Option<Vec<u8>> {
        let phase1 = solve_phase1(state, self.prune, self.phase1_max_bound)?;

        let table = moves();
        let mut reduced_state = state;
        for &index in &phase1 {
            reduced_state = make_move(&table[index as usize], reduced_state);
        }
        debug_assert!(is_domino_reduced(&reduced_state));

        let phase2 = self.solve_phase2(reduced_state)?;

        let mut solution = phase1;
        solution.extend(phase2);
        Some(solution)
    }
}

/// Solves within G1 from an already-reduced `state`: forward search meets a
/// backward lookup table, exactly as `SandwichSolver` and CFOP's endgame do,
/// restricted to the 10 domino moves. A free function (not a method) so the
/// multi-solution search below can call it once per phase-1 candidate
/// without needing a `DominoSolver` to hang it off of.
fn solve_phase2(
    state: CubeState,
    lookup: &LookupTable,
    forward_depth: u8,
    ceiling: Option<u8>,
) -> Option<Vec<u8>> {
    let domino_table = domino_moves();
    let mut best: Option<(u8, Vec<u8>)> = None;
    sandwich::search(
        state,
        forward_depth,
        None,
        &domino_table,
        lookup,
        &mut Vec::new(),
        &mut best,
        ceiling,
    );

    let (_, forward_path) = best?;
    let table = moves();
    let mut end_state = state;
    for &index in &forward_path {
        end_state = make_move(&table[index as usize], end_state);
    }

    let mut solution = forward_path;
    solution.extend(lookup.moves_to_solve(end_state));
    Some(solution)
}

/// Every distinct phase-1 solution up to `bound` moves, capped at `cap`
/// results. Unlike `solve_phase1` (which returns the very first hit), this
/// explores every branch — but never past a state that's already reduced,
/// since G1 only shrinks the useful move set from there, not grows it.
fn enumerate_phase1_solutions(
    state: CubeState,
    prune: &DominoPruneTables,
    bound: u8,
    cap: usize,
) -> Vec<Vec<u8>> {
    if is_domino_reduced(&state) {
        return vec![Vec::new()];
    }

    #[allow(clippy::too_many_arguments)]
    fn recurse(
        state: CubeState,
        bound: u8,
        moves_used: u8,
        prev: Option<&Move>,
        table: &[Move; 18],
        prune: &DominoPruneTables,
        path: &mut Vec<u8>,
        solutions: &mut Vec<Vec<u8>>,
        cap: usize,
    ) {
        if is_domino_reduced(&state) {
            solutions.push(path.clone());
            return;
        }
        if solutions.len() >= cap || moves_used + prune.heuristic(&state) > bound {
            return;
        }
        for mv in table {
            if !allowed_after(mv, prev) {
                continue;
            }
            path.push(mv.index);
            recurse(
                make_move(mv, state),
                bound,
                moves_used + 1,
                Some(mv),
                table,
                prune,
                path,
                solutions,
                cap,
            );
            path.pop();
            if solutions.len() >= cap {
                return;
            }
        }
    }

    let table = moves();
    let mut solutions = Vec::new();
    recurse(
        state,
        bound,
        0,
        None,
        table,
        prune,
        &mut Vec::new(),
        &mut solutions,
        cap,
    );
    solutions
}

/// If phase 1's last move and phase 2's first move share a face, they can be
/// combined into a single turn (or cancel outright), saving a move. Quarter-
/// turn counts are 1/2/3 (see `Move::quarter_turns`); their sum mod 4, if
/// nonzero, names exactly one move on that face.
fn merge_same_face(mut phase1: Vec<u8>, mut phase2: Vec<u8>, table: &[Move; 18]) -> Vec<u8> {
    if let (Some(&last), Some(&first)) = (phase1.last(), phase2.first()) {
        let last_move = &table[last as usize];
        let first_move = &table[first as usize];
        if last_move.face == first_move.face {
            let combined = (last_move.quarter_turns() + first_move.quarter_turns()) % 4;
            phase1.pop();
            phase2.remove(0);
            if combined != 0 {
                let merged = table
                    .iter()
                    .find(|m| m.face == last_move.face && m.quarter_turns() == combined)
                    .expect("every face has a move for each nonzero quarter-turn count")
                    .index;
                phase1.push(merged);
            }
        }
    }
    phase1.extend(phase2);
    phase1
}

/// The full two-phase solver with multi-solution search: rather than commit
/// to the first phase-1 reduction found, this tries many distinct ones (up
/// to `max_phase1_solutions`, at lengths from optimal up to `extra_depth`
/// plies longer) and keeps whichever total — phase 1 plus phase 2, after
/// same-face merging — comes out shortest. The single shortest phase-1
/// solution rarely leads to the shortest *total* solution, since a slightly
/// longer reduction can land somewhere phase 2 finishes in far fewer moves.
pub struct DominoSolverMulti<'a> {
    pub prune: &'a DominoPruneTables,
    pub phase2_lookup: &'a LookupTable,
    pub phase1_max_bound: u8,
    pub phase2_forward_depth: u8,
    pub extra_depth: u8,
    pub max_phase1_solutions: usize,
    /// Stop early once a solution this short or shorter is found.
    pub early_exit_total: u8,
}

impl<'a> DominoSolverMulti<'a> {
    pub fn new(prune: &'a DominoPruneTables, phase2_lookup: &'a LookupTable) -> Self {
        DominoSolverMulti {
            prune,
            phase2_lookup,
            phase1_max_bound: 12,
            phase2_forward_depth: 6,
            extra_depth: 2,
            max_phase1_solutions: 300,
            early_exit_total: 18,
        }
    }
}

impl Solver for DominoSolverMulti<'_> {
    fn solve(&mut self, state: CubeState) -> Option<Vec<u8>> {
        let shortest = solve_phase1(state, self.prune, self.phase1_max_bound)?.len() as u8;
        let search_bound = (shortest + self.extra_depth).min(self.phase1_max_bound);

        let candidates =
            enumerate_phase1_solutions(state, self.prune, search_bound, self.max_phase1_solutions);
        let table = moves();
        let mut best: Option<Vec<u8>> = None;

        for phase1 in candidates {
            if let Some(ref best_solution) = best {
                //even a same-face merge only ever saves one move, so a
                //phase-1 length already at or past the current best minus 1
                //can't possibly produce a shorter total.
                if phase1.len() as u8 + 1 >= best_solution.len() as u8 {
                    continue;
                }
            }

            let mut reduced_state = state;
            for &index in &phase1 {
                reduced_state = make_move(&table[index as usize], reduced_state);
            }

            //A phase-2 total >= best_len - phase1_len + 1 (allowing 1 slack
            //for a possible same-face merge) can't produce a shorter
            //overall solution, so the search doesn't need to fully explore
            //it — this is what makes trying many candidates tractable.
            let ceiling = best
                .as_ref()
                .map(|b| (b.len() as u8).saturating_sub(phase1.len() as u8) + 1);

            let Some(phase2) = solve_phase2(
                reduced_state,
                self.phase2_lookup,
                self.phase2_forward_depth,
                ceiling,
            ) else {
                continue;
            };

            let merged = merge_same_face(phase1, phase2, table);
            let improves = match &best {
                None => true,
                Some(current) => merged.len() < current.len(),
            };
            if improves {
                best = Some(merged);
            }

            if let Some(ref b) = best {
                if b.len() as u8 <= self.early_exit_total {
                    break;
                }
            }
        }

        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cube_core::parse_moves;
    use std::sync::OnceLock;

    /// Building the three prune tables costs real time; every test in this
    /// module needs the same one, so build it once per test binary rather
    /// than once per test.
    fn shared_prune() -> &'static DominoPruneTables {
        static PRUNE: OnceLock<DominoPruneTables> = OnceLock::new();
        PRUNE.get_or_init(DominoPruneTables::build)
    }

    /// The real phase-2 lookup depth `DominoSolver::new` documents as
    /// required (see there for how that was measured); cached for the same
    /// reason as `shared_prune`.
    fn shared_phase2_lookup() -> &'static LookupTable {
        static LOOKUP: OnceLock<LookupTable> = OnceLock::new();
        LOOKUP.get_or_init(|| LookupTable::build_with_moves(9, domino_moves()))
    }

    /// The depth `cube-cli dump-tables` actually ships (see its own doc
    /// comment for why this is shallower than `shared_phase2_lookup`'s
    /// depth 9): sufficient for `DominoSolverMulti`, which the web app uses
    /// exclusively, but not for a single-solution `DominoSolver` at its
    /// default forward depth.
    fn shared_shipped_lookup() -> &'static LookupTable {
        static LOOKUP: OnceLock<LookupTable> = OnceLock::new();
        LOOKUP.get_or_init(|| LookupTable::build_with_moves(7, domino_moves()))
    }

    fn apply(notation: &str) -> CubeState {
        let table = moves();
        let mut state = CubeState::SOLVED;
        for &index in &parse_moves(notation).unwrap() {
            state = make_move(&table[index as usize], state);
        }
        state
    }

    #[test]
    fn solved_state_is_domino_reduced() {
        assert!(is_domino_reduced(&CubeState::SOLVED));
    }

    #[test]
    fn a_scramble_is_not_domino_reduced() {
        assert!(!is_domino_reduced(&apply("R U F")));
    }

    #[test]
    fn domino_moves_alone_stay_domino_reduced() {
        //every generator of G1 must fix the reduction property, or the
        //subgroup isn't actually closed under them.
        for &index in &DOMINO_MOVE_INDICES {
            let table = moves();
            let state = make_move(&table[index as usize], CubeState::SOLVED);
            assert!(is_domino_reduced(&state), "move {index} left G1");
        }
    }

    #[test]
    fn heuristic_is_zero_when_already_reduced() {
        assert_eq!(shared_prune().heuristic(&CubeState::SOLVED), 0);
    }

    #[test]
    fn heuristic_is_admissible_against_known_short_solutions() {
        //A single quarter turn of a non-domino face (R/L/F/B — U and D are
        //themselves in G1, so they don't count) needs exactly 1 move to
        //undo: the move's own inverse. The heuristic must never
        //overestimate, and here it can't underestimate to 0 either (the
        //state genuinely isn't reduced), so this pins it exactly.
        let prune = shared_prune();
        for notation in ["R", "F", "L", "B"] {
            let state = apply(notation);
            assert_eq!(prune.heuristic(&state), 1, "{notation}");
        }
    }

    #[test]
    fn heuristic_never_exceeds_exact_distance_through_depth_four() {
        let prune = shared_prune();
        let lookup = LookupTable::build(4);
        for (state, distance) in lookup.entries() {
            assert!(prune.heuristic(&state) <= distance, "{state:?}");
        }
    }

    #[test]
    fn phase1_reduces_a_short_scramble() {
        let prune = shared_prune();
        let state = apply("R U F");
        let solution = solve_phase1(state, prune, 12).expect("should reduce a short scramble");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(is_domino_reduced(&check));
    }

    #[test]
    fn full_pipeline_solves_a_short_scramble() {
        let mut solver = DominoSolver::new(shared_prune(), shared_phase2_lookup());
        let state = apply("R U F");
        let solution = solver.solve(state).expect("should solve a short scramble");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
    }

    #[test]
    fn full_pipeline_solves_real_scrambles_at_the_documented_depth() {
        //these nine seeds (20-30 move scrambles) all failed with a shallow
        //phase-2 reach (lookup depth 6 + forward depth 4 = 10) even though
        //phase 1 reduced every one of them in 8-10 moves — this is the
        //regression test for that finding, pinned at the depth that fixed
        //it (lookup depth 9 + forward depth 6 = 15).
        let seeds: [u64; 9] = [
            3380776849, 361947764, 3223725655, 2781001427, 1813784697, 806554406, 2629966899,
            3510103874, 2424464043,
        ];
        let table = moves();

        for seed in seeds {
            let (_, state) = cube_core::scramble(cube_core::ScrambleSettings {
                seed,
                move_count_min: 20,
                move_count_max: 30,
            });

            let mut solver = DominoSolver::new(shared_prune(), shared_phase2_lookup());
            let solution = solver
                .solve(state)
                .unwrap_or_else(|| panic!("seed {seed} should solve"));

            let mut check = state;
            for &index in &solution {
                check = make_move(&table[index as usize], check);
            }
            assert!(check.is_solved(), "seed {seed}");
            assert!(
                solution.len() <= 25,
                "seed {seed}: {} moves, expected a domino-ish length",
                solution.len()
            );
        }
    }

    #[test]
    fn multi_solve_works_at_the_shipped_lookup_depth() {
        //check the smaller depth 7 table against the same nine scrambles
        let seeds: [u64; 9] = [
            3380776849, 361947764, 3223725655, 2781001427, 1813784697, 806554406, 2629966899,
            3510103874, 2424464043,
        ];
        let table = moves();

        for seed in seeds {
            let (_, state) = cube_core::scramble(cube_core::ScrambleSettings {
                seed,
                move_count_min: 20,
                move_count_max: 30,
            });

            let mut solver = DominoSolverMulti::new(shared_prune(), shared_shipped_lookup());
            let solution = solver
                .solve(state)
                .unwrap_or_else(|| panic!("seed {seed} should solve"));

            let mut check = state;
            for &index in &solution {
                check = make_move(&table[index as usize], check);
            }
            assert!(check.is_solved(), "seed {seed}");
        }
    }

    #[test]
    fn merge_cancels_opposite_quarter_turns() {
        let table = moves();
        //R (1 quarter turn) then R' (3 quarter turns): sum mod 4 = 0, cancel.
        let merged = merge_same_face(vec![3], vec![4], table);
        assert_eq!(merged, Vec::<u8>::new());
    }

    #[test]
    fn merge_combines_same_face_quarter_turns() {
        let table = moves();
        //R (1 quarter turn) then R (1 quarter turn) again: combine to R2.
        let merged = merge_same_face(vec![3], vec![3], table);
        assert_eq!(merged, vec![5]); // R2 is move index 5
    }

    #[test]
    fn merge_leaves_different_faces_untouched() {
        let table = moves();
        let merged = merge_same_face(vec![3], vec![9], table); // R then U
        assert_eq!(merged, vec![3, 9]);
    }

    #[test]
    fn enumerate_finds_multiple_distinct_solutions() {
        let prune = shared_prune();
        let state = apply("R U F");
        let shortest = solve_phase1(state, prune, 12).unwrap().len() as u8;

        let solutions = enumerate_phase1_solutions(state, prune, shortest + 2, 10_000);
        assert!(!solutions.is_empty());

        let table = moves();
        for solution in &solutions {
            let mut check = state;
            for &index in solution {
                check = make_move(&table[index as usize], check);
            }
            assert!(is_domino_reduced(&check));
        }

        //with slack beyond the optimal depth, there should be more than
        //just the single shortest solution to choose from.
        assert!(solutions.len() > 1);
    }

    #[test]
    fn multi_solve_matches_or_beats_single_solution_length() {
        let single_lookup = shared_phase2_lookup();
        let mut single = DominoSolver::new(shared_prune(), single_lookup);
        let mut multi = DominoSolverMulti::new(shared_prune(), single_lookup);

        let seeds: [u64; 3] = [3380776849, 361947764, 2781001427];
        let table = moves();

        for seed in seeds {
            let (_, state) = cube_core::scramble(cube_core::ScrambleSettings {
                seed,
                move_count_min: 20,
                move_count_max: 30,
            });

            let single_solution = single
                .solve(state)
                .expect("single-solution solve should succeed");
            let multi_solution = multi
                .solve(state)
                .expect("multi-solution solve should succeed");

            let mut check = state;
            for &index in &multi_solution {
                check = make_move(&table[index as usize], check);
            }
            assert!(check.is_solved(), "seed {seed}");
            assert!(
                multi_solution.len() <= single_solution.len(),
                "seed {seed}: multi found {} moves, single found {}",
                multi_solution.len(),
                single_solution.len()
            );
        }
    }
}
