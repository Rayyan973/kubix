//! Serializes/deserializes a built `DominoPruneTables` + `LookupTable` pair
//! to a flat binary blob, so they can be computed once (e.g. via `cube-cli
//! dump-tables`) and loaded instantly afterward instead of rebuilding from
//! scratch on every run. Building from scratch takes ~30s natively and much
//! longer through WASM (HashMap-heavy code pays disproportionate overhead
//! there) — loading a serialized blob is just reading bytes into hash maps,
//! no search involved.
//!
//! Format is deliberately plain (no external serialization crate): a 4-byte
//! magic, a version byte (so a stale cached file from a format change fails
//! loudly instead of silently misbehaving), then the three prune tables,
//! then the lookup table's max depth, its move set (by index, reconstructed
//! against `cube_core::moves()` rather than stored in full), and its own
//! entries.
//!
//! The prune-table keys are worth compressing before writing: each is a u64
//! with only a handful of bits ever set (bit 4 of each 5-bit slot for edge
//! orientation/E-slice, bits 3-4 for corner orientation — see domino.rs's
//! `evolve_*` functions), so storing the full 8 bytes per side is mostly
//! padding. Gathering the meaningful bits into a dense 12- or 16-bit value
//! before packing two of them into a u32 key cut the edge+corner orientation
//! table alone from ~76MB to ~18MB in practice, and does so losslessly —
//! `gather`/`scatter` are exact inverses, verified by this module's own
//! round-trip test. This packing only affects the file format; the runtime
//! `FxHashMap<(u64, u64), u8>` representation `DominoPruneTables` actually
//! solves with is unchanged.
//!
//! The lookup table's entries are full `CubeState`s, which don't have this
//! sparseness (all ~100 bits are meaningful), so they're written as-is.

use crate::domino::DominoPruneTables;
use crate::fxhash::FxHashMap;
use crate::lookup::LookupTable;
use cube_core::{moves, CubeState};

const MAGIC: &[u8; 4] = b"KBXT";
const FORMAT_VERSION: u8 = 1;

pub fn serialize_domino_solver(prune: &DominoPruneTables, lookup: &LookupTable) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(FORMAT_VERSION);

    let (edge_eslice, corner_eslice, edge_corner) = prune.maps();
    write_packed_map(
        &mut out,
        edge_eslice,
        gather_bit4_of_12,
        gather_bit4_of_12,
        12,
    );
    write_packed_map(
        &mut out,
        corner_eslice,
        gather_corner_orientation,
        gather_bit4_of_12,
        16,
    );
    write_packed_map(
        &mut out,
        edge_corner,
        gather_bit4_of_12,
        gather_corner_orientation,
        12,
    );

    out.push(lookup.max_depth);
    let allowed = lookup.allowed_moves();
    out.push(allowed.len() as u8);
    for mv in allowed {
        out.push(mv.index);
    }
    write_state_map(&mut out, lookup.entries());

    out
}

/// Panics on malformed input (wrong magic, unsupported version, or a buffer
/// too short) — this is only ever fed a file this crate itself just wrote,
/// so a parse failure means something is genuinely broken, not a case to
/// recover from.
pub fn deserialize_domino_solver(bytes: &[u8]) -> (DominoPruneTables, LookupTable) {
    let mut r = Reader::new(bytes);

    let magic = r.bytes(4);
    assert_eq!(magic, MAGIC, "not a kubix solver-table file");
    let version = r.u8();
    assert_eq!(
        version, FORMAT_VERSION,
        "unsupported solver-table format version {version}"
    );

    let edge_eslice = read_packed_map(&mut r, scatter_bit4_of_12, scatter_bit4_of_12, 12);
    let corner_eslice = read_packed_map(&mut r, scatter_corner_orientation, scatter_bit4_of_12, 16);
    let edge_corner = read_packed_map(&mut r, scatter_bit4_of_12, scatter_corner_orientation, 12);
    let prune = DominoPruneTables::from_maps(edge_eslice, corner_eslice, edge_corner);

    let max_depth = r.u8();
    let move_count = r.u8();
    let table = moves();
    let allowed_moves: Vec<_> = (0..move_count).map(|_| table[r.u8() as usize]).collect();
    let depths = read_state_map(&mut r);
    assert_eq!(r.pos, bytes.len(), "unexpected trailing solver data");
    let lookup = LookupTable::from_depths(max_depth, allowed_moves, depths);

    (prune, lookup)
}

