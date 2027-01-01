use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use gpui::{Hsla, Pixels, Rgba, px, rgb, rgba};

pub mod client_mix;
pub mod client_theme;
pub mod generated;
pub mod hot;
pub mod icons;
pub mod profile_theme;

use generated::idx;

pub fn c(hex: u32) -> Hsla {
    if is_token(hex) {
        rgba(resolve(hex)).into()
    } else {
        rgb(hex).into()
    }
}

pub fn ca(hex_rgba: u32) -> Hsla {
    rgba(resolve(hex_rgba)).into()
}

pub fn c_for(hex: u32, theme: AppTheme) -> Hsla {
    if is_token(hex) {
        rgba(resolve_for(hex, theme)).into()
    } else {
        rgb(hex).into()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppTheme {
    #[default]
    Dark,
    Light,
    Ash,
    Onyx,
}

impl AppTheme {
    pub const ALL: [AppTheme; 4] = [AppTheme::Light, AppTheme::Ash, AppTheme::Dark, AppTheme::Onyx];
    pub fn label(self) -> gpui::SharedString {
        match self {
            Self::Dark => phoenix_i18n::t!("settings.theme.dark"),
            Self::Light => phoenix_i18n::t!("settings.theme.light"),
            Self::Ash => phoenix_i18n::t!("settings.theme.ash"),
            Self::Onyx => phoenix_i18n::t!("settings.theme.onyx"),
        }
    }
    pub fn swatch(self) -> u32 {
        use crate::{generated::idx, tok};
        match self {
            Self::Dark => tok(idx::PLUM_20),
            Self::Light => tok(idx::WHITE),
            Self::Ash => tok(idx::PRIMARY_600),
            Self::Onyx => tok(idx::BLACK),
        }
    }
}

pub const fn tok(i: usize) -> u32 {
    TOKEN | i as u32
}

pub struct Palette;
#[allow(dead_code)]
impl Palette {
    pub const BG_TERTIARY: u32 = tok(idx::BACKGROUND_BASE_LOWEST);
    pub const BG_SECONDARY: u32 = tok(idx::BACKGROUND_BASE_LOWER);
    pub const BG_SECONDARY_ALT: u32 = tok(idx::BACKGROUND_BASE_LOW);
    pub const BG_PRIMARY: u32 = tok(idx::BACKGROUND_BASE_LOWER);
    pub const BG_FLOATING: u32 = tok(idx::BACKGROUND_SURFACE_HIGH);
    pub const BG_MOD_HOVER: u32 = tok(idx::BACKGROUND_MOD_SUBTLE);
    pub const BG_MOD_SELECTED: u32 = tok(idx::BACKGROUND_MOD_STRONG);
    pub const BG_MSG_HOVER: u32 = tok(idx::BACKGROUND_MOD_MUTED);
    pub const INPUT_BG: u32 = tok(idx::CHAT_BACKGROUND_DEFAULT);
    pub const EMBED_BG: u32 = tok(idx::BACKGROUND_SURFACE_HIGH);
    pub const CODE_BG: u32 = tok(idx::BACKGROUND_BASE_LOWEST);
    pub const CODE_BORDER: u32 = tok(idx::BORDER_SUBTLE);
    pub const DIVIDER: u32 = tok(idx::BORDER_SUBTLE);
    pub const HEADER_SHADOW: u32 = tok(idx::BORDER_SUBTLE);
    pub const TEXT_NORMAL: u32 = tok(idx::TEXT_DEFAULT);
    pub const TEXT_MUTED: u32 = tok(idx::TEXT_MUTED);
    pub const TEXT_HEADER: u32 = tok(idx::TEXT_STRONG);
    pub const TEXT_LINK: u32 = tok(idx::TEXT_LINK);
    pub const INTERACTIVE: u32 = tok(idx::INTERACTIVE_TEXT_DEFAULT);
    pub const INTERACTIVE_HOVER: u32 = tok(idx::INTERACTIVE_TEXT_HOVER);
    pub const INTERACTIVE_MUTED: u32 = tok(idx::INTERACTIVE_MUTED);
    pub const CHANNEL_ICON: u32 = tok(idx::CHANNEL_ICON);
    pub const BLURPLE: u32 = tok(idx::BACKGROUND_BRAND);
    pub const GREEN: u32 = tok(idx::STATUS_POSITIVE);
    pub const YELLOW: u32 = tok(idx::STATUS_WARNING);
    pub const RED: u32 = tok(idx::STATUS_DANGER);
    pub const MENTION_FG: u32 = tok(idx::MENTION_FOREGROUND);
    pub const SPOILER_BG: u32 = tok(idx::SPOILER_HIDDEN_BACKGROUND);
    pub const APP_FRAME: u32 = tok(idx::APP_FRAME_BACKGROUND);
    pub const SURFACE_HIGHER: u32 = tok(idx::BACKGROUND_SURFACE_HIGHER);
    pub const SURFACE_HIGHEST: u32 = tok(idx::BACKGROUND_SURFACE_HIGHEST);
    pub const NOTIFICATION: u32 = tok(idx::BACKGROUND_FEEDBACK_NOTIFICATION);
    pub const TEXT_BRAND: u32 = tok(idx::TEXT_BRAND);
    pub const GUILD_SEPARATOR: u32 = tok(idx::APP_FRAME_BORDER);
    pub const PANEL_BORDER: u32 = tok(idx::BORDER_SUBTLE);
    pub const GUILD_ICON_BG: u32 = tok(idx::BACKGROUND_MOD_SUBTLE);
    pub const TEXT_CRITICAL: u32 = tok(idx::TEXT_FEEDBACK_CRITICAL);
    pub const BORDER_MUTED: u32 = tok(idx::BORDER_MUTED);
    pub const APP_FRAME_BORDER: u32 = tok(idx::APP_FRAME_BORDER);
    pub const BG_BASE_LOW: u32 = tok(idx::BACKGROUND_BASE_LOW);
    pub const GREY: u32 = tok(idx::ICON_STATUS_OFFLINE);
    pub const MENTION_BG: u32 = tok(idx::MENTION_BACKGROUND);
    pub const MENTIONED_MSG_BG: u32 = tok(idx::MESSAGE_MENTIONED_BACKGROUND_DEFAULT);
    pub const MENTIONED_MSG_BAR: u32 = tok(idx::ICON_FEEDBACK_WARNING);
    pub const SPOILER_REVEALED: u32 = tok(idx::SPOILER_REVEALED_BACKGROUND);
}

pub const TOKEN: u32 = 0x0100_0000;
pub const TOKEN_COUNT: usize = generated::COLOR_COUNT;

fn is_token(hex: u32) -> bool {
    hex & 0xFF00_0000 == TOKEN && ((hex & 0xFFFF) as usize) < TOKEN_COUNT
}

pub static THEME: AtomicU8 = AtomicU8::new(0);
pub static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);

pub fn high_contrast() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}
pub static ZOOM: AtomicU32 = AtomicU32::new(100);
pub static FONT_PX: AtomicU32 = AtomicU32::new(16);
pub static DENSITY: AtomicU8 = AtomicU8::new(Density::Cozy as u8);
pub static SATURATION: AtomicU32 = AtomicU32::new(100);
pub static USER_COLORS: AtomicBool = AtomicBool::new(false);

