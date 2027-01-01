use std::path::{Path, PathBuf};

use parking_lot::RwLock;
use serde_json::{Value, json};

use crate::types::local_prefs::LiveWallpaperMode;

pub const THEME_EXTENSION: &str = ".aether-theme.toml";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomThemeMeta {
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomPaletteConfig {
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

impl CustomPaletteConfig {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn to_theme_palette(self) -> phoenix_theme::CustomPalette {
        phoenix_theme::CustomPalette {
            accent: self.accent,
            bg_lowest: self.bg_lowest,
            bg_lower: self.bg_lower,
            bg_low: self.bg_low,
            bg_chat: self.bg_chat,
            surface_high: self.surface_high,
            surface_higher: self.surface_higher,
            border: self.border,
            text_strong: self.text_strong,
            text_default: self.text_default,
            text_muted: self.text_muted,
        }
        .sanitized()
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

    pub fn from_json(v: &Value) -> Self {
        let hex = |k: &str| {
            v.get(k).and_then(|val| match val {
                Value::Number(n) => n.as_u64().map(|x| (x as u32) & 0x00FF_FFFF),
                Value::String(s) => parse_hex_color(s).ok(),
                _ => None,
            })
        };
        Self {
            accent: hex("accent"),
            bg_lowest: hex("bg_lowest"),
            bg_lower: hex("bg_lower"),
            bg_low: hex("bg_low"),
            bg_chat: hex("bg_chat"),
            surface_high: hex("surface_high"),
            surface_higher: hex("surface_higher"),
            border: hex("border"),
            text_strong: hex("text_strong"),
            text_default: hex("text_default"),
            text_muted: hex("text_muted"),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        let mut put = |k: &str, v: Option<u32>| {
            if let Some(rgb) = v {
                map.insert(k.to_owned(), json!(format!("#{:06X}", rgb & 0x00FF_FFFF)));
            }
        };
        put("accent", self.accent);
        put("bg_lowest", self.bg_lowest);
        put("bg_lower", self.bg_lower);
        put("bg_low", self.bg_low);
        put("bg_chat", self.bg_chat);
        put("surface_high", self.surface_high);
        put("surface_higher", self.surface_higher);
        put("border", self.border);
        put("text_strong", self.text_strong);
        put("text_default", self.text_default);
        put("text_muted", self.text_muted);
        Value::Object(map)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomTheme {
    pub meta: CustomThemeMeta,
    pub accent: Option<u32>,
    pub glass_panels: Option<bool>,
    pub panel_opacity: Option<f32>,
    pub wallpaper: Option<String>,
    pub wallpaper_opacity: Option<f32>,
    pub gpu_effect: Option<LiveWallpaperMode>,
    pub palette: CustomPaletteConfig,
}

impl CustomTheme {
    pub fn effective_palette(&self) -> CustomPaletteConfig {
        CustomPaletteConfig {
            accent: self.palette.accent.or(self.accent),
            ..self.palette
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CustomThemeEntry {
    Valid {
        file_name: String,
        path: PathBuf,
        theme: CustomTheme,
    },
    Invalid {
        file_name: String,
        path: PathBuf,
        error: String,
    },
}

impl CustomThemeEntry {
    pub fn file_name(&self) -> &str {
        match self {
            Self::Valid { file_name, .. } | Self::Invalid { file_name, .. } => file_name,
        }
    }

    pub fn path(&self) -> &Path {
        match self {
            Self::Valid { path, .. } | Self::Invalid { path, .. } => path,
        }
    }
}

static LOADED_THEMES: RwLock<Vec<CustomThemeEntry>> = RwLock::new(Vec::new());

pub fn is_theme_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(THEME_EXTENSION))
}

pub fn themes_dir() -> Option<PathBuf> {
    phoenix_base::paths::config_dir().map(|d| d.join("themes"))
}

pub fn ensure_themes_dir() -> Option<PathBuf> {
    let dir = themes_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

pub fn reload_themes() -> Vec<CustomThemeEntry> {
    let entries = themes_dir().map(|d| scan_themes_in(&d)).unwrap_or_default();
    *LOADED_THEMES.write() = entries.clone();
    entries
}

pub fn cached_themes() -> Vec<CustomThemeEntry> {
    LOADED_THEMES.read().clone()
}

pub fn active_theme(file_name: &str) -> Option<CustomTheme> {
    LOADED_THEMES.read().iter().find_map(|entry| match entry {
        CustomThemeEntry::Valid { file_name: f, theme, .. } if f == file_name => Some(theme.clone()),
        _ => None,
    })
}

pub fn scan_themes_in(dir: &Path) -> Vec<CustomThemeEntry> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_theme_file(p))
        .collect();
    paths.sort();

    paths
        .into_iter()
        .map(|path| {
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown.aether-theme.toml")
                .to_owned();
            match std::fs::read_to_string(&path) {
                Ok(raw) => match parse_theme_toml(&raw) {
                    Ok(theme) => CustomThemeEntry::Valid { file_name, path, theme },
                    Err(error) => CustomThemeEntry::Invalid { file_name, path, error },
                },
                Err(e) => CustomThemeEntry::Invalid {
                    file_name,
                    path,
                    error: format!("failed to read file: {e}"),
                },
            }
        })
        .collect()
}

pub fn import_theme_file(src: &Path) -> Result<CustomThemeEntry, String> {
    if !is_theme_file(src) {
        return Err(format!("expected a *{THEME_EXTENSION} file"));
    }
    let raw = std::fs::read_to_string(src).map_err(|e| format!("failed to read theme file: {e}"))?;
    let parsed = parse_theme_toml(&raw);
    let dir = ensure_themes_dir().ok_or_else(|| "config directory is unavailable".to_owned())?;
    let file_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid file name".to_owned())?
        .to_owned();
    let dest = dir.join(&file_name);
    if dest != src {
        std::fs::write(&dest, &raw).map_err(|e| format!("failed to copy theme into themes folder: {e}"))?;
    }
    reload_themes();
    match parsed {
        Ok(theme) => Ok(CustomThemeEntry::Valid { file_name, path: dest, theme }),
        Err(error) => Ok(CustomThemeEntry::Invalid { file_name, path: dest, error }),
    }
}

pub fn export_theme_file(slug: &str, theme: &CustomTheme) -> Result<PathBuf, String> {
    let dir = ensure_themes_dir().ok_or_else(|| "config directory is unavailable".to_owned())?;
    let clean_slug: String = slug
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch.to_ascii_lowercase() } else { '-' })
        .collect();
    let clean_slug = clean_slug.trim_matches('-');
    let base = if clean_slug.is_empty() { "custom" } else { clean_slug };
    let path = dir.join(format!("{base}{THEME_EXTENSION}"));
    let body = format_theme_toml(theme);
    std::fs::write(&path, body).map_err(|e| format!("failed to write theme file: {e}"))?;
    reload_themes();
    Ok(path)
}

pub fn parse_hex_color(raw: &str) -> Result<u32, String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix('#')
        .or_else(|| trimmed.strip_prefix("0x"))
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("invalid hex color '{trimmed}' (expected #RRGGBB)"));
    }
    u32::from_str_radix(hex, 16).map_err(|e| format!("invalid hex color '{trimmed}': {e}"))
}

fn parse_gpu_effect(raw: &str) -> Result<LiveWallpaperMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "" => Ok(LiveWallpaperMode::Off),
        "reze_dusk" | "reze-dusk" | "dusk_glow" | "dusk-glow" | "sakura" => Ok(LiveWallpaperMode::RezeDusk),
        "reze_snow" | "reze-snow" | "snowfall" | "snow" => Ok(LiveWallpaperMode::RezeSnow),
        "rain" => Ok(LiveWallpaperMode::Rain),
        "fireflies" => Ok(LiveWallpaperMode::Fireflies),
        "starfall" => Ok(LiveWallpaperMode::Starfall),
        "butterflies" | "butterfly" => Ok(LiveWallpaperMode::Butterflies),
        other => Err(format!("unknown gpu_effect '{other}'")),
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else if b == b'"' {
            in_double = true;
        } else if b == b'\'' {
            in_single = true;
        } else if b == b'#' {
            return &line[..i];
        }
    }
    line
}

