//! Running a search: the run controls, and the background driver that steps a run
//! in frame-sized slices while the window stays responsive.
//!
//! A run is owned by exactly one place at a time: a background driver task while it
//! plays or takes a step, or [`Phase::Paused`] while it waits. Pausing hands the run
//! back to the app, so a paused run costs nothing.

use std::{rc::Rc, time::Duration};

use gpui::{AsyncApp, Context, Priority, Task, WeakEntity};
use n_queens_problem::{
    ga::StopReason,
    run::{Progress, Run, RunConfig, Sample},
};
use web_time::Instant;

use super::{ChartTab, NQueensApp, Samples, Timeline};

/// Solver time per slice; about one frame, so progress redraws at roughly display rate.
/// In a browser the solver shares its thread with the window, which gets the other half.
const SLICE_BUDGET: Duration =
    Duration::from_millis(if cfg!(target_family = "wasm") { 8 } else { 16 });
/// How often a speed-limited run checks whether it may take more steps.
pub(super) const PACE_TICK: Duration = Duration::from_millis(16);
/// The board on screen goes before a batch, whose workers take every core.
pub(super) const LIVE_PRIORITY: Priority = Priority::High;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Speed {
    Slow,
    Medium,
    Fast,
    Max,
}

impl Speed {
    pub(super) const ALL: [Self; 4] = [Self::Slow, Self::Medium, Self::Fast, Self::Max];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Slow => "10/s",
            Self::Medium => "100/s",
            Self::Fast => "1k/s",
            Self::Max => "Max",
        }
    }

    /// The name saved in the settings file.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Medium => "medium",
            Self::Fast => "fast",
            Self::Max => "max",
        }
    }

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|speed| speed.name() == name)
    }

    /// The most epochs or passes per second, or `None` for as fast as possible.
    pub(super) const fn steps_per_second(self) -> Option<u32> {
        match self {
            Self::Slow => Some(10),
            Self::Medium => Some(100),
            Self::Fast => Some(1_000),
            Self::Max => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drive {
    /// Step until the run finishes or is paused or stopped.
    Play,
    /// Take one step, or show a new run's starting board, then pause.
    Step,
}

pub(super) enum Phase {
    /// No run in progress. The board shows the last result, if any.
    Idle,
    /// A background task owns the run. Dropping the task cancels it.
    Driving { mode: Drive, _task: Task<()> },
    /// The run waits here until Run, Step, or Stop.
    Paused(Box<Run>),
}

/// What the app asks of a playing run; the driver checks between slices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Request {
    Pause,
    Stop,
}

/// Keep the original result intact while a seeded search reconstructs its boards.
/// A reopened history entry may only have a downsampled chart.
pub(super) struct Replay {
    original: Rc<Progress>,
    samples: Samples,
    entry: Option<u32>,
    pub(super) speed: Speed,
}

enum Source {
    New(RunConfig),
    Resume(Box<Run>),
}

impl NQueensApp {
    /// Run when idle, resume when paused, pause when playing.
    pub(super) fn toggle_run(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.pause(cx);
        } else {
            self.run(cx);
        }
    }

    pub(super) const fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    pub(super) const fn is_paused(&self) -> bool {
        matches!(self.phase, Phase::Paused(_))
    }

    pub(super) const fn is_playing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Driving {
                mode: Drive::Play,
                ..
            }
        )
    }

    pub(super) const fn can_reset(&self) -> bool {
        !self.is_idle() || self.progress.is_some() || self.error.is_some()
    }

    /// Whether Step applies: no driver owns the run.
    pub(super) const fn can_step(&self) -> bool {
        !matches!(self.phase, Phase::Driving { .. })
    }

    pub(super) fn can_replay(&self) -> bool {
        self.is_idle() && self.progress.as_deref().is_some_and(Progress::is_finished)
    }

    pub(super) fn playback_speed(&self) -> Speed {
        self.replay
            .as_ref()
            .map_or(self.speed, |replay| replay.speed)
    }

    pub(super) fn replay(&mut self, cx: &mut Context<Self>) {
        if !self.can_replay() {
            return;
        }
        let Some(original) = self.progress.take() else {
            return;
        };
        self.replay = Some(Replay {
            original,
            samples: std::mem::take(&mut self.history),
            entry: self.shown_entry,
            // A full-speed run can finish before the next frame.
            speed: if self.speed == Speed::Max {
                Speed::Slow
            } else {
                self.speed
            },
        });
        self.run(cx);
    }

    fn end_replay(&mut self) {
        if let Some(replay) = self.replay.take() {
            self.phase = Phase::Idle;
            self.request = None;
            self.return_to_latest();
            self.timeline.remember(Rc::clone(&replay.original));
            self.update_board(replay.original);
            self.history = replay.samples;
            self.shown_entry = replay.entry.filter(|id| self.runs.get(*id).is_some());
            self.chart_span = None;
        }
    }

    /// Starts a new run, or resumes a paused one.
    pub(super) fn run(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.take_source() {
            self.drive(source, Drive::Play, cx);
        }
    }

    /// Takes one step of a paused run, or starts a new run paused on its starting board.
    pub(super) fn step(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.take_source() {
            self.drive(source, Drive::Step, cx);
        }
    }

    /// The paused run, or settings for a new one; `None` while a driver owns the run.
    fn take_source(&mut self) -> Option<Source> {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => Some(Source::New(self.config)),
            Phase::Paused(run) => Some(Source::Resume(run)),
            driving @ Phase::Driving { .. } => {
                self.phase = driving;
                None
            }
        }
    }

    pub(super) fn pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.request = Some(Request::Pause);
            cx.notify();
        }
    }

    /// Cancels the run but keeps its board.
    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        self.return_to_latest();
        if self.replay.is_some() {
            self.reset_motion();
            self.end_replay();
            cx.notify();
            return;
        }
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Paused(mut run) => self.cancel_paused(&mut run),
            driving @ Phase::Driving { .. } => {
                self.phase = driving;
                self.request = Some(Request::Stop);
            }
        }
        cx.notify();
    }

    fn cancel_paused(&mut self, run: &mut Run) {
        run.cancel();
        self.progress = Some(Rc::new(run.progress()));
        self.record_run();
    }

    /// Escape puts a hint away or closes the drawer, and then leaves timeline inspection
    /// before stopping a run or clearing selection.
    pub(super) fn escape(&mut self, cx: &mut Context<Self>) {
        if self.explained.take().is_some() || self.close_drawer(cx) {
            cx.notify();
        } else if self.timeline.inspecting() || self.compare_cursor().is_some() {
            self.return_to_latest();
            cx.notify();
        } else if self.is_idle() {
            if self.selected_queen.take().is_some() {
                cx.notify();
            }
        } else {
            self.stop(cx);
        }
    }

    /// Ends any run at once, recording it in the history as stopped, and clears the board.
    pub(super) fn reset(&mut self, cx: &mut Context<Self>) {
        self.end_replay();
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Paused(mut run) => self.cancel_paused(&mut run),
            // Dropping the driver cancels the run, so its last report stands for it.
            Phase::Driving { .. } => {
                if let Some(progress) = &mut self.progress {
                    Rc::make_mut(progress)
                        .stop_reason
                        .get_or_insert(StopReason::Cancelled);
                }
                self.record_run();
            }
        }
        self.request = None;
        self.progress = None;
        self.error = None;
        self.clear_shown_run();
        cx.notify();
    }

    /// Forgets what the board and charts show about the last run.
    fn clear_shown_run(&mut self) {
        self.reset_motion();
        self.timeline = Timeline::default();
        self.chart_hover = None;
        self.history.clear();
        self.selected_queen = None;
        self.shown_entry = None;
        self.show_result = false;
        self.map_drag = None;
        self.chart_span = None;
        self.chart_drag = None;
        self.chart_tab = ChartTab::Run;
    }

    fn drive(&mut self, source: Source, mode: Drive, cx: &mut Context<Self>) {
        self.return_to_latest();
        if matches!(source, Source::New(_)) {
            self.progress = None;
            self.error = None;
            self.clear_shown_run();
        }
        self.request = None;
        let replay_end = self.replay.as_ref().map(|replay| replay.original.iteration);
        let task =
            cx.spawn(async move |this, cx| drive_run(this, cx, source, mode, replay_end).await);
        // Replacing the phase drops any earlier driver, which cancels it.
        self.phase = Phase::Driving { mode, _task: task };
        cx.notify();
    }

    fn show_progress(&mut self, progress: Progress, samples: Vec<Sample>, cx: &mut Context<Self>) {
        self.history.extend(samples);
        if !self.timeline.inspecting() {
            self.animate_report(&progress, cx);
        }
        if self.replay.is_some() && self.at_end(&progress) {
            self.end_replay();
        } else {
            let finished = progress.is_finished();
            let progress = Rc::new(progress);
            self.timeline.remember(Rc::clone(&progress));
            self.update_board(progress);
            if finished {
                self.phase = Phase::Idle;
                self.request = None;
                self.record_run();
            }
        }
        cx.notify();
    }

    /// Takes a run back from its driver: it pauses, or stops if Stop was pressed.
    fn park(&mut self, mut run: Box<Run>, cx: &mut Context<Self>) {
        if self.request == Some(Request::Stop) {
            run.cancel();
        }
        self.request = None;
        let samples = run.samples_since(self.history.len());
        let progress = run.progress();
        if !self.at_end(&progress) {
            self.phase = Phase::Paused(run);
        }
        self.show_progress(progress, samples, cx);
    }

    fn at_end(&self, progress: &Progress) -> bool {
        progress.is_finished()
            || self
                .replay
                .as_ref()
                .is_some_and(|replay| progress.iteration >= replay.original.iteration)
    }

    /// Adds the finished run on the board to the history, which then shows it as
    /// current, and saves the history.
    fn record_run(&mut self) {
        if let Some(progress) = self
            .progress
            .as_deref()
            .filter(|progress| progress.is_finished())
            .cloned()
        {
            let id = self.runs.record(self.config, progress, &self.history);
            self.write_history();
            self.shown_entry = Some(id);
            self.show_result = true;
            if self.runs.pair().is_none() && self.chart_tab == ChartTab::Compare {
                self.chart_tab = ChartTab::Run;
            }
        }
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.reset_motion();
        self.phase = Phase::Idle;
        self.request = None;
        self.end_replay();
        self.error = Some(message.into());
        cx.notify();
    }
}

