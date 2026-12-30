use crate::lookup::LookupTable;
use crate::pruning::allowed_after;
use crate::sandwich;
use crate::Solver;
use cube_core::{make_move, moves, CubeState, Move};

/// Strict order-of-magnitude score tiers, so a lower stage can never
/// outweigh a higher one no matter how many pieces it involves.
const SCORE_CROSS: i64 = 10_000_000;
const SCORE_CORNER_F2L: i64 = 1_000_000;
const SCORE_EDGE_F2L: i64 = 100_000;
const SCORE_EDGE_OLL: i64 = 10_000;
const SCORE_CORNER_OLL: i64 = 1_000;

/// Piece-slot layout, per the ordering `PhysicalCube::assignIds` produces:
/// edges 0-3 and corners 0-3 are the "first" layer (cross + F2L base),
/// edges 4-7 are the middle layer (the other half of each F2L pair),
/// edges 8-11 and corners 4-7 are the "last" layer (OLL/PLL).
///
/// Plain functions rather than `const` ranges: a `Range` is an `Iterator`
/// whose consuming methods take `&mut self`, and calling one directly on a
/// `const` item auto-refs a throwaway temporary every time (harmless, but
/// clippy rightly flags it as misleading to read).
fn cross_edges() -> std::ops::Range<usize> {
    0..4
}
fn f2l_corners() -> std::ops::Range<usize> {
    0..4
}
fn f2l_edges() -> std::ops::Range<usize> {
    4..8
}
fn oll_edges() -> std::ops::Range<usize> {
    8..12
}
fn oll_corners() -> std::ops::Range<usize> {
    4..8
}

/// A staged evaluator mirroring the human CFOP method: cross, then F2L
/// corners, then F2L edges, then OLL edge orientation, then OLL corner
/// orientation — each stage worth an order of magnitude more than the next,
/// so the search can never trade a full stage away to gain in a lower one.
///
/// Two refinements matter: a middle-layer edge that's in its home slot but
/// flipped is *penalized* (without that, the search parks it there and can't
/// get it unstuck), and OLL corner orientation is only rewarded when the
/// oriented count is 1 or 4 — rewarding 2 or 3 leads into OLL states with no
/// short continuation, where from "exactly 1 oriented" the standard cases
/// are short.
fn cfop_score(state: &CubeState, moves_used: u8) -> i64 {
    let mut score = 0i64;

    for slot in cross_edges() {
        if state.edge(slot) == slot as u64 {
            score += SCORE_CROSS;
        }
    }
    for slot in f2l_corners() {
        if state.corner(slot) == slot as u64 {
            score += SCORE_CORNER_F2L;
        }
    }
    for slot in f2l_edges() {
        if state.edge(slot) == slot as u64 {
            score += SCORE_EDGE_F2L;
        } else if state.edge_id(slot) == slot as u8 {
            score -= SCORE_EDGE_F2L;
        }
    }
    for slot in oll_edges() {
        if state.edge_orientation(slot) == 0 {
            score += SCORE_EDGE_OLL;
        }
    }

    let corner_count_oll = oll_corners()
        .filter(|&slot| state.corner_orientation(slot) == 0)
        .count();
    if corner_count_oll == 1 || corner_count_oll == 4 {
        score += SCORE_CORNER_OLL * corner_count_oll as i64;
    }

    score - moves_used as i64
}

/// Cross, F2L, and OLL all complete: only a (last-layer-only) permutation
/// away from solved. Orientation is checked for the last layer; placement
/// doesn't matter yet, since PLL fixes that.
fn is_oll_solved(state: &CubeState) -> bool {
    cross_edges()
        .chain(f2l_edges())
        .all(|slot| state.edge(slot) == slot as u64)
        && f2l_corners().all(|slot| state.corner(slot) == slot as u64)
        && oll_edges().all(|slot| state.edge_orientation(slot) == 0)
        && oll_corners().all(|slot| state.corner_orientation(slot) == 0)
}

fn search(
    state: CubeState,
    depth_remaining: u8,
    moves_used: u8,
    prev: Option<&Move>,
    table: &[Move; 18],
) -> i64 {
    let mut best = cfop_score(&state, moves_used);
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

/// CFOP's staged evaluator, with a switch to an exact endgame lookup once
/// cross+F2L+OLL are done: at that point at most a PLL algorithm's worth of
/// moves remain, so a precomputed backward-search table can usually finish
/// it outright. The original also drops the last 6 moves (all F/B turns)
/// from the endgame search to roughly triple its throughput; most PLL cases
/// don't need them and the reach lost is made up for by table depth.
pub struct CfopSolver<'a> {
    pub min_depth: u8,
    pub max_depth: u8,
    pub max_total_moves: usize,
    pub endgame_lookup: &'a LookupTable,
    pub endgame_forward_depth: u8,
}

impl<'a> CfopSolver<'a> {
    pub fn new(endgame_lookup: &'a LookupTable) -> Self {
        CfopSolver {
            min_depth: 6,
            max_depth: 8,
            max_total_moves: 200,
            endgame_lookup,
            endgame_forward_depth: 4,
        }
    }

