use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use gpui::{
    AnyElement, App, Bounds, Corners, Hsla, IntoElement, ObjectFit, ParentElement, PathBuilder,
    RenderImage, Styled, StyledImage, Window, canvas, div, fill, img, point, px, size,
};
use image::imageops::FilterType;
use phoenix_backend::types::local_prefs::{LiveWallpaperMode, LocalPrefs};

static WALLPAPER_BYTES: AtomicU64 = AtomicU64::new(0);

pub fn cached_wallpaper_bytes() -> u64 {
    WALLPAPER_BYTES.load(Ordering::Relaxed)
}

const REZE_DUSK_COUNT: usize = 38;
const REZE_SNOW_COUNT: usize = 68;
const REZE_SNOW_BOKEH_COUNT: usize = 16;
const RAIN_COUNT: usize = 78;
const RAIN_RIPPLE_COUNT: usize = 10;
const FIREFLY_COUNT: usize = 30;
const FIREFLY_MOTE_COUNT: usize = 22;
const STAR_COUNT: usize = 56;
const SHOOTING_STAR_COUNT: usize = 5;
const BUTTERFLY_COUNT: usize = 20;
const BUTTERFLY_SPARKLE_COUNT: usize = 16;

const REZE_DUSK_COLORS: [u32; 3] = [0xF9C6E8, 0xF6BCE5, 0xFBD4EF];
const REZE_SNOW_COLORS: [u32; 3] = [0xEAF4FF, 0xD6EAFF, 0xC2E0FF];
const RAIN_COLORS: [u32; 3] = [0xB8C7FF, 0x9BB5FF, 0xC4B5FD];
const FIREFLY_COLORS: [u32; 4] = [0xFFE57F, 0xFFD54F, 0xD4FC79, 0xFFF3B0];
const STAR_COLORS: [u32; 4] = [0xFFFFFF, 0xE9D5FF, 0xDBEAFE, 0xFCE7F3];
const BUTTERFLY_COLORS: [u32; 5] = [0x7DD3FC, 0xC084FC, 0xF0ABFC, 0xFDE68A, 0xA5B4FC];

const FALLBACK_ACCENT: u32 = 0xC084FC;

// Right-side wing silhouettes mirrored along X for smooth wingbeat foreshortening.
const BUTTERFLY_FOREWING: [(f32, f32); 6] = [
    (0.0, -0.05),
    (0.45, -0.82),
    (1.05, -0.92),
    (1.18, -0.35),
    (0.82, 0.08),
    (0.06, 0.10),
];
const BUTTERFLY_HINDWING: [(f32, f32); 5] = [
    (0.04, 0.06),
    (0.76, 0.14),
    (0.86, 0.62),
    (0.42, 0.94),
    (0.0, 0.42),
];

// Sharp 5-vertex angular manga sakura shard silhouette (flat angular, not round).
const MANGA_SHARD_SHAPE: [(f32, f32); 5] = [
    (0.0, -1.05),
    (0.54, -0.18),
    (0.24, 0.92),
    (-0.34, 0.62),
    (-0.56, -0.26),
];

// Crisp 4-point star diamond for Starfall ambient stars.
const STAR_DIAMOND: [(f32, f32); 4] = [
    (0.0, -1.0),
    (0.42, 0.0),
    (0.0, 1.0),
    (-0.42, 0.0),
];

static LAST_PALETTE_PATH: Mutex<Option<String>> = Mutex::new(None);

fn find_wallpaper_path(name: &str) -> Option<String> {
    let dir = phoenix_base::paths::config_file("wallpapers")?;
    let candidate = dir.join(name);
    if candidate.is_file() {
        return Some(candidate.to_string_lossy().into_owned());
    }
    None
}

pub fn reze_left_path() -> Option<String> {
    find_wallpaper_path("reze-left.jpg")
}

pub fn reze_center_path() -> Option<String> {
    find_wallpaper_path("reze-center.jpg")
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let mut h = if (max - rf).abs() < 1e-6 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-6 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h /= 6.0;
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 0.5 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

fn hsl_to_rgb_u32(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let (r, g, b) = if s < 1e-6 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        (
            hue_to_rgb(p, q, h + 1.0 / 3.0),
            hue_to_rgb(p, q, h),
            hue_to_rgb(p, q, h - 1.0 / 3.0),
        )
    };
    let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(r) << 16) | (ch(g) << 8) | ch(b)
}

fn compute_palette_from_rgb(pixels: &[(u8, u8, u8)]) -> (u32, [u32; 6]) {
    let mut best_score = 0.0f32;
    let mut best_accent: Option<(f32, f32, f32)> = None;
    let mut sum_cos = 0.0f32;
    let mut sum_sin = 0.0f32;
    let mut weight_sum = 0.0f32;
    let mut sat_sum = 0.0f32;

    for &(r, g, b) in pixels {
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let w = s * (1.0 - (l - 0.5).abs() * 1.2).max(0.05);
        let angle = h * std::f32::consts::TAU;
        sum_cos += angle.cos() * w;
        sum_sin += angle.sin() * w;
        weight_sum += w;
        sat_sum += s;

        if (0.20..=0.80).contains(&l) && s >= 0.22 {
            let l_weight = 1.0 - (l - 0.56).abs() * 1.4;
            let score = s * s * l_weight.max(0.1);
            if score > best_score {
                best_score = score;
                best_accent = Some((h, s, l));
            }
        }
    }

    let accent = match best_accent {
        Some((h, s, l)) => hsl_to_rgb_u32(h, s.clamp(0.55, 0.92), l.clamp(0.52, 0.72)),
        None => FALLBACK_ACCENT,
    };

    let avg_hue = if weight_sum > 1e-4 {
        (sum_sin.atan2(sum_cos) / std::f32::consts::TAU).rem_euclid(1.0)
    } else {
        270.0 / 360.0
    };
    let avg_sat = if pixels.is_empty() {
        0.32
    } else {
        (sat_sum / pixels.len() as f32).clamp(0.18, 0.38)
    };

    // 6 dark-harmonized surface levels increasing gently in luminance (similar to #130D1E..#412F64).
    const SURFACE_LUMS: [f32; 6] = [0.084, 0.116, 0.153, 0.188, 0.235, 0.288];
    let surfaces = [
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[0]),
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[1]),
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[2]),
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[3]),
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[4]),
        hsl_to_rgb_u32(avg_hue, avg_sat, SURFACE_LUMS[5]),
    ];

    (accent, surfaces)
}

static SCALED_SRC_MAP: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);