/// Steps a run in the background until it finishes, or hands it back to the app to pause.
#[allow(
    clippy::future_not_send,
    reason = "The driver runs on gpui's foreground executor; only the solver slices move to worker threads."
)]
async fn drive_run(
    this: WeakEntity<NQueensApp>,
    cx: &mut AsyncApp,
    source: Source,
    mode: Drive,
    replay_end: Option<u32>,
) {
    let background = cx.background_executor().clone();
    let (mut run, is_new) = match source {
        Source::Resume(run) => (run, false),
        Source::New(config) => {
            match background
                .spawn_with_priority(
                    LIVE_PRIORITY,
                    async move { Run::start(config).map(Box::new) },
                )
                .await
            {
                Ok(run) => (run, true),
                Err(error) => {
                    log::error!("invalid run config: {error}");
                    this.update(cx, |app, cx| app.fail(error.to_string(), cx))
                        .ok();
                    return;
                }
            }
        }
    };

    if mode == Drive::Step {
        // A new run first shows its starting board; later steps advance one at a time.
        if !is_new {
            run = background
                .spawn_with_priority(LIVE_PRIORITY, async move {
                    run.step_up_to(1, SLICE_BUDGET);
                    run
                })
                .await;
        }
        this.update(cx, |app, cx| app.park(run, cx)).ok();
        return;
    }

    // The app already holds a resumed run's history, so send only what comes next.
    let mut sent = if is_new { 0 } else { run.sample_count() };
    let mut pacer = Pacer::new(Instant::now());
    // Start a replay on the initial board and give it one playback interval.
    if is_new && replay_end.is_some() {
        pacer.credit = 0.0;
    }
    loop {
        let Ok((request, speed)) = this.update(cx, |app, _| (app.request, app.playback_speed()))
        else {
            return;
        };
        if request.is_some() {
            this.update(cx, |app, cx| app.park(run, cx)).ok();
            return;
        }
        let max_steps = if replay_end.is_some() && sent == 0 {
            0
        } else {
            match speed.steps_per_second() {
                None => u32::MAX,
                Some(rate) => match pacer.allowance(rate, Instant::now()) {
                    0 => {
                        background.timer(PACE_TICK).await;
                        continue;
                    }
                    allowed => allowed,
                },
            }
        };
        // A stopped run can end before the solver's own limit. Each sample
        // corresponds to one iteration, including the starting board at zero.
        let max_steps = replay_end.map_or(max_steps, |end| {
            let iteration = u32::try_from(sent.saturating_sub(1)).unwrap_or(u32::MAX);
            max_steps.min(end.saturating_sub(iteration))
        });

        let (returned, progress, samples, boards) = background
            .spawn_with_priority(LIVE_PRIORITY, async move {
                let mut boards = Vec::new();
                if sent == 0 && max_steps > 0 {
                    boards.push(run.progress());
                }
                run.step_with_improvements(max_steps, SLICE_BUDGET, |run| {
                    boards.push(run.progress());
                });
                let samples = run.samples_since(sent);
                let progress = run.progress();
                (run, progress, samples, boards)
            })
            .await;
        run = returned;
        sent += samples.len();

        let playing = this.update(cx, |app, cx| {
            for board in boards {
                app.timeline.remember(Rc::new(board));
            }
            app.show_progress(progress, samples, cx);
            app.is_playing()
        });
        if !matches!(playing, Ok(true)) {
            return;
        }
    }
}

