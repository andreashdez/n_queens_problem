//! Monochrome toolbar artwork. GPUI caches each SVG by name and paint size.

use gpui::{IntoElement, TransformationMatrix, canvas, prelude::*, px, rgb};

#[derive(Clone, Copy)]
pub(super) struct Icon {
    name: &'static str,
    svg: &'static [u8],
}

macro_rules! icon {
    ($name:ident, $body:literal) => {
        pub(super) const $name: Icon = Icon {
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
    r#"<path d="M4 3v6h6M4 9a9 9 0 1 1 0 7"/><path fill="black" stroke-width="1" d="M10 8l6 4-6 4z"/>"#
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
icon!(DOWN, r#"<path d="m6 9 6 6 6-6"/>"#);

impl Icon {
    pub(super) fn paint(self, color: u32) -> impl IntoElement {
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