pub fn extract_and_apply_palette(path: &str) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    {
        let cache = LAST_PALETTE_PATH.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_deref() == Some(trimmed) {
            return;
        }
    }
    let preferred = SCALED_SRC_MAP
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(src, p)| src == trimmed && p.is_file())
        .map(|(_, p)| p.clone());
    let img = preferred
        .and_then(|p| image::open(p).ok())
        .or_else(|| image::open(trimmed).ok());
    let Some(img) = img else {
        return;
    };
    let small = img.resize_exact(32, 18, FilterType::Triangle).to_rgb8();
    let pixels: Vec<(u8, u8, u8)> = small.pixels().map(|p| (p[0], p[1], p[2])).collect();
    let (accent, surfaces) = compute_palette_from_rgb(&pixels);
    phoenix_theme::set_adaptive_palette(accent, surfaces);
    let mut cache = LAST_PALETTE_PATH.lock().unwrap_or_else(|e| e.into_inner());
    *cache = Some(trimmed.to_owned());
}

#[derive(Clone, Debug)]
struct Particle {
    x: f32,
    y: f32,
    speed: f32,
    wind: f32,
    size: f32,
    phase: f32,
    drift: f32,
    rot: f32,
    rot_speed: f32,
    depth: f32,
    color_idx: usize,
    // Secondary particle sub-kind (e.g. 0 = primary flake/drop/star, 1 = bokeh/ripple/shooting star).
    kind: u8,
}

struct ParticleState {
    mode: LiveWallpaperMode,
    last_tick: Instant,
    time: f32,
    particles: Vec<Particle>,
}

impl ParticleState {
    fn new() -> Self {
        Self {
            mode: LiveWallpaperMode::Off,
            last_tick: Instant::now(),
            time: 0.0,
            particles: Vec::new(),
        }
    }

    fn reseed(&mut self, mode: LiveWallpaperMode, now: Instant) {
        self.mode = mode;
        self.last_tick = now;
        self.time = 0.0;
        self.particles = seed_particles(mode);
    }

    fn step(&mut self, dt: f32) {
        self.time += dt;
        match self.mode {
            LiveWallpaperMode::Off => return,
            LiveWallpaperMode::RezeDusk => {
                for p in &mut self.particles {
                    p.phase += p.drift * dt;
                    p.rot += p.rot_speed * dt;
                    let sway = (self.time * 0.85 + p.phase).sin() * 0.024 * p.depth;
                    p.x += (p.wind + sway) * dt;
                    p.y += p.speed * dt;
                    wrap_xy(p);
                }
            }
            LiveWallpaperMode::RezeSnow => {
                for p in &mut self.particles {
                    p.phase += p.drift * dt;
                    if p.kind == 1 {
                        // Edge bokeh slowly drifts vertically while staying in side margins.
                        p.y += p.speed * dt;
                        if p.y > 1.05 {
                            p.y -= 1.10;
                        }
                    } else {
                        let sway = (self.time * 0.60 + p.phase).sin() * 0.015 * p.depth;
                        p.x += (p.wind + sway) * dt;
                        p.y += p.speed * dt;
                        wrap_xy(p);
                    }
                }
            }
            LiveWallpaperMode::Rain => {
                for p in &mut self.particles {
                    if p.kind == 1 {
                        // Ripple lifecycle in [0.0, 1.0)
                        p.phase = (p.phase + p.drift * dt).rem_euclid(1.0);
                    } else {
                        p.x += p.wind * dt;
                        p.y += p.speed * dt;
                        wrap_xy(p);
                    }
                }
            }
            LiveWallpaperMode::Fireflies => {
                for p in &mut self.particles {
                    p.phase += p.drift * dt;
                    if p.kind == 1 {
                        let vx = p.wind + (self.time * 0.25 + p.phase).sin() * 0.005;
                        p.x += vx * dt;
                        p.y -= p.speed * dt;
                    } else {
                        let vx = p.wind
                            + (self.time * 0.62 + p.phase).cos() * 0.022 * p.depth
                            + (self.time * 1.15 + p.phase * 1.7).sin() * 0.010 * p.depth;
                        let vy = -p.speed
                            + (self.time * 0.48 + p.phase * 1.3).sin() * 0.018 * p.depth
                            + (self.time * 0.92 + p.phase * 0.7).cos() * 0.008 * p.depth;
                        p.rot = vy.atan2(vx);
                        p.x += vx * dt;
                        p.y += vy * dt;
                    }
                    wrap_xy(p);
                }
            }
            LiveWallpaperMode::Starfall => {
                for p in &mut self.particles {
                    if p.kind == 1 {
                        // Shooting star periodic cycle in [0.0, 1.0).
                        p.phase = (p.phase + p.drift * dt).rem_euclid(1.0);
                    } else {
                        p.phase += p.drift * dt;
                        p.x += p.wind * dt;
                        p.y += p.speed * dt;
                        wrap_xy(p);
                    }
                }
            }
            LiveWallpaperMode::Butterflies => {
                for p in &mut self.particles {
                    p.phase += p.drift * dt;
                    if p.kind == 1 {
                        let vx = p.wind + (self.time * 0.5 + p.phase).sin() * 0.008;
                        p.x += vx * dt;
                        p.y -= p.speed * dt;
                    } else {
                        let vx = p.wind + (self.time * 0.52 + p.phase * 0.35).cos() * 0.026 * p.depth;
                        let vy = -p.speed
                            + (self.time * 0.70 + p.phase * 0.5).sin() * 0.016 * p.depth
                            - (self.time * p.rot_speed + p.phase).sin() * 0.007 * p.depth;
                        p.rot = vy.atan2(vx) + std::f32::consts::FRAC_PI_2;
                        p.x += vx * dt;
                        p.y += vy * dt;
                    }
                    wrap_xy(p);
                }
            }
        }
    }
}

fn wrap_xy(p: &mut Particle) {
    if p.y > 1.05 {
        p.y -= 1.10;
    } else if p.y < -0.05 {
        p.y += 1.10;
    }
    if p.x > 1.05 {
        p.x -= 1.10;
    } else if p.x < -0.05 {
        p.x += 1.10;
    }
}

thread_local! {
    static STATE: RefCell<ParticleState> = RefCell::new(ParticleState::new());
    static IMAGE_EXISTS: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
}

fn next_f32(seed: &mut u64) -> f32 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *seed = x;
    ((x >> 40) as f32) / ((1u32 << 24) as f32)
}

