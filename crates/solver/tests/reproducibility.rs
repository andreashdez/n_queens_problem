//! Exact results for fixed seeds. A seed must keep producing the same run across
//! dependency updates, so the CLI, the GUI, and recorded benchmarks stay comparable.
//! If a `rand` update or a solver change alters these, the change is deliberate only
//! if the new values are written down here and the change is called out.

use n_queens_problem::{
    ga::{self, GaConfig, StopReason},
    min_conflicts::{self, MinConflictsConfig},
};

#[test]
fn ga_seed_reproduces_its_run() {
    let mut solver = ga::build_genetic_algorithm(GaConfig::new(18, 500, 5_000, 42)).unwrap();
    let metrics = solver.run_algorithm();
    assert_eq!(metrics.stop_reason(), StopReason::Solved);
    assert_eq!(metrics.solved_epoch(), Some(39));
    assert_eq!(
        solver.get_best_chromosome().get_positions(),
        [3, 5, 13, 4, 0, 7, 12, 2, 15, 17, 10, 16, 1, 11, 8, 6, 9, 14]
    );
}

/// The run's best board and per-epoch conflicts on a rayon pool of `threads`.
fn ga_run_on_threads(threads: usize) -> (Vec<u16>, Vec<(u32, u32, u32)>) {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        // 1,000 offspring an epoch is past the size where crossover goes parallel,
        // and local search draws its own candidates.
        let config = GaConfig::new(24, 2_000, 20, 7).with_local_search_rate(0.05);
        let mut solver = ga::build_genetic_algorithm(config).unwrap();
        let mut epochs = Vec::new();
        solver.run_algorithm_with_progress(|snapshot| {
            let metrics = snapshot.metrics();
            epochs.push((
                metrics.epoch(),
                metrics.best_conflicts_sum(),
                metrics.average_conflicts_sum().to_bits(),
            ));
            true
        });
        (
            solver.get_best_chromosome().get_positions().to_vec(),
            epochs,
        )
    })
}

#[test]
fn ga_results_do_not_depend_on_the_thread_count() {
    let single = ga_run_on_threads(1);
    assert!(
        single.1.len() > 1,
        "the run lasts more than its starting epoch"
    );
    assert_eq!(single, ga_run_on_threads(4));
}

#[test]
fn unsolved_ga_seed_reproduces_its_best_board() {
    let mut solver = ga::build_genetic_algorithm(GaConfig::new(32, 200, 25, 7)).unwrap();
    let metrics = solver.run_algorithm();
    assert_eq!(metrics.stop_reason(), StopReason::EpochLimit);
    let best = solver.get_best_chromosome();
    assert_eq!(best.get_conflicts_sum(), 5);
    assert_eq!(
        best.get_positions(),
        [
            4, 24, 16, 9, 23, 15, 17, 25, 8, 26, 12, 31, 28, 20, 3, 11, 29, 2, 5, 13, 18, 30, 14,
            0, 10, 22, 27, 7, 21, 19, 1, 6
        ]
    );
}

#[test]
fn min_conflicts_seed_reproduces_its_run() {
    let result = min_conflicts::solve(MinConflictsConfig::new(64, 1_000, 42)).unwrap();
    assert_eq!(result.stop_reason(), StopReason::Solved);
    assert_eq!(
        (result.passes(), result.swaps(), result.restarts()),
        (16, 25, 6)
    );
    assert_eq!(
        result.best_chromosome().get_positions(),
        [
            46, 42, 7, 50, 4, 61, 17, 13, 36, 30, 52, 48, 38, 44, 18, 22, 19, 60, 16, 37, 43, 8,
            58, 31, 63, 49, 23, 15, 20, 62, 11, 27, 33, 0, 6, 47, 9, 57, 40, 29, 24, 26, 56, 12,
            59, 55, 5, 25, 41, 3, 45, 34, 32, 28, 53, 21, 14, 51, 2, 10, 1, 35, 39, 54
        ]
    );
}
