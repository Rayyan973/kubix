use std::process::{Command, Output};

fn run(command: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cube-cli"))
        .args(command.split_whitespace())
        .output()
        .unwrap()
}

#[test]
fn seeded_scramble_matches_the_move_engine() {
    let output = run("scramble --seed 42");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "seed 42: 21 moves\nF U R L F' R2 F L' U2 L' U' L' U2 B F2 L' D L' B' L2 D2\nsolved: false\n"
    );
}

#[test]
fn invalid_commands_fail_before_starting_a_search() {
    for command in [
        "unknown",
        "scramble --seed abc",
        "scramble --seed",
        "scramble --min 3 --max 2",
        "scramble --seed 2 --seed 3",
        "bench --runs 0",
        "bench --solver other",
        "bench --cfop-min 0",
        "bench --greedy-min 7 --greedy-max 6",
        "bench-search --depth 256",
        "bench-moves --iterations 0",
        "bench-lookup --deph 3",
        "dump-tables",
        "dump-tables --out .",
    ] {
        let output = run(command);
        assert_eq!(output.status.code(), Some(1), "{command}");
        assert!(output.stdout.is_empty(), "{command}");
        assert!(!output.stderr.is_empty(), "{command}");
    }
}

#[test]
fn fixed_length_scrambles_work_for_benchmarks() {
    let output = run("bench --runs 3 --min 1 --max 1 --greedy-min 1 --greedy-max 1");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("solved: 3/3 (100.0%)"));
    assert!(text.contains("moves: min 1, avg 1.0, max 1"));
}
