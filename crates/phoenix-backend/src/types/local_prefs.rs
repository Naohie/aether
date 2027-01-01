use std::path::PathBuf;

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiveWallpaperMode {
    #[default]
    Off,
    RezeDusk,
    RezeSnow,
    Rain,
    Fireflies,
    Starfall,
    Butterflies,
}

impl LiveWallpaperMode {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::RezeDusk,
        Self::RezeSnow,
        Self::Rain,
        Self::Fireflies,
        Self::Starfall,
        Self::Butterflies,
    ];

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "reze_dusk" | "reze-dusk" | "sakura" => Self::RezeDusk,
            "reze_snow" | "reze-snow" | "snow" => Self::RezeSnow,
            "rain" => Self::Rain,
            "fireflies" => Self::Fireflies,
            "starfall" => Self::Starfall,
            "butterflies" | "butterfly" => Self::Butterflies,
            _ => Self::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::RezeDusk => "reze_dusk",
            Self::RezeSnow => "reze_snow",
            Self::Rain => "rain",
            Self::Fireflies => "fireflies",
            Self::Starfall => "starfall",
            Self::Butterflies => "butterflies",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoborThemePreset {
    #[default]
    BoborPurple,
    AetherSky,
    MidnightViolet,
    RezePlum,
    AdaptivePhoto,
    Classic,
}

