# N-Queens in Rust (GPUI)

A desktop app for placing N queens on an N×N board so that no two share a row, column, or diagonal. The UI is built with [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework.

This is the GPUI edition of the N-Queens project. The solver library (`ga` and `min_conflicts`) comes from the command-line edition, `n_queens_problem_rust_cli`.

## Status

Early work in progress. Pick the genetic algorithm or the min-conflicts baseline, a board size from 4 to 32, and a seed, then press Run. The solver runs in the background, and the board and stats (status, epoch or pass, conflicts, restarts, time) update while it searches. You can stop a run or reset the board. Changing a setting clears the board until you run again. Planned: solver settings and metrics.

## Get started

You need Git and Rust with Cargo. The repository selects stable Rust through `rust-toolchain.toml`. The first build downloads and compiles GPUI and its dependencies.

```bash
cargo run --release
```

On macOS, the Xcode Command Line Tools are enough. The `runtime_shaders` GPUI feature compiles the Metal shaders when the app starts, so you don't need the `metal` compiler from a full Xcode install. On Linux, GPUI needs the Wayland/X11, xkbcommon, and Vulkan development packages.

## Library

```rust
use n_queens_problem_gpui::min_conflicts::{self, MinConflictsConfig};

let result = min_conflicts::solve(MinConflictsConfig::new(8, 1_000, 42)).unwrap();
println!("{} with {} conflicts", result.stop_reason(), result.best_chromosome().get_conflicts_sum());
```

`ga::build_genetic_algorithm()` builds the genetic algorithm. `start_run()` and `step_run()` let a caller drive it one epoch at a time.

`run::Run` wraps either solver behind one interface. `Run::step_for()` advances it for a time budget and `Run::progress()` returns the best board so far, which is how the GUI shows live progress from a background thread.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --all-features
```

## License

[MIT](LICENSE)
