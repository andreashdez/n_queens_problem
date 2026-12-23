//! Window colors for the dark and light appearances, as `0xRRGGBB`, and the user's
//! choice between them.

use gpui::WindowAppearance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: u32,
    pub panel: u32,
    pub text: u32,
    pub muted_text: u32,
    pub disabled_text: u32,
    pub button: u32,
    pub button_hover: u32,
    pub button_active: u32,
    pub accent: u32,
    pub accent_hover: u32,
    /// Text on an accent background.
    pub on_accent: u32,
    /// Values that differ from their defaults.
    pub changed_text: u32,

    pub running: u32,
    pub solved: u32,
    pub warning: u32,
    pub error: u32,

    /// Best conflicts. With `series_average`, validated as a pair against `panel` with
    /// the dataviz palette checker for color-vision deficiency, normal-vision
    /// separation, and at least 3:1 contrast.
    pub series_best: u32,
    pub series_average: u32,
    /// The same hues for small text: at least 4.5:1 on the panel and on their own resting tints.
    pub text_best: u32,
    pub text_average: u32,
    /// Diversity has its own chart, so its hue only needs to differ from the conflicts series.
    pub series_diversity: u32,
    pub chart_grid: u32,
    pub chart_crosshair: u32,
}

impl Theme {
    pub const DARK: Self = Self {
        background: 0x1e_21_27,
        panel: 0x27_2b_33,
        text: 0xe6_e6_e6,
        muted_text: 0x9a_a0_ab,
        disabled_text: 0x5c_62_6d,
        button: 0x3a_3f_4b,
        button_hover: 0x4b_52_61,
        button_active: 0x2c_30_39,
        accent: 0x2f_6f_d0,
        accent_hover: 0x3a_7d_e0,
        on_accent: 0xff_ff_ff,
        changed_text: 0x8c_bc_ff,

        running: 0x6c_a8_ff,
        solved: 0x5f_c9_7a,
        warning: 0xe0_b0_4f,
        error: 0xff_6b_6b,

        // CVD ΔE 26.8, normal-vision ΔE 31.8 against the panel.
        series_best: 0x39_87_e5,
        series_average: 0xd9_59_26,
        text_best: 0x7a_b0_f7,
        text_average: 0xf0_98_6e,
        series_diversity: 0x19_9e_70,
        chart_grid: 0x34_39_43,
        chart_crosshair: 0x9a_a0_ab,
    };

    pub const LIGHT: Self = Self {
        background: 0xee_ef_f2,
        panel: 0xff_ff_ff,
        text: 0x1f_23_28,
        muted_text: 0x5c_62_6d,
        disabled_text: 0xa8_ad_b5,
        button: 0xe2_e5_ea,
        button_hover: 0xd4_d8_df,
        button_active: 0xc6_cb_d3,
        accent: 0x2a_78_d6,
        accent_hover: 0x25_6a_bf,
        on_accent: 0xff_ff_ff,
        changed_text: 0x1c_5c_ab,

        running: 0x25_6a_bf,
        solved: 0x1a_7f_37,
        warning: 0x9a_67_00,
        error: 0xc0_1c_28,

        // CVD ΔE 24.7, normal-vision ΔE 33.6 against the panel.
        series_best: 0x2a_78_d6,
        series_average: 0xeb_68_34,
        text_best: 0x1c_5c_ab,
        text_average: 0xa8_3c_0f,
        series_diversity: 0x00_83_00,
        chart_grid: 0xe6_e8_ec,
        chart_crosshair: 0x5c_62_6d,
    };

    pub const fn for_appearance(appearance: WindowAppearance) -> &'static Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => &Self::LIGHT,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => &Self::DARK,
        }
    }
}

/// Which theme the window uses: the system's appearance, or one chosen by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Dark,
    Light,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    /// The name saved in the settings file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.name() == name)
    }

    /// The theme to draw with while the system's appearance is `appearance`.
    pub const fn resolve(self, appearance: WindowAppearance) -> &'static Theme {
        match self {
            Self::System => Theme::for_appearance(appearance),
            Self::Dark => &Theme::DARK,
            Self::Light => &Theme::LIGHT,
        }
    }
}

/// A board keeps its own colors when the window switches appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BoardTheme {
    #[default]
    Walnut,
    Sage,
    Slate,
    Maple,
    Graphite,
    Midnight,
}

#[derive(Clone, Copy)]
pub struct BoardColors {
    pub light: u32,
    pub dark: u32,
    pub frame: u32,
    pub queen: u32,
    pub attacked: u32,
    pub rim: u32,
    pub selection: u32,
    pub diagonal: u32,
    pub solved: u32,
}

impl BoardTheme {
    pub const ALL: [Self; 6] = [
        Self::Walnut,
        Self::Sage,
        Self::Slate,
        Self::Maple,
        Self::Graphite,
        Self::Midnight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Walnut => "Walnut",
            Self::Sage => "Sage",
            Self::Slate => "Slate",
            Self::Maple => "Maple",
            Self::Graphite => "Graphite",
            Self::Midnight => "Midnight",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.label().eq_ignore_ascii_case(name))
            .unwrap_or_default()
    }

    pub const fn colors(self) -> BoardColors {
        let (light, dark, frame, queen) = match self {
            Self::Walnut => (0xef_dc_c0, 0xb9_8d_6c, 0x65_45_33, 0x30_20_1b),
            Self::Sage => (0xe7_eb_d6, 0x93_ab_85, 0x42_59_45, 0x1d_32_29),
            Self::Slate => (0xdf_e7_ee, 0x95_ab_c0, 0x3b_50_67, 0x19_2c_43),
            Self::Maple => (0xfa_ed_d5, 0xda_b7_89, 0x98_69_44, 0x45_2b_1b),
            Self::Graphite => (0x0058_5c64, 0x37_3a_42, 0x23_26_2d, 0xfa_f5_ea),
            Self::Midnight => (0x3e_57_77, 0x22_35_52, 0x15_23_3c, 0xef_f6_ff),
        };
        let night = matches!(self, Self::Graphite | Self::Midnight);
        BoardColors {
            light,
            dark,
            frame,
            queen,
            attacked: if night { 0xff_85_80 } else { 0xa2_26_39 },
            rim: if night { 0x12_1c_2b } else { 0xff_f6_e5 },
            selection: if night { 0x84_db_ff } else { 0x14_53_ae },
            diagonal: if night { 0x76_c8_ff } else { 0x2d_77_cf },
            solved: if night { 0x6a_c6_9d } else { 0x39_88_68 },
        }
    }

    /// The colors while threat shading covers the squares. The shades are light on every
    /// board, so the night boards' light pieces and highlights turn dark to stand out.
    pub const fn colors_over_threats(self) -> BoardColors {
        let colors = self.colors();
        if !matches!(self, Self::Graphite | Self::Midnight) {
            return colors;
        }
        let day = Self::Slate.colors();
        BoardColors {
            queen: colors.frame,
            attacked: day.attacked,
            rim: day.rim,
            selection: day.selection,
            diagonal: day.diagonal,
            ..colors
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QueenStyle {
    Modern,
    Outline,
    #[default]
    #[serde(other)]
    Classic,
}

impl QueenStyle {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Modern, Self::Outline];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Modern => "Modern",
            Self::Outline => "Outline",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BoardOptions {
    pub style: QueenStyle,
    pub coordinates: bool,
    pub guides: bool,
    pub badges: bool,
}

impl Default for BoardOptions {
    fn default() -> Self {
        Self {
            style: QueenStyle::Classic,
            coordinates: true,
            guides: false,
            badges: true,
        }
    }
}
