//! Seeded scrambles, solver benchmarks and table generation.

use cube_core::{make_move, moves, CubeState, Rng};
use cube_solve::{
    domino_moves, serialize_domino_solver, CfopSolver, DominoPruneTables, DominoSolver,
    DominoSolverMulti, GreedySolver, LookupTable, Solver,
};
use std::fs;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, args)) = args.split_first() else {
        print_usage();
        return;
    };
    if command == "--help" || command == "-h" {
        print_usage();
        return;
    }

    let flags: &[&str] = match command.as_str() {
        "scramble" => &["--seed", "--min", "--max"],
        "bench-moves" => &["--seed", "--iterations"],
        "bench-search" | "bench-lookup" => &["--depth"],
        "bench" => &[
            "--solver",
            "--runs",
            "--seed",
            "--min",
            "--max",
            "--greedy-min",
            "--greedy-max",
            "--cfop-min",
            "--cfop-max",
            "--endgame-depth",
            "--domino-lookup-depth",
            "--domino-forward-depth",
        ],
        "dump-tables" => &["--out", "--lookup-depth"],
        _ => fail(&format!("unknown command: {command}")),
    };
    for (i, pair) in args.chunks(2).enumerate() {
        let name = &pair[0];
        if !flags.contains(&name.as_str()) {
            fail(&format!("unknown option for {command}: {name}"));
        }
        if args[..2 * i].iter().step_by(2).any(|arg| arg == name) {
            fail(&format!("duplicate option: {name}"));
        }
        if pair.len() < 2 || pair[1].is_empty() || pair[1].starts_with("--") {
            fail(&format!("missing value for {name}"));
        }
    }

    match command.as_str() {
        "scramble" => run_scramble(args),
        "bench-moves" => run_bench_moves(args),
        "bench-search" => run_bench_search(args),
        "bench" => run_bench(args),
        "bench-lookup" => run_bench_lookup(args),
        "dump-tables" => run_dump_tables(args),
        _ => unreachable!(),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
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
    args.chunks_exact(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

fn flag_or<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    let Some(value) = flag(args, name) else {
        return default;
    };
    value
        .parse()
        .unwrap_or_else(|_| fail(&format!("invalid value for {name}: {value}")))
}

fn run_scramble(args: &[String]) {
    let seed: u64 = flag_or(args, "--seed", 0);
    let move_count_min: u32 = flag_or(args, "--min", 20);
    let move_count_max: u32 = flag_or(args, "--max", 30);
    if move_count_min > move_count_max {
        fail("--min cannot exceed --max");
    }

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

    if iterations == 0 {
        fail("--iterations must be positive");
    }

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
    println!("final state solved: {}", state.is_solved()); //keep the result observable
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
    if move_count_min > move_count_max {
        fail("--min cannot exceed --max");
    }

    //a depth 8 search visits over a billion nodes on one thread
    let greedy_min: u8 = flag_or(args, "--greedy-min", 5);
    let greedy_max: u8 = flag_or(args, "--greedy-max", 6);
    let cfop_min: u8 = flag_or(args, "--cfop-min", 5);
    let cfop_max: u8 = flag_or(args, "--cfop-max", 6);
    let endgame_depth: u8 = flag_or(args, "--endgame-depth", 6);

    //a 6 + 4 search missed all nine regression seeds. 9 + 6 solved them all
    let domino_lookup_depth: u8 = flag_or(args, "--domino-lookup-depth", 9);
    let domino_forward_depth: u8 = flag_or(args, "--domino-forward-depth", 6);

    if !["greedy", "cfop", "domino", "domino-multi"].contains(&solver_name.as_str()) {
        fail(&format!(
            "unknown solver: {solver_name} (known: greedy, cfop, domino, domino-multi)"
        ));
    }
    if runs == 0 {
        fail("--runs must be positive");
    }
    if greedy_min == 0 || greedy_min > greedy_max || cfop_min == 0 || cfop_min > cfop_max {
        fail("search depths must satisfy 1 <= min <= max");
    }

    let lookup = (solver_name == "cfop").then(|| LookupTable::build(endgame_depth));

    //both domino searches reuse these tables across runs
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
                let (prune, phase2_lookup) = domino_setup
                    .as_ref()
                    .expect("built above when solver is domino");
                Box::new(DominoSolver {
                    phase2_forward_depth: domino_forward_depth,
                    ..DominoSolver::new(prune, phase2_lookup)
                })
            }
            "domino-multi" => {
                let (prune, phase2_lookup) = domino_setup
                    .as_ref()
                    .expect("built above when solver is domino-multi");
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
                let mut check = state;
                for &index in &solution {
                    check = make_move(&moves()[index as usize], check);
                }
                if !check.is_solved() {
                    fail(&format!("invalid solution for seed {scramble_seed}"));
                }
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

/// Measure the cost of building the backward lookup at a given depth.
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

/// Build both tables once for the web worker.
fn run_dump_tables(args: &[String]) {
    let out_path = flag(args, "--out").unwrap_or_else(|| {
        eprintln!("--out <path> is required");
        std::process::exit(1);
    });

    //trying several reductions lets the web solver use depth 7 (48 MB vs 582 MB at depth 9)
    let lookup_depth: u8 = flag_or(args, "--lookup-depth", 7);

    let path = std::path::Path::new(&out_path);
    if path.is_dir() {
        fail(&format!("output is a directory: {out_path}"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|err| fail(&format!("cannot create {}: {err}", parent.display())));
    }

    eprintln!("building prune tables...");
    let start = Instant::now();
    let prune = DominoPruneTables::build();
    eprintln!("  done in {:?}", start.elapsed());

    eprintln!("building phase-2 lookup table (depth {lookup_depth})...");
    let start = Instant::now();
    let lookup = LookupTable::build_with_moves(lookup_depth, domino_moves());
    eprintln!("  done in {:?}", start.elapsed());

    let bytes = serialize_domino_solver(&prune, &lookup);
    fs::write(&out_path, &bytes)
        .unwrap_or_else(|err| fail(&format!("cannot write {out_path}: {err}")));

    println!("wrote {} bytes to {out_path}", bytes.len());
}