/// Spreads a speed limit's steps over time: credit builds up at the step rate and
/// each step spends one.
struct Pacer {
    credit: f64,
    last: Instant,
}

impl Pacer {
    const fn new(now: Instant) -> Self {
        // Start with one step's credit, so a run starts moving at once.
        Self {
            credit: 1.0,
            last: now,
        }
    }

    /// How many steps may be taken at `now`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The credit is non-negative and capped well below u32::MAX."
    )]
    fn allowance(&mut self, steps_per_second: u32, now: Instant) -> u32 {
        let rate = f64::from(steps_per_second);
        // Cap the credit at a tenth of a second, so a stall doesn't cause a burst.
        self.credit = rate
            .mul_add(now.duration_since(self.last).as_secs_f64(), self.credit)
            .min(rate.mul_add(0.1, 1.0));
        self.last = now;
        let allowed = self.credit.floor();
        self.credit -= allowed;
        allowed as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pacer_spreads_steps_at_the_rate_and_caps_bursts() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut pacer = Pacer::new(start);
        assert_eq!(pacer.allowance(100, start), 1, "the first step is free");
        assert_eq!(pacer.allowance(100, start), 0);
        // 25 ms at 100 steps a second is 2.5 steps: two now, and half a step kept.
        assert_eq!(pacer.allowance(100, at(25)), 2);
        assert_eq!(pacer.allowance(100, at(30)), 1);
        // A long stall earns at most a tenth of a second's steps, plus one.
        assert_eq!(pacer.allowance(100, at(10_030)), 11);
    }
}