fn seed_particles(mode: LiveWallpaperMode) -> Vec<Particle> {
    match mode {
        LiveWallpaperMode::Off => Vec::new(),
        LiveWallpaperMode::RezeDusk => {
            let mut seed = 0x5245_5A45_4455_534Bu64;
            let mut out = Vec::with_capacity(REZE_DUSK_COUNT);
            for i in 0..REZE_DUSK_COUNT {
                let depth = 0.42 + next_f32(&mut seed) * 0.58;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.028 + next_f32(&mut seed) * 0.042) * depth,
                    wind: (0.016 + next_f32(&mut seed) * 0.022) * depth,
                    size: 4.8 + next_f32(&mut seed) * 4.4,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 1.0 + next_f32(&mut seed) * 1.4,
                    rot: next_f32(&mut seed) * std::f32::consts::TAU,
                    rot_speed: (next_f32(&mut seed) - 0.5) * 2.1,
                    depth,
                    color_idx: i % REZE_DUSK_COLORS.len(),
                    kind: 0,
                });
            }
            out
        }
        LiveWallpaperMode::RezeSnow => {
            let mut seed = 0x5245_5A45_534E_4F57u64;
            let mut out = Vec::with_capacity(REZE_SNOW_COUNT + REZE_SNOW_BOKEH_COUNT);
            // 3-layer parallax snow
            for i in 0..REZE_SNOW_COUNT {
                let depth = match i % 3 {
                    0 => 0.42 + next_f32(&mut seed) * 0.14,
                    1 => 0.64 + next_f32(&mut seed) * 0.14,
                    _ => 0.84 + next_f32(&mut seed) * 0.16,
                };
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.024 + next_f32(&mut seed) * 0.052) * depth,
                    wind: (next_f32(&mut seed) - 0.35) * 0.018 * depth,
                    size: 1.5 + next_f32(&mut seed) * 2.4,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 0.7 + next_f32(&mut seed) * 0.9,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % REZE_SNOW_COLORS.len(),
                    kind: 0,
                });
            }
            // Soft winter bokeh concentrated along left (x < 0.22) and right (x > 0.78) edges.
            for i in 0..REZE_SNOW_BOKEH_COUNT {
                let x = if i % 2 == 0 {
                    0.01 + next_f32(&mut seed) * 0.20
                } else {
                    0.79 + next_f32(&mut seed) * 0.20
                };
                let depth = 0.45 + next_f32(&mut seed) * 0.55;
                out.push(Particle {
                    x,
                    y: next_f32(&mut seed),
                    speed: (0.005 + next_f32(&mut seed) * 0.010) * depth,
                    wind: 0.0,
                    size: 14.0 + next_f32(&mut seed) * 24.0,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 0.35 + next_f32(&mut seed) * 0.45,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % REZE_SNOW_COLORS.len(),
                    kind: 1,
                });
            }
            out
        }
        LiveWallpaperMode::Rain => {
            let mut seed = 0x5241_494E_5649_4F4Cu64;
            let mut out = Vec::with_capacity(RAIN_COUNT + RAIN_RIPPLE_COUNT);
            for i in 0..RAIN_COUNT {
                let depth = 0.45 + next_f32(&mut seed) * 0.55;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.68 + next_f32(&mut seed) * 0.48) * depth,
                    wind: (0.09 + next_f32(&mut seed) * 0.05) * depth,
                    size: 12.0 + next_f32(&mut seed) * 14.0,
                    phase: next_f32(&mut seed),
                    drift: 0.0,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % RAIN_COLORS.len(),
                    kind: 0,
                });
            }
            // Subtle ripples near bottom (y > 0.85).
            for i in 0..RAIN_RIPPLE_COUNT {
                out.push(Particle {
                    x: 0.06 + next_f32(&mut seed) * 0.88,
                    y: 0.86 + next_f32(&mut seed) * 0.12,
                    speed: 0.0,
                    wind: 0.0,
                    size: 10.0 + next_f32(&mut seed) * 14.0,
                    phase: next_f32(&mut seed),
                    drift: 0.28 + next_f32(&mut seed) * 0.26,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth: 0.55 + next_f32(&mut seed) * 0.45,
                    color_idx: i % RAIN_COLORS.len(),
                    kind: 1,
                });
            }
            out
        }
        LiveWallpaperMode::Fireflies => {
            let mut seed = 0x4649_5245_464C_5932u64;
            let mut out = Vec::with_capacity(FIREFLY_COUNT + FIREFLY_MOTE_COUNT);
            for i in 0..FIREFLY_COUNT {
                let depth = 0.48 + next_f32(&mut seed) * 0.52;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.004 + next_f32(&mut seed) * 0.010) * depth,
                    wind: (next_f32(&mut seed) - 0.5) * 0.014 * depth,
                    size: 2.0 + next_f32(&mut seed) * 2.0,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 0.7 + next_f32(&mut seed) * 0.7,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % FIREFLY_COLORS.len(),
                    kind: 0,
                });
            }
            for i in 0..FIREFLY_MOTE_COUNT {
                let depth = 0.40 + next_f32(&mut seed) * 0.25;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.002 + next_f32(&mut seed) * 0.005) * depth,
                    wind: (next_f32(&mut seed) - 0.5) * 0.006,
                    size: 1.2 + next_f32(&mut seed) * 1.0,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 0.35 + next_f32(&mut seed) * 0.40,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % FIREFLY_COLORS.len(),
                    kind: 1,
                });
            }
            out
        }
        LiveWallpaperMode::Starfall => {
            let mut seed = 0x5354_4152_4641_4C4Cu64;
            let mut out = Vec::with_capacity(STAR_COUNT + SHOOTING_STAR_COUNT);
            for i in 0..STAR_COUNT {
                let depth = 0.40 + next_f32(&mut seed) * 0.60;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed) * 0.92,
                    speed: 0.001 + next_f32(&mut seed) * 0.002,
                    wind: (next_f32(&mut seed) - 0.5) * 0.002,
                    size: 1.4 + next_f32(&mut seed) * 2.2,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 1.2 + next_f32(&mut seed) * 2.2,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % STAR_COLORS.len(),
                    kind: 0,
                });
            }
            // Occasional diagonal shooting stars.
            for i in 0..SHOOTING_STAR_COUNT {
                out.push(Particle {
                    x: 0.12 + next_f32(&mut seed) * 0.65,
                    y: 0.04 + next_f32(&mut seed) * 0.36,
                    speed: 0.24 + next_f32(&mut seed) * 0.14,
                    wind: 0.36 + next_f32(&mut seed) * 0.18,
                    size: 56.0 + next_f32(&mut seed) * 44.0,
                    phase: (i as f32 / SHOOTING_STAR_COUNT as f32) + next_f32(&mut seed) * 0.12,
                    drift: 0.11 + next_f32(&mut seed) * 0.06,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth: 0.70 + next_f32(&mut seed) * 0.30,
                    color_idx: i % STAR_COLORS.len(),
                    kind: 1,
                });
            }
            out
        }
        LiveWallpaperMode::Butterflies => {
            let mut seed = 0x4255_5454_4552_464Cu64;
            let mut out = Vec::with_capacity(BUTTERFLY_COUNT + BUTTERFLY_SPARKLE_COUNT);
            for i in 0..BUTTERFLY_COUNT {
                let depth = 0.46 + next_f32(&mut seed) * 0.54;
                let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
                let wind = dir * (0.010 + next_f32(&mut seed) * 0.018) * depth;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.010 + next_f32(&mut seed) * 0.014) * depth,
                    wind,
                    size: 6.5 + next_f32(&mut seed) * 5.0,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 0.6 + next_f32(&mut seed) * 0.6,
                    rot: 0.0,
                    rot_speed: 6.5 + next_f32(&mut seed) * 4.0,
                    depth,
                    color_idx: i % BUTTERFLY_COLORS.len(),
                    kind: 0,
                });
            }
            for i in 0..BUTTERFLY_SPARKLE_COUNT {
                let depth = 0.42 + next_f32(&mut seed) * 0.43;
                out.push(Particle {
                    x: next_f32(&mut seed),
                    y: next_f32(&mut seed),
                    speed: (0.004 + next_f32(&mut seed) * 0.008) * depth,
                    wind: (next_f32(&mut seed) - 0.5) * 0.008,
                    size: 1.3 + next_f32(&mut seed) * 1.0,
                    phase: next_f32(&mut seed) * std::f32::consts::TAU,
                    drift: 1.4 + next_f32(&mut seed) * 1.0,
                    rot: 0.0,
                    rot_speed: 0.0,
                    depth,
                    color_idx: i % BUTTERFLY_COLORS.len(),
                    kind: 1,
                });
            }
            out
        }
    }
}