pub fn desaturate_rgb(v: u32, percent: u32) -> u32 {
    if percent >= 100 {
        return v;
    }
    let mut h: Hsla = rgb(v).into();
    h.s *= percent as f32 / 100.;
    let r: Rgba = h.into();
    let ch = |x: f32| (x.clamp(0., 1.) * 255.).round() as u32;
    (ch(r.r) << 16) | (ch(r.g) << 8) | ch(r.b)
}

pub fn user_color(v: u32) -> u32 {
    if !USER_COLORS.load(Ordering::Relaxed) {
        return v;
    }
    desaturate_rgb(v, SATURATION.load(Ordering::Relaxed))
}

pub fn user_color_saturation() -> f32 {
    if USER_COLORS.load(Ordering::Relaxed) { SATURATION.load(Ordering::Relaxed).min(100) as f32 / 100. } else { 1. }
}

pub fn base_low_rgb() -> u32 {
    if let Some(v) = profile_theme::lookup(idx::BACKGROUND_BASE_LOW) {
        return v >> 8;
    }
    let tables = if high_contrast() { &generated::THEMES_HC } else { &generated::THEMES };
    tables[THEME.load(Ordering::Relaxed) as usize][idx::BACKGROUND_BASE_LOW] >> 8
}

pub fn saturate(v: u32) -> u32 {
    let f = SATURATION.load(Ordering::Relaxed);
    if f >= 100 {
        return v;
    }
    let mut h: Hsla = rgba(v).into();
    h.s *= f as f32 / 100.;
    let r: Rgba = h.into();
    let ch = |x: f32| (x.clamp(0., 1.) * 255.).round() as u32;
    (ch(r.r) << 24) | (ch(r.g) << 16) | (ch(r.b) << 8) | ch(r.a)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    Compact = 0,
    Default = 1,
    #[default]
    Cozy = 2,
}

impl Density {
    pub const ALL: [Density; 3] = [Density::Compact, Density::Default, Density::Cozy];
    pub fn key(self) -> &'static str {
        match self {
            Density::Compact => "compact",
            Density::Default => "default",
            Density::Cozy => "cozy",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.key() == k)
    }
    pub const fn scale(self) -> [f32; 7] {
        match self {
            Density::Compact => [4., 6., 10., 12., 16., 20., 26.],
            Density::Default => [4., 8., 12., 16., 20., 24., 32.],
            Density::Cozy => [4., 10., 16., 20., 24., 30., 40.],
        }
    }
}

pub fn density() -> Density {
    match DENSITY.load(Ordering::Relaxed) {
        0 => Density::Compact,
        1 => Density::Default,
        _ => Density::Cozy,
    }
}

