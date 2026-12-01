# N-Queens in Rust (GPUI)

A desktop app for placing N queens on an N×N board so that no two share a row, column, or diagonal. The UI is built with [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework.

This repository is a Cargo workspace with three crates:

| Crate | Path | What it is |
|---|---|---|
| `n_queens_problem` | `crates/solver` | The solver library: the genetic algorithm, the min-conflicts baseline, and `run::Run` |
| `n_queens_problem_gpui` | `crates/gpui` | The desktop app described below |
| `n_queens_problem_cli` | `crates/cli` | The command-line runner and the `parameter_sweep` example; see [its README](crates/cli/README.md) |

Both apps use the same library, so a seed gives the same run in each.

## Status

Usable on macOS, the only platform CI builds the app on. In the **Settings** tab, pick the genetic algorithm or the min-conflicts baseline, a board size from 4 to 5,000, and a seed, then press Run above the board. A line above the run controls repeats the solver, size, and seed the next run uses. The solver runs in the background, and the board and stats (status, epoch or pass, best conflicts so far, restarts, solver time, and epochs or passes per second of solver time) update while it searches.

**−** and **+** change the board size by 1 up to 100, by 10 up to 1,000, and by 100 above that; click the size to type any size from 4 to 5,000. The board grows to fill the window. On boards too large for the window to show every square, the checker pattern is left out and each queen is a small square mark, with attacked queens drawn on top. Min-conflicts solves 5,000×5,000 in milliseconds. The genetic algorithm slows down as the board grows: with its default 5,000-epoch limit and seed 1, it solved 1,000×1,000 in 2,210 epochs but used up the limit on 5,000×5,000 after 28 s.

- **Seed**: click it to type any whole number up to 18446744073709551615, then press Enter (Esc cancels), or click **New** for a random one.
- **Pause**, **Resume**, and **Step** let you watch a run one epoch or pass at a time. Step on a new run shows its starting board.
- **Epochs/s** (or **Passes/s** for min-conflicts) limits a run to 10, 100, or 1,000 steps a second, or lets it run at full speed.
- **Stop** cancels a run and keeps its board. **Reset** clears the board; a run it ends is kept in the history as stopped.
- The **Settings** tab starts with presets: **Quick demo · 8×8**, **Recommended · 18×18** (the library defaults, and the starting point), a local-search hybrid, **Large board · 100×100**, **Min-conflicts · 100×100**, and **Min-conflicts · 5000×5000**. A preset sets the solver, size, and every setting, and keeps the seed. Below them come the solver, board size, and seed, then the chosen solver's settings: the genetic algorithm's population, epoch limit, selection, and rates, or min-conflicts' pass limit. Change them with **−** and **+** or by clicking a value and typing one within the buttons' range (rates in whole percent). A value out of range turns the field red, and the shortcut line says what it takes. Changed values show in blue, and **Defaults** restores them.
- While a run plays or is paused, the solver, size, seed, presets, and settings are locked, so a stray click or key cannot throw the run away. Stop or reset the run to change them.

### Inspect the board

Attacked queens are red, with their number of attackers in a badge when the squares are large enough. Hover over a square to read its column and row, counted from 1 at the top left. Click a queen to inspect it: it gets a blue ring, its diagonals are tinted, its attackers get red rings, and the line under the board lists their positions. Click it again, click an empty square, or press Esc to clear the selection. The selection follows the column while a run continues. **Tab** and **Shift-Tab** inspect the next or previous attacked queen, which finds conflicts on boards too fine to click.

Scroll over the board to zoom in around the pointer, down to 8 squares across, drag to pan, and double-click to show the whole board again. While zoomed in, Tab moves the view to the queen it inspects.

### Charts

The **Progress** chart plots best and average conflicts per epoch (for min-conflicts, the board being repaired), with restarts marked. For the genetic algorithm, a second chart plots population diversity. Hover over a chart to read any epoch's values.

- **Log scale** (on by default) keeps small best counts readable next to the population average.
- Scroll over a chart to zoom around the pointer, drag to pan, and double-click to show the whole run again. Both charts share the zoom.
- Click a legend entry to hide or show its series.

### Run history

The **History** tab keeps the last 10 finished or stopped runs with their settings, outcome, best board, and up to 1,024 chart samples, and they are still there after a restart. Click a run to put it back on the board with its settings, or **Rerun** it. Pick one run as **A** and another as **B** to plot their best conflicts together under **Compare A/B**. The comparison notes whether the seeds match, and warns when board sizes or solvers differ. **Clear** forgets the saved runs.

Changing the solver, size, seed, preset, or a setting clears the board until you run again.

### Batch runs

The **Batch** tab runs the current settings over 5, 10, 20, 50, or 100 consecutive seeds starting at the current one, one run per CPU core at a time, while the board stays free. It then reports how many runs solved, the median solver time, the median epochs or passes of the solved runs, and the median and fewest best conflicts, as the command line's `parameter_sweep` example does. Each run is listed with its seed and outcome; click one to load its settings and seed, then press Run to watch it on the board. **Cancel** stops a batch and keeps the runs it finished. Batch results are not saved.

### Export and reproduce

- **Export CSV** saves the run on the board, once it has finished or is paused, through the system's save dialog; picking an existing file replaces it. Each row is one epoch or pass with the run's settings, stop reason, final epoch, restart count, and solver time repeated, so the file stays rectangular. For min-conflicts, `max_epochs` holds the pass limit and `current_conflicts_sum` the board under repair. A run reopened from the history holds at most 1,024 samples and is marked `downsampled`.
- **Copy CLI command** copies a `cargo run -p n_queens_problem_cli` command with the current settings. Run it in a checkout of this repository; the same seed gives the same result.

A short confirmation, the error if saving fails, or the range a typed value must lie in replaces the shortcut line under the board for a few seconds.

### Theme and saved settings

**Theme** follows the system's light or dark appearance, or keeps the window **Dark** or **Light**. The title bar always follows the system.

The app remembers the run settings, speed, theme, log scale, and window size between launches, in `settings.json` under `~/Library/Application Support/n_queens_problem_gpui/` on macOS, `%APPDATA%\n_queens_problem_gpui\` on Windows, and `$XDG_CONFIG_HOME/n_queens_problem_gpui/` (or `~/.config/…`) on Linux. The run history is saved beside it in `history.json`. Missing or invalid values in either file fall back to the defaults; delete a file to start over. If a file is not valid JSON, the app starts without it and keeps the old file with a `.json.bad` extension.

### Menus, tooltips, and keyboard shortcuts

The **File**, **Edit**, **Run**, and **View** menus hold every action with its shortcut; an action that does not apply right now, such as changing the board size during a run, is greyed out and its shortcut does nothing. Hover over a button or value for a tooltip saying what it does, its shortcut, or why it is disabled. The line under the stats lists the most used shortcuts.

| Key | Action |
|---|---|
| Space | Run, pause, or resume |
| → | Step one epoch or pass |
| Esc | Stop, or clear the board's selection |
| R | Reset the board |
| ↑ / ↓ (or = / −) | Larger or smaller board, in the same steps as − and + |
| N | New seed |
| G / M | Genetic algorithm / min-conflicts |
| 1–4 | Speed limit: 10, 100, 1,000 steps a second, or full speed |
| Tab / ⇧Tab | Inspect the next / previous attacked queen |
| ⌘E | Export CSV |
| ⇧⌘C | Copy CLI command |
| ⌘Q | Quit |

## Get started

You need Git and Rust with Cargo. `rust-toolchain.toml` pins the Rust version, and rustup installs it on the first build. The first build also downloads and compiles GPUI and its dependencies.

```bash
cargo run --release -p n_queens_problem_gpui
```

Warnings and errors print to the terminal. Set `RUST_LOG=info` to also see each run's start and outcome.

On macOS, the Xcode Command Line Tools are enough. The `runtime_shaders` GPUI feature compiles the Metal shaders when the app starts, so you don't need the `metal` compiler from a full Xcode install. On Linux, GPUI needs the Wayland/X11, xkbcommon, and Vulkan development packages.

### macOS app bundle

`cargo run` starts the bare executable, so the menu bar and Dock show `n_queens_problem_gpui` and a generic icon. To get a proper app named N-Queens with its own icon, build the bundle:

```bash
scripts/bundle-macos.sh
open target/release/bundle/N-Queens.app
```

The script builds the release binary, wraps it with an `Info.plist` and `assets/AppIcon.icns` in `target/release/bundle/N-Queens.app`, and signs the bundle ad hoc. Drag the app into `/Applications` to keep it. `swift scripts/make-icon.swift` redraws the icon if you change its design.

## Library

```rust
use n_queens_problem::min_conflicts::{self, MinConflictsConfig};

let result = min_conflicts::solve(MinConflictsConfig::new(8, 1_000, 42)).unwrap();
println!("{} with {} conflicts", result.stop_reason(), result.best_chromosome().get_conflicts_sum());
```

`ga::build_genetic_algorithm()` builds the genetic algorithm. `start_run()` and `step_run()` let a caller drive it one epoch at a time.

`run::Run` wraps either solver behind one interface, configured by `run::RunConfig`. `Run::step_for()` advances it for a time budget, `Run::step_up_to()` also caps the number of steps, `Run::progress()` returns the best board so far, and `Run::samples_since()` returns the per-iteration history added since a given sample. This is how the GUI shows live progress from a background thread.

## Benchmarks

The [benchmark report](benchmarks/README.md) records how the solver defaults were measured and chosen, and how to reproduce each experiment.

## Development

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --locked --workspace --all-features
```

`crates/solver/tests/reproducibility.rs` pins the exact results of a few seeds. Each run seeds `rand::rngs::ChaCha12Rng`, a generator named by its algorithm, so a `rand` update cannot quietly change the generator. If that test fails after a dependency update, seeds no longer reproduce earlier runs or recorded benchmarks.

## License

[MIT](LICENSE)
