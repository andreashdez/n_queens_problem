//! The fonts of the platforms where gpui has no system font to rely on: Linux and
//! browsers.

use std::borrow::Cow;

use gpui::App;

/// IBM Plex Sans is what gpui uses as the system font there. It has no ⇧ or ⌘, so a
/// subset of Noto Sans Symbols 2 adds them.
const FONTS: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../../../assets/fonts/NotoSansSymbols2-Keys.ttf"),
];

/// Call before opening the window, which measures text at once.
pub fn load(cx: &App) {
    if let Err(error) = cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).into()) {
        log::error!("failed to load the fonts: {error}");
    }
}