impl BoborThemePreset {
    pub const ALL: [Self; 6] = [
        Self::AetherSky,
        Self::BoborPurple,
        Self::MidnightViolet,
        Self::RezePlum,
        Self::AdaptivePhoto,
        Self::Classic,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AetherSky => "aether_sky",
            Self::BoborPurple => "bobor_purple",
            Self::MidnightViolet => "midnight_violet",
            Self::RezePlum => "reze_plum",
            Self::AdaptivePhoto => "adaptive_photo",
            Self::Classic => "classic",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "aether_sky" | "aether-sky" | "sky" => Self::AetherSky,
            "bobor_purple" | "bobor-purple" | "aether_purple" | "aether-purple" => Self::BoborPurple,
            "midnight_violet" | "midnight-violet" => Self::MidnightViolet,
            "reze_plum" | "reze-plum" => Self::RezePlum,
            "adaptive_photo" | "adaptive-photo" => Self::AdaptivePhoto,
            "classic" | "off" => Self::Classic,
            _ => Self::BoborPurple,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AetherSky => "Aether Sky",
            Self::BoborPurple => "Aether Purple",
            Self::MidnightViolet => "Midnight Violet",
            Self::RezePlum => "Reze Plum",
            Self::AdaptivePhoto => "Adaptive Photo",
            Self::Classic => "Classic",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AetherMotionStyle {
    #[default]
    Springy,
    Calm,
    Off,
}

impl AetherMotionStyle {
    pub const ALL: [Self; 3] = [Self::Springy, Self::Calm, Self::Off];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Springy => "springy",
            Self::Calm => "calm",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "calm" => Self::Calm,
            "off" | "none" => Self::Off,
            _ => Self::Springy,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Springy => 0,
            Self::Calm => 1,
            Self::Off => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AetherMotionSpeed {
    Relaxed,
    #[default]
    Normal,
    Snappy,
}

impl AetherMotionSpeed {
    pub const ALL: [Self; 3] = [Self::Relaxed, Self::Normal, Self::Snappy];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Relaxed => "relaxed",
            Self::Normal => "normal",
            Self::Snappy => "snappy",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "relaxed" | "slow" => Self::Relaxed,
            "snappy" | "fast" => Self::Snappy,
            _ => Self::Normal,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Relaxed => 0,
            Self::Normal => 1,
            Self::Snappy => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoborPrefs {
    pub theme_preset: BoborThemePreset,
    pub motion_style: AetherMotionStyle,
    pub motion_speed: AetherMotionSpeed,
    pub glass_panels: bool,
    pub panel_opacity: f32,
    pub adaptive_wallpaper_theme: bool,
    pub custom_accent: Option<u32>,
    pub unlock_stream_quality: bool,
    pub message_logger: bool,
    pub friend_notifier: bool,
    pub silent_typing: bool,
    pub invisible_read: bool,
    pub double_click_action: bool,
    pub call_timer: bool,
    pub show_hidden_channels: bool,
    pub translator: bool,
    pub translate_lang: String,
    pub voice_boost_400: bool,
    pub speaking_overlay: bool,
    pub clean_links: bool,
    pub quick_copy: bool,
    pub account_dates: bool,
    pub game_mode_ts3: bool,
    pub anti_telemetry: bool,
    pub fake_nitro: bool,
    pub long_message_split: bool,
    pub layout_converter: bool,
    pub user_tags_enabled: bool,
    pub name_history_enabled: bool,
    pub voice_equalizer: bool,
    pub voice_log: bool,
    pub fake_deafen: bool,
    pub quick_media_download: bool,
    pub zen_mode: bool,
    pub custom_stream_bitrate_mbps: u32,
    pub active_custom_theme: Option<String>,
    pub custom_palette: crate::types::custom_themes::CustomPaletteConfig,
    pub custom_sounds: std::collections::BTreeMap<String, String>,
    pub user_tags: std::collections::BTreeMap<String, (String, u32)>,
}

impl Default for BoborPrefs {
    fn default() -> Self {
        Self {
            theme_preset: BoborThemePreset::BoborPurple,
            motion_style: AetherMotionStyle::Springy,
            motion_speed: AetherMotionSpeed::Normal,
            glass_panels: false,
            panel_opacity: 0.58,
            adaptive_wallpaper_theme: true,
            custom_accent: None,
            unlock_stream_quality: false,
            message_logger: true,
            friend_notifier: true,
            silent_typing: false,
            invisible_read: false,
            double_click_action: true,
            call_timer: true,
            show_hidden_channels: false,
            translator: true,
            translate_lang: "ru".into(),
            voice_boost_400: true,
            speaking_overlay: true,
            clean_links: true,
            quick_copy: true,
            account_dates: true,
            game_mode_ts3: true,
            anti_telemetry: true,
            fake_nitro: false,
            long_message_split: false,
            layout_converter: true,
            user_tags_enabled: true,
            name_history_enabled: true,
            voice_equalizer: true,
            voice_log: false,
            fake_deafen: false,
            quick_media_download: true,
            zen_mode: false,
            custom_stream_bitrate_mbps: 0,
            active_custom_theme: None,
            custom_palette: crate::types::custom_themes::CustomPaletteConfig::default(),
            custom_sounds: std::collections::BTreeMap::new(),
            user_tags: std::collections::BTreeMap::new(),
        }
    }
}

impl BoborPrefs {
    pub fn from_json(v: &Value) -> Self {
        let d = Self::default();
        let b = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
        let custom_sounds = v
            .get("custom_sounds")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, val)| val.as_str().map(|s| (k.clone(), s.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let user_tags = v
            .get("user_tags")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, val)| {
                        if let Some(arr) = val.as_array() {
                            let label = arr.first()?.as_str()?.to_owned();
                            let color = (arr.get(1)?.as_u64()? as u32) & 0x00FF_FFFF;
                            Some((k.clone(), (label, color)))
                        } else if let Some(obj) = val.as_object() {
                            let label = obj.get("label")?.as_str()?.to_owned();
                            let color = (obj.get("color")?.as_u64()? as u32) & 0x00FF_FFFF;
                            Some((k.clone(), (label, color)))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            theme_preset: v.get("theme_preset").and_then(Value::as_str).map(BoborThemePreset::from_str).unwrap_or(d.theme_preset),
            motion_style: v.get("motion_style").and_then(Value::as_str).map(AetherMotionStyle::from_str).unwrap_or(d.motion_style),
            motion_speed: v.get("motion_speed").and_then(Value::as_str).map(AetherMotionSpeed::from_str).unwrap_or(d.motion_speed),
            glass_panels: b("glass_panels", d.glass_panels),
            panel_opacity: v
                .get("panel_opacity")
                .and_then(Value::as_f64)
                .map(|x| (x as f32).clamp(0.20, 0.95))
                .unwrap_or(d.panel_opacity),
            adaptive_wallpaper_theme: b("adaptive_wallpaper_theme", d.adaptive_wallpaper_theme),
            custom_accent: v.get("custom_accent").and_then(Value::as_u64).map(|n| (n as u32) & 0x00FF_FFFF),
            unlock_stream_quality: b("unlock_stream_quality", d.unlock_stream_quality),
            message_logger: b("message_logger", d.message_logger),
            friend_notifier: b("friend_notifier", d.friend_notifier),
            silent_typing: b("silent_typing", d.silent_typing),
            invisible_read: b("invisible_read", d.invisible_read),
            double_click_action: b("double_click_action", d.double_click_action),
            call_timer: b("call_timer", d.call_timer),
            show_hidden_channels: b("show_hidden_channels", d.show_hidden_channels),
            translator: b("translator", d.translator),
            translate_lang: v
                .get("translate_lang")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or(d.translate_lang),
            voice_boost_400: b("voice_boost_400", d.voice_boost_400),
            speaking_overlay: b("speaking_overlay", d.speaking_overlay),
            clean_links: b("clean_links", d.clean_links),
            quick_copy: b("quick_copy", d.quick_copy),
            account_dates: b("account_dates", d.account_dates),
            game_mode_ts3: b("game_mode_ts3", d.game_mode_ts3),
            anti_telemetry: b("anti_telemetry", d.anti_telemetry),
            fake_nitro: b("fake_nitro", d.fake_nitro),
            long_message_split: b("long_message_split", d.long_message_split),
            layout_converter: b("layout_converter", d.layout_converter),
            user_tags_enabled: b("user_tags_enabled", d.user_tags_enabled),
            name_history_enabled: b("name_history_enabled", d.name_history_enabled),
            voice_equalizer: b("voice_equalizer", d.voice_equalizer),
            voice_log: b("voice_log", d.voice_log),
            fake_deafen: b("fake_deafen", d.fake_deafen),
            quick_media_download: b("quick_media_download", d.quick_media_download),
            zen_mode: b("zen_mode", d.zen_mode),
            custom_stream_bitrate_mbps: v
                .get("custom_stream_bitrate_mbps")
                .and_then(Value::as_u64)
                .map(|n| n as u32)
                .unwrap_or(d.custom_stream_bitrate_mbps),
            active_custom_theme: v
                .get("active_custom_theme")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            custom_palette: v
                .get("custom_palette")
                .map(crate::types::custom_themes::CustomPaletteConfig::from_json)
                .unwrap_or(d.custom_palette),
            custom_sounds,
            user_tags,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "theme_preset": self.theme_preset.as_str(),
            "motion_style": self.motion_style.as_str(),
            "motion_speed": self.motion_speed.as_str(),
            "glass_panels": self.glass_panels,
            "panel_opacity": self.panel_opacity,
            "adaptive_wallpaper_theme": self.adaptive_wallpaper_theme,
            "custom_accent": self.custom_accent,
            "unlock_stream_quality": self.unlock_stream_quality,
            "message_logger": self.message_logger,
            "friend_notifier": self.friend_notifier,
            "silent_typing": self.silent_typing,
            "invisible_read": self.invisible_read,
            "double_click_action": self.double_click_action,
            "call_timer": self.call_timer,
            "show_hidden_channels": self.show_hidden_channels,
            "translator": self.translator,
            "translate_lang": self.translate_lang,
            "voice_boost_400": self.voice_boost_400,
            "speaking_overlay": self.speaking_overlay,
            "clean_links": self.clean_links,
            "quick_copy": self.quick_copy,
            "account_dates": self.account_dates,
            "game_mode_ts3": self.game_mode_ts3,
            "anti_telemetry": self.anti_telemetry,
            "fake_nitro": self.fake_nitro,
            "long_message_split": self.long_message_split,
            "layout_converter": self.layout_converter,
            "user_tags_enabled": self.user_tags_enabled,
            "name_history_enabled": self.name_history_enabled,
            "voice_equalizer": self.voice_equalizer,
            "voice_log": self.voice_log,
            "fake_deafen": self.fake_deafen,
            "quick_media_download": self.quick_media_download,
            "zen_mode": self.zen_mode,
            "custom_stream_bitrate_mbps": self.custom_stream_bitrate_mbps,
            "active_custom_theme": self.active_custom_theme,
            "custom_palette": self.custom_palette.to_json(),
            "custom_sounds": self.custom_sounds,
            "user_tags": self.user_tags,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalPrefs {
    pub font_size: f32,
    pub zoom: u32,
    pub desktop_notifications: bool,
    pub notification_sounds: bool,
    pub reduced_motion: bool,
    pub animate_emoji: bool,
    pub saturation: u32,
    pub minimize_to_tray: bool,
    pub beta_channel: bool,
    pub live_wallpaper: LiveWallpaperMode,
    pub wallpaper_image: Option<String>,
    pub wallpaper_opacity: f32,
    pub bobor: BoborPrefs,
    pub ui: std::collections::BTreeMap<String, u64>,
    pub trusted_domains: std::collections::BTreeSet<String>,
    pub trusted_protocols: std::collections::BTreeSet<String>,
    pub collapsed_in_inbox: std::collections::BTreeSet<u64>,
    pub keybinds: Vec<crate::types::keybind::Keybind>,
    pub registered_games: std::collections::BTreeSet<String>,
    pub clips_directory: Option<PathBuf>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            font_size: 16.,
            zoom: 100,
            desktop_notifications: true,
            notification_sounds: true,
            reduced_motion: false,
            animate_emoji: true,
            saturation: 100,
            minimize_to_tray: false,
            beta_channel: false,
            live_wallpaper: LiveWallpaperMode::Off,
            wallpaper_image: None,
            wallpaper_opacity: 0.85,
            bobor: BoborPrefs::default(),
            ui: Default::default(),
            trusted_domains: Default::default(),
            trusted_protocols: Default::default(),
            collapsed_in_inbox: Default::default(),
            keybinds: Vec::new(),
            registered_games: Default::default(),
            clips_directory: None,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    phoenix_base::paths::config_file("settings.json")
}

pub const PROTECTED_WRITES: &str = "protected-writes";
pub const MCP_AUTOMATION: &str = "mcp-automation";
const CLOSE_TO_TRAY_V2: &str = "close-to-tray-v2";

impl LocalPrefs {
    pub fn mcp_automation(&self) -> bool {
        self.flag(MCP_AUTOMATION, false)
    }
    pub fn protected_writes(&self) -> bool {
        self.flag(PROTECTED_WRITES, false)
    }
    pub fn streamer_hides_info(&self) -> bool {
        self.flag("streamer", false) && self.flag("st-info", true)
    }
    pub fn notifications_on(&self) -> bool {
        self.desktop_notifications && !(self.flag("streamer", false) && self.flag("st-notifs", true))
    }
    pub fn flag(&self, id: &str, default: bool) -> bool {
        self.ui.get(id).map(|v| *v != 0).unwrap_or(default)
    }
    pub fn pick(&self, id: &str, default: usize) -> usize {
        self.ui.get(id).map(|v| *v as usize).unwrap_or(default)
    }
    pub fn from_json(v: &Value) -> Self {
        let d = Self::default();
        let f = |k: &str| v.get(k).and_then(Value::as_f64);
        let b = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
        let mut ui: std::collections::BTreeMap<String, u64> = v
            .get("ui")
            .and_then(Value::as_object)
            .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()?))).collect())
            .unwrap_or_default();
        // v0.1.4/v0.1.5 defaulted minimize_to_tray to true; reset that implicit default once.
        let minimize_to_tray = if ui.contains_key(CLOSE_TO_TRAY_V2) {
            b("minimize_to_tray", d.minimize_to_tray)
        } else {
            if v.get("minimize_to_tray").and_then(Value::as_bool) == Some(true) {
                ui.insert(CLOSE_TO_TRAY_V2.to_owned(), 1);
            }
            false
        };
        Self {
            clips_directory: v.get("clips_directory").and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute()),
            font_size: f("font_size").map(|x| (x as f32).clamp(12., 24.)).unwrap_or(d.font_size),
            zoom: f("zoom").map(|x| (x as u32).clamp(50, 200)).unwrap_or(d.zoom),
            desktop_notifications: b("desktop_notifications", d.desktop_notifications),
            notification_sounds: b("notification_sounds", d.notification_sounds),
            reduced_motion: b("reduced_motion", d.reduced_motion),
            animate_emoji: b("animate_emoji", d.animate_emoji),
            saturation: f("saturation").map(|x| (x as u32).min(100)).unwrap_or(d.saturation),
            minimize_to_tray,
            beta_channel: b("beta_channel", d.beta_channel),
            live_wallpaper: v.get("live_wallpaper").and_then(Value::as_str).map(LiveWallpaperMode::from_str).unwrap_or(d.live_wallpaper),
            wallpaper_image: v.get("wallpaper_image").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
            wallpaper_opacity: f("wallpaper_opacity").map(|x| (x as f32).clamp(0.10, 1.00)).unwrap_or(d.wallpaper_opacity),
            bobor: v.get("bobor").map(BoborPrefs::from_json).unwrap_or(d.bobor),
            ui,
            registered_games: strings(v, "registered_games"),
            trusted_domains: strings(v, "trusted_domains"),
            trusted_protocols: strings(v, "trusted_protocols"),
            collapsed_in_inbox: v
                .get("collapsed_in_inbox")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).collect())
                .unwrap_or_default(),
            keybinds: v.get("keybinds").and_then(Value::as_array).map(|a| a.iter().filter_map(crate::types::keybind::Keybind::from_json).collect()).unwrap_or_default(),
        }
    }
    pub fn to_json(&self) -> Value {
        let mut ui = self.ui.clone();
        if self.minimize_to_tray {
            ui.insert(CLOSE_TO_TRAY_V2.to_owned(), 1);
        }
        json!({
            "clips_directory": self.clips_directory,
            "font_size": self.font_size,
            "zoom": self.zoom,
            "desktop_notifications": self.desktop_notifications,
            "notification_sounds": self.notification_sounds,
            "reduced_motion": self.reduced_motion,
            "animate_emoji": self.animate_emoji,
            "saturation": self.saturation,
            "minimize_to_tray": self.minimize_to_tray,
            "beta_channel": self.beta_channel,
            "live_wallpaper": self.live_wallpaper.as_str(),
            "wallpaper_image": self.wallpaper_image,
            "wallpaper_opacity": self.wallpaper_opacity,
            "bobor": self.bobor.to_json(),
            "ui": ui,
            "registered_games": self.registered_games,
            "trusted_domains": self.trusted_domains,
            "trusted_protocols": self.trusted_protocols,
            "collapsed_in_inbox": self.collapsed_in_inbox,
            "keybinds": self.keybinds.iter().map(crate::types::keybind::Keybind::to_json).collect::<Vec<_>>(),
        })
    }
    pub fn load() -> Self {
        config_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .map(|v| Self::from_json(&v))
            .unwrap_or_default()
    }
    pub fn save(&self) {
        let Some(p) = config_path() else { return };
        let data = serde_json::to_vec_pretty(&self.to_json()).unwrap_or_default();
        std::thread::spawn(move || write_prefs(&p, &data));
    }
    pub fn save_blocking(&self) {
        let Some(p) = config_path() else { return };
        write_prefs(&p, &serde_json::to_vec_pretty(&self.to_json()).unwrap_or_default());
    }
}

fn strings(v: &Value, key: &str) -> std::collections::BTreeSet<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn write_prefs(p: &std::path::Path, data: &[u8]) {
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, data).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}