    fn solve_endgame(&self, state: CubeState) -> Option<Vec<u8>> {
        let table = moves();
        let endgame_moves = &table[0..12]; // L, R, D, U only — no F/B.

        let mut best: Option<(u8, Vec<u8>)> = None;
        sandwich::search(
            state,
            self.endgame_forward_depth,
            None,
            endgame_moves,
            self.endgame_lookup,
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
        solution.extend(self.endgame_lookup.moves_to_solve(end_state));
        Some(solution)
    }
}

impl Solver for CfopSolver<'_> {
    fn solve(&mut self, mut state: CubeState) -> Option<Vec<u8>> {
        let table = moves();
        let mut solution = Vec::new();

        while !is_oll_solved(&state) {
            if solution.len() >= self.max_total_moves {
                return None;
            }

            let root_score = cfop_score(&state, 0);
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

        let finishing = self.solve_endgame(state)?;
        solution.extend(finishing);
        Some(solution)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cube_core::parse_moves;

    fn apply(notation: &str) -> CubeState {
        let table = moves();
        let mut state = CubeState::SOLVED;
        for &index in &parse_moves(notation).unwrap() {
            state = make_move(&table[index as usize], state);
        }
        state
    }

    /// A state with cross+F2L+OLL solved but PLL still needed: swap two
    /// last-layer edges (slots 8, 9) and two last-layer corners (slots 4, 5)
    /// directly, by bit manipulation rather than via a real move sequence.
    ///
    /// A sourced PLL algorithm (e.g. a textbook T-perm) won't do here: those
    /// are written assuming the *last* layer being solved is U, but in this
    /// engine's slot ordering U is the *first* layer (edges/corners 0-3) —
    /// running one would disturb cross/F2L, not the last layer. Swapping two
    /// slot pairs directly sidesteps the convention entirely: each swap is a
    /// transposition (an odd permutation) on its piece type, so the two
    /// together preserve the even overall permutation parity every reachable
    /// cube state has, and orientation is untouched since only slot contents
    /// move, not their orientation bits.
    fn swap_last_layer_pair() -> CubeState {
        use cube_core::{BITS_PER_ENTRY, ENTRY_MASK};

        fn swap_slots(packed: u64, a: usize, b: usize) -> u64 {
            let shift_a = a as u32 * BITS_PER_ENTRY;
            let shift_b = b as u32 * BITS_PER_ENTRY;
            let entry_a = (packed >> shift_a) & ENTRY_MASK;
            let entry_b = (packed >> shift_b) & ENTRY_MASK;
            let cleared = packed & !((ENTRY_MASK << shift_a) | (ENTRY_MASK << shift_b));
            cleared | (entry_b << shift_a) | (entry_a << shift_b)
        }

        CubeState::new(
            swap_slots(CubeState::SOLVED.edges, 8, 9),
            swap_slots(CubeState::SOLVED.corners, 4, 5),
        )
    }

    #[test]
    fn solved_state_is_oll_solved() {
        assert!(is_oll_solved(&CubeState::SOLVED));
    }

    #[test]
    fn a_scramble_is_not_oll_solved() {
        assert!(!is_oll_solved(&apply("R U F")));
    }

    #[test]
    fn a_pure_pll_state_is_oll_solved_but_not_solved() {
        let state = swap_last_layer_pair();
        assert!(!state.is_solved());
        assert!(is_oll_solved(&state));
    }

    #[test]
    fn cfop_score_is_maximal_when_solved() {
        let solved_score = cfop_score(&CubeState::SOLVED, 0);
        let scrambled_score = cfop_score(&apply("R U F"), 0);
        assert!(solved_score > scrambled_score);
    }

    #[test]
    fn endgame_alone_finishes_a_pure_pll_state() {
        let lookup = LookupTable::build(6);
        let state = swap_last_layer_pair();

        let solver = CfopSolver {
            min_depth: 6,
            max_depth: 8,
            max_total_moves: 200,
            endgame_lookup: &lookup,
            endgame_forward_depth: 4,
        };
        let solution = solver
            .solve_endgame(state)
            .expect("T-perm should be within reach");

        let table = moves();
        let mut check = state;
        for &index in &solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
    }

    #[test]
    fn full_pipeline_solves_a_six_move_scramble_at_realistic_depth() {
        //min_depth must cover the true remaining distance to avoid the same
        //premature-commitment plateau GreedySolver hits at shallow depths —
        //see GreedySolver's equivalent test for the full explanation.
        let lookup = LookupTable::build(6);
        let state = apply("B' R F U2 F2 L'");

        let mut solver = CfopSolver {
            min_depth: 6,
            max_depth: 6,
            max_total_moves: 30,
            endgame_lookup: &lookup,
            endgame_forward_depth: 4,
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
    fn full_pipeline_solves_a_short_scramble() {
        //a short scramble is enough to check the switch to the endgame
        let lookup = LookupTable::build(5);
        let state = apply("R U F");

        let mut solver = CfopSolver {
            min_depth: 3,
            max_depth: 5,
            max_total_moves: 60,
            endgame_lookup: &lookup,
            endgame_forward_depth: 4,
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
        let lookup = LookupTable::build(0);
        let mut solver = CfopSolver::new(&lookup);
        solver.min_depth = 0;
        solver.max_depth = 0;
        let state = make_move(&moves()[3], CubeState::SOLVED);
        assert_eq!(solver.solve(state), None);
    }
}
