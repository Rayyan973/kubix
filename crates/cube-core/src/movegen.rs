//! Compiles the 18 face turns from Sebastian Lague's hand-authored move table.

use crate::moves::{bit_shift_entry, BitShift, CornerReorient, Move, EDGE_ORIENTATION_MASK};

pub const MOVE_COUNT: usize = 18;

/// Move notation, indexed by move index.
///
/// The grouping falls out of `PhysicalCube.CreateTurnInfoFromMoveIndex`:
/// axis = `index / 6` (x, y, z), sign = `((index / 3) & 1) * 2 - 1`,
/// turn type = `index % 3` (clockwise, counter-clockwise, half).
pub const MOVE_NAMES: [&str; MOVE_COUNT] = [
    "L", "L'", "L2", // -x
    "R", "R'", "R2", // +x
    "D", "D'", "D2", // -y
    "U", "U'", "U2", // +y
    "F", "F'", "F2", // -z
    "B", "B'", "B2", // +z
];

/// For each move: 8 ints of edge `(src, dst)` pairs, then 8 of corner pairs.
#[rustfmt::skip]
const MOVE_MAP: [usize; MOVE_COUNT * 16] = [
    1, 4, 4, 9, 5, 1, 9, 5,   0, 4, 1, 0, 4, 5, 5, 1,   // L
    1, 5, 4, 1, 5, 9, 9, 4,   0, 1, 1, 5, 4, 0, 5, 4,   // L'
    1, 9, 4, 5, 5, 4, 9, 1,   0, 5, 1, 4, 4, 1, 5, 0,   // L2
    3, 6, 6, 11, 7, 3, 11, 7, 2, 6, 3, 2, 6, 7, 7, 3,   // R
    3, 7, 6, 3, 7, 11, 11, 6, 2, 3, 3, 7, 6, 2, 7, 6,   // R'
    3, 11, 6, 7, 7, 6, 11, 3, 2, 7, 3, 6, 6, 3, 7, 2,   // R2
    8, 11, 9, 8, 10, 9, 11, 10, 4, 7, 5, 4, 6, 5, 7, 6, // D
    8, 9, 9, 10, 10, 11, 11, 8, 4, 5, 5, 6, 6, 7, 7, 4, // D'
    8, 10, 9, 11, 10, 8, 11, 9, 4, 6, 5, 7, 6, 4, 7, 5, // D2
    0, 1, 1, 2, 2, 3, 3, 0,   0, 1, 1, 2, 2, 3, 3, 0,   // U
    0, 3, 1, 0, 2, 1, 3, 2,   0, 3, 1, 0, 2, 1, 3, 2,   // U'
    0, 2, 1, 3, 2, 0, 3, 1,   0, 2, 1, 3, 2, 0, 3, 1,   // U2
    0, 7, 4, 0, 7, 8, 8, 4,   0, 3, 3, 7, 4, 0, 7, 4,   // F
    0, 4, 4, 8, 7, 0, 8, 7,   0, 4, 3, 0, 4, 7, 7, 3,   // F'
    0, 8, 4, 7, 7, 4, 8, 0,   0, 7, 3, 4, 4, 3, 7, 0,   // F2
    2, 5, 5, 10, 6, 2, 10, 6, 1, 5, 2, 1, 5, 6, 6, 2,   // B
    2, 6, 5, 2, 6, 10, 10, 5, 1, 2, 2, 6, 5, 1, 6, 5,   // B'
    2, 10, 5, 6, 6, 5, 10, 2, 1, 6, 2, 5, 5, 2, 6, 1,   // B2
];

/// 1 where the move flips edge orientation: the F and B quarter turns only.
#[rustfmt::skip]
const EDGE_FLIP_MAP: [u64; MOVE_COUNT] = [
    0, 0, 0,  0, 0, 0,  0, 0, 0,  0, 0, 0,  1, 1, 0,  1, 1, 0,
];

