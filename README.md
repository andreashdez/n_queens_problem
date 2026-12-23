# N-Queens in Rust

An app for placing N queens on an N×N board so that no two share a row, column, or diagonal. Watch a genetic algorithm or a min-conflicts search work on boards of up to 5,000×5,000, on the desktop or [in a browser](#in-a-browser). The UI is built with [GPUI](https://gpui.rs), Zed's GPU-accelerated UI framework. A command-line runner is included.

**[Try it in your browser](https://andreashdez.com/n_queens_problem/)**

This repository is a Cargo workspace with three crates:

| Crate | Path | What it is |
|---|---|---|
| `n_queens_problem` | `crates/solver` | The solver library: the genetic algorithm, the min-conflicts baseline, and `run::Run` |
| `n_queens_problem_gpui` | `crates/gpui` | The desktop and browser app described below |
| `n_queens_problem_cli` | `crates/cli` | The command-line runner and the `parameter_sweep` example; see [its README](crates/cli/README.md) |

Both apps use the same library, so a seed gives the same run in each.

## Status

Usable on macOS, on Linux and in a browser. CI builds and tests the Linux and browser versions, but not the macOS one. In the **Settings** tab, pick the genetic algorithm or the min-conflicts baseline, a board size from 4 to 5,000, and a seed, then press Run above the board. The board and stats update while the solver searches. **Status** and **Best conflicts** turn green when the board is solved. The bar under **Epoch** or **Pass** shows how much of the step limit the solver has used. It can finish anywhere along that bar.

**−** and **+** change the board size by 1 up to 100, by 10 up to 1,000, and by 100 above that; click the size to type any size from 4 to 5,000. The board grows to fill the window. On boards too large for the window to show every square, the checker pattern is left out and each queen is a small square mark, with attacked queens drawn on top. Min-conflicts solves 5,000×5,000 in milliseconds. The genetic algorithm slows down as the board grows: with its default 5,000-epoch limit and seed 1, it solved 1,000×1,000 in 2,210 epochs but used up the limit on 5,000×5,000 after 28 s.

- **Seed**: click it to type any whole number up to 18446744073709551615, then press Enter (Esc cancels), or click the shuffle button beside it for a random one.
- **Pause**, **Resume**, and **Step** let you watch a run one epoch or pass at a time. Step on a new run shows its starting board.
- **Playback** starts at 10 steps per second on first launch. You can raise the limit to 100 or 1,000, or choose **Max** for full speed. The app remembers your choice. The **Epochs/s** or **Passes/s** stat measures actual solver throughput, excluding playback delays and time spent paused.
- **Stop** cancels a run and keeps its board. **Reset** clears the board; a run it ends is kept in the history as stopped.

### Run statistics

The statistics panel sits beside or below the board, whichever leaves more room for the board. Hover over a statistic for its meaning. **Status** describes the run even when you preview or pin an earlier board. During inspection, **Latest** values show where the live run has reached.

**Best conflicts** shows the drop from the starting board next to the count. **Flat** counts epochs or passes since the last improvement. In a saved run with gaps between samples, **≥** or **≤** marks a bound rather than an exact count.

The bar under **Epoch** or **Pass** shows the share of the step limit used by the displayed board. It stays partly filled for an early solution. Improvements flash green, and the bar moves smoothly at **10/s**. **Max** speed and **Reduce Motion** disable both effects.

When a run ends, buttons for what to do next appear on the line under the board. **Status** shows the outcome. Selecting a queen hides the buttons until you clear the selection. **Replay**, in the toolbar, watches the same search again. **Run new seed** starts a fresh search with the same settings. If the run reached its limit and a higher setting is available, **Retry** instead raises the limit to the number shown and reruns the same seed. **Compare** opens History with this result as B and an earlier run as A, preferring the same board size and solver. **×** hides the buttons without clearing the board.

### Window layout

- Click **Focus** or press **F** to hide the sidebar and keep the board, playback controls, inspector, status, best conflicts and epoch or pass. Click **Exit focus** or press **F** again to restore the layout. Switching views keeps the run, zoom, selection and pinned sample.
- The toolbar above the board keeps playback and speed on one line. As the board narrows, secondary buttons switch to icons, then **Export**, **Panels** and **Appearance** move into **More** (•••). Hover over an icon for its action and shortcut.
- Use **Panels** or **View → Show Controls** and **View → Show Charts** to choose which panels are visible. You can also click **×** to hide a panel. Hide both to give the board the full width without hiding detailed statistics.
- **Controls** fits the active Settings, History or Batch tab. Long lists scroll beneath the tabs. **Charts** fills the remaining height.
- In a window too narrow for the sidebar, such as half a laptop screen, the board stands alone. **Panels** then opens **Controls** or **Charts** in a drawer below the toolbar, one at a time. **×** or Esc closes the drawer. Your panels return when the window is wide enough.
- Drag the divider beside the board to change the shared sidebar width. Double-click to reset it. The app remembers the width and which panels you left visible.

### Settings

Click a section heading to expand or collapse it. **General** and **Algorithm** start open.

- **General** lets you choose a preset, solver, board size, and seed. Click **Genetic algorithm** or **Min-conflicts** to switch solvers, or press **G** or **M**. Presets range from **Quick demo · 8×8** to **Min-conflicts · 5000×5000**. Each sets the solver, size, and solver settings while keeping the seed. **Recommended · 18×18** uses the library defaults.
- **Algorithm** shows selection, tournament size when applicable, population, and the epoch limit for the genetic algorithm. For min-conflicts it shows the pass limit.
- **Advanced** groups the genetic algorithm's mutation rate, elite and offspring ratios, and minimum diversity.
- **Local search** controls how often the genetic algorithm tries to improve a board and how many tries it gets. A rate of 0 % disables the tries field and keeps its value for later.

Use **−** and **+** or click a value to type within its range. Enter rates as whole percentages. An invalid field turns red and its tooltip shows the allowed range. A blue dot marks a setting that differs from its default. Hover over the dot to see the default and click to restore just that setting. Collapsed sections show how many values changed. **Defaults** restores all solver settings, keeping the solver, size, and seed.

While a run plays or is paused, **Locked** replaces **Defaults**. Narrow sidebars show just the lock or reset icon. You can still expand sections and read the values. Stop or reset the run to edit them.

Click the save icon beside **Preset** to name the current solver, board size and algorithm settings. Saved presets appear under **My presets** and keep the active seed when applied. Click **…** beside a saved preset or highlight it and press **→** to rename it or delete it after confirmation. **Esc** returns to the list.

### Inspect the board

The legend below the board distinguishes safe queens from attacked ones. Hover over a square to see its column and row, counted from 1 at the top left. The numbers along the top and left stay relative to the whole board as you zoom and pan. Attacked queens are red and show their attacker count in a cream-rimmed badge when the squares are large enough. On dense boards, queens become dots, then square markers. Below one pixel per square, a heatmap shows concentrations of attacked queens over individual safe pixels. Zoom in to inspect them.

Click a queen to see its position, how many queens attack it, and their coordinates. Scroll horizontally through a long list of attackers. A blue tint and inset outline mark the selected queen. Soft blue highlights trace its diagonals and red outlines mark its attackers. The selection follows the column as the solver runs. A zoomed view follows the selected queen if it moves off-screen, unless you pan away. Click the queen again or click an empty square to clear the selection. Esc also clears it when the run is over.

Lines connect a selected queen to its attackers. Other queens dim, and arrows at the edge point toward attackers outside the view. Click an attacker's coordinates to select it and bring it into view. On boards up to 64×64, turn on **Lines** to see every attacking pair, even without a selection. **Lines** and **Threats** can be used together. On narrow boards, hover over the icons for their labels.

**Threats** shades each square by the number of queens attacking it along its row, column and diagonals. A queen never counts itself. The color key runs from 0 to 5 or more. Hover for an exact count, even on a large board. Zoom in to 96 squares across or fewer to see the colors.

During **Step** and **10/s** playback, queens glide between rows, conflict colors and badges fade in and out, and newly safe squares briefly turn green. Faster speeds and dense boards update the pieces instantly. The frame turns green and pulses once when the solver finds a solution. The app reads the **Reduce Motion** setting of macOS or the browser at launch and skips these animations when it is on.

The red badge counts **attacked queens** on the displayed board, not pairs. A green check marks a solution. Use the arrows around the badge or **A** and **Shift-A** to inspect the next or previous attacked queen. **Q** and **Shift-Q** step through every queen, safe or not. When zoomed in, the view moves to the inspected queen.

Use **+** and **−** below the board to zoom around the selected queen or the center. Scrolling over the board zooms around the pointer. The closest view shows eight squares across, so smaller boards already fit at maximum detail. Drag to pan. Click the magnification or **Fit**, or double-click the board, to return to the whole board.

When zoomed in, a minimap beside the board shows the entire position. The blue outline marks the current view. Click elsewhere on the map to jump there, or drag the outline to pan without changing the zoom or selected queen.

### Replay a run

Once a run finishes or stops, **Replay** replaces Stop. Press it or **Shift-R** to watch the search again from the starting board. This also works after opening a run from History. Replay reconstructs the boards using the same solver, settings, and seed, up to the original final epoch or pass. Runs saved with older solver versions may follow a different path.

Pause, resume, step, and change playback speed as usual. If playback is set to **Max**, replay starts at 10 steps per second and leaves your saved speed alone unless you change it. Finishing replay or pressing **Stop** brings back the original result, chart, and timing. **Reset** clears the board. Replay adds no history entry. Use **Run** or **Rerun** for a fresh measurement.

### Charts

The **Progress** chart plots best and average conflicts per epoch (for min-conflicts, the board being repaired), with restarts marked. For the genetic algorithm, a second chart plots population diversity. Both plots share a timeline.

- **Hover** over either plot to preview the best board at that epoch or pass. Move away to return to the latest board or your pinned sample.
- **Click or drag** to pin a board. A solid blue line marks the pin on both plots; a dashed line follows the preview. Use the arrows below the plots, or **,** and **.**, to move one recorded sample at a time. Click **Latest** or press **Esc** to return to the current board.
- **Scroll** to zoom around the pointer or use **−** and **+** below the plots. When zoomed, drag to pan or **Shift-drag** to scrub. Click the magnification to fit the run without clearing the pin, or double-click the plot to reset both.

The solver keeps running during inspection. **Preview** or **Pinned** marks the epoch or pass on the board. The inspector and **Best conflicts** follow that sample. **Run status** still shows whether the solver is running, paused or finished. The other cards show the latest epoch or pass, latest best conflict count and solver time for the run. Export still uses the whole run. **Compare A/B** shows values for both runs without changing the board.

The app caches changes to the best board within an 8 MiB budget. Runs reopened from History snap to the nearest saved sample. Missing boards are reconstructed in the background using the original settings and seed. Older solver versions can produce different boards.

- **Log scale** (on by default) keeps small best counts readable next to the population average. While every count shown is 10 or more, the axis starts just below the lowest one instead of at 0.
- Click a legend entry to hide or show its series. Collapse **Diversity** to give conflicts more space. The headings still show the average and the diversity at the cursor; the statistics beside the board show the epoch or pass and the best count.
- **Restarts** toggles the triangular markers. Hover over one for its iteration or the range it covers, or press **T** and **Shift-T** to pin the next or previous restart; the line below the plots names it. Zoom in to separate nearby markers. Saved history can combine several restarts into one sample.
- In **Compare A/B**, hover or press **,** and **.** to see both best counts at one point. Esc returns to the outcomes. A dash means the run has already ended. Click **Differences** to collapse or expand the settings table.

### Run history

**History** saves the last 10 finished or stopped runs, including their settings, best board and up to 1,024 chart samples each. The highlighted row is the run on the board. Click a row to show it or use **Rerun** to repeat its search. Each miniature chart shows how best conflicts changed, scaled to that run. Hover over it, or press **H**, for the starting and final counts.

Pick **A** on one run and **B** on another to open **Compare A/B**. The strip above the list stays visible as you scroll. Click a filled slot to remove it, swap the two runs, or reset both picks. The comparison notes whether the seeds match and warns when board sizes or solvers differ. Scroll the table below the chart to see which settings differ. A dash means a setting does not apply.

The **…** menu on a row lets you copy its full seed or CLI command, export its saved samples as CSV, or delete that run without replacing the board. **Clear** removes all saved runs. Both deletion and clearing ask for confirmation and leave the board intact.

Changing the solver, size, seed, preset, or a setting clears the board until you run again.

### Batch runs

In **Batch**, pick 5, 10, 20, 50, or 100 runs, then click **Run batch**. After clicking a count, use **←** and **→** to change it. The batch runs the current settings over consecutive seeds, one run per CPU core at a time. A dot on the tab marks a running batch. The progress bar counts finished runs, whether solved or not, and the epochs or passes beside it show that long runs are still moving. You can keep using the board; its run takes priority over the batch.

The summary keeps the batch's original board size, solver and seed range even if you change settings. It shows the success rate, median solver time and median and fewest best conflicts across finished runs. Median epochs or passes count only solved runs. Click the distribution heading to collapse it, or a bar to see runs in that range. **All**, **Solved** and **Unsolved** filter the table without changing the summary or the board.

Click a column heading to sort, and click again to reverse the order. Hover over a row to see the full seed. Click the row to load its settings and seed, or use **…** to run it on the board, copy its seed or copy its CLI command.

**Cancel** keeps runs that already finished. **Export CSV** saves all finished runs in the current sort order, including filtered-out rows. **Clear** asks for confirmation. Starting another batch replaces these results; export them first if you want to keep them after that or after closing the app.

### Export and reproduce

- **Export CSV** saves the run on the board, once it has finished or is paused, through the system's save dialog; picking an existing file replaces it. Each row is one epoch or pass with the run's settings, stop reason, final epoch, restart count, and solver time repeated, so the file stays rectangular. For min-conflicts, `max_epochs` holds the pass limit and `current_conflicts_sum` the board under repair. A run reopened from the history holds at most 1,024 samples and is marked `downsampled`.
- **Copy CLI command** copies a `cargo run -p n_queens_problem_cli` command with the current settings. Run it in a checkout of this repository; the same seed gives the same result.

In a browser, **Export CSV** downloads the file instead of asking where to save it. If the CSV cannot be saved, an alert says why.

### Theme and saved settings

Use **Appearance** (the sliders icon) or the **View** menu to choose **Walnut** (the default), **Sage**, **Slate**, **Maple**, **Graphite**, or **Midnight**. Graphite and Midnight use light queens. The window can independently follow the **System** theme or stay **Dark** or **Light**. The title bar always follows the system.

In **Appearance**, choose **Classic**, **Modern**, or **Outline** queens. Toggle **Coordinates**, **Row and column guides on hover**, and **Conflict badges** independently. Guides also mark a selected queen's row and column. Use the arrow keys to navigate the gallery, Enter or Space to choose, and Esc to dismiss. The app remembers these choices. Changing them preserves the run, zoom, and selection.

The app remembers the run settings, speed, board colors, window theme, log scale, and window size between launches, in `settings.json` under `~/Library/Application Support/n_queens_problem_gpui/` on macOS, `%APPDATA%\n_queens_problem_gpui\` on Windows, and `$XDG_CONFIG_HOME/n_queens_problem_gpui/` (or `~/.config/…`) on Linux. The run history is saved beside it in `history.json`. Missing or invalid values in either file fall back to the defaults; delete a file to start over. If a file is not valid JSON, the app starts without it and keeps the old file with a `.json.bad` extension. In a browser, both live in the site's local storage under `n_queens_problem_gpui/`; clearing the site's data removes them.

### Menus, tooltips, and keyboard shortcuts

The **File**, **Edit**, **Run**, and **View** menus hold every action with its shortcut; an action that does not apply right now, such as changing the board size during a run, is greyed out and its shortcut does nothing. Hover over a button or value for a tooltip saying what it does, its shortcut, or why it is disabled. **H** and **Shift-H** show the same tooltips one after another, starting at the focused control; any other key puts them away. The line under the board shows inspection tips until you select a queen.

**Tab** and **Shift-Tab** move through every button, field and tab strip. Space or Enter presses the outlined control, and **←** and **→** move through a tab strip. Lists and fields give the focus back when they close. After a click, Space runs again. Controls, statistics, the board and the charts have names and values for screen readers such as VoiceOver.

Tab to the board to explore it by keyboard. The arrows move an outline from square to square, with the same readout as hovering, and Enter inspects the queen there or clears the selection. When zoomed in, the view follows the outline, and **Shift** with an arrow pans by half a view, so the minimap needs no pointer. Tab to the divider beside the sidebar to resize it with **←** and **→**; Enter restores its default width. **↑** and **↓** scroll the focused table of differences between two runs.

On Windows and Linux, use Ctrl instead of ⌘.

| Key | Action |
|---|---|
| Tab / ⇧Tab | Focus the next / previous control |
| Space | Run, pause, or resume, or press the focused control |
| F | Enter or leave Focus mode |
| → | Step one epoch or pass |
| Esc | Put a tooltip away, close the drawer, leave timeline inspection, stop playback, or clear the board selection |
| R | Reset the board |
| ⇧R | Replay the displayed result |
| ↑ / ↓ (or = / −) | Larger or smaller board, in the same steps as − and + |
| N | New seed |
| G / M | Genetic algorithm / min-conflicts |
| 1–4 | Speed limit: 10, 100, 1,000 steps a second, or full speed |
| Q / ⇧Q | Inspect the next / previous queen |
| A / ⇧A | Inspect the next / previous attacked queen |
| H / ⇧H | Show the next / previous tooltip |
| , / . | Pin the previous / next recorded sample, or move the cursor of a comparison |
| T / ⇧T | Pin the next / previous restart |
| ⌘= / ⌘− | Zoom the board in or out |
| ⌘0 | Fit the whole board |
| ⌘E | Export CSV |
| ⇧⌘C | Copy CLI command |
| ⌘Q | Quit (desktop only) |

## Get started

You need Git and Rust with Cargo. `rust-toolchain.toml` pins the Rust version, and rustup installs it on the first build. The first build also downloads and compiles GPUI and its dependencies.

```bash
cargo run --release -p n_queens_problem_gpui
```

Warnings and errors print to the terminal. Set `RUST_LOG=info` to also see each run's start and outcome.

On macOS, the Xcode Command Line Tools are enough. The `runtime_shaders` GPUI feature compiles the Metal shaders when the app starts, so you don't need the `metal` compiler from a full Xcode install.

On Linux, the app runs on Wayland and X11. Building it needs a C compiler, pkg-config, and the Fontconfig, XCB and xkbcommon development packages: `build-essential pkg-config libfontconfig1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev` on Debian and Ubuntu, or `base-devel fontconfig libxcb libxkbcommon libxkbcommon-x11` on Arch. Running it needs a graphics driver with Vulkan or OpenGL ES support.

### Linux app launcher

To find N-Queens in your app launcher, install it for your user:

```bash
scripts/install-linux.sh
```

The script builds the release binary and copies it to `~/.local/bin`, then adds a desktop entry and `assets/AppIcon.svg` under `~/.local/share`. Run it again to update the app. To uninstall, delete the three files it lists.

### macOS app bundle

`cargo run` starts the bare executable, so the menu bar and Dock show `n_queens_problem_gpui` and a generic icon. To get a proper app named N-Queens with its own icon, build the bundle:

```bash
scripts/bundle-macos.sh
open target/release/bundle/N-Queens.app
```

The script builds the release binary, wraps it with an `Info.plist` and `assets/AppIcon.icns` in `target/release/bundle/N-Queens.app`, and signs the bundle ad hoc. Drag the app into `/Applications` to keep it. The board and app icon share the Bold queen in `assets/queen.svg`. After editing the SVG, run `swift scripts/make-icon.swift` to regenerate the icon before bundling, and copy the change to `assets/AppIcon.svg`, the Linux icon.

### In a browser

The app also runs in a browser with WebGPU or WebGL2. CI publishes the latest version from `main` to [GitHub Pages](https://andreashdez.com/n_queens_problem/). To build it yourself, install [Trunk](https://trunk-rs.github.io/trunk/), then serve the page at <http://localhost:8080/>:

```bash
cd crates/gpui
trunk serve --release
```

`trunk build --release` writes the page to `target/web/`, ready for any static web host. The browser build is single-threaded: the solver takes turns with the window, so searches run slower than on the desktop, and a batch runs one seed at a time. There is no menu bar; every action has a button or a key.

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
cargo clippy --locked -p n_queens_problem_gpui --target wasm32-unknown-unknown -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --locked --workspace --all-features
```

To test the browser build, run `trunk build --release` in `crates/gpui`, then `node scripts/test-web.mjs` from the repository root. It opens the page in headless Chrome, solves a board and checks the solution. It needs Node 22 or later and Chrome; set `CHROME` to the executable if it is not found.

`crates/solver/tests/reproducibility.rs` pins the exact results of a few seeds. Each run seeds `rand::rngs::ChaCha12Rng`, a generator named by its algorithm, so a `rand` update cannot quietly change the generator. If that test fails after a dependency update, seeds no longer reproduce earlier runs or recorded benchmarks.

## License

[MIT](LICENSE). The fonts in `assets/fonts`, which the Linux and browser builds include, are under the SIL Open Font License: [IBM Plex Sans](assets/fonts/IBMPlexSans-LICENSE.txt) and two glyphs of [Noto Sans Symbols 2](assets/fonts/NotoSansSymbols2-LICENSE.txt).