/// Bit 4 of each 5-bit slot, gathered into a dense 12-bit value (one bit per
/// slot, 12 slots). Shared by edge orientation and E-slice membership, since
/// both use exactly this layout.
fn gather_bit4_of_12(sparse: u64) -> u32 {
    let mut dense = 0u32;
    for slot in 0..12u32 {
        if (sparse >> (slot * 5 + 4)) & 1 != 0 {
            dense |= 1 << slot;
        }
    }
    dense
}

fn scatter_bit4_of_12(dense: u32) -> u64 {
    let mut sparse = 0u64;
    for slot in 0..12u32 {
        if (dense >> slot) & 1 != 0 {
            sparse |= 1u64 << (slot * 5 + 4);
        }
    }
    sparse
}

/// Bits 3-4 of each 5-bit slot (corner orientation, 0/1/2), gathered into a
/// dense 16-bit value (2 bits x 8 corner slots).
fn gather_corner_orientation(sparse: u64) -> u32 {
    let mut dense = 0u32;
    for slot in 0..8u32 {
        let bits = (sparse >> (slot * 5 + 3)) & 0b11;
        dense |= (bits as u32) << (slot * 2);
    }
    dense
}

fn scatter_corner_orientation(dense: u32) -> u64 {
    let mut sparse = 0u64;
    for slot in 0..8u32 {
        let bits = ((dense >> (slot * 2)) & 0b11) as u64;
        sparse |= bits << (slot * 5 + 3);
    }
    sparse
}

/// Writes a prune-table map as `[u32 count][(u32 packed_key, u8 depth) * count]`.
/// `gather_a`/`gather_b` compress each side of the `(u64, u64)` key; `bits_a`
/// is how far to shift `gather_b`'s result left to pack both into one u32.
fn write_packed_map(
    out: &mut Vec<u8>,
    map: &FxHashMap<(u64, u64), u8>,
    gather_a: fn(u64) -> u32,
    gather_b: fn(u64) -> u32,
    bits_a: u32,
) {
    out.extend_from_slice(&(map.len() as u32).to_le_bytes());
    for (&(a, b), &depth) in map {
        let packed = gather_a(a) | (gather_b(b) << bits_a);
        out.extend_from_slice(&packed.to_le_bytes());
        out.push(depth);
    }
}

fn read_packed_map(
    r: &mut Reader,
    scatter_a: fn(u32) -> u64,
    scatter_b: fn(u32) -> u64,
    bits_a: u32,
) -> FxHashMap<(u64, u64), u8> {
    let count = r.entry_count(5);
    let mut map = FxHashMap::with_capacity_and_hasher(count as usize, Default::default());
    let mask_a = (1u32 << bits_a) - 1;
    for _ in 0..count {
        let packed = r.u32();
        let a = scatter_a(packed & mask_a);
        let b = scatter_b(packed >> bits_a);
        let depth = r.u8();
        map.insert((a, b), depth);
    }
    map
}

fn write_state_map(out: &mut Vec<u8>, entries: impl ExactSizeIterator<Item = (CubeState, u8)>) {
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (state, depth) in entries {
        out.extend_from_slice(&state.edges.to_le_bytes());
        out.extend_from_slice(&state.corners.to_le_bytes());
        out.push(depth);
    }
}

fn read_state_map(r: &mut Reader) -> FxHashMap<CubeState, u8> {
    let count = r.entry_count(17);
    let mut map = FxHashMap::with_capacity_and_hasher(count as usize, Default::default());
    for _ in 0..count {
        let edges = r.u64();
        let corners = r.u64();
        let depth = r.u8();
        map.insert(CubeState::new(edges, corners), depth);
    }
    map
}

