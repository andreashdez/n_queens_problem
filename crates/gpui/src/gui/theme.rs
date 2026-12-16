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

    pub queen: u32,
    pub attacked_queen: u32,
    /// The ring around the inspected queen.
    pub selection: u32,
    /// The tint over the inspected queen's diagonals, as `0xRRGGBBAA`.
    pub diagonal: u32,

    /// Best conflicts. With `series_average`, validated as a pair against `panel` with
    /// the dataviz palette checker for color-vision deficiency, normal-vision
    /// separation, and at least 3:1 contrast.
    pub series_best: u32,
    pub series_average: u32,
    /// Diversity has its own chart, so its hue only needs to differ from the conflicts series.
    pub series_diversity: u32,
    pub chart_grid: u32,
    pub chart_restart: u32,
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

        queen: 0x21_1c_1a,
        attacked_queen: 0x00ac_2032,
        selection: 0x1d_4e_d8,
        diagonal: 0x3b_82_f6_66,

        // CVD ΔE 26.8, normal-vision ΔE 31.8 against the panel.
        series_best: 0x39_87_e5,
        series_average: 0xd9_59_26,
        series_diversity: 0x19_9e_70,
        chart_grid: 0x34_39_43,
        chart_restart: 0x55_5b_67,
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

        queen: 0x21_1c_1a,
        attacked_queen: 0x00ac_2032,
        selection: 0x1d_4e_d8,
        diagonal: 0x3b_82_f6_66,

        // CVD ΔE 24.7, normal-vision ΔE 33.6 against the panel.
        series_best: 0x2a_78_d6,
        series_average: 0xeb_68_34,
        series_diversity: 0x00_83_00,
        chart_grid: 0xe6_e8_ec,
        chart_restart: 0xc3_c7_ce,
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

    /// The name the toolbar's theme button shows.
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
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
}

#[derive(Clone, Copy)]
pub struct BoardColors {
    pub light: u32,
    pub dark: u32,
    pub frame: u32,
}

impl BoardTheme {
    pub const ALL: [Self; 3] = [Self::Walnut, Self::Sage, Self::Slate];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Walnut => "Walnut",
            Self::Sage => "Sage",
            Self::Slate => "Slate",
        }
    }

    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.label().eq_ignore_ascii_case(name))
            .unwrap_or_default()
    }

    pub const fn colors(self) -> BoardColors {
        match self {
            Self::Walnut => BoardColors {
                light: 0xeb_d8_bb,
                dark: 0xa6_7b_5b,
                frame: 0x57_39_27,
            },
            Self::Sage => BoardColors {
                light: 0xee_ee_d2,
                dark: 0x76_96_56,
                frame: 0x35_4b_2a,
            },
            Self::Slate => BoardColors {
                light: 0xdc_e3_eb,
                dark: 0x71_86_9b,
                frame: 0x32_43_56,
            },
        }
    }
}
