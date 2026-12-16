//! A run or batch as CSV, and a run's settings as a command for the command-line edition.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

use n_queens_problem::{
    Solver,
    run::{Progress, RunConfig, Sample},
};

use super::batch::BatchRun;

const RUN_COLUMNS: &str = "solver,seed,board_size,target_population,max_epochs,mutation_rate,elite_ratio,offspring_ratio,min_diversity_ratio,selection_strategy,tournament_size,local_search_rate,local_search_attempts,stop_reason,final_epoch";
const SAMPLE_COLUMNS: &str = "restart_count,run_elapsed_ms,downsampled,epoch,best_conflicts_sum,average_conflicts_sum,current_conflicts_sum,diversity_ratio,restart";

/// For min-conflicts, `max_epochs` holds the pass limit and GA settings stay empty.
fn settings(config: &RunConfig) -> String {
    let ga = &config.ga;
    if config.solver == Solver::Ga {
        format!(
            "{},{},{},{},{},{},{},{},{},{}",
            ga.population,
            ga.max_epochs,
            ga.mutation_rate,
            ga.elite_ratio,
            ga.offspring_ratio,
            ga.min_diversity_ratio,
            ga.selection_strategy,
            ga.tournament_size,
            ga.local_search_rate,
            ga.local_search_attempts,
        )
    } else {
        format!(",{},,,,,,,,", config.max_passes)
    }
}

/// One row per finished seed, in table order. Use the actual seeds, since a
/// cancelled batch may have gaps, and retain sub-millisecond solver timings.
pub fn batch_csv(config: &RunConfig, runs: &[BatchRun]) -> String {
    let settings = settings(config);
    let mut output =
        String::with_capacity(RUN_COLUMNS.len() + 40 + runs.len() * (settings.len() + 80));
    let _ = writeln!(output, "{RUN_COLUMNS},best_conflicts_sum,run_elapsed_ms");
    for run in runs {
        let _ = writeln!(
            output,
            "{},{},{},{settings},{},{},{},{:.6}",
            config.solver,
            run.seed,
            config.size,
            run.stop_reason,
            run.iteration,
            run.best_conflicts,
            run.elapsed.as_secs_f64() * 1_000.0,
        );
    }
    output
}

/// A run's samples as CSV, with its settings and outcome on every row. A paused
/// run has an empty `stop_reason`. For min-conflicts, `epoch` is the pass and
/// `current_conflicts_sum` describes the board under repair.
pub fn csv(config: &RunConfig, progress: &Progress, samples: &[Sample]) -> String {
    let is_ga = config.solver == Solver::Ga;
    let settings = settings(config);
    // Thinned histories, such as runs kept in the history panel, skip iterations.
    let downsampled = samples
        .last()
        .is_some_and(|last| samples.len() != last.iteration as usize + 1);
    let run = format!(
        "{},{},{},{settings},{},{},{},{},{downsampled}",
        config.solver,
        config.seed,
        config.size,
        progress
            .stop_reason
            .map_or_else(String::new, |reason| reason.to_string()),
        progress.iteration,
        progress.restarts,
        progress.elapsed.as_millis(),
    );

    let mut output = String::with_capacity((samples.len() + 1) * (run.len() + 32));
    let _ = writeln!(output, "{RUN_COLUMNS},{SAMPLE_COLUMNS}");
    for sample in samples {
        let (average, current) = if is_ga {
            (sample.average_conflicts.to_string(), String::new())
        } else {
            (String::new(), format!("{:.0}", sample.average_conflicts))
        };
        let diversity = sample
            .diversity
            .map_or_else(String::new, |share| share.to_string());
        let _ = writeln!(
            output,
            "{run},{},{},{average},{current},{diversity},{}",
            sample.iteration, sample.best_conflicts, sample.restarted,
        );
    }
    output
}

/// Writes a run's CSV to `path`, replacing any file there.
pub fn write_csv(
    path: &Path,
    config: &RunConfig,
    progress: &Progress,
    samples: &[Sample],
) -> io::Result<()> {
    fs::write(path, csv(config, progress, samples))
}

/// A file name that says which run the CSV holds.
pub fn file_name(config: &RunConfig) -> String {
    format!(
        "n-queens-{}-{}x{}-seed-{}.csv",
        config.solver, config.size, config.size, config.seed
    )
}

/// Where the save dialog starts: Downloads if there is one, else the home directory.
pub fn export_directory() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