/// A minimal little-endian byte cursor — avoids pulling in a serialization
/// crate for a format this small, and works identically whether the source
/// is a file read natively or a `Uint8Array` handed in from JS.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, pos: 0 }
    }

    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        slice
    }

    fn entry_count(&mut self, size: usize) -> u32 {
        let count = self.u32();
        //check the length before reserving space for the entire map
        assert!(
            count as usize <= (self.bytes.len() - self.pos) / size,
            "truncated solver table"
        );
        count
    }

    fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes(4).try_into().unwrap())
    }

    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.bytes(8).try_into().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domino::{domino_moves, DominoSolver};
    use crate::Solver;
    use cube_core::{make_move, parse_moves, CORNER_ORIENTATION_MASK, EDGE_ORIENTATION_MASK};

    #[test]
    fn bit4_of_12_gather_scatter_round_trips() {
        for slot in 0..12u32 {
            let sparse = 1u64 << (slot * 5 + 4);
            let dense = gather_bit4_of_12(sparse);
            assert_eq!(dense, 1 << slot, "slot {slot}");
            assert_eq!(scatter_bit4_of_12(dense), sparse, "slot {slot}");
        }
        assert_eq!(gather_bit4_of_12(EDGE_ORIENTATION_MASK), 0xFFF);
        assert_eq!(scatter_bit4_of_12(0xFFF), EDGE_ORIENTATION_MASK);
    }

    #[test]
    fn corner_orientation_gather_scatter_round_trips() {
        for slot in 0..8u32 {
            for value in 0..3u64 {
                let sparse = value << (slot * 5 + 3);
                let dense = gather_corner_orientation(sparse);
                assert_eq!(
                    scatter_corner_orientation(dense),
                    sparse,
                    "slot {slot} value {value}"
                );
            }
        }
        assert_eq!(
            scatter_corner_orientation(gather_corner_orientation(CORNER_ORIENTATION_MASK)),
            CORNER_ORIENTATION_MASK
        );
    }

    #[test]
    fn round_trip_preserves_solving_behaviour() {
        //small depths keep this fast — this only needs to prove the byte
        //format round-trips correctly, not exercise realistic table sizes
        //(dump-tables + the actual shipped file cover that).
        let prune = DominoPruneTables::build();
        let lookup = LookupTable::build_with_moves(6, domino_moves());

        let bytes = serialize_domino_solver(&prune, &lookup);
        let (loaded_prune, loaded_lookup) = deserialize_domino_solver(&bytes);

        let table = moves();
        let mut state = CubeState::SOLVED;
        for &index in &parse_moves("R U F").unwrap() {
            state = make_move(&table[index as usize], state);
        }

        let mut original = DominoSolver::new(&prune, &lookup);
        let mut loaded = DominoSolver::new(&loaded_prune, &loaded_lookup);

        let original_solution = original.solve(state).expect("original should solve");
        let loaded_solution = loaded.solve(state).expect("loaded should solve");
        assert_eq!(original_solution, loaded_solution);

        let mut check = state;
        for &index in &loaded_solution {
            check = make_move(&table[index as usize], check);
        }
        assert!(check.is_solved());
    }

    #[test]
    #[should_panic(expected = "truncated solver table")]
    fn rejects_impossible_entry_counts_before_allocating() {
        let mut bytes = MAGIC.to_vec();
        bytes.push(FORMAT_VERSION);
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        deserialize_domino_solver(&bytes);
    }

    #[test]
    #[should_panic(expected = "not a kubix solver-table file")]
    fn rejects_bad_magic() {
        deserialize_domino_solver(&[0u8; 32]);
    }

    #[test]
    #[should_panic(expected = "unsupported solver-table format version")]
    fn rejects_wrong_version() {
        let mut bytes = MAGIC.to_vec();
        bytes.push(FORMAT_VERSION + 1);
        bytes.extend_from_slice(&[0u8; 32]);
        deserialize_domino_solver(&bytes);
    }
}
