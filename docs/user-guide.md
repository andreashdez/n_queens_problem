# User guide

How to use the N-Queens app, on the desktop or [in a browser](https://andreashdez.com/n_queens_problem/). Hover over any button or value to see what it does, its shortcut, or why it is disabled. **Help** in the toolbar, or F1, opens this guide.

- [Run a search](#run-a-search)
- [Change the settings](#change-the-settings)
- [Read the statistics](#read-the-statistics)
- [Inspect the board](#inspect-the-board)
- [Explore the timeline](#explore-the-timeline)
- [Replay a run](#replay-a-run)
- [Compare earlier runs](#compare-earlier-runs)
- [Run a batch](#run-a-batch)
- [Export and reproduce a run](#export-and-reproduce-a-run)
- [Arrange the window](#arrange-the-window)
- [Change the appearance](#change-the-appearance)
- Reference: [keyboard shortcuts](#keyboard-shortcuts), [links](#links), [CSV export](#csv-export), [saved files](#saved-files), [browser differences](#browser-differences)

## Run a search

1. In the **Settings** tab, pick a solver, a board size from 4 to 5,000, and a seed. Or pick a preset, which sets everything but the seed.
2. Press **Run** above the board, or Space.
3. Watch the board and charts update. **Status** and **Best conflicts** turn green when the board is solved.

The same settings and seed always give the same run. The solver stops when it finds a solution or reaches its limit of epochs (genetic algorithm) or passes (min-conflicts).

**Which solver?** Min-conflicts solves 5,000×5,000 in milliseconds; [How it works](how-it-works.md#why-min-conflicts-is-so-much-faster) explains why. The genetic algorithm slows down as the board grows: with its default 5,000-epoch limit and seed 1, it solved 1,000×1,000 in 2,210 epochs but used up the limit on 5,000×5,000 after 28 s.

While a search runs:

- **Pause**, **Resume** and **Step** let you watch one epoch or pass at a time. Step on a new run shows its starting board.
- The line under the board says what the last epoch or pass did. It appears while the run is paused or over, and for a point you pick on the timeline.
    - **Genetic algorithm:** whether the best board improved, and how the population changed. For example, *Epoch 4: new best, 4 → 3 conflicts · average 9.6 · 97% distinct boards*.
    - **Min-conflicts:** which columns were swapped, such as *Pass 1: swapped columns 2 and 7 · 3 → 1 conflict*. Yellow squares show where those queens moved from and to. When no swap helps, the solver starts a new board, but you keep seeing the best one until the new board beats it.
- The speed menu limits playback to 10, 100 or 1,000 steps per second. **Max** removes the limit. The app starts at 10 the first time and then remembers your choice.
- **Stop** ends the run and keeps its board. **Reset** clears the board. Either way the run is kept in the history.

When a run ends, buttons under the board suggest what to do next:

- **Run new seed** starts a fresh search with the same settings.
- **Retry** appears instead if the run hit its limit and the limit can go higher. It raises the limit to the number shown and reruns the same seed.
- **Compare** opens this run beside an earlier one, preferring the same board size and solver.

## Change the settings

Click a value to type it, or use **−** and **+**. Enter rates as whole percentages. An invalid field turns red and its tooltip shows the allowed range.

- **General**: preset, solver, board size and seed. The shuffle button picks a random seed. Seeds go up to 18446744073709551615.
- **Algorithm**: selection, tournament size, population and epoch limit for the genetic algorithm; the pass limit for min-conflicts.
- **Advanced**: the genetic algorithm's mutation rate, elite and offspring ratios, and minimum diversity.
- **Local search**: how often the genetic algorithm tries to improve a board, and how many tries it gets. A rate of 0 % turns it off.

[How it works](how-it-works.md#what-each-setting-does) explains what each genetic algorithm setting does.

A blue dot marks a setting that differs from its default. Click the dot to restore that setting, or **Defaults** to restore all solver settings. **Defaults** keeps the solver, size and seed.

Settings are locked while a run plays or is paused; stop or reset it to edit them. Changing the solver, size, seed, preset or a setting clears the board until you run again.

To save your own preset, click the save icon beside **Preset** and name it. It appears under **My presets**, where **…** (or **→** on the highlighted preset) renames or deletes it. Like the built-in presets, it leaves the seed alone.

## Read the statistics

| Statistic | Meaning |
|---|---|
| **Status** | State of the run, even while you look at an earlier board |
| **Best conflicts** | Attacking pairs on the displayed board, which is the best one found up to that point, and the drop from the starting board. Zero means solved. **Flat** counts the epochs or passes since the last improvement; **≥** or **≤** marks a bound, for a saved run with gaps between its samples |
| **Epoch** or **Pass** | Steps completed. The bar shows the share of the limit used, so an early solution leaves it partly filled |
| **Solver time** | Time spent searching, without playback delays or pauses |
| **Restarts** | Times the solver got stuck and started again from a partly or wholly new set of boards |
| **Epochs/s** or **Passes/s** | Solver throughput, also without delays or pauses |

While you inspect an earlier board, **Latest** values show how far the live run has reached.

## Inspect the board

Attacked queens are red, with a badge counting their attackers when the squares are large enough. Dense boards simplify queens to dots, then square marks. Below one pixel per square, a heatmap shows where attacked queens concentrate; zoom in to see them one by one.

**Select a queen** by clicking it. You see its position, its diagonals, and lines to the queens attacking it, with arrows toward attackers outside the view. Click an attacker's coordinates to go to it. The selection follows its column while the solver runs. Click the queen again or an empty square to clear it.

**Find problem queens** with the arrows around the red badge below the board, or **A** and **Shift-A**. The badge counts attacked *queens*, not attacking pairs, so it differs from **Best conflicts**.

**Lines** shows every attacking pair on boards up to 64×64. **Threats** shades each square by how many queens attack it; a queen never counts itself. The colors need 96 squares across or fewer, but hovering gives an exact count at any size.

**Zoom** by scrolling over the board or with **+** and **−** below it, and drag to pan. Double-click the board, or click **Fit** or the magnification, to see the whole board again. While zoomed in, a minimap shows the entire position: click it to jump there, or drag the blue outline to pan. The closest view is eight squares across.

## Explore the timeline

The **Progress** chart plots best and average conflicts per epoch. For min-conflicts, the second line is the board being repaired. The genetic algorithm also gets a **Diversity** chart, which shares the same timeline.

- **Hover** over a chart to preview the best board at that point.
- **Click or drag** to pin that board. The arrows below the charts, or **,** and **.**, move the pin one sample at a time. Click **Latest** or press Esc to go back to the current board.
- **Scroll** to zoom. When zoomed in, drag to pan, or **Shift-drag** to move the pin. Click the magnification to fit the run and keep the pin; double-click the chart to reset both.

The solver keeps running while you look. The board, inspector and **Best conflicts** follow the point you chose; the other statistics stay with the live run. Export always covers the whole run.

- **Log** (on by default) keeps small best counts readable next to the population average. When every count shown is 10 or more, the axis starts just below the lowest one, not at 0.
- Click a legend entry to hide or show its line.
- Triangles mark restarts. Press **T** and **Shift-T** to step through them. In a saved run, one marker can stand for several restarts.

Boards that are no longer in memory are rebuilt in the background from the settings and seed. For a run from the history, the pin snaps to the nearest saved sample.

## Replay a run

Once a run ends, **Replay** replaces Stop. Press it or **Shift-R** to watch the same search again from its starting board. It also works on runs opened from the history.

Pause, step and speed work as usual. If your speed is **Max**, replay starts at 10 steps per second and leaves your saved speed alone. When replay ends, or you press **Stop**, the original result and timing come back. A replay adds nothing to the history; use **Run** for a fresh measurement.

Runs saved by an older version of the solver can take a different path when replayed or rebuilt.

## Compare earlier runs

**History** keeps the last 10 finished or stopped runs with their settings and best board. Click a row to show the run, or **Rerun** to repeat its search.

To compare two runs, pick **A** on one and **B** on another. This opens **Compare A/B**, which overlays both runs, lists the settings that differ, and warns when the board sizes or solvers don't match. A dash means a setting does not apply, or that the run had already ended at that point. The board does not change while you compare.

A row's **…** menu copies its seed, a link or its CLI command, exports it as CSV, or deletes it. **Clear** deletes the whole history. Neither touches the board.

## Run a batch

One seed says little about how well settings work. A batch runs the current settings over many consecutive seeds.

1. In **Batch**, pick 5 to 100 runs and click **Run batch**. The desktop app runs one seed per CPU core at a time.
2. Keep using the board if you like; its run takes priority.
3. Read the summary: success rate, median solver time, and median and fewest best conflicts. Median epochs or passes count solved runs only.

The summary keeps describing the settings the batch started with, even if you change them. Click a column heading to sort, a bar in the distribution to see its runs, or **Solved** or **Unsolved** to filter the table. Filters never change the summary. Click a row to load its settings and seed.

**Cancel** keeps the runs that already finished. Results are not saved between launches, and a new batch replaces them, so use **Export CSV** first if you need them. The file holds every finished run in the current sort order, including filtered-out rows.

## Export and reproduce a run

- **Export CSV** saves the run on the board once it has finished or is paused. See [CSV export](#csv-export) for the columns.
- **Copy link** copies a link that opens the browser app with the same settings and seed, ready to run. See [Links](#links).
- **Copy CLI command** copies a command that repeats the run. Paste it in a checkout of this repository; the same seed gives the same result. See the [CLI README](https://github.com/andreashdez/n_queens_problem/blob/main/crates/cli/README.md).

## Arrange the window

- **Focus** (**F**) hides the sidebar and most statistics to leave room for the board.
- **Panels** shows or hides **Controls** (Settings, History and Batch) and **Charts**.
- Drag the divider beside the board to resize the sidebar; double-click it to reset.
- In a narrow window the sidebar becomes a drawer below the toolbar, opened from **Panels**. The toolbar moves buttons that don't fit into **•••**.

The app remembers the sidebar width and which panels are open.

## Change the appearance

**Appearance** (the sliders icon) sets the board colors, queen style, and a dark, light or system theme. It also toggles coordinates, row and column guides, and conflict badges.

At 10 steps per second and in **Step**, queens glide between squares. Faster speeds and dense boards skip this. On macOS and in a browser, turn animations off by enabling **Reduce Motion** in your system settings, then restart the app or reload the page.

## Keyboard shortcuts

On Windows and Linux, use Ctrl instead of ⌘.

| Key | Action |
|---|---|
| Space | Run, pause, or resume, or press the focused control |
| → | Step one epoch or pass |
| 1–4 | Speed limit: 10, 100, 1,000 steps a second, or full speed |
| R | Reset the board |
| ⇧R | Replay the displayed result |
| N | New seed |
| G / M | Genetic algorithm / min-conflicts |
| ↑ / ↓ (or = / −) | Larger or smaller board: by 1 up to 100, by 10 up to 1,000, then by 100 |
| Q / ⇧Q | Inspect the next / previous queen |
| A / ⇧A | Inspect the next / previous attacked queen |
| , / . | Pin the previous / next recorded sample, or move the cursor of a comparison |
| T / ⇧T | Pin the next / previous restart |
| F | Enter or leave Focus mode |
| H / ⇧H | Show the next / previous tooltip |
| Tab / ⇧Tab | Focus the next / previous control |
| Esc | Put a tooltip away, close the drawer, leave timeline inspection, stop playback, or clear the board selection |
| ⌘= / ⌘− | Zoom the board in or out |
| ⌘0 | Fit the whole board |
| ⌘E | Export CSV |
| ⇧⌘C | Copy CLI command |
| F1 | Open this guide |
| ⌘Q | Quit (desktop only) |

Everything works without a mouse. Tab reaches every control, and some have keys of their own while focused:

| Focused control | Keys |
|---|---|
| Board | Arrows move an outline from square to square, Enter inspects the queen there, Shift with an arrow pans half a view |
| Tab strip | ← and → switch tabs |
| Sidebar divider | ← and → resize, Enter restores the default width |
| Table of differences between two runs | ↑ and ↓ scroll |

Controls, statistics, the board and the charts have names and values for screen readers such as VoiceOver.

## Links

A link opens the browser app with a run's settings filled in. Press **Run** to start it. For example, [this link](https://andreashdez.com/n_queens_problem/?solver=min-conflicts&size=8&seed=138) opens an 8×8 board that min-conflicts solves in two passes:

```text
https://andreashdez.com/n_queens_problem/?solver=min-conflicts&size=8&seed=138
```

You can write one yourself. The parameters are the [command line's](https://github.com/andreashdez/n_queens_problem/blob/main/crates/cli/README.md) options:

- **Both solvers**: `solver` (`ga` or `min-conflicts`), `size`, `seed`, and `epochs`, which is the pass limit for min-conflicts.
- **Genetic algorithm**: `population`, `selection` (`tournament` or `roulette`), `tournament-size`, `mutation-rate`, `elite-ratio`, `offspring-ratio`, `min-diversity-ratio`, `local-search-rate` and `local-search-attempts`. Rates and ratios go from 0 to 1.

Anything you leave out takes its default. Values outside the range that the app's own fields accept are ignored.

Opening a link does not replace your saved settings until you change one of the run's settings.

## CSV export

Each row is one epoch or pass. The run's settings, stop reason, final epoch, restart count and solver time repeat on every row, so the file stays rectangular.

- For min-conflicts, `max_epochs` holds the pass limit and `current_conflicts_sum` the board under repair.
- A run reopened from the history holds at most 1,024 samples and is marked `downsampled`.

## Saved files

The app saves your settings, window layout and appearance in `settings.json`, and the run history in `history.json`:

| Platform | Location |
|---|---|
| macOS | `~/Library/Application Support/n_queens_problem_gpui/` |
| Windows | `%APPDATA%\n_queens_problem_gpui\` |
| Linux | `$XDG_CONFIG_HOME/n_queens_problem_gpui/` or `~/.config/n_queens_problem_gpui/` |
| Browser | The site's local storage, under `n_queens_problem_gpui/` |

Delete a file to start over; in a browser, clear the site's data. Missing or invalid values fall back to the defaults. If a file is not valid JSON, the app starts without it and keeps the old file with a `.json.bad` extension.

## Browser differences

- Searches run slower than on the desktop, because the solver shares one thread with the window. A batch runs one seed at a time.
- **Export CSV** downloads the file instead of asking where to save it.
- There is no menu bar, but every action in it has a button or a key. **Help → How It Works** opens [this page](how-it-works.md).
