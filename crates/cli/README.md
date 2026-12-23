# N-Queens in Rust (CLI)

A genetic algorithm that places N queens on an N×N board without sharing a row, column, or diagonal. Run seeded experiments from the command line or use the Rust library.

This is the command-line crate of the N-Queens workspace. It shares the solver library, `n_queens_problem` in `crates/solver`, with the desktop and browser app in `crates/gpui`, so a seed gives the same run in both. Run the commands below from the workspace root.

## Get started

You need Git and Rust with Cargo. The repository selects stable Rust through `rust-toolchain.toml`. The first build downloads and compiles dependencies.

```bash
cargo run --release --locked -p n_queens_problem_cli -- --size 18 --seed 42
```

This prints progress, a result summary, and the best board. **Zero conflicts means solved.** `epoch_limit` means the search used its budget without finding a solution; sizes 2 and 3 normally stop immediately as `unsolvable`. Check the stop reason, since unsolved runs still return a successful process exit status; add `--fail-unsolved` to exit with status 1 instead.

Add `--json` for machine-readable output, `--metrics-csv run.csv` to record every epoch, or `--help` for all options. Add `--solver min-conflicts` to compare against a fast min-conflicts local-search baseline. CLI CSV export replaces an existing file at the selected path.

A fixed seed reproduces a run with the same implementation and dependencies. Keep the source revision and lockfile when comparing results.

## Library

```rust
use n_queens_problem::ga::{self, GaConfig, RunOptions};

fn main() -> Result<(), ga::GaConfigError> {
    let mut solver = ga::build_genetic_algorithm(GaConfig::new(18, 4_000, 200, 42))?;
    let metrics = solver.run_algorithm_with_options(
        RunOptions {
            allow_unsolvable: false,
            collect_history: false,
            profile: true,
        },
        |snapshot| {
            println!("epoch {}", snapshot.metrics().epoch());
            true // return false to cancel after this completed epoch
        },
    );
    println!("{}", metrics.stop_reason());
    Ok(())
}
```

`min_conflicts::solve()` runs the non-evolutionary min-conflicts baseline on a single board.

## Benchmarks and tuning

Start with the shipped defaults. The [benchmark report](../../benchmarks/README.md) records measured configurations, how the defaults were chosen, and how to reproduce each experiment with the `parameter_sweep` example.

## Development

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --workspace --all-features
cargo test -p n_queens_problem_cli --all-features --examples
```

## License

[MIT](../../LICENSE)