fn parse_toml_string(raw: &str, line_no: usize) -> Result<String, String> {
    let s = raw.trim();
    if let Some(inner) = s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        return Ok(inner.to_owned());
    }
    let Some(inner) = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else {
        return Err(format!("line {line_no}: expected quoted string"));
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => return Err(format!("line {line_no}: unsupported escape '\\{other}'")),
                None => return Err(format!("line {line_no}: trailing backslash in string")),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_toml_bool(raw: &str, line_no: usize) -> Result<bool, String> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("line {line_no}: expected boolean true/false, got '{other}'")),
    }
}

fn parse_toml_f32(raw: &str, line_no: usize) -> Result<f32, String> {
    raw.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("line {line_no}: expected number, got '{}'", raw.trim()))
}

pub fn parse_theme_toml(src: &str) -> Result<CustomTheme, String> {
    let mut section = String::new();
    let mut saw_meta = false;
    let mut theme = CustomTheme::default();

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') || line.starts_with("[[") {
                return Err(format!("line {line_no}: malformed section header '{line}'"));
            }
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section == "meta" {
                saw_meta = true;
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("line {line_no}: expected key = value"));
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        if key.is_empty() || val.is_empty() {
            return Err(format!("line {line_no}: empty key or value"));
        }

        match section.as_str() {
            "meta" => match key.as_str() {
                "name" => theme.meta.name = parse_toml_string(val, line_no)?,
                "author" => theme.meta.author = parse_toml_string(val, line_no)?,
                "description" => theme.meta.description = parse_toml_string(val, line_no)?,
                "version" => theme.meta.version = parse_toml_string(val, line_no)?,
                other => return Err(format!("line {line_no}: unknown [meta] key '{other}'")),
            },
            "appearance" | "theme" => match key.as_str() {
                "accent" => {
                    let s = parse_toml_string(val, line_no)?;
                    if !s.trim().is_empty() {
                        theme.accent = Some(parse_hex_color(&s).map_err(|e| format!("line {line_no}: {e}"))?);
                    }
                }
                "glass_panels" => theme.glass_panels = Some(parse_toml_bool(val, line_no)?),
                "panel_opacity" => {
                    let n = parse_toml_f32(val, line_no)?;
                    if !(0.20..=0.95).contains(&n) {
                        return Err(format!("line {line_no}: panel_opacity must be between 0.20 and 0.95"));
                    }
                    theme.panel_opacity = Some(n);
                }
                "wallpaper" | "background" => {
                    let s = parse_toml_string(val, line_no)?;
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        theme.wallpaper = None;
                    } else {
                        theme.wallpaper = Some(trimmed.to_owned());
                    }
                }
                "wallpaper_opacity" | "background_opacity" => {
                    let n = parse_toml_f32(val, line_no)?;
                    if !(0.10..=1.00).contains(&n) {
                        return Err(format!("line {line_no}: wallpaper_opacity must be between 0.10 and 1.00"));
                    }
                    theme.wallpaper_opacity = Some(n);
                }
                "gpu_effect" | "live_wallpaper" => {
                    let s = parse_toml_string(val, line_no)?;
                    theme.gpu_effect = Some(parse_gpu_effect(&s).map_err(|e| format!("line {line_no}: {e}"))?);
                }
                other => return Err(format!("line {line_no}: unknown [{section}] key '{other}'")),
            },
            "palette" | "colors" => {
                let s = parse_toml_string(val, line_no)?;
                if s.trim().is_empty() {
                    continue;
                }
                let rgb = parse_hex_color(&s).map_err(|e| format!("line {line_no}: {e}"))?;
                match key.as_str() {
                    "accent" => theme.palette.accent = Some(rgb),
                    "bg_lowest" | "app_frame" => theme.palette.bg_lowest = Some(rgb),
                    "bg_lower" | "sidebar" => theme.palette.bg_lower = Some(rgb),
                    "bg_low" | "panel" => theme.palette.bg_low = Some(rgb),
                    "bg_chat" | "chat" => theme.palette.bg_chat = Some(rgb),
                    "surface_high" | "card" => theme.palette.surface_high = Some(rgb),
                    "surface_higher" | "hover" => theme.palette.surface_higher = Some(rgb),
                    "border" => theme.palette.border = Some(rgb),
                    "text_strong" => theme.palette.text_strong = Some(rgb),
                    "text_default" | "text" => theme.palette.text_default = Some(rgb),
                    "text_muted" => theme.palette.text_muted = Some(rgb),
                    other => return Err(format!("line {line_no}: unknown [{section}] key '{other}'")),
                }
            }
            "" => return Err(format!("line {line_no}: key '{key}' must be inside a [section]")),
            other => return Err(format!("line {line_no}: unknown section '[{other}]'")),
        }
    }

    if !saw_meta {
        return Err("missing required [meta] section".to_owned());
    }
    if theme.meta.name.trim().is_empty() {
        return Err("missing required [meta].name".to_owned());
    }
    if theme.meta.author.trim().is_empty() {
        return Err("missing required [meta].author".to_owned());
    }
    if theme.meta.description.trim().is_empty() {
        return Err("missing required [meta].description".to_owned());
    }
    if theme.meta.version.trim().is_empty() {
        return Err("missing required [meta].version".to_owned());
    }
    Ok(theme)
}