pub mod space {
    use super::density;
    pub fn xxs() -> f32 { super::hot::size("space.xxs", density().scale()[0]) }
    pub fn xs() -> f32 { super::hot::size("space.xs", density().scale()[1]) }
    pub fn sm() -> f32 { super::hot::size("space.sm", density().scale()[2]) }
    pub fn md() -> f32 { super::hot::size("space.md", density().scale()[3]) }
    pub fn lg() -> f32 { super::hot::size("space.lg", density().scale()[4]) }
    pub fn xl() -> f32 { super::hot::size("space.xl", density().scale()[5]) }
    pub fn xxl() -> f32 { super::hot::size("space.xxl", density().scale()[6]) }
    pub fn channels_name_lh() -> f32 { [20., 24., 28.][density() as usize] }
    pub fn spine_left() -> f32 { [20., 24., 28.][density() as usize] }
    pub fn category_before() -> f32 { if density() == super::Density::Compact { 8. } else { 16. } }
}
pub static STYLE_GEN: AtomicU32 = AtomicU32::new(0);

pub fn bump_style_generation() {
    STYLE_GEN.fetch_add(1, Ordering::Relaxed);
}

pub fn style_generation() -> u32 {
    STYLE_GEN.load(Ordering::Relaxed)
}

pub fn theme_index(t: AppTheme) -> u8 {
    match t {
        AppTheme::Dark => 0,
        AppTheme::Light => 1,
        AppTheme::Ash => 2,
        AppTheme::Onyx => 3,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PurplePreset {
    #[default]
    Off,
    AetherSky,
    BoborPurple,
    MidnightViolet,
    RezePlum,
    AdaptivePhoto,
}

static BOBOR_PRESET: AtomicU8 = AtomicU8::new(0);
static BOBOR_GLASS: AtomicBool = AtomicBool::new(false);
static BOBOR_ACCENT: AtomicU32 = AtomicU32::new(0);
static PANEL_TRANSLUCENCY: AtomicBool = AtomicBool::new(false);
static PANEL_OPACITY_BITS: AtomicU32 = AtomicU32::new(0x3F14_7AE1); // 0.58_f32.to_bits()
static ADAPTIVE_PALETTE: parking_lot::RwLock<(u32, [u32; 6])> = parking_lot::RwLock::new((
    0x8B5CF6,
    [0x130D1E, 0x1A1229, 0x221836, 0x2A1E42, 0x352652, 0x412F64],
));

pub fn set_adaptive_palette(accent: u32, surfaces: [u32; 6]) {
    let clean_accent = accent & 0x00FF_FFFF;
    let clean_surfaces = [
        surfaces[0] & 0x00FF_FFFF,
        surfaces[1] & 0x00FF_FFFF,
        surfaces[2] & 0x00FF_FFFF,
        surfaces[3] & 0x00FF_FFFF,
        surfaces[4] & 0x00FF_FFFF,
        surfaces[5] & 0x00FF_FFFF,
    ];
    let mut guard = ADAPTIVE_PALETTE.write();
    if *guard != (clean_accent, clean_surfaces) {
        *guard = (clean_accent, clean_surfaces);
        drop(guard);
        bump_style_generation();
    }
}

pub fn set_panel_translucency(active: bool, panel_opacity: f32) {
    let clamped = panel_opacity.clamp(0.20, 0.95);
    let bits = clamped.to_bits();
    let prev_active = PANEL_TRANSLUCENCY.swap(active, Ordering::Relaxed);
    let prev_bits = PANEL_OPACITY_BITS.swap(bits, Ordering::Relaxed);
    if prev_active != active || prev_bits != bits {
        bump_style_generation();
    }
}

pub fn set_bobor_theme(preset: PurplePreset, glass_panels: bool, custom_accent: Option<u32>) {
    let p = match preset {
        PurplePreset::Off => 0,
        PurplePreset::BoborPurple => 1,
        PurplePreset::MidnightViolet => 2,
        PurplePreset::RezePlum => 3,
        PurplePreset::AdaptivePhoto => 4,
        PurplePreset::AetherSky => 5,
    };
    let a = custom_accent.map(|c| 0xFF00_0000 | (c & 0x00FF_FFFF)).unwrap_or(0);
    let prev_p = BOBOR_PRESET.swap(p, Ordering::Relaxed);
    let prev_g = BOBOR_GLASS.swap(glass_panels, Ordering::Relaxed);
    let prev_a = BOBOR_ACCENT.swap(a, Ordering::Relaxed);
    if prev_p != p || prev_g != glass_panels || prev_a != a {
        bump_style_generation();
    }
}

pub fn bobor_preset() -> PurplePreset {
    match BOBOR_PRESET.load(Ordering::Relaxed) {
        1 => PurplePreset::BoborPurple,
        2 => PurplePreset::MidnightViolet,
        3 => PurplePreset::RezePlum,
        4 => PurplePreset::AdaptivePhoto,
        5 => PurplePreset::AetherSky,
        _ => PurplePreset::Off,
    }
}

fn rgba_u32(rgb: u32, alpha: u8) -> u32 {
    ((rgb & 0x00FF_FFFF) << 8) | alpha as u32
}

fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let ch = |shift: u32| {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        (ca + (cb - ca) * t).clamp(0.0, 255.0).round() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn bobor_override(i: usize) -> Option<u32> {
    let preset = bobor_preset();
    if preset == PurplePreset::Off {
        return None;
    }

    let (default_accent, default_light, default_dark, surfaces) = match preset {
        PurplePreset::AetherSky => (
            0x7CC4FA,
            0xBAE6FD,
            0x38BDF8,
            (0x0D1522, 0x121D2E, 0x18263C, 0x20314D, 0x293E60, 0x344E76),
        ),
        PurplePreset::BoborPurple => (
            0x8B5CF6,
            0xA855F7,
            0x7C3AED,
            (0x130D1E, 0x1A1229, 0x221836, 0x2A1E42, 0x352652, 0x412F64),
        ),
        PurplePreset::MidnightViolet => (
            0x9333EA,
            0xA855F7,
            0x7C3AED,
            (0x0B0814, 0x120D1F, 0x19122B, 0x221838, 0x2B2046, 0x362857),
        ),
        PurplePreset::RezePlum => (
            0xB565F2,
            0xC084FC,
            0x9333EA,
            (0x170E1A, 0x1F1424, 0x291B30, 0x34233C, 0x402B4A, 0x4D3459),
        ),
        PurplePreset::AdaptivePhoto => {
            let (a, s) = *ADAPTIVE_PALETTE.read();
            (
                a,
                mix_rgb(a, 0xFFFFFF, 0.22),
                mix_rgb(a, 0x000000, 0.16),
                (s[0], s[1], s[2], s[3], s[4], s[5]),
            )
        }
        PurplePreset::Off => return None,
    };

    let custom = BOBOR_ACCENT.load(Ordering::Relaxed);
    let (accent, accent_light, accent_dark) = if custom != 0 {
        let base = custom & 0x00FF_FFFF;
        (base, mix_rgb(base, 0xFFFFFF, 0.22), mix_rgb(base, 0x000000, 0.16))
    } else {
        (default_accent, default_light, default_dark)
    };

    let light = is_light();
    match i {
        idx::BACKGROUND_BRAND | idx::BRAND_500 => return Some(rgba_u32(accent, 0xFF)),
        idx::BRAND_400 => return Some(rgba_u32(accent_light, 0xFF)),
        idx::BRAND_460 => return Some(rgba_u32(mix_rgb(accent, accent_light, 0.45), 0xFF)),
        idx::BRAND_560 => return Some(rgba_u32(accent_dark, 0xFF)),
        idx::TEXT_BRAND | idx::TEXT_LINK => return Some(rgba_u32(if light { accent_dark } else { accent_light }, 0xFF)),
        idx::MENTION_FOREGROUND => {
            return Some(rgba_u32(if light { accent_dark } else { mix_rgb(accent_light, 0xFFFFFF, 0.35) }, 0xFF));
        }
        idx::MENTION_BACKGROUND => return Some(rgba_u32(accent, if light { 0x26 } else { 0x3D })),
        _ => {}
    }

    if light {
        return None;
    }

    let glass = BOBOR_GLASS.load(Ordering::Relaxed);
    let (lowest, lower, low, surf_high, surf_higher, surf_highest) = surfaces;
    match i {
        idx::BACKGROUND_BASE_LOWEST | idx::APP_FRAME_BACKGROUND => Some(rgba_u32(lowest, if glass { 0xBC } else { 0xFF })),
        idx::BACKGROUND_BASE_LOWER => Some(rgba_u32(lower, if glass { 0xCC } else { 0xFF })),
        idx::BACKGROUND_BASE_LOW => Some(rgba_u32(low, if glass { 0xCC } else { 0xFF })),
        idx::CHAT_BACKGROUND_DEFAULT => Some(rgba_u32(low, if glass { 0xD0 } else { 0xFF })),
        idx::BACKGROUND_SURFACE_HIGH => Some(rgba_u32(surf_high, if glass { 0xD8 } else { 0xFF })),
        idx::BACKGROUND_SURFACE_HIGHER => Some(rgba_u32(surf_higher, if glass { 0xE4 } else { 0xFF })),
        idx::BACKGROUND_SURFACE_HIGHEST => Some(rgba_u32(surf_highest, if glass { 0xE4 } else { 0xFF })),
        idx::BACKGROUND_MOD_SUBTLE => Some(rgba_u32(accent_light, 0x18)),
        idx::BACKGROUND_MOD_MUTED => Some(rgba_u32(accent_light, 0x22)),
        idx::BACKGROUND_MOD_STRONG => Some(rgba_u32(accent_light, 0x34)),
        idx::BORDER_SUBTLE => Some(rgba_u32(accent_light, 0x24)),
        idx::BORDER_MUTED => Some(rgba_u32(accent_light, 0x1A)),
        idx::APP_FRAME_BORDER => Some(rgba_u32(accent_light, 0x2E)),
        idx::SPOILER_HIDDEN_BACKGROUND => Some(rgba_u32(surf_higher, 0xFF)),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomPalette {
    pub accent: Option<u32>,
    pub bg_lowest: Option<u32>,
    pub bg_lower: Option<u32>,
    pub bg_low: Option<u32>,
    pub bg_chat: Option<u32>,
    pub surface_high: Option<u32>,
    pub surface_higher: Option<u32>,
    pub border: Option<u32>,
    pub text_strong: Option<u32>,
    pub text_default: Option<u32>,
    pub text_muted: Option<u32>,
}

impl CustomPalette {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitized(self) -> Self {
        let m = |v: Option<u32>| v.map(|c| c & 0x00FF_FFFF);
        Self {
            accent: m(self.accent),
            bg_lowest: m(self.bg_lowest),
            bg_lower: m(self.bg_lower),
            bg_low: m(self.bg_low),
            bg_chat: m(self.bg_chat),
            surface_high: m(self.surface_high),
            surface_higher: m(self.surface_higher),
            border: m(self.border),
            text_strong: m(self.text_strong),
            text_default: m(self.text_default),
            text_muted: m(self.text_muted),
        }
    }

    pub fn overlay(self, top: Self) -> Self {
        Self {
            accent: top.accent.or(self.accent),
            bg_lowest: top.bg_lowest.or(self.bg_lowest),
            bg_lower: top.bg_lower.or(self.bg_lower),
            bg_low: top.bg_low.or(self.bg_low),
            bg_chat: top.bg_chat.or(self.bg_chat),
            surface_high: top.surface_high.or(self.surface_high),
            surface_higher: top.surface_higher.or(self.surface_higher),
            border: top.border.or(self.border),
            text_strong: top.text_strong.or(self.text_strong),
            text_default: top.text_default.or(self.text_default),
            text_muted: top.text_muted.or(self.text_muted),
        }
    }
}

static CUSTOM_PALETTE: parking_lot::RwLock<CustomPalette> = parking_lot::RwLock::new(CustomPalette {
    accent: None,
    bg_lowest: None,
    bg_lower: None,
    bg_low: None,
    bg_chat: None,
    surface_high: None,
    surface_higher: None,
    border: None,
    text_strong: None,
    text_default: None,
    text_muted: None,
});

pub fn set_custom_palette(palette: CustomPalette) {
    let clean = palette.sanitized();
    let mut guard = CUSTOM_PALETTE.write();
    if *guard != clean {
        *guard = clean;
        drop(guard);
        bump_style_generation();
    }
}

pub fn custom_palette() -> CustomPalette {
    *CUSTOM_PALETTE.read()
}

fn custom_palette_override(i: usize) -> Option<u32> {
    let p = *CUSTOM_PALETTE.read();
    if p.is_empty() {
        return None;
    }
    let light = is_light();
    if let Some(accent) = p.accent {
        let accent_light = mix_rgb(accent, 0xFFFFFF, 0.22);
        let accent_dark = mix_rgb(accent, 0x000000, 0.16);
        match i {
            idx::BACKGROUND_BRAND | idx::BRAND_500 => return Some(rgba_u32(accent, 0xFF)),
            idx::BRAND_400 => return Some(rgba_u32(accent_light, 0xFF)),
            idx::BRAND_460 => return Some(rgba_u32(mix_rgb(accent, accent_light, 0.45), 0xFF)),
            idx::BRAND_560 => return Some(rgba_u32(accent_dark, 0xFF)),
            idx::TEXT_BRAND | idx::TEXT_LINK => return Some(rgba_u32(if light { accent_dark } else { accent_light }, 0xFF)),
            idx::MENTION_FOREGROUND => {
                return Some(rgba_u32(if light { accent_dark } else { mix_rgb(accent_light, 0xFFFFFF, 0.35) }, 0xFF));
            }
            idx::MENTION_BACKGROUND => return Some(rgba_u32(accent, if light { 0x26 } else { 0x3D })),
            idx::BACKGROUND_MOD_SUBTLE if !light => return Some(rgba_u32(accent_light, 0x18)),
            idx::BACKGROUND_MOD_MUTED if !light => return Some(rgba_u32(accent_light, 0x22)),
            idx::BACKGROUND_MOD_STRONG if !light => return Some(rgba_u32(accent_light, 0x34)),
            _ => {}
        }
    }
    let glass = BOBOR_GLASS.load(Ordering::Relaxed);
    match i {
        idx::BACKGROUND_BASE_LOWEST | idx::APP_FRAME_BACKGROUND => p.bg_lowest.map(|rgb| rgba_u32(rgb, if glass { 0xBC } else { 0xFF })),
        idx::BACKGROUND_BASE_LOWER => p.bg_lower.map(|rgb| rgba_u32(rgb, if glass { 0xCC } else { 0xFF })),
        idx::BACKGROUND_BASE_LOW => p.bg_low.map(|rgb| rgba_u32(rgb, if glass { 0xCC } else { 0xFF })),
        idx::CHAT_BACKGROUND_DEFAULT => p.bg_chat.or(p.bg_low).map(|rgb| rgba_u32(rgb, if glass { 0xD0 } else { 0xFF })),
        idx::BACKGROUND_SURFACE_HIGH => p.surface_high.map(|rgb| rgba_u32(rgb, if glass { 0xD8 } else { 0xFF })),
        idx::BACKGROUND_SURFACE_HIGHER | idx::BACKGROUND_SURFACE_HIGHEST => p.surface_higher.map(|rgb| rgba_u32(rgb, if glass { 0xE4 } else { 0xFF })),
        idx::SPOILER_HIDDEN_BACKGROUND => p.surface_higher.map(|rgb| rgba_u32(rgb, 0xFF)),
        idx::BORDER_SUBTLE => p.border.map(|rgb| rgba_u32(rgb, 0x66)),
        idx::BORDER_MUTED => p.border.map(|rgb| rgba_u32(rgb, 0x44)),
        idx::APP_FRAME_BORDER => p.border.map(|rgb| rgba_u32(rgb, 0x78)),
        idx::TEXT_STRONG => p.text_strong.map(|rgb| rgba_u32(rgb, 0xFF)),
        idx::TEXT_DEFAULT => p.text_default.map(|rgb| rgba_u32(rgb, 0xFF)),
        idx::TEXT_MUTED => p.text_muted.map(|rgb| rgba_u32(rgb, 0xFF)),
        _ => None,
    }
}

fn apply_panel_translucency(i: usize, color: u32) -> u32 {
    if !PANEL_TRANSLUCENCY.load(Ordering::Relaxed) {
        return color;
    }
    let opacity = f32::from_bits(PANEL_OPACITY_BITS.load(Ordering::Relaxed)).clamp(0.20, 0.95);
    let scaled = match i {
        idx::APP_FRAME_BACKGROUND | idx::BACKGROUND_BASE_LOWEST => (opacity * 0.88).clamp(0.20, 0.95),
        idx::BACKGROUND_BASE_LOWER | idx::BACKGROUND_BASE_LOW | idx::CHAT_BACKGROUND_DEFAULT => opacity,
        idx::BACKGROUND_SURFACE_HIGH | idx::BACKGROUND_SURFACE_HIGHER | idx::BACKGROUND_SURFACE_HIGHEST => {
            (opacity * 1.08).clamp(0.20, 0.95)
        }
        _ => return color,
    };
    let alpha = (scaled * 255.0).round().clamp(0.0, 255.0) as u32;
    (color & 0xFFFF_FF00) | alpha
}

pub fn resolve(hex: u32) -> u32 {
    if is_token(hex) {
        let i = (hex & 0xFFFF) as usize;
        if let Some(v) = hot::color(i) {
            return v;
        }
        if let Some(v) = crate::profile_theme::lookup(i) {
            return v;
        }
        let base = if let Some(v) = custom_palette_override(i) {
            saturate(v)
        } else if let Some(v) = client_theme::lookup(i) {
            saturate(v)
        } else if let Some(v) = bobor_override(i) {
            saturate(v)
        } else {
            let tables = if high_contrast() { &generated::THEMES_HC } else { &generated::THEMES };
            saturate(tables[THEME.load(Ordering::Relaxed) as usize][i])
        };
        apply_panel_translucency(i, base)
    } else {
        hex
    }
}

pub fn resolve_for(hex: u32, theme: AppTheme) -> u32 {
    if is_token(hex) {
        generated::THEMES[theme_index(theme) as usize][(hex & 0xFFFF) as usize]
    } else {
        hex
    }
}

pub fn active() -> AppTheme {
    match THEME.load(Ordering::Relaxed) {
        1 => AppTheme::Light,
        2 => AppTheme::Ash,
        3 => AppTheme::Onyx,
        _ => AppTheme::Dark,
    }
}

pub fn frame_borders() -> bool {
    active() == AppTheme::Onyx || high_contrast()
}

pub fn is_light() -> bool {
    active() == AppTheme::Light
}

pub fn effective_density(set: Density, responsive: bool, css_w: f32, css_h: f32) -> Density {
    match responsive {
        false => set,
        true if css_w >= 1024. && css_h >= 820. => Density::Cozy,
        true => Density::Compact,
    }
}

pub fn zoom_raw() -> u32 {
    ZOOM.load(Ordering::Relaxed)
}

pub fn page_zoom() -> f32 {
    ZOOM.load(Ordering::Relaxed) as f32 / 100.
}

pub fn zoom() -> f32 {
    1.0
}

pub fn font_scale() -> f32 {
    FONT_PX.load(Ordering::Relaxed) as f32 / 16.
}

pub fn font_scaled_down() -> bool {
    FONT_PX.load(Ordering::Relaxed) < 16
}

pub fn z(v: f32) -> Pixels {
    px(v * zoom())
}

pub fn fz(v: f32) -> Pixels {
    px(v * zoom() * font_scale())
}

pub const DEFAULT_AVATAR: [u32; 5] = [0x5865F2, 0x757E8A, 0x3BA55C, 0xFAA61A, 0xED4245];

pub fn role_color(v: Option<u32>) -> Hsla {
    v.map(c).unwrap_or_else(|| c(Palette::TEXT_NORMAL))
}

#[allow(dead_code)]
pub fn to_rgba(h: Hsla) -> Rgba {
    h.into()
}

pub mod m {
    use super::generated::global as g;
    pub const SERVER_BAR_W: f32 = 80.;
    pub fn server_bar_w() -> f32 {
        super::hot::size("server-bar-w", rail_w(super::density()))
    }
    pub fn rail_w(d: super::Density) -> f32 {
        GUILD_ICON_BOX + 2. * d.scale()[3]
    }
    const GUILD_ICON_BOX: f32 = 40.;
    pub fn sidebar_extra_w() -> f32 {
        SERVER_BAR_W - server_bar_w()
    }
    pub const GUILD_ICON: f32 = g::GUILDBAR_AVATAR_SIZE;
    pub const SIDEBAR_W: f32 = g::CUSTOM_GUILD_SIDEBAR_WIDTH;
    pub fn member_list_w() -> f32 {
        super::hot::size("member-list-w", match super::density() {
            super::Density::Compact => 256.,
            super::Density::Default => g::CUSTOM_MEMBER_LIST_WIDTH,
            super::Density::Cozy => 268.,
        })
    }
    pub const HEADER_H: f32 = g::CUSTOM_CHANNEL_HEADER_HEIGHT;
    pub const TITLE_BAR_H: f32 = g::CUSTOM_APP_TOP_BAR_HEIGHT;
    pub const TITLE_BAR_ITEM_RADIUS: f32 = g::CUSTOM_APP_TOP_BAR_ITEM_RADIUS;
    pub const HEADER_ICON: f32 = g::CHAT_INPUT_ICON_SIZE;
    pub const FRAME_RADIUS: f32 = g::RADIUS_MD;
    pub const USER_PANEL_H: f32 = 56.;
    pub const PANELS_OVERLAP: f32 = 16.;
    pub const AVATAR: f32 = 40.;
    pub const MSG_GUTTER: f32 = 72.;
    pub const MEMBER_ROW_H: f32 = 42.;
}

#[cfg(test)]
mod tests {
    use super::generated::{self, global, idx, shadow};
    use super::*;

    #[test]
    fn guild_rail_follows_the_density() {
        assert_eq!(m::rail_w(Density::Compact), 64.);
        assert_eq!(m::rail_w(Density::Default), 72.);
        assert_eq!(m::rail_w(Density::Cozy), 80.);
        assert_eq!(m::SERVER_BAR_W, m::rail_w(Density::Cozy));
        assert_eq!(m::SERVER_BAR_W + m::SIDEBAR_W - m::rail_w(Density::Default), m::SIDEBAR_W + 8.);
    }

    #[test]
    fn responsive_density_follows_the_window_size() {
        assert_eq!(effective_density(Density::Default, false, 940., 500.), Density::Default);
        assert_eq!(effective_density(Density::Default, true, 1024., 820.), Density::Cozy);
        assert_eq!(effective_density(Density::Default, true, 1023., 900.), Density::Compact);
        assert_eq!(effective_density(Density::Default, true, 1920., 819.), Density::Compact);
    }

    #[test]
    fn generated_tokens_parse_known_values() {
        assert_eq!(generated::DARK[idx::BACKGROUND_BASE_LOW], 0x202024FF);
        assert_eq!(generated::ASH[idx::BACKGROUND_BASE_LOW], 0x36373EFF);
        assert_eq!(generated::DARK[idx::TEXT_DEFAULT], 0xEFEFF1FF);
        assert_eq!(generated::DARK[idx::MENTION_BACKGROUND], 0x5865F23D);
        assert_eq!(generated::NAMES[idx::BACKGROUND_BRAND], "--background-brand");
        assert_eq!(global::SPACE_8, 8.0);
        assert_eq!(global::RADIUS_MD, 12.0);
        assert_eq!(global::GUILDBAR_AVATAR_SIZE, 40.0);
        assert_eq!(shadow::SHADOW_HIGH[0][0].blur, 24.0);
        assert_eq!(resolve_for(Palette::BG_TERTIARY, AppTheme::Dark), 0x121214FF);
        assert_eq!(resolve_for(Palette::BLURPLE, AppTheme::Light), 0x5865F2FF);
    }
}

#[cfg(test)]
mod user_color_tests {
    #[test]
    fn user_colors_lose_saturation_like_the_client() {
        assert_eq!(super::desaturate_rgb(0xFF0000, 100), 0xFF0000);
        assert_eq!(super::desaturate_rgb(0xFF0000, 0), 0x808080);
        let half = super::desaturate_rgb(0xFF0000, 50);
        assert_eq!(half, 0xBF4040);
    }
}

#[cfg(test)]
mod density_tests {
    use super::Density;

    #[test]
    fn density_scales_match_css() {
        let c = Density::Cozy.scale();
        assert_eq!((c[1], c[3], c[5]), (10., 20., 30.));
        assert_eq!(Density::Default.scale()[3], 16.);
        assert_eq!(Density::Compact.scale()[6], 26.);
        assert_eq!(Density::default(), Density::Cozy);
        for d in Density::ALL {
            assert_eq!(Density::from_key(d.key()), Some(d));
        }
    }
}

#[cfg(test)]
mod bobor_theme_tests {
    use super::*;

    #[test]
    fn bobor_purple_theme_overrides() {
        THEME.store(theme_index(AppTheme::Dark), Ordering::Relaxed);
        set_bobor_theme(PurplePreset::Off, false, None);
        assert_eq!(bobor_preset(), PurplePreset::Off);

        // Off leaves tokens identical to generated table.
        assert_eq!(resolve(Palette::BG_TERTIARY), generated::DARK[idx::BACKGROUND_BASE_LOWEST]);
        assert_eq!(resolve(Palette::BLURPLE), generated::DARK[idx::BACKGROUND_BRAND]);

        // BoborPurple remaps base and brand tokens to purple.
        let gen_before = style_generation();
        set_bobor_theme(PurplePreset::BoborPurple, false, None);
        assert_eq!(bobor_preset(), PurplePreset::BoborPurple);
        assert!(style_generation() > gen_before);
        assert_eq!(resolve(Palette::BG_TERTIARY), 0x130D1EFF);
        assert_eq!(resolve(Palette::BG_BASE_LOW), 0x221836FF);
        assert_eq!(resolve(Palette::BLURPLE), 0x8B5CF6FF);

        // Custom accent overrides brand token.
        set_bobor_theme(PurplePreset::BoborPurple, false, Some(0xE879F9));
        assert_eq!(resolve(Palette::BLURPLE), 0xE879F9FF);

        // Glass panels reduces surface alpha below 0xFF.
        set_bobor_theme(PurplePreset::RezePlum, true, None);
        let bg_alpha = resolve(Palette::BG_TERTIARY) & 0xFF;
        let chat_alpha = resolve(Palette::INPUT_BG) & 0xFF;
        assert!(bg_alpha < 0xFF);
        assert!(chat_alpha < 0xFF);

        // Light theme keeps light surfaces while applying purple brand accent.
        THEME.store(theme_index(AppTheme::Light), Ordering::Relaxed);
        assert_eq!(resolve(Palette::BG_TERTIARY), generated::LIGHT[idx::BACKGROUND_BASE_LOWEST]);
        assert_eq!(resolve(Palette::BLURPLE), 0xB565F2FF);

        // AdaptivePhoto uses custom palette from set_adaptive_palette.
        THEME.store(theme_index(AppTheme::Dark), Ordering::Relaxed);
        set_adaptive_palette(0xE11D48, [0x10080C, 0x180D12, 0x22121A, 0x2D1822, 0x391F2B, 0x462635]);
        set_bobor_theme(PurplePreset::AdaptivePhoto, false, None);
        assert_eq!(bobor_preset(), PurplePreset::AdaptivePhoto);
        assert_eq!(resolve(Palette::BLURPLE), 0xE11D48FF);
        assert_eq!(resolve(Palette::BG_TERTIARY), 0x10080CFF);
        assert_eq!(resolve(Palette::BG_BASE_LOW), 0x22121AFF);

        // Independent panel translucency works even when PurplePreset::Off (Classic).
        set_bobor_theme(PurplePreset::Off, false, None);
        set_panel_translucency(true, 0.58);
        let classic_bg = resolve(Palette::BG_TERTIARY);
        let classic_chat = resolve(Palette::INPUT_BG);
        let classic_high = resolve(Palette::BG_FLOATING);
        assert_eq!(classic_bg >> 8, generated::DARK[idx::BACKGROUND_BASE_LOWEST] >> 8);
        assert_eq!(classic_bg & 0xFF, (0.58_f32 * 0.88 * 255.0).round() as u32);
        assert_eq!(classic_chat & 0xFF, (0.58_f32 * 255.0).round() as u32);
        assert_eq!(classic_high & 0xFF, (0.58_f32 * 1.08 * 255.0).round() as u32);
        // Non-surface tokens remain opaque.
        assert_eq!(resolve(Palette::BLURPLE) & 0xFF, 0xFF);

        // Restore defaults.
        set_panel_translucency(false, 1.0);
        THEME.store(theme_index(AppTheme::Dark), Ordering::Relaxed);
        set_bobor_theme(PurplePreset::Off, false, None);
    }
}
