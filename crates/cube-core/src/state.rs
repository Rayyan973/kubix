use core::fmt;

/// Bits per piece slot in the packed state.
pub const BITS_PER_ENTRY: u32 = 5;
/// Mask for a single slot.
pub const ENTRY_MASK: u64 = (1 << BITS_PER_ENTRY) - 1;

pub const EDGE_COUNT: usize = 12;
pub const CORNER_COUNT: usize = 8;

/// Identity permutation: slot `i` holds piece `i`, orientation zero.
const fn solved(count: u64) -> u64 {
    let mut packed = 0;
    let mut i = 0;
    while i < count {
        packed |= i << (i as u32 * BITS_PER_ENTRY);
        i += 1;
    }
    packed
}

/// The whole cube, in 16 bytes.
///
/// * `edges`   — 12 slots x 5 bits, each `O EEEE` (1 orientation bit, 4-bit edge id)
/// * `corners` —  8 slots x 5 bits, each `OO CCC` (2 orientation bits, 3-bit corner id)
///
/// The index of a slot is *where* on the cube it is; the value stored there is
/// *which piece* currently sits in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CubeState {
    pub edges: u64,
    pub corners: u64,
}

impl CubeState {
    pub const SOLVED_EDGES: u64 = solved(EDGE_COUNT as u64);
    pub const SOLVED_CORNERS: u64 = solved(CORNER_COUNT as u64);

    pub const SOLVED: CubeState = CubeState {
        edges: Self::SOLVED_EDGES,
        corners: Self::SOLVED_CORNERS,
    };

    #[inline]
    pub const fn new(edges: u64, corners: u64) -> Self {
        CubeState { edges, corners }
    }

    #[inline]
    pub const fn is_solved(&self) -> bool {
        self.edges == Self::SOLVED_EDGES && self.corners == Self::SOLVED_CORNERS
    }

    /// Full 5-bit entry (orientation + id) in edge slot `slot`.
    #[inline]
    pub const fn edge(&self, slot: usize) -> u64 {
        (self.edges >> (slot as u32 * BITS_PER_ENTRY)) & ENTRY_MASK
    }

    /// Full 5-bit entry (orientation + id) in corner slot `slot`.
    #[inline]
    pub const fn corner(&self, slot: usize) -> u64 {
        (self.corners >> (slot as u32 * BITS_PER_ENTRY)) & ENTRY_MASK
    }

    #[inline]
    pub const fn edge_id(&self, slot: usize) -> u8 {
        (self.edge(slot) & 0b0_1111) as u8
    }

    #[inline]
    pub const fn edge_orientation(&self, slot: usize) -> u8 {
        ((self.edge(slot) >> 4) & 0b1) as u8
    }

    #[inline]
    pub const fn corner_id(&self, slot: usize) -> u8 {
        (self.corner(slot) & 0b00_111) as u8
    }

    #[inline]
    pub const fn corner_orientation(&self, slot: usize) -> u8 {
        ((self.corner(slot) >> 3) & 0b11) as u8
    }
}

impl Default for CubeState {
    fn default() -> Self {
        Self::SOLVED
    }
}

impl fmt::Debug for CubeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CubeState {{ edges: [")?;
        for slot in 0..EDGE_COUNT {
            if slot > 0 {
                write!(f, " ")?;
            }
            write!(
                f,
                "{}{}",
                self.edge_id(slot),
                if self.edge_orientation(slot) == 1 {
                    "'"
                } else {
                    ""
                }
            )?;
        }
        write!(f, "], corners: [")?;
        for slot in 0..CORNER_COUNT {
            if slot > 0 {
                write!(f, " ")?;
            }
            write!(
                f,
                "{}.{}",
                self.corner_id(slot),
                self.corner_orientation(slot)
            )?;
        }
        write!(f, "] }}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solved_constants_match_the_original() {
        //literals lifted verbatim from CubeState.cs, as a transcription check
        //on the `solved()` const fn.
        assert_eq!(
            CubeState::SOLVED_EDGES,
            0b_01011_01010_01001_01000_00111_00110_00101_00100_00011_00010_00001_00000
        );
        assert_eq!(
            CubeState::SOLVED_CORNERS,
            0b_00111_00110_00101_00100_00011_00010_00001_00000
        );
    }

    #[test]
    fn solved_state_accessors() {
        let s = CubeState::SOLVED;
        assert!(s.is_solved());
        for slot in 0..EDGE_COUNT {
            assert_eq!(s.edge_id(slot), slot as u8);
            assert_eq!(s.edge_orientation(slot), 0);
        }
        for slot in 0..CORNER_COUNT {
            assert_eq!(s.corner_id(slot), slot as u8);
            assert_eq!(s.corner_orientation(slot), 0);
        }
    }

    #[test]
    fn state_is_sixteen_bytes() {
        assert_eq!(core::mem::size_of::<CubeState>(), 16);
    }
}
