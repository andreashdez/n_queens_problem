//! Board-only vector masks. GPUI caches a raster by name and size, independently
//! of tint. A second, slightly heavier stroke gives each shape a continuous rim.

use gpui::{
    App, Bounds, Pixels, Rgba, TransformationMatrix, Window, canvas, point, prelude::*, px, rgb,
    size,
};

use crate::gui::theme::{BoardColors, QueenStyle};

struct Art {
    name: &'static str,
    face: &'static [u8],
    rim_name: &'static str,
    rim: &'static [u8],
}

macro_rules! mask {
    ($width:literal, $drawing:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" stroke="black" stroke-linecap="round" stroke-linejoin="round" stroke-width=""#,
            $width, "\">", $drawing, "</svg>"
        ).as_bytes()
    };
}

macro_rules! art {
    ($name:literal, $face:literal, $rim:literal, $drawing:literal) => {
        Art {
            name: $name,
            face: mask!($face, $drawing),
            rim_name: concat!($name, "-rim"),
            rim: mask!($rim, $drawing),
        }
    };
}

const CLASSIC: Art = art!(
    "board-classic",
    "1",
    "4",
    r#"
    <path d="M18 35 Q27 43 33 45 L33 24 L44 43 L50 18 L56 43 L67 24 L67 45 Q73 43 82 35 L69 59 Q50 55 31 59 Z"/>
    <circle cx="18" cy="34" r="5"/><circle cx="33" cy="24" r="5"/>
    <circle cx="50" cy="18" r="5.6"/><circle cx="67" cy="24" r="5"/><circle cx="82" cy="34" r="5"/>
    <path d="M32 64 Q50 60 68 64 Q65 69 72 75 H28 Q35 69 32 64 Z"/>
    <rect x="24" y="80" width="52" height="7" rx="3.5"/>"#
);

const MODERN: Art = art!(
    "board-modern",
    "2.5",
    "5.5",
    r#"
    <path d="M15 31 L36 48 L50 17 L64 48 L85 31 L73 68 H27 Z"/>
    <rect x="27" y="76" width="46" height="8" rx="2"/>"#
);

const OUTLINE: Art = art!(
    "board-outline",
    "4.8",
    "8",
    r#"
    <g fill="none" transform="translate(0 1.5)">
        <path d="M20 38 L38 49 L50 23 L62 49 L80 38 L69 67 H31 Z M30 76 H70 L74 85 H26 Z"/>
        <circle cx="18" cy="32" r="5"/><circle cx="50" cy="17" r="5"/><circle cx="82" cy="32" r="5"/>
    </g>"#
);

pub(super) fn paint(
    bounds: Bounds<Pixels>,
    style: QueenStyle,
    ink: Rgba,
    rim: Rgba,
    window: &mut Window,
    cx: &App,
) {
    let art = match style {
        QueenStyle::Classic => &CLASSIC,
        QueenStyle::Modern => &MODERN,
        QueenStyle::Outline => &OUTLINE,
    };
    // GPUI snaps both SVG edges before rasterizing. Use a shared square mask
    // and let the sprite transform carry the fractional position and scale.
    let scale = window.scale_factor();
    let width = f32::from(bounds.size.width) * scale;
    let raster = (width / 8.0).ceil() * 8.0;
    let side = px(raster / scale);
    let mask = Bounds::new(point(px(0.0), px(0.0)), size(side, side));
    let ratio = width / raster;
    let mut layer = |origin: gpui::Point<Pixels>, name: &'static str, svg, color: Rgba| {
        let transform = TransformationMatrix::default()
            .translate(origin.scale(scale))
            .scale(size(ratio, ratio));
        if let Err(error) =
            window.paint_svg(mask, name.into(), Some(svg), transform, color.into(), cx)
        {
            log::warn!("could not paint queen: {error}");
        }
    };
    let shadow = ((bounds.size.width - px(26.0)) / px(8.0)).clamp(0.0, 1.0);
    if shadow > 0.0 {
        let drop = (bounds.size.height * 0.025).min(px(2.0));
        layer(
            bounds.origin + point(px(0.0), drop),
            art.rim_name,
            art.rim,
            rgb(0x18_10_10).alpha(0.22 * ink.a * shadow),
        );
    }
    layer(bounds.origin, art.rim_name, art.rim, rim);
    layer(bounds.origin, art.name, art.face, ink);
}

pub fn queen_preview(style: QueenStyle, colors: BoardColors) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            paint(
                bounds,
                style,
                rgb(colors.queen),
                rgb(colors.rim),
                window,
                cx,
            );
        },
    )
    .size(px(22.0))
    .flex_shrink_0()
}
