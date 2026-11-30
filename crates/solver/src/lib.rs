//! N-Queens solvers: a genetic algorithm and a min-conflicts baseline, plus [`run::Run`],
//! which steps either one in time-boxed slices.

pub mod ga;
pub mod min_conflicts;
pub mod run;
mod solver;

pub use solver::Solver;

/// The generator behind every seeded run.
///
/// Named by algorithm because `rand` may change what `StdRng` is in any release,
/// which would silently change what every seed produces. In rand 0.10, `StdRng`
/// is this generator seeded the same way, so pinning it kept existing results.
/// `tests/reproducibility.rs` pins the results themselves.
pub(crate) type SeedRng = rand::rngs::ChaCha12Rng;
