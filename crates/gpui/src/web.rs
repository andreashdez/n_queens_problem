//! What the app needs from a browser: startup, fonts, saved files, and downloads.
//!
//! The app is single-threaded there, so the page needs neither nightly Rust nor
//! cross-origin isolation headers.

use std::borrow::Cow;

use gpui::{App, Application};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

/// How long a downloaded file stays readable. The browser does not say when it has
/// read the file.
const DOWNLOAD_MILLISECONDS: i32 = 60_000;

/// IBM Plex Sans is the font gpui falls back to in a browser. It has no ⇧ or ⌘, so
/// a subset of Noto Sans Symbols 2 adds them.
const FONTS: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../../../assets/fonts/NotoSansSymbols2-Keys.ttf"),
];

/// Whether the system asks for less motion.
pub fn prefers_reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|query| query.matches())
}

/// Hands `csv` to the browser as a file to download, named `name`.
pub fn download_csv(name: &str, csv: &str) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("there is no window")?;
    let document = window.document().ok_or("there is no page")?;
    let options = BlobPropertyBag::new();
    options.set_type("text/csv");
    let parts = js_sys::Array::of1(&csv.into());
    let blob = Blob::new_with_str_sequence_and_options(&parts, &options)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    let link: HtmlAnchorElement = document.create_element("a")?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    let release = Closure::once_into_js(move || Url::revoke_object_url(&url));
    window.set_timeout_with_callback_and_timeout_and_arguments_0(
        release.unchecked_ref(),
        DOWNLOAD_MILLISECONDS,
    )?;
    Ok(())
}

/// The browser's storage for this site, which stands in for files: a file's path is
/// the key of its text.
pub mod storage {
    use std::{io, path::Path};

    use wasm_bindgen::JsValue;

    fn check<T>(result: Result<T, JsValue>) -> io::Result<T> {
        result.map_err(|error| io::Error::other(format!("{error:?}")))
    }

    fn open() -> io::Result<web_sys::Storage> {
        let window = web_sys::window().ok_or_else(|| io::Error::other("there is no window"))?;
        check(window.local_storage())?
            .ok_or_else(|| io::Error::other("the browser has no storage for this page"))
    }

    pub fn read(path: &Path) -> io::Result<String> {
        check(open()?.get_item(&path.to_string_lossy()))?
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    pub fn write(path: &Path, text: &str) -> io::Result<()> {
        check(open()?.set_item(&path.to_string_lossy(), text))
    }

    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        write(to, &read(from)?)?;
        check(open()?.remove_item(&from.to_string_lossy()))
    }
}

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
