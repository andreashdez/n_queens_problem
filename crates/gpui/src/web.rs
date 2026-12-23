//! Browser startup: a single-threaded app, so the page needs neither nightly Rust nor
//! cross-origin isolation headers, and the fonts, since a page has no system fonts.

use std::borrow::Cow;

use gpui::{App, Application};

/// IBM Plex Sans is the font gpui falls back to in a browser. It has no ⇧ or ⌘, so
/// a subset of Noto Sans Symbols 2 adds them.
const FONTS: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../../../assets/fonts/NotoSansSymbols2-Keys.ttf"),
];

/// Log messages and panics go to the browser console.
pub fn application() -> Application {
    gpui_platform::web_init();
    gpui_platform::single_threaded_web()
}

/// Call before opening the window, which measures text at once.
pub fn load_fonts(cx: &App) {
    if let Err(error) = cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).into()) {
        log::error!("failed to load the fonts: {error}");
    }
}
