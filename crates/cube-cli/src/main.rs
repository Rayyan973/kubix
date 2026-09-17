//! Native harness for `cube-core`: reproduce a scramble from a seed, or
//! benchmark raw move-application throughput. No solver lives here yet —
//! this is the "prove the move engine is fast" step the Kociemba-style
//! solvers in Phase C will be built on top of.

use cube_core::{make_move, moves, CubeState, Rng};
use cube_solve::{
    domino_moves, serialize_domino_solver, CfopSolver, DominoPruneTables, DominoSolver, DominoSolverMulti,
    GreedySolver, LookupTable, Solver,
};
use std::fs;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scramble") => run_scramble(&args[1..]),
        Some("bench-moves") => run_bench_moves(&args[1..]),
        Some("bench-search") => run_bench_search(&args[1..]),
        Some("bench") => run_bench(&args[1..]),
        Some("bench-lookup") => run_bench_lookup(&args[1..]),
        Some("dump-tables") => run_dump_tables(&args[1..]),
        _ => print_usage(),
    }
}

fn print_usage() {
    eprintln!(
        "usage:\n  \
         cube-cli scramble --seed <u64> [--min <u32>] [--max <u32>]\n  \
         cube-cli bench-moves --seed <u64> [--iterations <u64>]\n  \
         cube-cli bench-search --depth <u8>\n  \
         cube-cli bench --solver <greedy|cfop|domino|domino-multi> --runs <u32> --seed <u64> [--min <u32>] [--max <u32>]\n  \
         cube-cli bench-lookup --depth <u8>\n  \
         cube-cli dump-tables --out <path> [--lookup-depth <u8>]"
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

/// Exhaustively counts pruned-search nodes at `--depth` from solved, and
/// reports the resulting node rate. This is the real search's node rate,
/// pruning rules included, not `bench-moves`' raw single-move throughput.
fn run_bench_search(args: &[String]) {
    let depth: u8 = flag_or(args, "--depth", 6);

    let start = Instant::now();
    let nodes = cube_solve::count_nodes_at_depth(CubeState::SOLVED, depth);
    let elapsed = start.elapsed();

    let rate = nodes as f64 / elapsed.as_secs_f64();
    println!("depth {depth}: {nodes} nodes in {elapsed:?} ({rate:.0} nodes/sec)");
}

/// Port of the original's `SolverController.RunTest` / `TestStats`: scramble
/// `--runs` seeded cubes, solve each, and report solve rate plus move-count
/// and solve-time min/avg/max. Failed seeds are printed so a regression can
/// be reproduced exactly.
fn run_bench(args: &[String]) {
    let solver_name = flag(args, "--solver").unwrap_or_else(|| "greedy".to_string());
    let runs: u32 = flag_or(args, "--runs", 100);
    let seed: u64 = flag_or(args, "--seed", 1);
    let move_count_min: u32 = flag_or(args, "--min", 20);
    let move_count_max: u32 = flag_or(args, "--max", 30);

    // The original's 6/7/8 escalation is single-threaded here (root-level
    // parallelism is a later commit) and a depth-8 search alone is ~1.3B
    // nodes, so default to shallower depths for a benchmark run that
    // finishes in reasonable time; override with --greedy-min/--greedy-max
    // (and the --cfop-* / --endgame-depth equivalents).
    let greedy_min: u8 = flag_or(args, "--greedy-min", 5);
    let greedy_max: u8 = flag_or(args, "--greedy-max", 6);
    let cfop_min: u8 = flag_or(args, "--cfop-min", 5);
    let cfop_max: u8 = flag_or(args, "--cfop-max", 6);
    let endgame_depth: u8 = flag_or(args, "--endgame-depth", 6);
    // Measured empirically (see DominoSolver::new's doc comment): depth 6
    // + forward depth 4 failed on 9/9 real scrambles despite phase 1
    // reducing every one fine, since G1's diameter is larger than that
    // shallow a reach covers. Depth 9 + forward depth 6 solved all 9.
    let domino_lookup_depth: u8 = flag_or(args, "--domino-lookup-depth", 9);
    let domino_forward_depth: u8 = flag_or(args, "--domino-forward-depth", 6);

    if !["greedy", "cfop", "domino", "domino-multi"].contains(&solver_name.as_str()) {
        eprintln!("unknown solver: {solver_name} (known: greedy, cfop, domino, domino-multi)");
        return;
    }

    // Only cfop needs this, but at depth 6 it's cheap enough (~1.6s) to just
    // always build it when requested rather than threading an Option through
    // every call site below.
    let lookup = (solver_name == "cfop").then(|| LookupTable::build(endgame_depth));

    // Domino's two setup costs are real (the corner+edge orientation prune
    // table alone is ~4.5M entries and takes on the order of 20s to build
    // single-threaded), so build both once, up front, not per scramble.
    // domino-multi reuses the exact same tables — only the search on top
    // differs.
    let domino_setup = (solver_name == "domino" || solver_name == "domino-multi").then(|| {
        eprintln!("building domino prune tables and phase-2 lookup (this takes a while)...");
        let start = Instant::now();
        let prune = DominoPruneTables::build();
        let phase2_lookup = LookupTable::build_with_moves(domino_lookup_depth, domino_moves());
        eprintln!("done in {:?}", start.elapsed());
        (prune, phase2_lookup)
    });

    let mut rng = Rng::new(seed);
    let mut solved_count = 0u32;
    let mut failed_seeds = Vec::new();
    let mut move_counts = Vec::new();
    let mut solve_times = Vec::new();

    for _ in 0..runs {
        let scramble_seed = rng.next_u32() as u64;
        let (_, state) = cube_core::scramble(cube_core::ScrambleSettings {
            seed: scramble_seed,
            move_count_min,
            move_count_max,
        });

        let mut solver: Box<dyn Solver + '_> = match solver_name.as_str() {
            "greedy" => Box::new(GreedySolver {
                min_depth: greedy_min,
                max_depth: greedy_max,
                ..GreedySolver::default()
            }),
            "cfop" => Box::new(CfopSolver {
                min_depth: cfop_min,
                max_depth: cfop_max,
                max_total_moves: 200,
                endgame_lookup: lookup.as_ref().expect("built above when solver is cfop"),
                endgame_forward_depth: 4,
            }),
            "domino" => {
                let (prune, phase2_lookup) =
                    domino_setup.as_ref().expect("built above when solver is domino");
                Box::new(DominoSolver {
                    phase2_forward_depth: domino_forward_depth,
                    ..DominoSolver::new(prune, phase2_lookup)
                })
            }
            "domino-multi" => {
                let (prune, phase2_lookup) =
                    domino_setup.as_ref().expect("built above when solver is domino-multi");
                Box::new(DominoSolverMulti {
                    phase2_forward_depth: domino_forward_depth,
                    ..DominoSolverMulti::new(prune, phase2_lookup)
                })
            }
            _ => unreachable!("validated above"),
        };

        let start = Instant::now();
        let result = solver.solve(state);
        let elapsed = start.elapsed();

        match result {
            Some(solution) => {
                solved_count += 1;
                move_counts.push(solution.len());
                solve_times.push(elapsed);
            }
            None => failed_seeds.push(scramble_seed),
        }
    }

    println!("solver: {solver_name}, runs: {runs}");
    println!(
        "solved: {solved_count}/{runs} ({:.1}%)",
        100.0 * solved_count as f64 / runs as f64
    );

    if let (Some(&min), Some(&max)) = (move_counts.iter().min(), move_counts.iter().max()) {
        let avg = move_counts.iter().sum::<usize>() as f64 / move_counts.len() as f64;
        println!("moves: min {min}, avg {avg:.1}, max {max}");
    }
    if let (Some(&min), Some(&max)) = (solve_times.iter().min(), solve_times.iter().max()) {
        let avg = solve_times.iter().sum::<std::time::Duration>() / solve_times.len() as u32;
        println!("time: min {min:?}, avg {avg:?}, max {max:?}");
    }
    if !failed_seeds.is_empty() {
        println!("failed seeds: {failed_seeds:?}");
    }
}

/// Times how long it takes to build a backward-search lookup table to
/// `--depth` moves, and reports its size. Useful for picking a practical
/// depth before wiring one into an actual solver.
fn run_bench_lookup(args: &[String]) {
    let depth: u8 = flag_or(args, "--depth", 6);

    let start = Instant::now();
    let table = LookupTable::build(depth);
    let elapsed = start.elapsed();

    println!(
        "depth {depth}: {} states in {elapsed:?} ({:.0} states/sec)",
        table.len(),
        table.len() as f64 / elapsed.as_secs_f64()
    );
}

/// Builds the domino solver's tables once natively (fast — on the order of
/// 30s, not the ~137s WASM pays for the same work) and writes them to
/// `--out` in cube-solve's serialized format, so the frontend can load a
/// finished file instead of paying that cost itself on every visit.
fn run_dump_tables(args: &[String]) {
    let out_path = flag(args, "--out").unwrap_or_else(|| {
        eprintln!("--out <path> is required");
        std::process::exit(1);
    });
    // Depth 9 (DominoSolver's own documented recommendation for single-
    // solution use) produced a ~582MB file — the domino subgroup is vastly
    // bigger than the prune tables' own reduced feature spaces, so its
    // lookup table doesn't saturate the way those do and keeps growing
    // ~5.5x per depth. Depth 7 (~48MB, packed) is what this file actually
    // ships: verified empirically to still solve 9/9 real 20-30 move
    // scrambles via DominoSolverMulti at its existing default forward depth
    // (6) — multi-solution search tries many phase-1 reductions, so it
    // tolerates a shallower table that a single-solution DominoSolver
    // wouldn't (that needs forward depth 8, or depth 9, to match).
    let lookup_depth: u8 = flag_or(args, "--lookup-depth", 7);

    eprintln!("building prune tables...");
    let start = Instant::now();
    let prune = DominoPruneTables::build();
    eprintln!("  done in {:?}", start.elapsed());

    eprintln!("building phase-2 lookup table (depth {lookup_depth})...");
    let start = Instant::now();
    let lookup = LookupTable::build_with_moves(lookup_depth, domino_moves());
    eprintln!("  done in {:?}", start.elapsed());

    let bytes = serialize_domino_solver(&prune, &lookup);
    if let Some(parent) = std::path::Path::new(&out_path).parent() {
        fs::create_dir_all(parent).expect("failed to create output directory");
    }
    fs::write(&out_path, &bytes).expect("failed to write output file");

    println!("wrote {} bytes to {out_path}", bytes.len());
}