/// The command that runs `config` with the command-line crate, from a checkout of
/// this workspace. Every value is a number or a fixed word, so nothing needs shell
/// quoting. Min-conflicts leaves out the GA flags, which the CLI rejects for it.
pub fn cli_command(config: &RunConfig) -> String {
    let prefix = "cargo run --release --locked -p n_queens_problem_cli --";
    match config.solver {
        Solver::MinConflicts => format!(
            "{prefix} --solver min-conflicts --size {} --epochs {} --seed {}",
            config.size, config.max_passes, config.seed
        ),
        Solver::Ga => {
            let ga = &config.ga;
            format!(
                "{prefix} --size {} --population {} --epochs {} --seed {} --mutation-rate {} --elite-ratio {} --offspring-ratio {} --min-diversity-ratio {} --selection {} --tournament-size {} --local-search-rate {} --local-search-attempts {}",
                config.size,
                ga.population,
                ga.max_epochs,
                config.seed,
                ga.mutation_rate,
                ga.elite_ratio,
                ga.offspring_ratio,
                ga.min_diversity_ratio,
                ga.selection_strategy,
                ga.tournament_size,
                ga.local_search_rate,
                ga.local_search_attempts,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use n_queens_problem::{
        ga::{SelectionStrategy, StopReason},
        run::Run,
    };

    use super::*;

    fn finished(config: RunConfig) -> (Progress, Vec<Sample>) {
        let mut run = Run::start(config).unwrap();
        while run.step_for(Duration::from_millis(5)) {}
        (run.progress(), run.samples_since(0))
    }

    fn columns(line: &str) -> Vec<&str> {
        line.split(',').collect()
    }

    fn column<'a>(header: &str, row: &[&'a str], name: &str) -> &'a str {
        let index = columns(header)
            .iter()
            .position(|header| *header == name)
            .unwrap();
        row[index]
    }

    #[test]
    fn csv_has_one_rectangular_row_per_sample() {
        for solver in Solver::ALL {
            let config = RunConfig::new(solver, 16, 5);
            let (progress, samples) = finished(config);
            let csv = csv(&config, &progress, &samples);
            let lines: Vec<&str> = csv.lines().collect();
            let header = lines[0];
            assert_eq!(lines.len(), samples.len() + 1, "{solver}");
            let width = columns(header).len();
            assert!(
                lines.iter().all(|line| columns(line).len() == width),
                "{solver}"
            );

            let first = columns(lines[1]);
            let last = columns(lines.last().unwrap());
            assert_eq!(column(header, &first, "solver"), solver.name());
            assert_eq!(column(header, &first, "epoch"), "0");
            assert_eq!(column(header, &last, "best_conflicts_sum"), "0");
            assert_eq!(column(header, &last, "stop_reason"), "solved");
            assert_eq!(column(header, &last, "downsampled"), "false");
            assert_eq!(
                column(header, &last, "final_epoch"),
                progress.iteration.to_string()
            );
            match solver {
                Solver::Ga => {
                    assert_eq!(column(header, &first, "target_population"), "500");
                    assert_eq!(column(header, &first, "max_epochs"), "5000");
                    assert_ne!(column(header, &first, "diversity_ratio"), "");
                    assert_eq!(column(header, &first, "current_conflicts_sum"), "");
                }
                Solver::MinConflicts => {
                    assert_eq!(column(header, &first, "target_population"), "");
                    assert_eq!(column(header, &first, "max_epochs"), "1000");
                    assert_eq!(column(header, &first, "average_conflicts_sum"), "");
                    assert_ne!(column(header, &first, "current_conflicts_sum"), "");
                }
            }
        }
    }

    #[test]
    fn thinned_histories_are_marked_downsampled() {
        let config = RunConfig::new(Solver::Ga, 16, 5);
        let (progress, samples) = finished(config);
        let thinned: Vec<Sample> = samples.iter().step_by(2).copied().collect();
        let csv = csv(&config, &progress, &thinned);
        let last = columns(csv.lines().last().unwrap());
        assert_eq!(
            column(csv.lines().next().unwrap(), &last, "downsampled"),
            "true"
        );
    }

    /// The CSV has no quoting, so no value written as text may contain a separator.
    #[test]
    fn every_strategy_and_stop_reason_keeps_rows_rectangular() {
        let mut config = RunConfig::new(Solver::Ga, 8, 5);
        let (mut progress, samples) = finished(config);
        let width = columns(RUN_COLUMNS).len() + columns(SAMPLE_COLUMNS).len();
        for strategy in [SelectionStrategy::Roulette, SelectionStrategy::Tournament] {
            for reason in [
                StopReason::Solved,
                StopReason::EpochLimit,
                StopReason::Cancelled,
                StopReason::Unsolvable,
            ] {
                config.ga.selection_strategy = strategy;
                progress.stop_reason = Some(reason);
                let csv = csv(&config, &progress, &samples);
                assert!(!csv.contains('"'), "{strategy} {reason}");
                assert!(
                    csv.lines().all(|line| columns(line).len() == width),
                    "{strategy} {reason}"
                );
            }
        }
    }

    #[test]
    fn batch_export_preserves_partial_out_of_order_results_and_their_settings() {
        let runs = [
            BatchRun {
                seed: 1,
                stop_reason: StopReason::EpochLimit,
                iteration: 37,
                best_conflicts: 4,
                elapsed: Duration::from_micros(450),
            },
            BatchRun {
                seed: u64::MAX,
                stop_reason: StopReason::Solved,
                iteration: 11,
                best_conflicts: 0,
                elapsed: Duration::from_millis(17),
            },
        ];
        for solver in Solver::ALL {
            let mut config = RunConfig::new(solver, 19, u64::MAX - 1);
            config.ga.max_epochs = 37;
            config.ga.population = 125;
            config.max_passes = 37;
            let file = batch_csv(&config, &runs);
            let mut lines = file.lines();
            let header = lines.next().unwrap();
            let first = columns(lines.next().unwrap());
            let second = columns(lines.next().unwrap());
            assert!(lines.next().is_none());
            for row in [&first, &second] {
                assert_eq!(row.len(), columns(header).len());
                assert_eq!(column(header, row, "solver"), solver.name());
                assert_eq!(column(header, row, "board_size"), "19");
                assert_eq!(column(header, row, "max_epochs"), "37");
                assert_eq!(
                    column(header, row, "target_population"),
                    if solver == Solver::Ga { "125" } else { "" }
                );
            }
            assert_eq!(column(header, &first, "seed"), "1");
            assert_eq!(
                column(header, &first, "stop_reason"),
                StopReason::EpochLimit.to_string()
            );
            assert_eq!(column(header, &first, "final_epoch"), "37");
            assert_eq!(column(header, &first, "best_conflicts_sum"), "4");
            assert_eq!(column(header, &first, "run_elapsed_ms"), "0.450000");
            assert_eq!(column(header, &second, "seed"), u64::MAX.to_string());
            assert_eq!(column(header, &second, "stop_reason"), "solved");
            assert_eq!(column(header, &second, "final_epoch"), "11");
            assert_eq!(column(header, &second, "best_conflicts_sum"), "0");
        }
    }

    #[test]
    fn write_csv_replaces_an_existing_file() {
        let config = RunConfig::new(Solver::MinConflicts, 8, 1);
        let (progress, samples) = finished(config);
        let path = std::env::temp_dir().join(format!("n_queens_export_{}.csv", std::process::id()));
        fs::write(
            &path,
            "old contents that are longer than nothing\n".repeat(100),
        )
        .unwrap();
        write_csv(&path, &config, &progress, &samples).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            csv(&config, &progress, &samples)
        );
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn cli_command_spells_out_the_settings() {
        let ga = RunConfig::new(Solver::Ga, 18, 42);
        assert_eq!(
            cli_command(&ga),
            "cargo run --release --locked -p n_queens_problem_cli -- --size 18 --population 500 --epochs 5000 --seed 42 --mutation-rate 0.16 --elite-ratio 0.1 --offspring-ratio 0.5 --min-diversity-ratio 0.1 --selection tournament --tournament-size 3 --local-search-rate 0 --local-search-attempts 8"
        );

        let mut min_conflicts = RunConfig::new(Solver::MinConflicts, 100, u64::MAX);
        min_conflicts.max_passes = 50;
        assert_eq!(
            cli_command(&min_conflicts),
            "cargo run --release --locked -p n_queens_problem_cli -- --solver min-conflicts --size 100 --epochs 50 --seed 18446744073709551615"
        );
    }

    #[test]
    fn file_names_identify_the_run() {
        assert_eq!(
            file_name(&RunConfig::new(Solver::MinConflicts, 12, 7)),
            "n-queens-min-conflicts-12x12-seed-7.csv"
        );
    }
}