#[rustfmt::skip]
const CORNER_REORIENT_MAP: [CornerReorient; MOVE_COUNT] = {
    use CornerReorient::{FrontBack as FB, LeftRight as LR, None as NA, UpDown as UD};
    [
        LR, LR, NA,  LR, LR, NA,  UD, UD, NA,  UD, UD, NA,  FB, FB, NA,  FB, FB, NA,
    ]
};

#[rustfmt::skip]
const FACE_MAP: [u8; MOVE_COUNT] = [
    4, 4, 4,  5, 5, 5,  1, 1, 1,  0, 0, 0,  2, 2, 2,  3, 3, 3,
];

#[rustfmt::skip]
const OPPOSITE_FACE_MAP: [u8; MOVE_COUNT] = [
    5, 5, 5,  4, 4, 4,  0, 0, 0,  1, 1, 1,  3, 3, 3,  2, 2, 2,
];

const fn build_shift(base: usize) -> BitShift {
    BitShift::new([
        bit_shift_entry(MOVE_MAP[base], MOVE_MAP[base + 1]),
        bit_shift_entry(MOVE_MAP[base + 2], MOVE_MAP[base + 3]),
        bit_shift_entry(MOVE_MAP[base + 4], MOVE_MAP[base + 5]),
        bit_shift_entry(MOVE_MAP[base + 6], MOVE_MAP[base + 7]),
    ])
}

const fn build_move(index: usize) -> Move {
    let edge_shift = build_shift(index * 16);
    let corner_shift = build_shift(index * 16 + 8);

    //flip only the four edges this move actually moves.
    let edge_flip_mask = (EDGE_ORIENTATION_MASK & !edge_shift.clear) * EDGE_FLIP_MAP[index];

    Move {
        edge_shift,
        corner_shift,
        edge_flip_mask,
        corner_reorient: CORNER_REORIENT_MAP[index],
        index: index as u8,
        face: FACE_MAP[index],
        opposite_face: OPPOSITE_FACE_MAP[index],
    }
}

const fn build_moves() -> [Move; MOVE_COUNT] {
    let mut out = [build_move(0); MOVE_COUNT];
    let mut i = 1;
    while i < MOVE_COUNT {
        out[i] = build_move(i);
        i += 1;
    }
    out
}

static MOVES: [Move; MOVE_COUNT] = build_moves();

/// The 18 face turns, indexed by move index.
#[inline]
pub fn moves() -> &'static [Move; MOVE_COUNT] {
    &MOVES
}

/// Rotation axis of a move, as a signed unit vector.
///
/// Mirrors `PhysicalCube.CreateTurnInfoFromMoveIndex`, and is the bridge
/// between a move index and the geometry the renderer has to rotate:
/// axis = `index / 6` (x, y, z) and sign = `((index / 3) & 1) * 2 - 1`.
pub const fn move_axis(index: u8) -> [i8; 3] {
    let axis_index = index / 6;
    let sign = ((index as i8 / 3) & 1) * 2 - 1;
    [
        if axis_index == 0 { sign } else { 0 },
        if axis_index == 1 { sign } else { 0 },
        if axis_index == 2 { sign } else { 0 },
    ]
}

