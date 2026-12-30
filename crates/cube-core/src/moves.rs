use crate::state::{CubeState, BITS_PER_ENTRY, CORNER_COUNT, EDGE_COUNT, ENTRY_MASK};

/// Bit 4 of every edge slot: the single orientation (flip) bit.
pub const EDGE_ORIENTATION_MASK: u64 = repeat(0b1_0000, EDGE_COUNT as u64);
/// Bits 3-4 of every corner slot: the two orientation (twist) bits.
pub const CORNER_ORIENTATION_MASK: u64 = repeat(0b11_000, CORNER_COUNT as u64);

const fn repeat(pattern: u64, count: u64) -> u64 {
    let mut packed = 0;
    let mut i = 0;
    while i < count {
        packed |= pattern << (i as u32 * BITS_PER_ENTRY);
        i += 1;
    }
    packed
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TurnType {
    Clockwise,
    CounterClockwise,
    Half,
}

/// How a face turn transforms the 3-state corner twist.
///
/// A quarter turn permutes the twist values; which permutation depends only on
/// the axis of the face. Half turns leave the twist alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CornerReorient {
    /// U / D: 0 -> 0, 1 -> 2, 2 -> 1
    UpDown,
    /// L / R: 0 -> 1, 1 -> 0, 2 -> 2
    LeftRight,
    /// F / B: 0 -> 2, 1 -> 1, 2 -> 0
    FrontBack,
    /// Half turns
    None,
}

/// A face turn, precompiled into masked bit-rotations.
///
/// Four pieces move, each by a different distance, so four
/// `(mask, rotate-left)` pairs are needed. The rotation is a *rotate*, not a
/// shift, so a piece travelling from the top slot back to slot 0 wraps
/// correctly.
#[derive(Clone, Copy)]
pub struct BitShift {
    pub masks: [u64; 4],
    pub rots: [u32; 4],
    /// `!(masks[0] | masks[1] | masks[2] | masks[3])` — the slots left alone.
    pub clear: u64,
}

impl BitShift {
    pub(crate) const fn new(entries: [(u64, u32); 4]) -> Self {
        let masks = [entries[0].0, entries[1].0, entries[2].0, entries[3].0];
        let rots = [entries[0].1, entries[1].1, entries[2].1, entries[3].1];
        let clear = !(masks[0] | masks[1] | masks[2] | masks[3]);
        BitShift { masks, rots, clear }
    }

    #[inline(always)]
    pub fn apply(&self, state: u64) -> u64 {
        (state & self.clear)
            | (state.rotate_left(self.rots[0]) & self.masks[0])
            | (state.rotate_left(self.rots[1]) & self.masks[1])
            | (state.rotate_left(self.rots[2]) & self.masks[2])
            | (state.rotate_left(self.rots[3]) & self.masks[3])
    }
}

#[derive(Clone, Copy)]
pub struct Move {
    pub edge_shift: BitShift,
    pub corner_shift: BitShift,
    /// XOR mask that flips the orientation bit of the four moved edges.
    /// Non-zero only for F and B quarter turns.
    pub edge_flip_mask: u64,
    pub corner_reorient: CornerReorient,
    pub index: u8,
    pub face: u8,
    pub opposite_face: u8,
}

impl Move {
    #[inline]
    pub const fn turn_type(&self) -> TurnType {
        match self.index % 3 {
            0 => TurnType::Clockwise,
            1 => TurnType::CounterClockwise,
            _ => TurnType::Half,
        }
    }

    #[inline]
    pub const fn is_half_turn(&self) -> bool {
        self.index % 3 == 2
    }

    /// Index of the move that undoes this one.
    #[inline]
    pub const fn inverse_index(&self) -> u8 {
        match self.index % 3 {
            0 => self.index + 1,
            1 => self.index - 1,
            _ => self.index,
        }
    }

    /// Number of clockwise quarter turns this move represents (1, 2, or 3).
    #[inline]
    pub const fn quarter_turns(&self) -> u8 {
        match self.index % 3 {
            0 => 1,
            1 => 3,
            _ => 2,
        }
    }
}

/// Apply a face turn to a packed state.
#[inline(always)]
pub fn make_move(mv: &Move, state: CubeState) -> CubeState {
    let edges = mv.edge_shift.apply(state.edges ^ mv.edge_flip_mask);
    let corners = mv.corner_shift.apply(state.corners);

    //permute the corner twists. The shifts below can push bits out of the
    //orientation fields; `apply_mask` discards those, and also restricts the
    //update to the four slots this move actually touched.
    let twists = corners & CORNER_ORIENTATION_MASK;
    let twists = match mv.corner_reorient {
        CornerReorient::UpDown => (twists << 1) | (twists >> 1),
        CornerReorient::LeftRight => twists ^ ((!twists & CORNER_ORIENTATION_MASK) >> 1),
        CornerReorient::FrontBack => twists ^ ((!twists & CORNER_ORIENTATION_MASK) << 1),
        CornerReorient::None => twists,
    };

    let apply_mask = !mv.corner_shift.clear & CORNER_ORIENTATION_MASK;
    let corners = (corners & !apply_mask) | (twists & apply_mask);

    CubeState { edges, corners }
}

/// Mask and rotate amount that carry the piece in slot `src` to slot `dst`.
pub(crate) const fn bit_shift_entry(src: usize, dst: usize) -> (u64, u32) {
    let mask = ENTRY_MASK << (dst as u32 * BITS_PER_ENTRY);
    let shift = (dst as i32 - src as i32) * BITS_PER_ENTRY as i32;
    let shift = if shift < 0 { shift + 64 } else { shift };
    (mask, shift as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_masks() {
        assert_eq!(
            EDGE_ORIENTATION_MASK,
            0b_10000_10000_10000_10000_10000_10000_10000_10000_10000_10000_10000_10000
        );
        assert_eq!(
            CORNER_ORIENTATION_MASK,
            0b_11000_11000_11000_11000_11000_11000_11000_11000
        );
    }

    #[test]
    fn corner_twist_permutations() {
        //exercise the branchless twist transforms on a single slot.
        let twist = |o: u64, case: CornerReorient| -> u64 {
            let packed = o << 3;
            let t = packed & CORNER_ORIENTATION_MASK;
            let t = match case {
                CornerReorient::UpDown => (t << 1) | (t >> 1),
                CornerReorient::LeftRight => t ^ ((!t & CORNER_ORIENTATION_MASK) >> 1),
                CornerReorient::FrontBack => t ^ ((!t & CORNER_ORIENTATION_MASK) << 1),
                CornerReorient::None => t,
            };
            ((t & 0b11_000) >> 3) & 0b11
        };

        for (case, expected) in [
            (CornerReorient::UpDown, [0, 2, 1]),
            (CornerReorient::LeftRight, [1, 0, 2]),
            (CornerReorient::FrontBack, [2, 1, 0]),
            (CornerReorient::None, [0, 1, 2]),
        ] {
            for o in 0..3u64 {
                assert_eq!(
                    twist(o, case),
                    expected[o as usize],
                    "{case:?} on twist {o}"
                );
            }
        }
    }

    #[test]
    fn bit_shift_entry_wraps() {
        //slot 11 -> slot 0 must rotate, not shift off the end.
        let (mask, rot) = bit_shift_entry(11, 0);
        assert_eq!(mask, ENTRY_MASK);
        assert_eq!(rot, 64 - 55);
    }
}