#[cfg(test)]
mod mcp_tests {
    use super::*;

    #[test]
    fn ai_automation_stays_off_for_new_and_existing_profiles() {
        assert!(!LocalPrefs::from_json(&serde_json::json!({})).mcp_automation());
        assert!(!LocalPrefs::from_json(&serde_json::json!({ "ui": { "protected-writes": 1 } })).mcp_automation());
        let mut p = LocalPrefs::from_json(&serde_json::json!({}));
        p.ui.insert(MCP_AUTOMATION.to_owned(), 1);
        assert!(p.mcp_automation());
    }

    #[test]
    fn live_wallpaper_prefs_roundtrip_and_defaults() {
        let def = LocalPrefs::from_json(&serde_json::json!({}));
        assert_eq!(def.live_wallpaper, LiveWallpaperMode::Off);
        assert_eq!(def.wallpaper_image, None);
        assert!((def.wallpaper_opacity - 0.85).abs() < 1e-6);

        for mode in LiveWallpaperMode::ALL {
            assert_eq!(LiveWallpaperMode::from_str(mode.as_str()), mode);
        }
        assert_eq!(LiveWallpaperMode::from_str("sakura"), LiveWallpaperMode::RezeDusk);
        assert_eq!(LiveWallpaperMode::from_str("snow"), LiveWallpaperMode::RezeSnow);

        let custom = LocalPrefs {
            live_wallpaper: LiveWallpaperMode::RezeDusk,
            wallpaper_image: Some("C:/art/reze.png".to_owned()),
            wallpaper_opacity: 0.45,
            ..Default::default()
        };
        let rt = LocalPrefs::from_json(&custom.to_json());
        assert_eq!(rt.live_wallpaper, LiveWallpaperMode::RezeDusk);
        assert_eq!(rt.wallpaper_image.as_deref(), Some("C:/art/reze.png"));
        assert!((rt.wallpaper_opacity - 0.45).abs() < 1e-6);

        let clamped = LocalPrefs::from_json(&serde_json::json!({
            "live_wallpaper": "SNOW",
            "wallpaper_image": "   ",
            "wallpaper_opacity": 2.5
        }));
        assert_eq!(clamped.live_wallpaper, LiveWallpaperMode::RezeSnow);
        assert_eq!(clamped.wallpaper_image, None);
        assert!((clamped.wallpaper_opacity - 1.00).abs() < 1e-6);

        let low = LocalPrefs::from_json(&serde_json::json!({ "wallpaper_opacity": 0.0 }));
        assert!((low.wallpaper_opacity - 0.10).abs() < 1e-6);
    }

