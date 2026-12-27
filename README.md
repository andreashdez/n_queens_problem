# N-Queens in Rust

Place N queens on an N×N board so that no two share a row, column, or diagonal. This app lets you watch a genetic algorithm or a min-conflicts search solve it, on boards of up to 5,000×5,000.

**[Try it in your browser](https://andreashdez.com/n_queens_problem/)**

![The app after solving an 18×18 board: statistics on the left, the board in the middle, settings and progress charts on the right](docs/images/app.png)

- Step through a search, or scrub back to any earlier board.
- See which queens attack each other, and which squares are under threat.
- Compare two runs, or run up to 100 seeds to see how reliable your settings are.
- Repeat any run exactly from its seed, in the app or on the command line.

## Get started

You need Git and Rust with Cargo. In a checkout of this repository, start the desktop app:

```bash
cargo run --release -p n_queens_problem_gpui
```

Then press **Run**. The [user guide](docs/user-guide.md) covers the rest.

Or solve a board in the terminal:

```bash
cargo run --release -p n_queens_problem_cli -- --size 18 --seed 42
```

The app runs on macOS, on Linux and in a browser. CI builds and tests the Linux and browser versions, but not the macOS one. On Linux, install the [system packages](docs/development.md#set-up) first.

## Documentation

Read it on the [documentation site](https://andreashdez.com/n_queens_problem/docs/), or here on GitHub:

- [User guide](docs/user-guide.md): settings, inspection, replay, batches, export, and keyboard shortcuts
- [How it works](docs/how-it-works.md): both algorithms, followed step by step on real runs
- [CLI](crates/cli/README.md): seeded experiments from the terminal
- [Benchmarks](benchmarks/README.md): how the solver defaults were measured and chosen
- [Development](docs/development.md): building, testing, and publishing

## Workspace

| Crate | Path | What it is |
|---|---|---|
| `n_queens_problem` | `crates/solver` | The solver library, used by both apps |
| `n_queens_problem_gpui` | `crates/gpui` | The desktop and browser app, built with [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework |
| `n_queens_problem_cli` | `crates/cli` | The command-line runner and the `parameter_sweep` example |

To use the library from Rust:

```rust
use n_queens_problem::min_conflicts::{self, MinConflictsConfig};

let result = min_conflicts::solve(MinConflictsConfig::new(8, 1_000, 42)).unwrap();
println!("{} with {} conflicts", result.stop_reason(), result.best_chromosome().get_conflicts_sum());
```

`ga::build_genetic_algorithm()` builds the genetic algorithm. `run::Run` steps either solver in time-boxed slices, which is how the app shows live progress. The [API reference](https://andreashdez.com/n_queens_problem/api/) describes both.

## License

[MIT](LICENSE). The fonts in `assets/fonts`, which the Linux and browser builds include, are under the SIL Open Font License: [IBM Plex Sans](assets/fonts/IBMPlexSans-LICENSE.txt) and two glyphs of [Noto Sans Symbols 2](assets/fonts/NotoSansSymbols2-LICENSE.txt).
