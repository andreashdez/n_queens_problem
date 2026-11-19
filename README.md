# N-Queens in Rust (GPUI)

A desktop app for placing N queens on an N×N board so that no two share a row, column, or diagonal. The UI is built with [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework.

This is the GPUI edition of the N-Queens project. The solver library (`ga` and `min_conflicts`) comes from the command-line edition, `n_queens_problem_rust_cli`.

## Status

Early work in progress. Pick the genetic algorithm or the min-conflicts baseline, a board size from 4 to 100, and a seed, then press Run. The solver runs in the background, and the board and stats (status, epoch or pass, conflicts, restarts, solver time) update while it searches.

- **Pause**, **Resume**, and **Step** let you watch a run one epoch or pass at a time. Step on a new run shows its starting board.
- **Speed** limits a run to 10, 100, or 1,000 steps a second, or lets it run at full speed.
- **Stop** cancels a run and keeps its board. **Reset** clears the board.
- The **Settings** panel changes the genetic algorithm's population, epoch limit, selection, and rates, or min-conflicts' pass limit. Changed values show in blue, and **Defaults** restores them.

- The **Progress** chart plots best and average conflicts per epoch (for min-conflicts, the board being repaired), with restarts marked. For the genetic algorithm, a second chart plots population diversity. Hover over a chart to read any epoch's values.

Changing the solver, size, seed, or a setting clears the board until you run again. The window follows the system's light or dark appearance.

### Keyboard shortcuts

| Key | Action |
|---|---|
| Space | Run, pause, or resume |
| → | Step one epoch or pass |
| Esc | Stop |
| R | Reset the board |
| ↑ / ↓ (or = / −) | Larger or smaller board |
| N | New seed |
| G / M | Genetic algorithm / min-conflicts |
| 1–4 | Speed: 10/s, 100/s, 1k/s, max |
| ⌘Q | Quit |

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

`run::Run` wraps either solver behind one interface, configured by `run::RunConfig`. `Run::step_for()` advances it for a time budget, `Run::step_up_to()` also caps the number of steps, `Run::progress()` returns the best board so far, and `Run::samples_since()` returns the per-iteration history added since a given sample. This is how the GUI shows live progress from a background thread.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --all-features
```

## License

[MIT](LICENSE)
