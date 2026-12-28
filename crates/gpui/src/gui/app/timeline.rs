//! The chart cursor is independent of the run. Both solvers replace the best
//! board only on strict improvement, so a conflict count identifies one board
//! across an entire plateau, even when only some chart samples were saved.

use std::{collections::VecDeque, rc::Rc, time::Duration};

use gpui::{Context, Task};
use n_queens_problem::run::{Progress, Run, Sample};

use super::{NQueensApp, driver::LIVE_PRIORITY};

/// Bound the active run's snapshots, including lazily calculated conflicts.
const CACHE_BYTES: usize = 8 * 1024 * 1024;
/// Shorter in a browser, where the rebuild holds up the window.
const REBUILD_SLICE: Duration =
    Duration::from_millis(if cfg!(target_family = "wasm") { 8 } else { 12 });

#[derive(Default)]
pub(super) struct Timeline {
    boards: VecDeque<Rc<Progress>>,
    pub(super) pin: Option<Sample>,
    pub(super) target: Option<Sample>,
    preview: Option<Rc<Progress>>,
    rebuild: Option<Task<()>>,
    pub(super) unavailable: bool,
}

impl Timeline {
    pub(super) fn remember(&mut self, progress: Rc<Progress>) {
        let count = progress.board.get_conflicts_sum();
        if self
            .boards
            .iter()
            .rev()
            .any(|p| p.board.get_conflicts_sum() == count)
        {
            return;
        }
        let bytes = size_of::<Progress>()
            + 32
            + progress.board.get_positions().len() * 6
            + progress.swaps.len() * 4;
        let capacity = (CACHE_BYTES / bytes).max(1);
        while self.boards.len() >= capacity {
            self.boards.pop_front();
        }
        self.boards.push_back(progress);
    }

    fn lookup(&self, sample: Sample) -> Option<Rc<Progress>> {
        self.boards
            .iter()
            .rev()
            .find(|p| p.board.get_conflicts_sum() == sample.best_conflicts)
            .cloned()
    }

    pub(super) const fn loading(&self) -> bool {
        self.rebuild.is_some()
    }

    pub(super) const fn inspecting(&self) -> bool {
        self.target.is_some()
    }

    pub(super) fn pinned(&self) -> bool {
        self.pin.is_some_and(|pin| {
            self.target
                .is_some_and(|target| pin.iteration == target.iteration)
        })
    }

    fn clear(&mut self) {
        self.pin = None;
        self.target = None;
        self.preview = None;
        self.rebuild = None;
        self.unavailable = false;
    }
}

impl NQueensApp {
    /// Board interactions use the preview. Run controls, exports and recording
    /// continue to use the driver's actual progress.
    pub(super) const fn displayed(&self) -> Option<&Rc<Progress>> {
        if self.timeline.inspecting() {
            self.timeline.preview.as_ref()
        } else {
            self.progress.as_ref()
        }
    }

    pub(super) fn displayed_iteration(&self) -> Option<u32> {
        if self.timeline.inspecting() {
            return self.timeline.target.map(|sample| sample.iteration);
        }
        self.progress.as_ref().map(|progress| progress.iteration)
    }

    pub(super) fn return_to_latest(&mut self) {
        self.timeline.clear();
        self.compare_pin = None;
        self.chart_hover = None;
        self.chart_drag = None;
    }

    pub(super) fn inspect_sample(&mut self, sample: Option<Sample>, cx: &mut Context<Self>) {
        let target = sample.or(self.timeline.pin);
        if self.timeline.target.map(|s| s.iteration) == target.map(|s| s.iteration) {
            return;
        }
        self.timeline.target = target;
        self.timeline.unavailable = false;
        self.timeline.preview = None;
        if let Some(target) = target {
            self.reset_motion();
            self.timeline.preview = self.timeline.lookup(target);
            if self.timeline.preview.is_none() {
                self.rebuild_missing_boards(cx);
            } else {
                self.timeline.rebuild = None;
            }
        } else {
            self.timeline.rebuild = None;
        }
        cx.notify();
    }

    /// Older history entries and evicted snapshots have only chart data. Run
    /// one seeded reconstruction at a time, following the latest cursor request
    /// between slices. Dropping the task cancels it after the in-flight slice.
    fn rebuild_missing_boards(&mut self, cx: &Context<Self>) {
        if self.timeline.rebuild.is_some() {
            return;
        }
        let config = self.config;
        self.timeline.rebuild = Some(cx.spawn(async move |this, cx| {
            let background = cx.background_executor().clone();
            let Ok(mut run) = background
                .spawn_with_priority(LIVE_PRIORITY, async move { Run::start(config) })
                .await
            else {
                this.update(cx, Self::finish_rebuild).ok();
                return;
            };
            let mut first = true;
            loop {
                let Ok(Some(target)) = this.read_with(cx, |app, _| app.timeline.target) else {
                    break;
                };
                let (next, boards) = background
                    .spawn_with_priority(LIVE_PRIORITY, async move {
                        let mut boards = Vec::new();
                        if first {
                            boards.push(run.progress());
                        }
                        let iteration =
                            u32::try_from(run.sample_count().saturating_sub(1)).unwrap_or(u32::MAX);
                        run.step_with_improvements(
                            target.iteration.saturating_sub(iteration),
                            REBUILD_SLICE,
                            |run| {
                                boards.push(run.progress());
                            },
                        );
                        (run, boards)
                    })
                    .await;
                first = false;
                run = next;
                let done = this.update(cx, |app, cx| {
                    for board in boards {
                        app.timeline.remember(Rc::new(board));
                    }
                    let reached = app.timeline.target.is_none_or(|s| {
                        run.sample_count() > s.iteration as usize
                            || app.timeline.lookup(s).is_some()
                    });
                    if reached || run.is_finished() {
                        app.finish_rebuild(cx);
                        true
                    } else {
                        false
                    }
                });
                if !matches!(done, Ok(false)) {
                    break;
                }
            }
        }));
    }

    fn finish_rebuild(&mut self, cx: &mut Context<Self>) {
        self.timeline.rebuild = None;
        if let Some(target) = self.timeline.target {
            self.timeline.preview = self.timeline.lookup(target);
            self.timeline.unavailable = self.timeline.preview.is_none();
        }
        cx.notify();
    }
}