fn escape_toml_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub fn format_theme_toml(theme: &CustomTheme) -> String {
    let mut out = String::new();
    out.push_str("[meta]\n");
    out.push_str(&format!("name = \"{}\"\n", escape_toml_str(&theme.meta.name)));
    out.push_str(&format!("author = \"{}\"\n", escape_toml_str(&theme.meta.author)));
    out.push_str(&format!("description = \"{}\"\n", escape_toml_str(&theme.meta.description)));
    out.push_str(&format!("version = \"{}\"\n\n", escape_toml_str(&theme.meta.version)));

    out.push_str("[appearance]\n");
    if let Some(accent) = theme.accent.or(theme.palette.accent) {
        out.push_str(&format!("accent = \"#{:06X}\"\n", accent & 0x00FF_FFFF));
    }
    if let Some(glass) = theme.glass_panels {
        out.push_str(&format!("glass_panels = {glass}\n"));
    }
    if let Some(op) = theme.panel_opacity {
        out.push_str(&format!("panel_opacity = {:.2}\n", op.clamp(0.20, 0.95)));
    }
    if let Some(wp) = &theme.wallpaper {
        out.push_str(&format!("wallpaper = \"{}\"\n", escape_toml_str(wp)));
    }
    if let Some(op) = theme.wallpaper_opacity {
        out.push_str(&format!("wallpaper_opacity = {:.2}\n", op.clamp(0.10, 1.00)));
    }
    if let Some(fx) = theme.gpu_effect {
        out.push_str(&format!("gpu_effect = \"{}\"\n", fx.as_str()));
    }

    let p = theme.effective_palette();
    if !p.is_empty() {
        out.push_str("\n[palette]\n");
        let mut put = |k: &str, v: Option<u32>| {
            if let Some(rgb) = v {
                out.push_str(&format!("{k} = \"#{:06X}\"\n", rgb & 0x00FF_FFFF));
            }
        };
        put("accent", p.accent);
        put("bg_lowest", p.bg_lowest);
        put("bg_lower", p.bg_lower);
        put("bg_low", p.bg_low);
        put("bg_chat", p.bg_chat);
        put("surface_high", p.surface_high);
        put("surface_higher", p.surface_higher);
        put("border", p.border);
        put("text_strong", p.text_strong);
        put("text_default", p.text_default);
        put("text_muted", p.text_muted);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_theme_and_roundtrip() {
        let src = r##"
# Example Aether Theme
[meta]
name = "Midnight Sakura"
author = "Aether"
description = "Soft pink accents over deep purple panels"
version = "1.0.0"

[appearance]
accent = "#F472B6"
glass_panels = true
panel_opacity = 0.64
wallpaper = 'C:\Wallpapers\sakura.png'
wallpaper_opacity = 0.85
gpu_effect = "starfall"

[palette]
bg_lowest = "#0D0814"
bg_lower = "#140D1E"
bg_low = "#1A1128"
bg_chat = "#1E142E"
surface_high = "#291C3E"
surface_higher = "#362552"
border = "#54387D"
text_strong = "#FFF5FA"
text_default = "#EBDCE6"
text_muted = "#A78EA1"
"##;
        let parsed = parse_theme_toml(src).expect("valid theme");
        assert_eq!(parsed.meta.name, "Midnight Sakura");
        assert_eq!(parsed.meta.author, "Aether");
        assert_eq!(parsed.meta.version, "1.0.0");
        assert_eq!(parsed.accent, Some(0xF472B6));
        assert_eq!(parsed.glass_panels, Some(true));
        assert!((parsed.panel_opacity.unwrap() - 0.64).abs() < 1e-6);
        assert_eq!(parsed.wallpaper.as_deref(), Some(r"C:\Wallpapers\sakura.png"));
        assert_eq!(parsed.gpu_effect, Some(LiveWallpaperMode::Starfall));
        assert_eq!(parsed.palette.bg_chat, Some(0x1E142E));
        assert_eq!(parsed.palette.text_strong, Some(0xFFF5FA));

        let serialized = format_theme_toml(&parsed);
        let reparsed = parse_theme_toml(&serialized).expect("roundtrip theme");
        assert_eq!(reparsed.meta, parsed.meta);
        assert_eq!(reparsed.effective_palette(), parsed.effective_palette());
        assert_eq!(reparsed.gpu_effect, parsed.gpu_effect);
        assert_eq!(reparsed.wallpaper, parsed.wallpaper);
    }

    #[test]
    fn broken_or_incomplete_themes_return_errors_without_panicking() {
        assert!(parse_theme_toml("[appearance]\naccent = \"#112233\"").is_err());
        assert!(parse_theme_toml("[meta]\nname = \"Only Name\"").is_err());
        assert!(parse_theme_toml("[meta]\nname = \"A\"\nauthor = \"B\"\ndescription = \"C\"\nversion = \"1\"\n[palette]\nbg_chat = \"not-a-color\"").is_err());
        assert!(parse_theme_toml("[meta]\nname = \"A\"\nauthor = \"B\"\ndescription = \"C\"\nversion = \"1\"\n[appearance]\npanel_opacity = 5.0").is_err());
        assert!(parse_theme_toml("[meta]\nname = \"A\"\nauthor = \"B\"\ndescription = \"C\"\nversion = \"1\"\n[appearance]\ngpu_effect = \"lasers\"").is_err());
        assert!(parse_theme_toml("broken syntax without equals").is_err());
    }

    #[test]
    fn scan_themes_skips_broken_files_and_reports_errors() {
        let tmp = std::env::temp_dir().join(format!("aether-themes-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("01-good.aether-theme.toml"),
            "[meta]\nname = \"Good\"\nauthor = \"Me\"\ndescription = \"Works\"\nversion = \"1.0\"\n[colors]\naccent = \"#38BDF8\"\n",
        )
        .unwrap();
        std::fs::write(tmp.join("02-bad.aether-theme.toml"), "[meta]\nname = \"Broken\"\n").unwrap();
        std::fs::write(tmp.join("ignored.txt"), "hello").unwrap();

        let entries = scan_themes_in(&tmp);
        assert_eq!(entries.len(), 2);
        assert!(matches!(&entries[0], CustomThemeEntry::Valid { file_name, .. } if file_name == "01-good.aether-theme.toml"));
        assert!(matches!(&entries[1], CustomThemeEntry::Invalid { file_name, error, .. } if file_name == "02-bad.aether-theme.toml" && !error.is_empty()));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bundled_example_themes_parse_cleanly() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
        let entries = scan_themes_in(&dir);
        assert!(entries.len() >= 3, "expected at least 3 example themes in docs/examples");
        for entry in entries {
            match entry {
                CustomThemeEntry::Valid { theme, .. } => {
                    assert!(!theme.meta.name.is_empty());
                    assert!(!theme.effective_palette().is_empty());
                }
                CustomThemeEntry::Invalid { file_name, error, .. } => {
                    panic!("bundled example theme {file_name} failed to parse: {error}");
                }
            }
        }
    }
}