    #[test]
    fn bobor_prefs_defaults_and_roundtrip() {
        let def = LocalPrefs::from_json(&serde_json::json!({}));
        assert_eq!(def.bobor, BoborPrefs::default());
        assert_eq!(def.bobor.theme_preset, BoborThemePreset::BoborPurple);
        assert_eq!(BoborThemePreset::from_str("aether_purple"), BoborThemePreset::BoborPurple);
        assert_eq!(BoborThemePreset::BoborPurple.label(), "Aether Purple");
        assert!(!def.bobor.glass_panels);
        assert!((def.bobor.panel_opacity - 0.58).abs() < 1e-6);
        assert!(def.bobor.adaptive_wallpaper_theme);
        assert_eq!(def.bobor.custom_accent, None);
        assert!(!def.bobor.unlock_stream_quality);
        assert!(def.bobor.message_logger);
        assert!(def.bobor.friend_notifier);
        assert!(!def.bobor.silent_typing);
        assert!(!def.bobor.invisible_read);
        assert!(def.bobor.double_click_action);
        assert!(def.bobor.call_timer);
        assert!(!def.bobor.show_hidden_channels);
        assert!(def.bobor.translator);
        assert_eq!(def.bobor.translate_lang, "ru");
        assert!(def.bobor.voice_boost_400);
        assert!(def.bobor.speaking_overlay);
        assert!(def.bobor.clean_links);
        assert!(def.bobor.quick_copy);
        assert!(def.bobor.account_dates);
        assert!(def.bobor.game_mode_ts3);
        assert!(def.bobor.anti_telemetry);
        assert!(!def.bobor.fake_nitro);
        assert!(!def.bobor.long_message_split);
        assert!(def.bobor.layout_converter);
        assert!(def.bobor.user_tags_enabled);
        assert!(def.bobor.name_history_enabled);
        assert!(def.bobor.voice_equalizer);
        assert!(!def.bobor.voice_log);
        assert!(!def.bobor.fake_deafen);
        assert!(def.bobor.quick_media_download);
        assert!(!def.bobor.zen_mode);
        assert_eq!(def.bobor.custom_stream_bitrate_mbps, 0);
        assert_eq!(def.bobor.active_custom_theme, None);
        assert!(def.bobor.custom_palette.is_empty());
        assert!(def.bobor.custom_sounds.is_empty());
        assert!(def.bobor.user_tags.is_empty());

        for preset in BoborThemePreset::ALL {
            assert_eq!(BoborThemePreset::from_str(preset.as_str()), preset);
            assert!(!preset.label().is_empty());
        }

        let mut custom_sounds = std::collections::BTreeMap::new();
        custom_sounds.insert("message".to_owned(), "C:/sounds/pop.wav".to_owned());
        let mut user_tags = std::collections::BTreeMap::new();
        user_tags.insert("42".to_owned(), ("VIP".to_owned(), 0xA855F7));

        let custom = LocalPrefs {
            bobor: BoborPrefs {
                theme_preset: BoborThemePreset::AdaptivePhoto,
                motion_style: AetherMotionStyle::Calm,
                motion_speed: AetherMotionSpeed::Snappy,
                glass_panels: true,
                panel_opacity: 0.72,
                adaptive_wallpaper_theme: false,
                custom_accent: Some(0xC084FC),
                unlock_stream_quality: true,
                message_logger: false,
                friend_notifier: false,
                silent_typing: true,
                invisible_read: true,
                double_click_action: false,
                call_timer: false,
                show_hidden_channels: true,
                translator: false,
                translate_lang: "en".into(),
                voice_boost_400: false,
                speaking_overlay: false,
                clean_links: false,
                quick_copy: false,
                account_dates: false,
                game_mode_ts3: false,
                anti_telemetry: false,
                fake_nitro: true,
                long_message_split: true,
                layout_converter: false,
                user_tags_enabled: false,
                name_history_enabled: false,
                voice_equalizer: false,
                voice_log: false,
                fake_deafen: true,
                quick_media_download: false,
                zen_mode: true,
                custom_stream_bitrate_mbps: 12,
                active_custom_theme: Some("midnight-sakura.aether-theme.toml".to_owned()),
                custom_palette: crate::types::custom_themes::CustomPaletteConfig {
                    bg_chat: Some(0x1E142E),
                    border: Some(0x54387D),
                    ..Default::default()
                },
                custom_sounds,
                user_tags,
            },
            ..Default::default()
        };
        let rt = LocalPrefs::from_json(&custom.to_json());
        assert_eq!(rt.bobor, custom.bobor);

        let obj_tags = BoborPrefs::from_json(&serde_json::json!({
            "panel_opacity": 0.05,
            "user_tags": {
                "1": ["Mod", 0x112233],
                "2": { "label": "Friend", "color": 0x445566 }
            }
        }));
        assert!((obj_tags.panel_opacity - 0.20).abs() < 1e-6);
        assert_eq!(obj_tags.user_tags.get("1"), Some(&("Mod".to_owned(), 0x112233)));
        assert_eq!(obj_tags.user_tags.get("2"), Some(&("Friend".to_owned(), 0x445566)));
    }

