# Kubix

Turn a 3×3 cube in the browser, scramble it and watch a two-phase solver play back a solution. Rust owns the cube state and searches for moves. Three.js draws the 26 pieces and animates the turns. A Web Worker loads the solver on the first request, so you can orbit the cube while it searches.

The move engine and solver experiments draw on [Sebastian Lague’s Rubik’s Cube project](https://github.com/SebLague/Rubiks-Cube) and his two Coding Adventure videos on [building](https://www.youtube.com/watch?v=fy0HRViXZnE) and [improving](https://www.youtube.com/watch?v=Eysf6-E3ino) the solver.

## Run locally

Use a current stable Rust toolchain with Cargo and rustup, Node.js 24 with npm, and a WebGL 2 browser with WebAssembly and module workers. Put Cargo’s bin directory on your PATH. The first build needs network access for any dependencies or wasm-pack tools missing from your cache.

From the repository root, run

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --locked  # skip if installed
cargo build --workspace --release --locked
cd web
npm ci
npm run dev
```

Open the local URL printed by Vite. For a production build and local preview, run these commands from the repository root.

```sh
cd web
npm run build
npm run preview
```

Both dev and build compile the WebAssembly bindings and prepare the solver tables before starting Vite. The first run can take a minute or more. Serve the contents of `web/dist` at the site root over HTTP with WebAssembly files served as `application/wasm`. Opening the HTML file directly skips the server that the worker and asset requests need.

## Controls

| Action | Control |
| --- | --- |
| Turn a layer | Drag across an edge or corner sticker with a pointer. Short drags cancel. |
| Turn a face | Press L, R, U, D, F or B. Hold Shift for the inverse. F is green and B is blue. |
| Move the camera | Right-drag to orbit, scroll to zoom, middle-click to restore the view. |
| Scramble | Start from solved and animate a seeded sequence of 20–29 moves. |
| Solve | Wait for the last turn to land, then click Solve. The status gives the solution length after playback. |
| Reset | Cancel the drag, queue or search, restore the cube and clear the counter and seed. |

The move counter includes scramble, manual and solution turns. A half turn counts once. Search and playback block manual turns. Reset or Scramble can interrupt either one. If a table download fails, check that the server is serving the matching build and try Solve again.

Audio is optional. Supply your own `turn1.wav` through `turn5.wav` and `turn-half1.wav` through `turn-half4.wav` in `web/public/sfx/` before building. Missing clips leave the app silent.

## Native CLI

The CLI prints scrambles, measures move and search throughput, benchmarks solvers and exports tables. Use release builds for search. After building from the root, try

```sh
target/release/cube-cli scramble --seed 42
target/release/cube-cli bench-moves --seed 42 --iterations 10000000
target/release/cube-cli bench-search --depth 6
target/release/cube-cli bench-lookup --depth 4
target/release/cube-cli bench --solver domino-multi --runs 5 --seed 42 --domino-lookup-depth 7
```

Seed 42 with the default range gives

```text
seed 42: 21 moves
F U R L F' R2 F L' U2 L' U' L' U2 B F2 L' D L' B' L2 D2
solved: false
```

The lower bound is inclusive and the upper bound exclusive. Set both to the same value for a fixed length. A benchmark seed starts a stream of scramble seeds. Replay an individual failed seed with `scramble` and the same bounds. Invalid flags and values exit with status 1.

The benchmark supports `greedy`, `cfop`, `domino` and `domino-multi`. Each returned solution is replayed before counting it. Times exclude table construction and replay. Search is bounded and can fail or find a longer solution than necessary. Greedy and CFOP can stall on difficult scrambles. Lookup costs grow steeply with depth. The native domino benchmark defaults to depth 9 and can use several GiB of RAM. Use depth 7 with the multi-candidate solver to match the browser.

## What gets built

- `crates/cube-core` packs edges and corners into two 64-bit words. It defines the 18 moves, notation and deterministic scrambler.
- `crates/cube-solve` implements depth-first search, greedy and CFOP evaluation, meet-in-the-middle lookup and two domino solvers. Domino first fixes orientations and middle-layer membership, then finishes with a restricted set of ten moves. The multi-candidate solver tries several reductions.
- `crates/cube-cli` generates the binary table. To export it independently, run `target/release/cube-cli dump-tables --out /tmp/kubix-domino.bin --lookup-depth 7`.
- `crates/cube-wasm` exposes the cube and solver to `web/src`. The worker receives four 32-bit words and returns move indices.

The web build generates `web/src/wasm/`, `web/public/tables/domino.bin` and `web/.domino-cache`. The cache records SHA-256 digests of the generator inputs and output. Missing, changed or corrupt files trigger a rebuild. The worker requests the expected table by digest and checks its integrity. Keep the worker and table from the same build. To force regeneration, run `npm run tables -- --force` in `web`, then restart Vite or rebuild. The binary format is for trusted, locally generated tables.

## Verify

Run these from the repository root after installing dependencies. The full Rust suite builds several large lookup tables. Running tests serially reduces peak memory.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked -- --test-threads=1
cd web
npm run build
npm run typecheck
npm run verify
npm run verify:solver
```

The model checks compare the Three.js transforms with the packed state across single moves, long scrambles, drag gestures and interrupted turns. The solver check loads the generated WASM and binary, plays each solution through both models and checks the orientation of all 54 stickers.

For a browser check, drag a sticker, solve, then scramble and solve again. The final faces should each be a single colour. Try Reset during a turn and during a search. The cube should stay solved at zero moves. Block the table request on a fresh page, solve a mixed cube, unblock it and retry without reloading.

### Local results

On a Ryzen 5 5600H with Rust 1.98.1, wasm-pack 0.15.0 and Node 24.18.0, a release run counted 7,706,988 pruned paths at depth 6 in 54.6 ms. The depth-4 lookup contained 46,741 distinct states. These are single-run measurements and timings vary by machine.

The depth-7 binary was 47,895,783 bytes before HTTP compression. The WASM verifier solved seeds 1, 2, 3, 42 and 99 in 22, 22, 21, 21 and 20 moves respectively. This small regression set does not establish a general solve rate.

The five-run native `domino-multi` command above solved 5/5 scrambles with 21–22 moves, averaging 21.2 moves and 2.35 seconds of search per cube. Its initial table setup took 51.2 seconds. In Chromium, seed 42 finished at 42 total turns, including the 21-turn scramble. The release suite passed 89 tests, and all nine model checks passed.