fn color_with_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut color: Hsla = gpui::rgb(hex).into();
    color.a = alpha.clamp(0.0, 1.0);
    color
}

fn file_exists_cached(path: &str) -> bool {
    IMAGE_EXISTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((cached, ok)) = cache.as_ref()
            && cached == path
        {
            return *ok;
        }
        let ok = Path::new(path).is_file();
        *cache = Some((path.to_owned(), ok));
        ok
    })
}

fn is_http_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

pub fn effective_live_mode(prefs: &LocalPrefs) -> LiveWallpaperMode {
    prefs
        .bobor
        .active_custom_theme
        .as_deref()
        .and_then(phoenix_backend::types::custom_themes::active_theme)
        .and_then(|t| t.gpu_effect)
        .unwrap_or(prefs.live_wallpaper)
}

fn is_gif_path(s: &str) -> bool {
    Path::new(s).extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

pub fn bucket_target_size(width: f32, height: f32, scale: f32) -> (u32, u32) {
    let scale = if scale.is_finite() && scale > 1.0 { scale } else { 1.0 };
    let phys_w = (width.max(1.0) * scale).ceil() as u32;
    let phys_h = (height.max(1.0) * scale).ceil() as u32;
    let bucket = |v: u32| v.clamp(256, 7680).div_ceil(128) * 128;
    (bucket(phys_w), bucket(phys_h))
}

/// Returns `(scaled_w, scaled_h, crop_w, crop_h)` for `ObjectFit::Cover` without upscaling.
pub fn compute_cover_size(src_w: u32, src_h: u32, target_w: u32, target_h: u32) -> (u32, u32, u32, u32) {
    if src_w == 0 || src_h == 0 || target_w == 0 || target_h == 0 {
        return (src_w, src_h, src_w, src_h);
    }
    let scale = (target_w as f64 / src_w as f64).max(target_h as f64 / src_h as f64);
    if scale >= 1.0 {
        return (src_w, src_h, src_w, src_h);
    }
    let scaled_w = ((src_w as f64 * scale).round() as u32).clamp(1, src_w);
    let scaled_h = ((src_h as f64 * scale).round() as u32).clamp(1, src_h);
    let crop_w = scaled_w.min(target_w.max(1));
    let crop_h = scaled_h.min(target_h.max(1));
    (scaled_w, scaled_h, crop_w, crop_h)
}

fn scaled_cache_dir() -> Option<PathBuf> {
    Some(phoenix_base::paths::cache_dir()?.join("wallpaper_scaled"))
}

fn trim_scaled_cache(dir: &Path) {
    let mut entries: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
                Some((e.metadata().ok()?.modified().ok()?, path))
            } else {
                None
            }
        })
        .collect();
    if entries.len() <= 4 {
        return;
    }
    entries.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    for (_, p) in entries.into_iter().skip(4) {
        let _ = std::fs::remove_file(p);
    }
}

fn scaled_cache_path(path: &Path, crop_w: u32, crop_h: u32) -> Option<PathBuf> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let mut h = DefaultHasher::new();
    path.to_string_lossy().hash(&mut h);
    meta.len().hash(&mut h);
    mtime.hash(&mut h);
    crop_w.hash(&mut h);
    crop_h.hash(&mut h);
    Some(scaled_cache_dir()?.join(format!("{:016x}_{crop_w}x{crop_h}.png", h.finish())))
}

/// Decodes `path`, cover-scales without upscaling, center-crops, and converts RGBA -> BGRA for GPUI.
pub fn downscale_cover_bgra(path: &Path, target_w: u32, target_h: u32, use_disk_cache: bool) -> Option<(image::RgbaImage, Option<PathBuf>)> {
    let (orig_w, orig_h) = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
    let (scaled_w, scaled_h, crop_w, crop_h) = compute_cover_size(orig_w, orig_h, target_w, target_h);
    let was_scaled = scaled_w != orig_w || scaled_h != orig_h || crop_w != orig_w || crop_h != orig_h;
    let disk_path = if use_disk_cache && was_scaled {
        scaled_cache_path(path, crop_w, crop_h)
    } else {
        None
    };

    let mut rgba = if let Some(ref cached) = disk_path
        && cached.is_file()
    {
        image::open(cached).ok()?.into_rgba8()
    } else {
        let src = image::open(path).ok()?.into_rgba8();
        let resized = if scaled_w != src.width() || scaled_h != src.height() {
            image::imageops::resize(&src, scaled_w, scaled_h, FilterType::CatmullRom)
        } else {
            src
        };
        let out = if crop_w < resized.width() || crop_h < resized.height() {
            let x = (resized.width() - crop_w) / 2;
            let y = (resized.height() - crop_h) / 2;
            image::imageops::crop_imm(&resized, x, y, crop_w, crop_h).to_image()
        } else {
            resized
        };
        if let Some(ref cached) = disk_path
            && let Some(dir) = cached.parent()
        {
            let _ = std::fs::create_dir_all(dir);
            let tmp = cached.with_extension("png.tmp");
            if out.save_with_format(&tmp, image::ImageFormat::Png).is_ok() {
                if std::fs::rename(&tmp, cached).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                } else {
                    trim_scaled_cache(dir);
                }
            }
        }
        out
    };

    // GPUI RenderImage expects BGRA pixel order.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some((rgba, disk_path.filter(|p| p.is_file())))
}

