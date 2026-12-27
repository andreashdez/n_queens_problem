# Development

Run every command from the repository root unless it says otherwise.

## Set up

You need Git and Rust with Cargo. `rust-toolchain.toml` pins the Rust version and the browser target, and rustup installs both on the first build. The first build also downloads and compiles GPUI and its dependencies.

- **macOS**: the Xcode Command Line Tools are enough. The `runtime_shaders` GPUI feature compiles the Metal shaders when the app starts, so you don't need the `metal` compiler from a full Xcode install.
- **Linux**: the app runs on Wayland and X11. Building it needs a C compiler, pkg-config, and the Fontconfig, XCB and xkbcommon development packages. Running it needs a graphics driver with Vulkan or OpenGL ES support. The solver and CLI need none of the graphics packages.

    | Distribution | Packages |
    |---|---|
    | Debian, Ubuntu | `build-essential pkg-config libfontconfig1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev` |
    | Arch | `base-devel fontconfig libxcb libxkbcommon libxkbcommon-x11` |

## Desktop app

```bash
cargo run --release -p n_queens_problem_gpui
```

Warnings and errors print to the terminal. Set `RUST_LOG=info` to also see each run's start and outcome.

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

The script signs the bundle ad hoc. Drag the app into `/Applications` to keep it.

### App icon

The board and app icon share the Bold queen in `assets/queen.svg`. After editing the SVG, run `swift scripts/make-icon.swift` to regenerate the macOS icon before bundling, and copy the change to `assets/AppIcon.svg`, the Linux icon.

## Browser app

The browser app needs WebGPU or WebGL2. To build it, install [Trunk](https://trunk-rs.github.io/trunk/), then serve the page at <http://localhost:8080/>:

```bash
cd crates/gpui
trunk serve --release
```

`trunk build --release` writes the page to `target/web/`, ready for any static web host.

## Documentation

The guides in `docs/` are published as a [website](https://andreashdez.com/n_queens_problem/docs/), built with [Zensical](https://zensical.org/), next to the solver library's [API reference](https://andreashdez.com/n_queens_problem/api/). To build both into `target/site`, you need Python 3.11 or later:

```bash
scripts/build-docs.sh
```

The build fails on broken links between guides. Files outside `docs/` are not on the site, so link to them with full GitHub URLs, which the build does not check. The guides are also read on GitHub, so keep to Markdown that works in both places, and indent anything nested in a list by four spaces.

To preview the guides while you edit, run the script once, then `target/docs-venv/bin/zensical serve`. `scripts/docs-requirements.txt` pins Zensical and says how to update it.

## Checks

CI runs these checks on Linux, in [`rust.yml`](https://github.com/andreashdez/n_queens_problem/blob/main/.github/workflows/rust.yml):

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo clippy --locked -p n_queens_problem_gpui --target wasm32-unknown-unknown -- -D clippy::pedantic -D clippy::nursery -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --all-features
cargo test --locked -p n_queens_problem_cli --all-features --examples
```

Every public item in the solver library needs a doc comment; Clippy fails without one. The tests also run the Rust examples in those comments and in the main README.

To test the browser build, run `trunk build --release` in `crates/gpui`, then this from the repository root:

```bash
node scripts/test-web.mjs
```

It opens the page in headless Chrome, solves a board and checks the solution. It needs Node 22 or later and Chrome; set `CHROME` to the executable if it is not found.

CI also opens the Linux app on a virtual display and waits for its window. It does not build the macOS app, so check changes to that one on a Mac.

### Reproducible seeds

`crates/solver/tests/reproducibility.rs` pins the exact results of a few seeds. Each run seeds `rand::rngs::ChaCha12Rng`, a generator named by its algorithm, so a `rand` update cannot quietly change the generator. If that test fails after a dependency update, seeds no longer reproduce earlier runs or recorded benchmarks.

## Publishing

**Every push to `main` publishes the browser app and the documentation** to [GitHub Pages](https://andreashdez.com/n_queens_problem/) once the test, browser and documentation jobs all pass. They go out together because each deploy replaces the whole site.

| Address | Content |
|---|---|
| [`/n_queens_problem/`](https://andreashdez.com/n_queens_problem/) | The browser app |
| [`/n_queens_problem/docs/`](https://andreashdez.com/n_queens_problem/docs/) | The guides |
| [`/n_queens_problem/api/`](https://andreashdez.com/n_queens_problem/api/) | The library's API reference |
