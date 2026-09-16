//! Native harness for `cube-core`: reproduce a scramble from a seed, or
//! benchmark raw move-application throughput. No solver lives here yet —
//! this is the "prove the move engine is fast" step the Kociemba-style
//! solvers in Phase C will be built on top of.

use cube_core::{make_move, moves, CubeState, Rng};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scramble") => run_scramble(&args[1..]),
        Some("bench-moves") => run_bench_moves(&args[1..]),
        _ => print_usage(),
    }
}

fn print_usage() {
    eprintln!(
        "usage:\n  \
         cube-cli scramble --seed <u64> [--min <u32>] [--max <u32>]\n  \
         cube-cli bench-moves --seed <u64> [--iterations <u64>]"
    );
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn flag_or<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    flag(args, name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn run_scramble(args: &[String]) {
    let seed: u64 = flag_or(args, "--seed", 0);
    let move_count_min: u32 = flag_or(args, "--min", 20);
    let move_count_max: u32 = flag_or(args, "--max", 30);

    let (sequence, state) = cube_core::scramble(cube_core::ScrambleSettings {
        seed,
        move_count_min,
        move_count_max,
    });

    let notation: Vec<&str> = sequence
        .iter()
        .map(|&index| cube_core::MOVE_NAMES[index as usize])
        .collect();

    println!("seed {seed}: {} moves", sequence.len());
    println!("{}", notation.join(" "));
    println!("solved: {}", state.is_solved());
}

/// Applies random single moves in a tight loop and reports throughput. This
/// is a proxy for search node-rate: a DFS/IDA* node is dominated by exactly
/// this — one `make_move` plus a couple of comparisons.
fn run_bench_moves(args: &[String]) {
    let seed: u64 = flag_or(args, "--seed", 1);
    let iterations: u64 = flag_or(args, "--iterations", 50_000_000);

    let mut rng = Rng::new(seed);
    let mut state = CubeState::SOLVED;
    let table = moves();

    let start = Instant::now();
    for _ in 0..iterations {
        let index = rng.below(cube_core::MOVE_COUNT as u32) as usize;
        state = make_move(&table[index], state);
    }
    let elapsed = start.elapsed();

    let rate = iterations as f64 / elapsed.as_secs_f64();
    println!("{iterations} moves in {elapsed:?} ({rate:.0} moves/sec)");
    println!("final state solved: {}", state.is_solved()); // sink, keeps the loop from being optimized away
}