#[derive(Clone, PartialEq, Eq)]
struct WallpaperKey {
    path: String,
    target_w: u32,
    target_h: u32,
}

#[derive(Default)]
struct WallpaperCache {
    key: Option<WallpaperKey>,
    image: Option<Arc<RenderImage>>,
    loading: Option<WallpaperKey>,
    failed: Option<WallpaperKey>,
    pending_drop: Vec<Arc<RenderImage>>,
}

thread_local! {
    static WALLPAPER_CACHE: RefCell<WallpaperCache> = RefCell::new(WallpaperCache::default());
}

fn flush_pending_drops(window: &mut Window, cx: &mut App) {
    let drops = WALLPAPER_CACHE.with_borrow_mut(|c| std::mem::take(&mut c.pending_drop));
    for old in drops {
        window.defer(cx, move |w, cx| cx.drop_image(old, Some(w)));
    }
}

fn clear_wallpaper_cache(window: &mut Window, cx: &mut App) {
    let old = WALLPAPER_CACHE.with_borrow_mut(|c| {
        c.key = None;
        c.loading = None;
        c.failed = None;
        c.image.take()
    });
    WALLPAPER_BYTES.store(0, Ordering::Relaxed);
    if let Some(img) = old {
        window.defer(cx, move |w, cx| cx.drop_image(img, Some(w)));
    }
    flush_pending_drops(window, cx);
}

pub fn backdrop(prefs: &LocalPrefs, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    flush_pending_drops(window, cx);
    let active_theme = prefs
        .bobor
        .active_custom_theme
        .as_deref()
        .and_then(phoenix_backend::types::custom_themes::active_theme);
    let theme_wp = active_theme
        .as_ref()
        .and_then(|t| t.wallpaper.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(path) = theme_wp.or_else(|| prefs.wallpaper_image.as_deref().map(str::trim).filter(|s| !s.is_empty())) else {
        clear_wallpaper_cache(window, cx);
        return None;
    };
    let opacity = active_theme
        .as_ref()
        .and_then(|t| t.wallpaper_opacity)
        .unwrap_or(prefs.wallpaper_opacity)
        .clamp(0.10, 1.00);
    let image = if is_http_url(path) {
        clear_wallpaper_cache(window, cx);
        img(gpui::SharedUri::from(path.to_owned()))
    } else if !file_exists_cached(path) {
        clear_wallpaper_cache(window, cx);
        return None;
    } else if is_gif_path(path) {
        clear_wallpaper_cache(window, cx);
        img(PathBuf::from(path))
    } else {
        let vp = window.viewport_size();
        let (target_w, target_h) = bucket_target_size(f32::from(vp.width), f32::from(vp.height), window.scale_factor());
        let wanted = WallpaperKey {
            path: path.to_owned(),
            target_w,
            target_h,
        };
        let (shown, should_spawn) = WALLPAPER_CACHE.with_borrow_mut(|c| {
            let exact = c.key.as_ref() == Some(&wanted);
            let shown = if exact || c.key.as_ref().is_some_and(|k| k.path == wanted.path) {
                c.image.clone()
            } else {
                None
            };
            let is_failed = c.failed.as_ref() == Some(&wanted);
            let should_spawn = !exact && !is_failed && c.loading.as_ref() != Some(&wanted);
            if should_spawn {
                c.failed = None;
                c.loading = Some(wanted.clone());
            }
            (shown, should_spawn)
        });
        if should_spawn {
            let src_path = PathBuf::from(path);
            let key_done = wanted.clone();
            cx.spawn(async move |cx| {
                let loaded = cx
                    .background_executor()
                    .spawn(async move { downscale_cover_bgra(&src_path, key_done.target_w, key_done.target_h, true) })
                    .await;
                cx.update(|cx| {
                    let applied = WALLPAPER_CACHE.with_borrow_mut(|c| {
                        if c.loading.as_ref() != Some(&wanted) {
                            return false;
                        }
                        c.loading = None;
                        let Some((rgba, disk_path)) = loaded else {
                            c.failed = Some(wanted.clone());
                            return false;
                        };
                        c.failed = None;
                        let bytes = (rgba.width() as u64) * (rgba.height() as u64) * 4;
                        if let Some(p) = disk_path {
                            *SCALED_SRC_MAP.lock().unwrap_or_else(|e| e.into_inner()) = Some((wanted.path.clone(), p));
                        }
                        let next = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
                        if let Some(prev) = c.image.replace(next) {
                            c.pending_drop.push(prev);
                        }
                        c.key = Some(wanted.clone());
                        WALLPAPER_BYTES.store(bytes, Ordering::Relaxed);
                        true
                    });
                    if applied {
                        cx.refresh_windows();
                    }
                });
            })
            .detach();
        }
        img(shown?)
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .size_full()
            .overflow_hidden()
            .child(image.size_full().object_fit(ObjectFit::Cover).opacity(opacity))
            .into_any_element(),
    )
}

pub struct ParticleLayer {
    mode: LiveWallpaperMode,
    reduced: bool,
}

impl ParticleLayer {
    pub fn new(mode: LiveWallpaperMode, reduced: bool) -> Self {
        Self { mode, reduced }
    }

    pub fn sync(&mut self, mode: LiveWallpaperMode, reduced: bool, cx: &mut gpui::Context<Self>) {
        if self.mode != mode || self.reduced != reduced {
            self.mode = mode;
            self.reduced = reduced;
            cx.notify();
        }
    }
}

impl gpui::Render for ParticleLayer {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        if self.mode == LiveWallpaperMode::Off {
            return div().into_any_element();
        }
        particles_canvas(self.mode, self.reduced)
    }
}

