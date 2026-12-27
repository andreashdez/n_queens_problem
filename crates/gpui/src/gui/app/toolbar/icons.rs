//! Monochrome toolbar artwork. GPUI caches each SVG by name and paint size.

use gpui::{IntoElement, TransformationMatrix, canvas, prelude::*, px, rgb};

#[derive(Clone, Copy)]
pub struct Icon {
    name: &'static str,
    svg: &'static [u8],
}

macro_rules! icon {
    ($name:ident, $body:literal) => {
        pub const $name: Icon = Icon {
            name: concat!("toolbar-", stringify!($name)),
            svg: concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none">"#,
                $body,
                "</svg>"
            ).as_bytes(),
        };
    };
}

icon!(PLAY, r#"<path fill="black" d="M6 4l13 8-13 8z"/>"#);
icon!(PAUSE, r#"<path stroke-width="4" d="M8 5v14M16 5v14"/>"#);
icon!(STEP, r#"<path d="M4 5l11 7-11 7zM19 5v14"/>"#);
icon!(
    STOP,
    r#"<rect x="5" y="5" width="14" height="14" rx="2" fill="black"/>"#
);
icon!(RESET, r#"<path d="M3 4v6h6M3.5 10a9 9 0 1 1 1.8 8"/>"#);
icon!(
    REPLAY,
    r#"<path d="M3 4v6h6M3.5 10a9 9 0 1 1 1.8 8"/><path fill="black" stroke-width="1" d="M11 8.5l5.5 3.5-5.5 3.5z"/>"#
);
icon!(
    PANELS,
    r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M14 4v16m0-8h8"/>"#
);
icon!(
    APPEARANCE,
    r#"<path d="M3 7h3m5 0h10M3 17h10m5 0h3"/><circle cx="8.5" cy="7" r="2.5"/><circle cx="15.5" cy="17" r="2.5"/>"#
);
icon!(FOCUS, r#"<path d="M3 9V4h5m8 0h5v5m0 6v5h-5m-8 0H3v-5"/>"#);
icon!(
    EXIT_FOCUS,
    r#"<path d="M8 4v5H3m18 0h-5V4m0 16v-5h5M3 15h5v5"/>"#
);
icon!(
    EXPORT,
    r#"<path d="M12 15V2m-5 5 5-5 5 5M5 10H3v11h18V10h-2"/>"#
);
icon!(
    MORE,
    r#"<path stroke-width="4" d="M4 12h.1M12 12h.1M20 12h.1"/>"#
);
icon!(
    HELP,
    r#"<circle cx="12" cy="12" r="10"/><path d="M9 9a3 3 0 1 1 4.5 2.6C12.5 12.2 12 12.8 12 14m0 3.5h.01"/>"#
);
icon!(DOWN, r#"<path d="m6 9 6 6 6-6"/>"#);
icon!(UP, r#"<path d="m6 15 6-6 6 6"/>"#);
icon!(
    LOCK,
    r#"<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3M12 14v3"/>"#
);
icon!(
    SAVE,
    r#"<path d="M4 3h12l5 5v13H3V3zM8 3v6h7V3M7 21v-8h10v8"/>"#
);
icon!(
    SHUFFLE,
    r#"<path d="M3 6h2c6 0 7 12 13 12h3m-3-3 3 3-3 3M3 18h2q3 0 5-4m4-5q2-3 4-3h3m-3-3 3 3-3 3"/>"#
);
icon!(
    LINES,
    r#"<path d="M6 6l12 12M6 18 18 6"/><circle cx="5" cy="5" r="2"/><circle cx="19" cy="5" r="2"/><circle cx="5" cy="19" r="2"/><circle cx="19" cy="19" r="2"/>"#
);
icon!(
    THREATS,
    r#"<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M12 3v18M3 12h18"/><path fill="black" d="M12 3h6q3 0 3 3v6h-9z"/>"#
);
icon!(PREVIOUS, r#"<path d="m15 6-6 6 6 6"/>"#);
icon!(NEXT, r#"<path d="m9 6 6 6-6 6"/>"#);
icon!(CHECK, r#"<path d="m4 12 5 5L20 6"/>"#);
icon!(
    TRASH,
    r#"<path d="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/>"#
);
icon!(SWAP, r#"<path d="M3 7h18l-4-4M21 17H3l4 4"/>"#);
icon!(CLOSE, r#"<path d="m6 6 12 12M6 18 18 6"/>"#);
icon!(
    HISTORY,
    r#"<path d="M3 4v6h6M3.5 10a9 9 0 1 1 1.8 8M12 7v5l4 2"/>"#
);
icon!(
    BATCH,
    r#"<path stroke-width="3" d="M5 19v-8m7 8V5m7 14V8"/>"#
);
icon!(CHART, r#"<path d="M3 3v18h18M6 7l5 5 4-2 6 6"/>"#);
icon!(LOG, r#"<path d="M3 3v18h18M6 17C7 8 11 6 21 5"/>"#);
icon!(
    RESTARTS,
    r#"<path d="M12 9v3m0 4v4"/><path fill="black" d="M7 3h10l-5 6z"/>"#
);
icon!(MINUS, r#"<path d="M4 12h16"/>"#);
icon!(PLUS, r#"<path d="M4 12h16M12 4v16"/>"#);
icon!(
    FIT,
    r#"<path d="M3 8V3h5m8 0h5v5m0 8v5h-5m-8 0H3v-5"/><rect x="8" y="8" width="8" height="8" rx="1"/>"#
);

impl Icon {
    pub fn paint(self, color: u32) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                if let Err(error) = window.paint_svg(
                    bounds,
                    self.name.into(),
                    Some(self.svg),
                    TransformationMatrix::default(),
                    rgb(color).into(),
                    cx,
                ) {
                    log::warn!("could not paint {}: {error}", self.name);
                }
            },
        )
        .size(px(16.0))
        .flex_shrink_0()
    }
}