/// Parse standard notation, e.g. `"R U R' U'"`. Returns `None` on a bad token.
pub fn parse_moves(notation: &str) -> Option<Vec<u8>> {
    notation
        .split_whitespace()
        .map(|token| {
            MOVE_NAMES
                .iter()
                .position(|name| *name == token)
                .map(|i| i as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::{make_move, TurnType};
    use crate::state::{CubeState, CORNER_COUNT, EDGE_COUNT};
    use std::collections::HashSet;

    fn apply(state: CubeState, notation: &str) -> CubeState {
        parse_moves(notation)
            .expect("valid notation")
            .iter()
            .fold(state, |s, &i| make_move(&moves()[i as usize], s))
    }

    #[test]
    fn move_axes_are_face_aligned_and_paired() {
        //L/R on x, D/U on y, F/B on z — the layout the renderer depends on.
        assert_eq!(move_axis(0), [-1, 0, 0]); // L
        assert_eq!(move_axis(3), [1, 0, 0]); // R
        assert_eq!(move_axis(6), [0, -1, 0]); // D
        assert_eq!(move_axis(9), [0, 1, 0]); // U
        assert_eq!(move_axis(12), [0, 0, -1]); // F
        assert_eq!(move_axis(15), [0, 0, 1]); // B

        for mv in moves() {
            let axis = move_axis(mv.index);
            //all three turns of a face share an axis.
            let face_base = (mv.index / 3) * 3;
            assert_eq!(axis, move_axis(face_base));
            //exactly one non-zero component, of unit length.
            assert_eq!(axis.iter().filter(|c| **c != 0).count(), 1);
            //opposite faces have negated axes.
            let opposite = moves().iter().find(|m| m.face == mv.opposite_face).unwrap();
            let opposite_axis = move_axis(opposite.index);
            assert_eq!(
                [-axis[0], -axis[1], -axis[2]],
                opposite_axis,
                "{} vs {}",
                MOVE_NAMES[mv.index as usize],
                MOVE_NAMES[opposite.index as usize]
            );
        }
    }

    #[test]
    fn notation_round_trips() {
        assert_eq!(parse_moves("R U R' U'"), Some(vec![3, 9, 4, 10]));
        assert_eq!(parse_moves("L2 F2"), Some(vec![2, 14]));
        assert!(parse_moves("R3").is_none());
    }

    #[test]
    fn quarter_turn_has_order_four() {
        for mv in moves() {
            if mv.is_half_turn() {
                continue;
            }
            let mut state = CubeState::SOLVED;
            for _ in 0..4 {
                state = make_move(mv, state);
            }
            assert!(
                state.is_solved(),
                "{} applied 4x is not identity",
                MOVE_NAMES[mv.index as usize]
            );
        }
    }

    #[test]
    fn half_turn_has_order_two() {
        for mv in moves().iter().filter(|m| m.is_half_turn()) {
            let state = make_move(mv, make_move(mv, CubeState::SOLVED));
            assert!(
                state.is_solved(),
                "{} applied 2x is not identity",
                MOVE_NAMES[mv.index as usize]
            );
        }
    }

    #[test]
    fn half_turn_equals_two_quarter_turns() {
        for face_base in (0..MOVE_COUNT).step_by(3) {
            let cw = &moves()[face_base];
            let half = &moves()[face_base + 2];
            let twice = make_move(cw, make_move(cw, CubeState::SOLVED));
            assert_eq!(
                twice,
                make_move(half, CubeState::SOLVED),
                "{}{} != {}",
                MOVE_NAMES[face_base],
                MOVE_NAMES[face_base],
                MOVE_NAMES[face_base + 2]
            );
        }
    }

    #[test]
    fn prime_undoes_clockwise() {
        for mv in moves() {
            let inverse = &moves()[mv.inverse_index() as usize];
            let state = make_move(inverse, make_move(mv, CubeState::SOLVED));
            assert!(
                state.is_solved(),
                "{} then its inverse is not identity",
                MOVE_NAMES[mv.index as usize]
            );
        }
    }

    #[test]
    fn sexy_move_has_order_six() {
        //(R U R' U') x 6 returns a solved cube — the classic sanity check.
        let mut state = CubeState::SOLVED;
        for i in 1..=6 {
            state = apply(state, "R U R' U'");
            assert_eq!(state.is_solved(), i == 6, "after {i} repetitions");
        }
    }

    #[test]
    fn sune_has_order_six() {
        let mut state = CubeState::SOLVED;
        for i in 1..=6 {
            state = apply(state, "R U R' U R U2 R'");
            assert_eq!(state.is_solved(), i == 6, "after {i} repetitions");
        }
    }

    #[test]
    fn opposite_faces_commute() {
        //U and D touch disjoint pieces, so their order cannot matter. This is
        //the assumption behind the canonical-ordering search prune.
        for mv in moves() {
            let opposite: Vec<&Move> = moves()
                .iter()
                .filter(|m| m.face == mv.opposite_face)
                .collect();
            for other in opposite {
                let a = make_move(other, make_move(mv, CubeState::SOLVED));
                let b = make_move(mv, make_move(other, CubeState::SOLVED));
                assert_eq!(
                    a, b,
                    "{} and {} do not commute",
                    MOVE_NAMES[mv.index as usize], MOVE_NAMES[other.index as usize]
                );
            }
        }
    }

    #[test]
    fn faces_are_paired_consistently() {
        for mv in moves() {
            assert_ne!(mv.face, mv.opposite_face);
            let back = moves().iter().find(|m| m.face == mv.opposite_face).unwrap();
            assert_eq!(back.opposite_face, mv.face);
        }
        //six distinct faces, three moves each.
        for face in 0..6u8 {
            assert_eq!(moves().iter().filter(|m| m.face == face).count(), 3);
        }
    }

    #[test]
    fn turn_types_follow_index_mod_three() {
        for (i, mv) in moves().iter().enumerate() {
            let expected = match i % 3 {
                0 => TurnType::Clockwise,
                1 => TurnType::CounterClockwise,
                _ => TurnType::Half,
            };
            assert_eq!(mv.turn_type(), expected);
        }
    }

    /// Every reachable state must be a permutation of the pieces with legal
    /// orientation values. These invariants catch essentially any transcription
    /// error in `MOVE_MAP`.
    ///
    /// Note there is deliberately no "corner twists sum to 0 mod 3" check. That
    /// invariant belongs to the usual convention where the twist counts an
    /// offset from the U/D facing. Lague's field instead records *which axis*
    /// the corner's reference sticker currently points along (0 = y, 1 = z,
    /// 2 = x) — which is why the three transforms in `CornerReorient` are
    /// transpositions rather than rotations. Under that convention the sum is
    /// not conserved.
    fn assert_valid(state: CubeState, context: &str) {
        let mut edge_seen = [false; EDGE_COUNT];
        let mut edge_flips = 0u32;
        for slot in 0..EDGE_COUNT {
            let id = state.edge_id(slot) as usize;
            assert!(id < EDGE_COUNT, "{context}: edge id {id} out of range");
            assert!(!edge_seen[id], "{context}: edge {id} appears twice");
            edge_seen[id] = true;
            edge_flips += state.edge_orientation(slot) as u32;
        }
        //each F/B quarter turn flips exactly four edges, so flip parity is even.
        assert_eq!(edge_flips % 2, 0, "{context}: edge flip parity is odd");

        let mut corner_seen = [false; CORNER_COUNT];
        for slot in 0..CORNER_COUNT {
            let id = state.corner_id(slot) as usize;
            assert!(id < CORNER_COUNT, "{context}: corner id {id} out of range");
            assert!(!corner_seen[id], "{context}: corner {id} appears twice");
            corner_seen[id] = true;
            let twist = state.corner_orientation(slot);
            assert!(
                twist < 3,
                "{context}: corner twist {twist} is not 0, 1 or 2"
            );
        }
    }

    #[test]
    fn single_moves_preserve_invariants() {
        for mv in moves() {
            let state = make_move(mv, CubeState::SOLVED);
            assert_valid(state, MOVE_NAMES[mv.index as usize]);
        }
    }

    #[test]
    fn random_walks_preserve_invariants() {
        let mut rng = crate::scramble::Rng::new(0xC0FFEE);
        for run in 0..200 {
            let mut state = CubeState::SOLVED;
            for step in 0..60 {
                let mv = &moves()[rng.below(MOVE_COUNT as u32) as usize];
                state = make_move(mv, state);
                assert_valid(state, &format!("run {run} step {step}"));
            }
        }
    }

    /// Order of a sequence: how many repetitions return the cube to solved.
    fn order_of(notation: &str) -> u32 {
        let mut state = CubeState::SOLVED;
        for repetitions in 1..=2000u32 {
            state = apply(state, notation);
            if state.is_solved() {
                return repetitions;
            }
        }
        panic!("{notation} did not return to solved within 2000 repetitions");
    }

    #[test]
    fn known_sequence_orders() {
        //textbook values for the cube group. Getting all of these right is a
        //far stronger check on the move table than any local invariant.
        assert_eq!(order_of("R U"), 105);
        assert_eq!(order_of("R U R' U'"), 6);
        assert_eq!(order_of("R U R' U R U2 R'"), 6); // sune
        assert_eq!(order_of("R"), 4);
        assert_eq!(order_of("R U2 D' B D'"), 1260); // the classic maximal order
        assert_eq!(order_of("F2 R2"), 6);
        assert_eq!(order_of("R2 U2"), 6);
        //A conjugate has the same order as what it conjugates: U2 has order 2.
        assert_eq!(order_of("R L U2 R' L'"), 2);
    }

    #[test]
    fn superflip_is_an_involution() {
        //the superflip flips all 12 edges in place and leaves corners alone,
        //so applying it twice must solve the cube. It is the sequence that
        //exercises edge orientation hardest.
        const SUPERFLIP: &str = "U R2 F B R B2 R U2 L B2 R U' D' R2 F R' L B2 U2 F2";
        let once = apply(CubeState::SOLVED, SUPERFLIP);
        assert!(!once.is_solved());

        //all corners home and untwisted; all edges home but flipped.
        assert_eq!(once.corners, CubeState::SOLVED_CORNERS);
        for slot in 0..EDGE_COUNT {
            assert_eq!(once.edge_id(slot), slot as u8, "edge {slot} moved");
            assert_eq!(once.edge_orientation(slot), 1, "edge {slot} not flipped");
        }

        assert!(apply(once, SUPERFLIP).is_solved());
    }

    #[test]
    fn position_counts_by_depth_match_known_values() {
        //number of distinct positions reachable in exactly n face turns.
        //published values for the quarter+half turn metric: this simultaneously
        //validates the move engine, the uniqueness of the packed encoding, and
        //its Hash/Eq implementation.
        const EXPECTED: [usize; 6] = [1, 18, 243, 3240, 43_239, 574_908];

        let mut seen: HashSet<CubeState> = HashSet::new();
        let mut frontier = vec![CubeState::SOLVED];
        seen.insert(CubeState::SOLVED);
        assert_eq!(frontier.len(), EXPECTED[0]);

        for (depth, &expected) in EXPECTED.iter().enumerate().skip(1) {
            let mut next = Vec::new();
            for &state in &frontier {
                for mv in moves() {
                    let child = make_move(mv, state);
                    if seen.insert(child) {
                        next.push(child);
                    }
                }
            }
            assert_eq!(next.len(), expected, "positions at depth {depth}");
            frontier = next;
        }
    }

    #[test]
    fn random_sequence_then_inverse_returns_to_solved() {
        let mut rng = crate::scramble::Rng::new(1234);
        for _ in 0..200 {
            let sequence: Vec<u8> = (0..80)
                .map(|_| rng.below(MOVE_COUNT as u32) as u8)
                .collect();
            let mut state = CubeState::SOLVED;
            for &i in &sequence {
                state = make_move(&moves()[i as usize], state);
            }
            for &i in sequence.iter().rev() {
                state = make_move(
                    &moves()[moves()[i as usize].inverse_index() as usize],
                    state,
                );
            }
            assert!(state.is_solved());
        }
    }
}