    #[test]
    fn motion_prefs_round_trip_and_defaults() {
        let def = BoborPrefs::from_json(&serde_json::json!({}));
        assert_eq!(def.motion_style, AetherMotionStyle::Springy);
        assert_eq!(def.motion_speed, AetherMotionSpeed::Normal);

        for style in AetherMotionStyle::ALL {
            for speed in AetherMotionSpeed::ALL {
                let p = BoborPrefs {
                    motion_style: style,
                    motion_speed: speed,
                    ..Default::default()
                };
                let rt = BoborPrefs::from_json(&p.to_json());
                assert_eq!(rt.motion_style, style);
                assert_eq!(rt.motion_speed, speed);
            }
        }
        assert_eq!(AetherMotionStyle::from_str("none"), AetherMotionStyle::Off);
        assert_eq!(AetherMotionSpeed::from_str("slow"), AetherMotionSpeed::Relaxed);
        assert_eq!(AetherMotionSpeed::from_str("fast"), AetherMotionSpeed::Snappy);
    }

    #[test]
    fn close_to_tray_defaults_false_and_migrates_legacy_once() {
        assert!(!LocalPrefs::default().minimize_to_tray);
        assert!(!LocalPrefs::from_json(&serde_json::json!({})).minimize_to_tray);

        let migrated = LocalPrefs::from_json(&serde_json::json!({ "minimize_to_tray": true }));
        assert!(!migrated.minimize_to_tray);
        assert_eq!(migrated.ui.get(CLOSE_TO_TRAY_V2), Some(&1));

        let opted_in = LocalPrefs::from_json(&serde_json::json!({
            "minimize_to_tray": true,
            "ui": { "close-to-tray-v2": 1 }
        }));
        assert!(opted_in.minimize_to_tray);

        let rt = LocalPrefs::from_json(&LocalPrefs { minimize_to_tray: true, ..Default::default() }.to_json());
        assert!(rt.minimize_to_tray);
        assert_eq!(rt.ui.get(CLOSE_TO_TRAY_V2), Some(&1));
    }
}
