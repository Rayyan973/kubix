//! Bit-packed 3x3 Rubik's cube state and move engine.
//!
//! The entire cube is two `u64`s. Centres are never stored: they are fixed by
//! definition, which is also why only the 18 face turns are needed and no slice
//! or whole-cube rotations.
//!
//! Ported from Sebastian Lague's C# implementation
//! (<https://github.com/SebLague/Rubiks-Cube>), described in his two
//! "Coding Adventure: Rubik's Cube" videos.

mod movegen;
mod moves;
mod scramble;
mod state;

pub use moves::{
    make_move, CornerReorient, Move, TurnType, CORNER_ORIENTATION_MASK, EDGE_ORIENTATION_MASK,
};
pub use movegen::{move_axis, moves, parse_moves, MOVE_COUNT, MOVE_NAMES};
pub use scramble::{scramble, Rng, ScrambleSettings};
pub use state::{CubeState, BITS_PER_ENTRY, CORNER_COUNT, EDGE_COUNT, ENTRY_MASK};