fn particles_canvas(mode: LiveWallpaperMode, reduced: bool) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 1.0 || h < 1.0 {
                return;
            }
            let now = Instant::now();
            let active = window.is_window_active();
            STATE.with(|cell| {
                let mut state = cell.borrow_mut();
                if state.mode != mode || state.particles.is_empty() {
                    state.reseed(mode, now);
                }
                // Zero-GPU-load gaming pause: when unfocused/minimized or reduced_motion,
                // do not advance simulation and do not schedule another animation frame.
                if active && !reduced {
                    let dt = now.duration_since(state.last_tick).as_secs_f32().clamp(0.0, 0.05);
                    state.last_tick = now;
                    if dt > 0.0 {
                        state.step(dt);
                    }
                } else {
                    state.last_tick = now;
                }
                match state.mode {
                    LiveWallpaperMode::RezeDusk => paint_reze_dusk(&state.particles, bounds, w, h, window),
                    LiveWallpaperMode::RezeSnow => paint_reze_snow(&state.particles, bounds, w, h, window),
                    LiveWallpaperMode::Rain => paint_rain(&state.particles, bounds, w, h, window),
                    LiveWallpaperMode::Fireflies => paint_fireflies(&state.particles, state.time, bounds, w, h, window),
                    LiveWallpaperMode::Starfall => paint_starfall(&state.particles, state.time, bounds, w, h, window),
                    LiveWallpaperMode::Butterflies => paint_butterflies(&state.particles, state.time, bounds, w, h, window),
                    LiveWallpaperMode::Off => {}
                }
            });
            if active && !reduced {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
    .into_any_element()
}

pub fn particles(prefs: &LocalPrefs, _window: &Window) -> Option<AnyElement> {
    let mode = prefs.live_wallpaper;
    if mode == LiveWallpaperMode::Off {
        return None;
    }
    let reduced = prefs.reduced_motion || crate::ui::settings::effects::reduced_motion();
    Some(particles_canvas(mode, reduced))
}

fn paint_circle(cx: f32, cy: f32, r: f32, color: Hsla, window: &mut Window) {
    let quad_bounds = Bounds::new(point(px(cx - r), px(cy - r)), size(px(r * 2.0), px(r * 2.0)));
    window.paint_quad(fill(quad_bounds, color).corner_radii(Corners::all(px(r))));
}

fn paint_reze_dusk(particles: &[Particle], bounds: Bounds<gpui::Pixels>, w: f32, h: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let cx = ox + p.x * w;
        let cy = oy + p.y * h;
        let r = p.size * (0.62 + 0.52 * p.depth);
        let squash = p.phase.cos().abs() * 0.72 + 0.28;
        let (sin_r, cos_r) = p.rot.sin_cos();
        let alpha = (0.30 + p.depth * 0.42).clamp(0.28, 0.74);
        let color = color_with_alpha(REZE_DUSK_COLORS[p.color_idx % REZE_DUSK_COLORS.len()], alpha);

        let mut pb = PathBuilder::fill();
        for (idx, (px0, py0)) in MANGA_SHARD_SHAPE.iter().enumerate() {
            let lx = px0 * r * squash;
            let ly = py0 * r;
            let rx = lx * cos_r - ly * sin_r;
            let ry = lx * sin_r + ly * cos_r;
            let pt = point(px(cx + rx), px(cy + ry));
            if idx == 0 {
                pb.move_to(pt);
            } else {
                pb.line_to(pt);
            }
        }
        pb.close();
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_reze_snow(particles: &[Particle], bounds: Bounds<gpui::Pixels>, w: f32, h: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let cx = ox + p.x * w;
        let cy = oy + p.y * h;
        let hex = REZE_SNOW_COLORS[p.color_idx % REZE_SNOW_COLORS.len()];
        if p.kind == 1 {
            // Soft winter bokeh layered translucent circles along left/right edges.
            let pulse = 0.72 + 0.28 * p.phase.sin();
            let base_r = p.size * (0.70 + 0.45 * p.depth);
            paint_circle(cx, cy, base_r * 1.35, color_with_alpha(hex, 0.045 * pulse), window);
            paint_circle(cx, cy, base_r * 0.92, color_with_alpha(hex, 0.085 * pulse), window);
            paint_circle(cx, cy, base_r * 0.52, color_with_alpha(hex, 0.13 * pulse), window);
        } else {
            let r = p.size * (0.55 + 0.65 * p.depth);
            let alpha = (0.24 + p.depth * 0.42).clamp(0.24, 0.68);
            paint_circle(cx, cy, r, color_with_alpha(hex, alpha), window);
        }
    }
}

fn paint_rain(particles: &[Particle], bounds: Bounds<gpui::Pixels>, w: f32, h: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let cx = ox + p.x * w;
        let cy = oy + p.y * h;
        let hex = RAIN_COLORS[p.color_idx % RAIN_COLORS.len()];
        if p.kind == 1 {
            // Occasional subtle expanding ripple near bottom (y > 0.85).
            let t = p.phase;
            if t < 0.72 {
                let norm = t / 0.72;
                let rx = p.size * (0.35 + norm * 1.45);
                let ry = rx * 0.28;
                let alpha = (1.0 - norm) * 0.24 * p.depth;
                let outer = Bounds::new(point(px(cx - rx), px(cy - ry)), size(px(rx * 2.0), px(ry * 2.0)));
                window.paint_quad(fill(outer, color_with_alpha(hex, alpha * 0.55)).corner_radii(Corners::all(px(ry))));
                let irx = rx * 0.62;
                let iry = ry * 0.62;
                let inner = Bounds::new(point(px(cx - irx), px(cy - iry)), size(px(irx * 2.0), px(iry * 2.0)));
                window.paint_quad(fill(inner, color_with_alpha(hex, alpha)).corner_radii(Corners::all(px(iry))));
            }
        } else {
            // Angled crisp violet-blue rain streak aligned with velocity.
            let vx = p.wind * w;
            let vy = p.speed * h;
            let len_v = (vx * vx + vy * vy).sqrt().max(1.0);
            let dx = vx / len_v;
            let dy = vy / len_v;
            let nx = -dy;
            let ny = dx;
            let streak_len = p.size * (0.75 + 0.55 * p.depth);
            let half_w = 0.65 + 0.35 * p.depth;
            let alpha = (0.18 + p.depth * 0.34).clamp(0.18, 0.56);
            let color = color_with_alpha(hex, alpha);

            let x0 = cx - dx * streak_len;
            let y0 = cy - dy * streak_len;
            let mut pb = PathBuilder::fill();
            pb.move_to(point(px(x0 + nx * half_w * 0.4), px(y0 + ny * half_w * 0.4)));
            pb.line_to(point(px(cx + nx * half_w), px(cy + ny * half_w)));
            pb.line_to(point(px(cx - nx * half_w), px(cy - ny * half_w)));
            pb.line_to(point(px(x0 - nx * half_w * 0.4), px(y0 - ny * half_w * 0.4)));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        }
    }
}

