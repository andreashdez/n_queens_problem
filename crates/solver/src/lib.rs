//! N-Queens solvers: a genetic algorithm and a min-conflicts baseline.
//!
//! Start with [`run::Run`], which drives either solver through one interface and
//! hands back the best board between slices of work:
//!
//! ```
//! use std::time::Duration;
//!
//! use n_queens_problem::{
//!     Solver,
//!     ga::StopReason,
//!     run::{Run, RunConfig},
//! };
//!
//! let mut run = Run::start(RunConfig::new(Solver::Ga, 18, 42))?;
//! while run.step_for(Duration::from_millis(16)) {
//!     let progress = run.progress();
//!     println!(
//!         "epoch {}: {} conflicts",
//!         progress.iteration,
//!         progress.board.get_conflicts_sum(),
//!     );
//! }
//!
//! let progress = run.progress();
//! assert_eq!(progress.stop_reason, Some(StopReason::Solved));
//! println!("rows by column: {:?}", progress.board.get_positions());
//! # Ok::<(), n_queens_problem::run::RunError>(())
//! ```
//!
//! To run one solver to the end, call [`min_conflicts::solve`] or
//! [`ga::GeneticAlgorithm::run_algorithm`] instead.
//!
//! # Boards
//!
//! A board is one row number per column, both counted from zero. The rows are always
//! a permutation, so queens never share a row or a column and only diagonals can
//! conflict. Conflict counts are pairs of queens on the same diagonal, whether or not
//! another queen stands between them. Sizes 2 and 3 have no solution.
//!
//! # Seeds
//!
//! The same configuration and seed give the same run with the same version of this
//! crate and its dependencies. Only the measured times differ.
//!
//! [How it works](https://andreashdez.com/n_queens_problem/docs/how-it-works/) follows
//! both algorithms on real runs.

#![warn(missing_docs)]

pub mod ga;
pub mod min_conflicts;
pub mod run;
mod solver;

pub use solver::Solver;

// Compiles and runs the README's Rust example with the doc tests.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;

/// The generator behind every seeded run.
///
/// Named by algorithm because `rand` may change what `StdRng` is in any release,
/// which would silently change what every seed produces. In rand 0.10, `StdRng`
/// is this generator seeded the same way, so pinning it kept existing results.
/// `tests/reproducibility.rs` pins the results themselves.
pub(crate) type SeedRng = rand::rngs::ChaCha12Rng;
