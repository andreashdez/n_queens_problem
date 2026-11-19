//! Window colors, as `0xRRGGBB`.

pub const BACKGROUND: u32 = 0x1e_21_27;
pub const PANEL: u32 = 0x27_2b_33;
pub const TEXT: u32 = 0xe6_e6_e6;
pub const MUTED_TEXT: u32 = 0x9a_a0_ab;
pub const DISABLED_TEXT: u32 = 0x5c_62_6d;
pub const BUTTON: u32 = 0x3a_3f_4b;
pub const BUTTON_HOVER: u32 = 0x4b_52_61;
pub const BUTTON_ACTIVE: u32 = 0x2c_30_39;
pub const ACCENT: u32 = 0x2f_6f_d0;
pub const ACCENT_HOVER: u32 = 0x3a_7d_e0;
/// Values that differ from their defaults.
pub const CHANGED_TEXT: u32 = 0x8c_bc_ff;
pub const RUNNING: u32 = 0x6c_a8_ff;
pub const SOLVED: u32 = 0x5f_c9_7a;
pub const WARNING: u32 = 0xe0_b0_4f;
pub const ERROR: u32 = 0xff_6b_6b;

pub const LIGHT_SQUARE: u32 = 0xf0_d9_b5;
pub const DARK_SQUARE: u32 = 0xb5_88_63;
pub const BOARD_BORDER: u32 = 0x3d_2b_1f;
pub const QUEEN: u32 = 0x1a_1a_1a;
pub const ATTACKED_QUEEN: u32 = 0xc0_1c_28;

// Chart series, validated as a pair against PANEL with the dataviz palette checker:
// CVD ΔE 26.8, normal-vision ΔE 31.8, both at least 3:1 contrast.
pub const SERIES_BEST: u32 = 0x39_87_e5;
pub const SERIES_AVERAGE: u32 = 0xd9_59_26;
/// Diversity has its own chart, so its hue only needs to differ from the conflicts series.
pub const SERIES_DIVERSITY: u32 = 0x19_9e_70;
pub const CHART_GRID: u32 = 0x34_39_43;
pub const CHART_RESTART: u32 = 0x55_5b_67;
pub const CHART_CROSSHAIR: u32 = 0x9a_a0_ab;