fn paint_fireflies(
    particles: &[Particle],
    time: f32,
    bounds: Bounds<gpui::Pixels>,
    w: f32,
    h: f32,
    window: &mut Window,
) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let cx = ox + p.x * w;
        let cy = oy + p.y * h;
        let hex = FIREFLY_COLORS[p.color_idx % FIREFLY_COLORS.len()];
        if p.kind == 1 {
            let pulse = 0.50 + 0.50 * (time * p.drift + p.phase).sin();
            let alpha = (0.08 + 0.10 * p.depth) * pulse;
            paint_circle(cx, cy, p.size * 1.4, color_with_alpha(hex, alpha * 0.45), window);
            paint_circle(cx, cy, p.size * 0.65, color_with_alpha(0xFFF8E1, alpha), window);
            continue;
        }
        let wave = (time * (0.55 + 0.35 * p.depth) + p.phase).sin() * 0.5 + 0.5;
        let pulse = 0.08 + 0.92 * wave.powf(2.6);
        let r = p.size * (0.78 + 0.48 * p.depth);

        // Soft 3-dot trailing wake opposite the direction of travel.
        let dx = p.rot.cos();
        let dy = p.rot.sin();
        for (dist, scale, a) in [(4.0f32, 0.72f32, 0.24f32), (8.0, 0.52, 0.14), (12.0, 0.36, 0.07)] {
            paint_circle(
                cx - dx * dist,
                cy - dy * dist,
                r * scale,
                color_with_alpha(hex, a * pulse * p.depth),
                window,
            );
        }

        // 4-layer warm nocturnal bioluminescent halo.
        paint_circle(cx, cy, r * 4.4, color_with_alpha(hex, 0.055 * pulse), window);
        paint_circle(cx, cy, r * 2.5, color_with_alpha(hex, 0.15 * pulse), window);
        paint_circle(cx, cy, r * 1.15, color_with_alpha(hex, 0.48 * pulse), window);
        paint_circle(cx, cy, r * 0.55, color_with_alpha(0xFFFDF0, 0.88 * pulse), window);

        // Subtle 4-point star glint near peak glow.
        if pulse > 0.72 {
            let glint = ((pulse - 0.72) / 0.28).clamp(0.0, 1.0);
            let gr = r * (1.8 + 0.9 * glint);
            let mut pb = PathBuilder::fill();
            for (idx, (sx, sy)) in STAR_DIAMOND.iter().enumerate() {
                let pt = point(px(cx + sx * gr), px(cy + sy * gr));
                if idx == 0 {
                    pb.move_to(pt);
                } else {
                    pb.line_to(pt);
                }
            }
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color_with_alpha(0xFFFDF0, 0.36 * glint));
            }
        }
    }
}

fn paint_wing(
    cx: f32,
    cy: f32,
    s: f32,
    flap: f32,
    side: f32,
    sin_r: f32,
    cos_r: f32,
    shape: &[(f32, f32)],
    scale: f32,
    color: Hsla,
    window: &mut Window,
) {
    let mut pb = PathBuilder::fill();
    for (idx, &(wx, wy)) in shape.iter().enumerate() {
        let lx = wx * side * flap * s * scale;
        let ly = wy * s * scale;
        let rx = lx * cos_r - ly * sin_r;
        let ry = lx * sin_r + ly * cos_r;
        let pt = point(px(cx + rx), px(cy + ry));
        if idx == 0 {
            pb.move_to(pt);
        } else {
            pb.line_to(pt);
        }
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn paint_butterflies(
    particles: &[Particle],
    time: f32,
    bounds: Bounds<gpui::Pixels>,
    w: f32,
    h: f32,
    window: &mut Window,
) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let cx = ox + p.x * w;
        let cy = oy + p.y * h;
        let hex = BUTTERFLY_COLORS[p.color_idx % BUTTERFLY_COLORS.len()];
        if p.kind == 1 {
            let twinkle = 0.25 + 0.75 * ((time * p.drift + p.phase).sin() * 0.5 + 0.5);
            let r = p.size * (0.75 + 0.45 * p.depth) * 1.4;
            let alpha = (0.18 + 0.37 * p.depth) * twinkle;
            let mut pb = PathBuilder::fill();
            for (idx, (sx, sy)) in STAR_DIAMOND.iter().enumerate() {
                let pt = point(px(cx + sx * r), px(cy + sy * r));
                if idx == 0 {
                    pb.move_to(pt);
                } else {
                    pb.line_to(pt);
                }
            }
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color_with_alpha(hex, alpha));
            }
            continue;
        }
        let flap = 0.24 + 0.76 * (time * p.rot_speed + p.phase).sin().abs();
        let s = p.size * (0.65 + 0.55 * p.depth);
        let (sin_r, cos_r) = p.rot.sin_cos();

        paint_circle(cx, cy, s * 1.55, color_with_alpha(hex, 0.055 * p.depth), window);

        let wing_alpha = (0.28 + 0.36 * p.depth) * (0.78 + 0.22 * flap);
        let wing_color = color_with_alpha(hex, wing_alpha);
        let shimmer_color = color_with_alpha(0xFFFFFF, 0.16 * p.depth * flap);
        for side in [-1.0f32, 1.0f32] {
            paint_wing(cx, cy, s, flap, side, sin_r, cos_r, &BUTTERFLY_HINDWING, 1.0, wing_color, window);
            paint_wing(cx, cy, s, flap, side, sin_r, cos_r, &BUTTERFLY_FOREWING, 1.0, wing_color, window);
            paint_wing(cx, cy, s, flap, side, sin_r, cos_r, &BUTTERFLY_FOREWING, 0.58, shimmer_color, window);
        }

        // Slender dark body aligned along flight heading.
        let bw = (s * 0.11).max(0.8);
        let bh = s * 0.52;
        let body_color = color_with_alpha(0x1E1B2E, 0.55 * p.depth);
        let mut pb = PathBuilder::fill();
        for (idx, &(bx, by)) in [(0.0, -bh), (bw, -bh * 0.2), (bw * 0.7, bh * 0.8), (0.0, bh), (-bw * 0.7, bh * 0.8), (-bw, -bh * 0.2)].iter().enumerate() {
            let rx = bx * cos_r - by * sin_r;
            let ry = bx * sin_r + by * cos_r;
            let pt = point(px(cx + rx), px(cy + ry));
            if idx == 0 {
                pb.move_to(pt);
            } else {
                pb.line_to(pt);
            }
        }
        pb.close();
        if let Ok(path) = pb.build() {
            window.paint_path(path, body_color);
        }
    }
}

fn paint_starfall(
    particles: &[Particle],
    time: f32,
    bounds: Bounds<gpui::Pixels>,
    w: f32,
    h: f32,
    window: &mut Window,
) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    for p in particles {
        let hex = STAR_COLORS[p.color_idx % STAR_COLORS.len()];
        if p.kind == 1 {
            // Occasional diagonal shooting star with fading comet trail.
            let active_span = 0.20;
            if p.phase < active_span {
                let t = p.phase / active_span;
                let fade = (t * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                let hx = ox + (p.x + p.wind * t) * w;
                let hy = oy + (p.y + p.speed * t) * h;
                let vx = p.wind * w;
                let vy = p.speed * h;
                let len_v = (vx * vx + vy * vy).sqrt().max(1.0);
                let dx = vx / len_v;
                let dy = vy / len_v;
                let nx = -dy;
                let ny = dx;
                let trail_len = p.size * (0.65 + 0.35 * fade);
                let tx = hx - dx * trail_len;
                let ty = hy - dy * trail_len;
                let head_w = 1.6 * p.depth;

                let mut pb = PathBuilder::fill();
                pb.move_to(point(px(hx + nx * head_w), px(hy + ny * head_w)));
                pb.line_to(point(px(hx - nx * head_w), px(hy - ny * head_w)));
                pb.line_to(point(px(tx), px(ty)));
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color_with_alpha(hex, 0.42 * fade));
                }
                paint_circle(hx, hy, 4.2 * p.depth, color_with_alpha(hex, 0.20 * fade), window);
                paint_circle(hx, hy, 1.8 * p.depth, color_with_alpha(0xFFFFFF, 0.85 * fade), window);
            }
        } else {
            // Twinkling ambient star.
            let cx = ox + p.x * w;
            let cy = oy + p.y * h;
            let twinkle = 0.25 + 0.75 * ((time * p.drift + p.phase).sin() * 0.5 + 0.5);
            let r = p.size * (0.65 + 0.50 * p.depth);
            let alpha = (0.28 + p.depth * 0.52) * twinkle;
            let mut pb = PathBuilder::fill();
            for (idx, (sx, sy)) in STAR_DIAMOND.iter().enumerate() {
                let pt = point(px(cx + sx * r * 1.45), px(cy + sy * r * 1.45));
                if idx == 0 {
                    pb.move_to(pt);
                } else {
                    pb.line_to(pt);
                }
            }
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color_with_alpha(hex, alpha));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_and_steps_all_six_modes_deterministically() {
        let cases = [
            (LiveWallpaperMode::RezeDusk, REZE_DUSK_COUNT),
            (LiveWallpaperMode::RezeSnow, REZE_SNOW_COUNT + REZE_SNOW_BOKEH_COUNT),
            (LiveWallpaperMode::Rain, RAIN_COUNT + RAIN_RIPPLE_COUNT),
            (LiveWallpaperMode::Fireflies, FIREFLY_COUNT + FIREFLY_MOTE_COUNT),
            (LiveWallpaperMode::Starfall, STAR_COUNT + SHOOTING_STAR_COUNT),
            (LiveWallpaperMode::Butterflies, BUTTERFLY_COUNT + BUTTERFLY_SPARKLE_COUNT),
        ];
        for (mode, expected_count) in cases {
            let mut state = ParticleState::new();
            state.reseed(mode, Instant::now());
            assert_eq!(state.particles.len(), expected_count);
            for p in &state.particles {
                assert!((0.0..=1.0).contains(&p.x));
                assert!((0.0..=1.0).contains(&p.y));
                assert!((0.40..=1.0).contains(&p.depth));
            }
            for _ in 0..300 {
                state.step(1.0 / 60.0);
                for p in &state.particles {
                    assert!((-0.05..=1.05).contains(&p.x), "x out of bounds for {mode:?}: {}", p.x);
                    assert!((-0.05..=1.05).contains(&p.y), "y out of bounds for {mode:?}: {}", p.y);
                }
            }
        }
    }

    #[test]
    fn reze_snow_bokeh_stays_in_side_edges() {
        let particles = seed_particles(LiveWallpaperMode::RezeSnow);
        let bokeh: Vec<_> = particles.iter().filter(|p| p.kind == 1).collect();
        assert_eq!(bokeh.len(), REZE_SNOW_BOKEH_COUNT);
        for p in bokeh {
            assert!(p.x < 0.22 || p.x > 0.78, "bokeh x should be on side edge, got {}", p.x);
        }
    }

    #[test]
    fn compute_palette_produces_vibrant_accent_and_six_ascending_dark_surfaces() {
        let pixels = vec![(190, 90, 240); 64];
        let (accent, surfaces) = compute_palette_from_rgb(&pixels);
        assert_ne!(accent, 0);
        let lums: Vec<f32> = surfaces
            .iter()
            .map(|&c| rgb_to_hsl(((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8).2)
            .collect();
        for w in lums.windows(2) {
            assert!(w[1] > w[0], "surfaces must increase in luminance: {lums:?}");
        }
        assert!(lums[0] < 0.12 && lums[5] < 0.35);

        // Monochrome image falls back to default vibrant purple accent.
        let (fallback, _) = compute_palette_from_rgb(&[(30, 30, 30); 16]);
        assert_eq!(fallback, FALLBACK_ACCENT);
    }

    #[test]
    fn extract_and_apply_palette_ignores_missing_path() {
        extract_and_apply_palette("");
        extract_and_apply_palette("Z:/definitely/does/not/exist/wallpaper.jpg");
    }

    #[test]
    fn cover_size_downscales_4k_and_never_upscales_small() {
        assert_eq!(compute_cover_size(3840, 2160, 1920, 1080), (1920, 1080, 1920, 1080));
        // Ultrawide source covers 1920x1080 height and center-crops extra horizontal bleed.
        assert_eq!(compute_cover_size(3840, 1600, 1920, 1080), (2592, 1080, 1920, 1080));
        // Portrait source covers 1920x1080 width and center-crops extra vertical bleed.
        assert_eq!(compute_cover_size(2160, 3840, 1920, 1080), (1920, 3413, 1920, 1080));
        // Small source is never upscaled.
        assert_eq!(compute_cover_size(800, 600, 1920, 1080), (800, 600, 800, 600));
        assert_eq!(bucket_target_size(1920.0, 1080.0, 1.0), (1920, 1152));
    }

    #[test]
    fn downscale_to_bgra_swaps_red_and_blue() {
        let tmp = std::env::temp_dir().join(format!("aether_wp_bgra_test_{}.png", std::process::id()));
        let img = image::RgbaImage::from_pixel(128, 128, image::Rgba([200, 100, 50, 255]));
        img.save(&tmp).expect("save temp wallpaper");

        let (bgra, disk_path) = downscale_cover_bgra(&tmp, 64, 64, false).expect("downscale");
        assert_eq!(disk_path, None);
        assert_eq!((bgra.width(), bgra.height()), (64, 64));
        assert_eq!(bgra.get_pixel(32, 32).0, [50, 100, 200, 255]);

        let _ = std::fs::remove_file(&tmp);
    }
}
