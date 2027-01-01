use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::blocks::{desc_text, eid, title_text, tr, update_local};
use crate::state::Prefs;
use crate::host::SettingsHost;
use phoenix_backend::backend::Backend;
use phoenix_backend::types::local_prefs::{AetherMotionSpeed, AetherMotionStyle, BoborThemePreset, LiveWallpaperMode, LocalPrefs};

static ON_BOBOR_CHANGE: parking_lot::Mutex<Option<std::sync::Arc<dyn Fn(&LocalPrefs) + Send + Sync>>> = parking_lot::Mutex::new(None);
static REZE_PRESET_PATH: parking_lot::Mutex<Option<std::sync::Arc<dyn Fn(bool) -> Option<String> + Send + Sync>>> = parking_lot::Mutex::new(None);

pub fn set_bobor_sync_hook(f: impl Fn(&LocalPrefs) + Send + Sync + 'static) {
    *ON_BOBOR_CHANGE.lock() = Some(std::sync::Arc::new(f));
}

pub fn set_reze_preset_hook(f: impl Fn(bool) -> Option<String> + Send + Sync + 'static) {
    *REZE_PRESET_PATH.lock() = Some(std::sync::Arc::new(f));
}

fn resolve_reze_preset(left: bool) -> Option<String> {
    if let Some(f) = REZE_PRESET_PATH.lock().clone()
        && let Some(path) = f(left)
    {
        return Some(path);
    }
    let filename = if left { "reze-left.jpg" } else { "reze-center.jpg" };
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("crates/phoenix-app/assets/wallpapers").join(filename));
        candidates.push(dir.join("assets/wallpapers").join(filename));
    }
    candidates.push(std::path::PathBuf::from("crates/phoenix-app/assets/wallpapers").join(filename));
    candidates.push(std::path::PathBuf::from("assets/wallpapers").join(filename));
    candidates.into_iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

pub(crate) fn notify_bobor_change(prefs: &LocalPrefs) {
    if let Some(f) = ON_BOBOR_CHANGE.lock().clone() {
        f(prefs);
    }
}

fn update_bobor<H: SettingsHost>(app: &mut H, f: impl FnOnce(&mut LocalPrefs), cx: &mut Context<H>) {
    update_local(app, f, cx);
    let snapshot = app.prefs().local.clone();
    notify_bobor_change(&snapshot);
    cx.notify();
}

pub const LOCAL_THEME: &str = "theme-local";

pub const LOCAL_CLIENT_THEME: &str = "client-theme-local";

pub fn client_source(prefs: &Prefs) -> Option<phoenix_theme::client_theme::Source> {
    use phoenix_theme::client_theme::{Source, by_id};
    let preset = |id: u64| u32::try_from(id).ok().and_then(by_id).map(Source::Preset);
    match prefs.local.ui.get(LOCAL_CLIENT_THEME) {
        Some(0) => None,
        Some(v) => preset(v - 1),
        None => match &prefs.synced.custom_theme {
            Some(t) => Some(Source::Custom(t.clone())),
            None => preset(*prefs.synced.proto.get("client-theme")?),
        },
    }
}

pub fn client_preset(prefs: &Prefs) -> Option<&'static phoenix_theme::client_theme::Preset> {
    match client_source(prefs)? {
        phoenix_theme::client_theme::Source::Preset(p) => Some(p),
        phoenix_theme::client_theme::Source::Custom(_) => None,
    }
}

pub fn effective_theme(prefs: &Prefs, os_dark: bool) -> phoenix_theme::AppTheme {
    if let Some(p) = client_preset(prefs) {
        return if p.light { phoenix_theme::AppTheme::Light } else { phoenix_theme::AppTheme::Dark };
    }
    let local = prefs.local.ui.get(LOCAL_THEME).and_then(|i| phoenix_theme::AppTheme::ALL.get(*i as usize)).copied();
    let base = match local {
        Some(t) if !prefs.local.flag("theme-devices", true) => t,
        _ => prefs.synced.theme,
    };
    if !prefs.local.flag("theme-sync", false) {
        return base;
    }
    match (os_dark, base) {
        (false, _) => phoenix_theme::AppTheme::Light,
        (true, phoenix_theme::AppTheme::Light) => phoenix_theme::AppTheme::Dark,
        (true, t) => t,
    }
}

pub const LIMITED_THEME_END_ALL: i64 = 1_797_184_800_000;
pub const LIMITED_THEME_END_NITRO: i64 = 1_803_146_400_000;

#[derive(Debug, PartialEq, Eq)]
pub enum TimeLeft {
    Days(i64),
    Hours(i64),
    UnderHour,
}

pub fn limited_time_left(now_ms: i64, end_ms: i64) -> Option<TimeLeft> {
    let secs = (end_ms - now_ms) / 1000;
    if secs <= 0 {
        return None;
    }
    let (mut d, mut h, mut m, sec) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60, secs % 60);
    if sec > 0 {
        m += 1;
    }
    if m == 60 {
        h += 1;
        m = 0;
    }
    if h == 24 {
        d += 1;
        h = 0;
    }
    Some(if d > 0 {
        TimeLeft::Days(d + i64::from(h > 0))
    } else if h > 0 {
        let h = h + i64::from(m > 45);
        if h > 11 { TimeLeft::Days(1) } else { TimeLeft::Hours(h) }
    } else if m > 45 {
        TimeLeft::Hours(1)
    } else {
        TimeLeft::UnderHour
    })
}

pub fn time_left_label(t: TimeLeft) -> SharedString {
    match t {
        TimeLeft::Days(n) => phoenix_i18n::t!("sp.ap.limited_left", n = n),
        TimeLeft::Hours(n) => phoenix_i18n::t!("sp.ap.limited_left_h", n = n),
        TimeLeft::UnderHour => phoenix_i18n::t!("sp.ap.limited_left_m"),
    }
}

pub fn nitro_app_icon<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .child(div().flex().flex_col().gap(z(4.)).child(controls::section_title(tr("sp.ap.app_icon"))).child(desc_text(tr("sp.ap.app_icon_d"))))
                .child(controls::button(eid("icon-preview"), tr("sp.ap.icon_preview"), BtnKind::Secondary)),
        )
        .child(div().pt(z(20.)).flex().flex_wrap().gap(z(8.)).children(crate::art::app_icons().into_iter().enumerate().map(|(i, u)| app_icon_tile(i, u))))
        .child(div().pt(z(30.)).child(title_text(tr("sp.ap.limited_icon"))))
        .child(div().pt(z(72.)).child(app_icon_tile(99, crate::art::limited_app_icon())))
        .into_any_element()
}

fn app_icon_tile(i: usize, url: String) -> gpui::Stateful<Div> {
    div()
        .id(eid(format!("nitro-icon-{i}")))
        .size(z(48.))
        .rounded(z(8.))
        .overflow_hidden()
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: c(tok(idx::INTERACTIVE_TEXT_DEFAULT)),
            offset: gpui::point(gpui::px(0.), gpui::px(0.)),
            blur_radius: gpui::px(2.),
            spread_radius: gpui::px(0.),
            inset: false,
        }])
        .child(gpui::img(SharedString::from(url)).size_full().rounded(z(8.)))
}

pub fn theme_banner<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    div()
        .mt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .min_h(z(104.))
        .flex()
        .items_center()
        .gap(z(16.))
        .py(z(16.))
        .px(z(25.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(gpui::img(SharedString::from(crate::art::theme_banner())).w(z(117.)).h(z(69.)).flex_none())
        .child(
            div()
                .w(z(378.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(tr("sp.ap.banner")))
                .child(desc_text(tr("sp.ap.banner_d")).text_color(c(tok(idx::TEXT_DEFAULT)))),
        )
        .child(controls::button(eid("theme-banner-try"), tr("sp.ap.banner_try"), BtnKind::Primary))
        .into_any_element()
}

pub fn limited_theme<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let selected = client_preset(app.prefs()).is_some_and(|p| p.id == phoenix_theme::client_theme::VICE_CITY.id);
    let end = if app.backend().premium_tier2() { LIMITED_THEME_END_NITRO } else { LIMITED_THEME_END_ALL };
    let left = limited_time_left(chrono::Utc::now().timestamp_millis(), end).map(time_left_label);
    div()
        .mt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(title_text(tr("sp.ap.limited")).font_weight(FontWeight::SEMIBOLD))
                .children(left.map(|left| {
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .px(z(8.))
                        .h(z(16.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(gpui::svg().path(phoenix_theme::icons::path("picker/clock")).size(z(12.)).text_color(c(tok(idx::TEXT_DEFAULT))))
                        .child(left)
                })),
        )
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child({
                    let (note, more) = (tr("sp.ap.limited_d"), tr("sp.ap.limited_more"));
                    let start = note.len() + 1;
                    let text = format!("{note} {more}");
                    let end = text.len();
                    gpui::StyledText::new(text).with_highlights([(start..end, gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })])
                }),
        )
        .child(
            div().pt(z(20.)).child(
                div()
                    .id("theme-vice-city")
                    .relative()
                    .size(z(48.))
                    .rounded(z(8.))
                    .cursor_pointer()
                    .bg(gpui::linear_gradient(135., gpui::linear_color_stop(gpui::rgb(0x4645ff), 0.), gpui::linear_color_stop(gpui::rgb(0xf89a03), 1.)))
                    .child(
                        div()
                            .size_full()
                            .rounded(z(8.))
                            .bg(gpui::linear_gradient(135., gpui::linear_color_stop(gpui::rgba(0xaf01f380), 0.33), gpui::linear_color_stop(gpui::rgba(0xff669880), 0.67)))
                            .child(div().size_full().rounded(z(8.)).bg(gpui::rgba(0x00000033))),
                    )
                    .when(selected, |d| d.child(selected_ring()))
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(|a, _, _, cx| {
                        update_bobor(a, |p| {
                            p.ui.insert(LOCAL_CLIENT_THEME.into(), u64::from(phoenix_theme::client_theme::VICE_CITY.id) + 1);
                            p.bobor.theme_preset = BoborThemePreset::Classic;
                        }, cx)
                    })),
            ),
        )
        .into_any_element()
}

pub fn theme_title<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    let title = tr("sp.ap.t1");
    let hid = phoenix_ui_kit::tag::id_for(|| format!("heading-{}", phoenix_ui_kit::tag::slug(&title)));
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(z(phoenix_theme::space::lg() - 9.))
        .child(div().node_opt("heading", hid).text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(title))
        .child(controls::button(eid("theme-preview"), tr("sp.ap.theme_preview"), BtnKind::Secondary))
        .into_any_element()
}

const THEME_SWATCHES: [(f32, u32, f32, u32, f32); 22] = [
    (180., 0xa7d9cd, 0.06, 0xcde3b0, 0.93),
    (180., 0xf9d796, 0.31, 0xf6c0a8, 0.67),
    (149., 0x99bbce, 0.06, 0xbcbcdb, 0.26),
    (38., 0xf7d3d7, 0.04, 0xd1eccf, 0.69),
    (154., 0xcd9cb7, 0.09, 0xd1c89a, 0.76),
    (180., 0xf9d3da, 0.09, 0xd6dffd, 0.94),
    (180., 0xd0defb, 0.07, 0xe6eecf, 0.96),
    (39., 0xf3ece7, 0.13, 0xefeacf, 0.52),
    (180., 0x48288c, 0.28, 0xdb7f4b, 0.71),
    (180., 0x0eb5bf, 0.04, 0xa308a7, 0.40),
    (180., 0x142215, 0.11, 0xa98e4b, 0.84),
    (180., 0x950909, 0.16, 0x000000, 0.72),
    (180., 0x5348ca, 0.11, 0x140730, 0.62),
    (180., 0x895240, 0.15, 0x8f4343, 0.75),
    (180., 0x665069, 0.13, 0x91a3d1, 0.86),
    (180., 0x647962, 0.02, 0x6a8482, 0.96),
    (180., 0x3a7ca1, 0.06, 0x58579a, 0.26),
    (180., 0x01a89e, 0.00, 0xb43898, 1.00),
    (180., 0xaf1a6c, 0.19, 0xe7a525, 0.81),
    (180., 0x062053, 0.10, 0x13929a, 0.48),
    (180., 0x857664, 0.14, 0x5b4421, 0.60),
    (180., 0x2c3fe7, 0.11, 0x261d83, 0.65),
];

fn selected_ring() -> gpui::Div {
    div().absolute().top(z(-2.)).left(z(-2.)).size(z(52.)).child(div().size_full().rounded(z(8.)).border(z(4.)).border_color(c(tok(idx::BRAND_500)))).child(
        div()
            .absolute()
            .top(z(-4.))
            .right(z(-4.))
            .size(z(20.))
            .rounded_full()
            .bg(c(tok(idx::BRAND_500)))
            .flex()
            .items_center()
            .justify_center()
            .child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(14.)).text_color(gpui::white())),
    )
}

pub fn nitro_themes<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let current = client_preset(app.prefs()).map(|p| p.id);
    let tile = |i: usize, (ang, a, pa, b, pb): (f32, u32, f32, u32, f32)| {
        let preset = phoenix_theme::client_theme::PRESETS.get(i).map(|p| p.id);
        let selected = preset.is_some() && preset == current;
        let face = div().size_full().rounded(z(8.)).bg(gpui::linear_gradient(
            ang,
            gpui::linear_color_stop(gpui::rgb(a), pa),
            gpui::linear_color_stop(gpui::rgb(b), pb),
        ));
        div()
            .id(eid(format!("nitro-theme-{i}")))
            .relative()
            .flex_none()
            .size(z(48.))
            .cursor_pointer()
            .child(face)
            .when(selected, |d| d.child(selected_ring()))
            .hover(|s| s.opacity(0.9))
            .when_some(preset, |d, id| {
                d.on_click(cx.listener(move |a, _, _, cx| {
                    update_bobor(a, |p| {
                        p.ui.insert(LOCAL_CLIENT_THEME.into(), u64::from(id) + 1);
                        p.bobor.theme_preset = BoborThemePreset::Classic;
                    }, cx)
                }))
            })
    };
    let custom = div()
        .id("nitro-theme-custom")
        .relative()
        .flex_none()
        .size(z(48.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_STRONG)))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::svg().path(phoenix_theme::icons::path("palette")).size(z(24.)).text_color(c(tok(idx::ICON_STRONG))))
        .child(
            div()
                .absolute()
                .top(z(-8.))
                .left(z(-12.))
                .w(z(72.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(z(8.))
                        .rounded_full()
                        .bg(c(tok(idx::BACKGROUND_BRAND)))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(tr("sp.ap.new")),
                ),
        );
    div()
        .flex()
        .flex_col()
        .pt(z(phoenix_theme::space::md() + phoenix_theme::space::xs()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(title_text(tr("sp.ap.color_themes")).font_weight(FontWeight::SEMIBOLD))
                .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG)))),
        )
        .child(desc_text(tr("sp.ap.color_themes_d")))
        .child(
            div()
                .pt(z(24.))
                .flex()
                .flex_wrap()
                .gap(z(8.))
                .child(custom)
                .children(THEME_SWATCHES.iter().enumerate().map(|(i, s)| tile(i, *s))),
        )
        .into_any_element()
}

pub fn live_wallpaper<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let mode = app.prefs().local.live_wallpaper;
    let img_path = app.prefs().local.wallpaper_image.clone();
    let opacity_pct = (app.prefs().local.wallpaper_opacity.clamp(0.10, 1.00) * 100.0).round() as i32;
    let panel_opacity_pct = (app.prefs().local.bobor.panel_opacity.clamp(0.20, 0.95) * 100.0).round() as i32;
    let adaptive_on = app.prefs().local.bobor.adaptive_wallpaper_theme;
    let path_label: SharedString = img_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| SharedString::from(s.to_owned()))
        .unwrap_or_else(|| SharedString::from(phoenix_i18n::tr("No image selected", "Картинка не выбрана")));

    let mode_buttons = LiveWallpaperMode::ALL.into_iter().map(|m| {
        let label = match m {
            LiveWallpaperMode::Off => "Off",
            LiveWallpaperMode::RezeDusk => "Dusk Glow",
            LiveWallpaperMode::RezeSnow => "Snowfall",
            LiveWallpaperMode::Rain => "Rain",
            LiveWallpaperMode::Fireflies => "Fireflies",
            LiveWallpaperMode::Starfall => "Starfall",
            LiveWallpaperMode::Butterflies => phoenix_i18n::tr("Butterflies", "Бабочки"),
        };
        let kind = if m == mode { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button(eid(format!("wallpaper-mode-{}", m.as_str())), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| p.live_wallpaper = m, cx);
        }))
    });

    let pick_btn = controls::button(eid("wallpaper-pick-image"), phoenix_i18n::tr("Choose file", "Выбрать файл"), BtnKind::Secondary).on_click(cx.listener(|_, _, _, cx| {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(p) = paths.pop()
                && phoenix_backend::file_types::accepts(&p, &phoenix_backend::file_types::IMAGES)
            {
                let path_str = p.to_string_lossy().into_owned();
                let _ = this.update(cx, |a, cx| {
                    update_bobor(a, |prefs| prefs.wallpaper_image = Some(path_str), cx);
                });
            }
        })
        .detach();
    }));

    let reze_left_btn = resolve_reze_preset(true).map(|path| {
        controls::button(eid("wallpaper-reze-left"), phoenix_i18n::tr("Preset 1", "Пресет 1"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
            let p_str = path.clone();
            update_bobor(a, |p| {
                p.wallpaper_image = Some(p_str);
                if p.live_wallpaper == LiveWallpaperMode::Off {
                    p.live_wallpaper = LiveWallpaperMode::RezeDusk;
                }
            }, cx);
        }))
    });

    let reze_center_btn = resolve_reze_preset(false).map(|path| {
        controls::button(eid("wallpaper-reze-center"), phoenix_i18n::tr("Preset 2", "Пресет 2"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
            let p_str = path.clone();
            update_bobor(a, |p| {
                p.wallpaper_image = Some(p_str);
                if p.live_wallpaper == LiveWallpaperMode::Off {
                    p.live_wallpaper = LiveWallpaperMode::RezeDusk;
                }
            }, cx);
        }))
    });

    let clear_btn = img_path.as_ref().map(|_| {
        controls::button(eid("wallpaper-clear-image"), phoenix_i18n::tr("Clear", "Очистить"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
            update_bobor(a, |p| p.wallpaper_image = None, cx);
        }))
    });

    let dec_btn = controls::button(eid("wallpaper-opacity-dec"), "-", BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| {
            p.wallpaper_opacity = (((p.wallpaper_opacity - 0.05) * 100.0).round() / 100.0).clamp(0.10, 1.00);
        }, cx);
    }));
    let inc_btn = controls::button(eid("wallpaper-opacity-inc"), "+", BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| {
            p.wallpaper_opacity = (((p.wallpaper_opacity + 0.05) * 100.0).round() / 100.0).clamp(0.10, 1.00);
        }, cx);
    }));

    let panel_dec_btn = controls::button(eid("panel-opacity-dec"), "-", BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| {
            p.bobor.panel_opacity = (((p.bobor.panel_opacity - 0.05) * 100.0).round() / 100.0).clamp(0.20, 0.95);
        }, cx);
    }));
    let panel_inc_btn = controls::button(eid("panel-opacity-inc"), "+", BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| {
            p.bobor.panel_opacity = (((p.bobor.panel_opacity + 0.05) * 100.0).round() / 100.0).clamp(0.20, 0.95);
        }, cx);
    }));

    div()
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(controls::section_title(phoenix_i18n::tr("Live Wallpapers & Background", "Живые обои и фон")))
                .child(desc_text(SharedString::from(phoenix_i18n::tr("Ambient 60 FPS GPU particles, background art, and panel translucency.", "Атмосферные 60 FPS GPU-частицы, фоновый арт и прозрачность панелей.")))),
        )
        .child(div().flex().flex_wrap().items_center().gap(z(8.)).children(mode_buttons))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(8.))
                .pt(z(4.))
                .child(title_text(SharedString::from(phoenix_i18n::tr("Background Image", "Фоновая картинка"))))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(z(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(z(180.))
                                .px(z(12.))
                                .py(z(8.))
                                .rounded(z(8.))
                                .border_1()
                                .border_color(c(tok(idx::BORDER_SUBTLE)))
                                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                                .text_size(z(13.))
                                .text_color(c(tok(if img_path.is_some() { idx::TEXT_DEFAULT } else { idx::TEXT_MUTED })))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(path_label),
                        )
                        .child(pick_btn)
                        .children(reze_left_btn)
                        .children(reze_center_btn)
                        .children(clear_btn),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(z(12.))
                .pt(z(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(z(2.))
                        .child(title_text(SharedString::from(format!("{}: {opacity_pct}%", phoenix_i18n::tr("Background Opacity", "Яркость картинки")))))
                        .child(desc_text(SharedString::from(phoenix_i18n::tr("How clearly the background image shows behind the UI (10%–100%)", "Насколько ярко видна сама картинка за интерфейсом (10%–100%)")))),
                )
                .child(div().flex().items_center().gap(z(8.)).child(dec_btn).child(inc_btn)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(z(12.))
                .pt(z(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(z(2.))
                        .child(title_text(SharedString::from(format!("{}: {panel_opacity_pct}%", phoenix_i18n::tr("Panel Opacity", "Прозрачность панелей")))))
                        .child(desc_text(SharedString::from(phoenix_i18n::tr("Makes chat, channel, and member panels translucent on any theme (20%–95%)", "Делает панели чата, каналов и участников прозрачными на любой теме (20%–95%)")))),
                )
                .child(div().flex().items_center().gap(z(8.)).child(panel_dec_btn).child(panel_inc_btn)),
        )
        .child(
            div()
                .id(eid("wallpaper-sw-adaptive-theme"))
                .flex()
                .items_center()
                .justify_between()
                .gap(z(12.))
                .py(z(6.))
                .cursor_pointer()
                .group(controls::SWITCH_ROW)
                .on_click(cx.listener(move |a, _, _, cx| {
                    update_bobor(a, |p| p.bobor.adaptive_wallpaper_theme = !adaptive_on, cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(z(2.))
                        .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::tr("Adaptive Theme from Wallpaper", "Адаптивная тема под цвета картинки")))
                        .child(desc_text(SharedString::from(phoenix_i18n::tr("Automatically derives UI accent colors from your chosen image.", "Автоматически подбирает акценты и оттенки интерфейса из выбранного арта.")))),
                )
                .child(controls::switch(eid("wallpaper-sw-knob-adaptive-theme"), adaptive_on)),
        )
        .into_any_element()
}

pub fn aether_page<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let local = app.prefs().local.clone();
    let b = local.bobor.clone();
    let mode = local.live_wallpaper;
    let img_path = local.wallpaper_image.clone();
    let opacity_pct = (local.wallpaper_opacity.clamp(0.10, 1.00) * 100.0).round() as i32;
    let panel_opacity_pct = (b.panel_opacity.clamp(0.20, 0.95) * 100.0).round() as i32;
    let adaptive_on = b.adaptive_wallpaper_theme;
    let game_mode_on = b.game_mode_ts3;
    let translator_on = b.translator;
    let lang_is_en = b.translate_lang.eq_ignore_ascii_case("en");
    let path_label: SharedString = img_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| std::path::Path::new(s).file_name().and_then(|n| n.to_str()).map(|n| SharedString::from(n.to_owned())))
        .or_else(|| img_path.clone().map(SharedString::from))
        .unwrap_or_else(|| SharedString::from(phoenix_i18n::tr("No background selected", "Фон не выбран")));

    let group_card = |heading: &'static str, rows: Vec<AnyElement>| -> AnyElement {
        let mut inner = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col();
        let last_idx = rows.len().saturating_sub(1);
        for (i, row) in rows.into_iter().enumerate() {
            inner = inner.child(row);
            if i < last_idx {
                inner = inner.child(div().w_full().h(z(1.)).bg(gpui::rgba(0xFFFFFF10)));
            }
        }
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(
                div()
                    .px(z(6.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(heading),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .px(z(16.))
                    .py(z(6.))
                    .rounded(z(16.))
                    .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                    .border_1()
                    .border_color(gpui::rgba(0xFFFFFF18))
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0., 0., 0., 0.16),
                        offset: gpui::point(z(0.), z(4.)),
                        blur_radius: z(14.),
                        spread_radius: z(0.),
                        inset: false,
                    }])
                    .child(inner),
            )
            .into_any_element()
    };

    let risk_note = || {
        phoenix_i18n::tr(
            "Violates Discord ToS and may increase the risk of account restrictions.",
            "Нарушает ToS Discord и может повысить риск ограничений аккаунта.",
        )
    };

    let toggle_row = |id: &'static str,
                      label: &'static str,
                      sub: &'static str,
                      on: bool,
                      setter: fn(&mut LocalPrefs, bool),
                      cx: &mut Context<H>|
     -> AnyElement {
        div()
            .id(eid(format!("aether-sw-{id}")))
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(z(16.))
            .py(z(10.))
            .cursor_pointer()
            .group(controls::SWITCH_ROW)
            .on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| setter(p, !on), cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(2.))
                    .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(label))
                    .when(!sub.is_empty(), |d| d.child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(sub))),
            )
            .child(div().flex_none().child(controls::switch(eid(format!("aether-sw-knob-{id}")), on)))
            .into_any_element()
    };

    let risk_toggle_row = |id: &'static str,
                           label: &'static str,
                           sub: &'static str,
                           on: bool,
                           setter: fn(&mut LocalPrefs, bool),
                           cx: &mut Context<H>|
     -> AnyElement {
        div()
            .id(eid(format!("aether-sw-{id}")))
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(z(16.))
            .py(z(10.))
            .cursor_pointer()
            .group(controls::SWITCH_ROW)
            .on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| setter(p, !on), cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(2.))
                    .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(label))
                    .when(!sub.is_empty(), |d| d.child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(sub)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(5.))
                            .pt(z(2.))
                            .child(gpui::svg().path(phoenix_theme::icons::path("warning")).flex_none().size(z(12.)).text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))))
                            .child(div().flex_1().min_w_0().text_size(z(11.)).line_height(z(14.)).text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))).child(risk_note())),
                    ),
            )
            .child(div().flex_none().child(controls::switch(eid(format!("aether-sw-knob-{id}")), on)))
            .into_any_element()
    };

    let preset_buttons = [
        (BoborThemePreset::AetherSky, "aether-sky", "Aether Sky"),
        (BoborThemePreset::BoborPurple, "bobor-purple", "Aether Purple"),
        (BoborThemePreset::MidnightViolet, "midnight-violet", "Midnight Violet"),
        (BoborThemePreset::RezePlum, "reze-plum", "Dusk Plum"),
        (BoborThemePreset::AdaptivePhoto, "adaptive-photo", "Adaptive Photo"),
        (BoborThemePreset::Classic, "classic", "Classic"),
    ]
    .into_iter()
    .map(|(preset, slug, label)| {
        let kind = if b.theme_preset == preset { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button_sm(eid(format!("aether-preset-{slug}")), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| {
                p.bobor.theme_preset = preset;
                if preset != BoborThemePreset::Classic {
                    p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
                }
            }, cx);
        }))
    })
    .collect::<Vec<_>>();

    let accents: [(u32, &str); 6] = [
        (0x7CC4FA, "#7CC4FA"),
        (0xBAE6FD, "#BAE6FD"),
        (0x8B5CF6, "#8B5CF6"),
        (0xA855F7, "#A855F7"),
        (0xC084FC, "#C084FC"),
        (0xE879F9, "#E879F9"),
    ];
    let accent_swatches = accents
        .into_iter()
        .map(|(rgb, label)| {
            let selected = b.custom_accent == Some(rgb);
            div()
                .id(eid(format!("aether-accent-{rgb:06x}")))
                .flex()
                .items_center()
                .gap(z(6.))
                .px(z(10.))
                .h(z(30.))
                .rounded(z(10.))
                .cursor_pointer()
                .border_1()
                .border_color(if selected { c(tok(idx::BRAND_500)) } else { gpui::rgba(0xFFFFFF16).into() })
                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                .hover(|s| s.opacity(0.9))
                .active(|s| s.opacity(0.8))
                .on_click(cx.listener(move |a, _, _, cx| {
                    update_bobor(a, |p| p.bobor.custom_accent = Some(rgb), cx);
                }))
                .child(div().size(z(12.)).rounded_full().bg(gpui::rgb(rgb)))
                .child(div().text_size(z(12.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(label))
        })
        .collect::<Vec<_>>();
    let reset_accent = controls::button_sm(
        eid("aether-accent-reset"),
        phoenix_i18n::tr("Reset", "Сброс"),
        if b.custom_accent.is_none() { BtnKind::Primary } else { BtnKind::Secondary },
    )
    .on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.custom_accent = None, cx);
    }));

    let mode_buttons = LiveWallpaperMode::ALL.into_iter().map(|m| {
        let label = match m {
            LiveWallpaperMode::Off => "Off",
            LiveWallpaperMode::RezeDusk => "Dusk Glow",
            LiveWallpaperMode::RezeSnow => "Snowfall",
            LiveWallpaperMode::Rain => "Rain",
            LiveWallpaperMode::Fireflies => "Fireflies",
            LiveWallpaperMode::Starfall => "Starfall",
            LiveWallpaperMode::Butterflies => phoenix_i18n::tr("Butterflies", "Бабочки"),
        };
        let kind = if m == mode { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button_sm(eid(format!("aether-wp-mode-{}", m.as_str())), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| p.live_wallpaper = m, cx);
        }))
    }).collect::<Vec<_>>();

    let motion_style_buttons = AetherMotionStyle::ALL.into_iter().map(|s| {
        let label = match s {
            AetherMotionStyle::Springy => phoenix_i18n::tr("Springy", "Пружинистый"),
            AetherMotionStyle::Calm => phoenix_i18n::tr("Calm", "Спокойный"),
            AetherMotionStyle::Off => phoenix_i18n::tr("Off", "Выкл"),
        };
        let kind = if b.motion_style == s { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button_sm(eid(format!("aether-motion-style-{}", s.as_str())), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| p.bobor.motion_style = s, cx);
        }))
    }).collect::<Vec<_>>();

    let motion_speed_buttons = AetherMotionSpeed::ALL.into_iter().map(|sp| {
        let label = match sp {
            AetherMotionSpeed::Relaxed => phoenix_i18n::tr("Relaxed", "Медленно"),
            AetherMotionSpeed::Normal => phoenix_i18n::tr("Normal", "Обычная"),
            AetherMotionSpeed::Snappy => phoenix_i18n::tr("Snappy", "Быстро"),
        };
        let kind = if b.motion_speed == sp { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button_sm(eid(format!("aether-motion-speed-{}", sp.as_str())), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| p.bobor.motion_speed = sp, cx);
        }))
    }).collect::<Vec<_>>();

    let pick_btn = controls::button_sm(eid("aether-wp-pick"), phoenix_i18n::tr("Choose file", "Выбрать файл"), BtnKind::Secondary).on_click(cx.listener(|_, _, _, cx| {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await
                && let Some(p) = paths.pop()
                && phoenix_backend::file_types::accepts(&p, &phoenix_backend::file_types::IMAGES)
            {
                let path_str = p.to_string_lossy().into_owned();
                let _ = this.update(cx, |a, cx| {
                    update_bobor(a, |prefs| prefs.wallpaper_image = Some(path_str), cx);
                });
            }
        })
        .detach();
    }));
    let reze_left_btn = resolve_reze_preset(true).map(|path| {
        controls::button_sm(eid("aether-wp-reze-left"), phoenix_i18n::tr("Preset 1", "Пресет 1"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
            let p_str = path.clone();
            update_bobor(a, |p| {
                p.wallpaper_image = Some(p_str);
                if p.live_wallpaper == LiveWallpaperMode::Off {
                    p.live_wallpaper = LiveWallpaperMode::RezeDusk;
                }
            }, cx);
        }))
    });
    let reze_center_btn = resolve_reze_preset(false).map(|path| {
        controls::button_sm(eid("aether-wp-reze-center"), phoenix_i18n::tr("Preset 2", "Пресет 2"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
            let p_str = path.clone();
            update_bobor(a, |p| {
                p.wallpaper_image = Some(p_str);
                if p.live_wallpaper == LiveWallpaperMode::Off {
                    p.live_wallpaper = LiveWallpaperMode::RezeDusk;
                }
            }, cx);
        }))
    });
    let clear_btn = img_path.as_ref().map(|_| {
        controls::button_sm(eid("aether-wp-clear"), phoenix_i18n::tr("Clear", "Очистить"), BtnKind::Secondary).on_click(cx.listener(|a, _, _, cx| {
            update_bobor(a, |p| p.wallpaper_image = None, cx);
        }))
    });

    let sound_row = |key: &'static str, label: &'static str, cx: &mut Context<H>| -> AnyElement {
        let current = b.custom_sounds.get(key).cloned();
        let display: SharedString = current
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()))
            .map(|n| SharedString::from(n.to_owned()))
            .or_else(|| current.clone().map(SharedString::from))
            .unwrap_or_else(|| SharedString::from(phoenix_i18n::tr("Default", "По умолчанию")));
        let pick_sound = controls::button_sm(eid(format!("aether-snd-pick-{key}")), phoenix_i18n::tr("Choose", "Выбрать"), BtnKind::Secondary).on_click(cx.listener(move |_, _, _, cx| {
            let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(mut paths))) = rx.await
                    && let Some(p) = paths.pop()
                    && phoenix_backend::file_types::accepts(&p, &["wav", "mp3", "ogg"])
                {
                    let path_str = p.to_string_lossy().into_owned();
                    let _ = this.update(cx, |a, cx| {
                        update_bobor(a, |prefs| {
                            prefs.bobor.custom_sounds.insert(key.to_owned(), path_str);
                        }, cx);
                    });
                }
            })
            .detach();
        }));
        let clear_sound = current.as_ref().map(|_| {
            controls::button_sm(eid(format!("aether-snd-clear-{key}")), phoenix_i18n::tr("Clear", "Очистить"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| {
                    p.bobor.custom_sounds.remove(key);
                }, cx);
            }))
        });
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(z(10.))
            .py(z(10.))
            .child(div().w(z(118.)).flex_none().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(z(10.))
                    .py(z(6.))
                    .rounded(z(8.))
                    .border_1()
                    .border_color(gpui::rgba(0xFFFFFF12))
                    .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                    .text_size(z(12.))
                    .text_color(c(tok(if current.is_some() { idx::TEXT_DEFAULT } else { idx::TEXT_MUTED })))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(display),
            )
            .child(div().flex_none().flex().items_center().gap(z(6.)).child(pick_sound).children(clear_sound))
            .into_any_element()
    };

    let stepper_row = |id: &'static str, title: String, sub: &'static str, on_dec: Box<dyn Fn(&mut LocalPrefs)>, on_inc: Box<dyn Fn(&mut LocalPrefs)>, cx: &mut Context<H>| -> AnyElement {
        let dec = controls::button_sm(eid(format!("aether-dec-{id}")), "−", BtnKind::Secondary).min_w(z(34.)).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| on_dec(p), cx);
        }));
        let inc = controls::button_sm(eid(format!("aether-inc-{id}")), "+", BtnKind::Secondary).min_w(z(34.)).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| on_inc(p), cx);
        }));
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(z(12.))
            .py(z(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(2.))
                    .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(title))
                    .child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(sub)),
            )
            .child(div().flex_none().flex().items_center().gap(z(6.)).child(dec).child(inc))
            .into_any_element()
    };

    let ru_btn = controls::button_sm(eid("aether-lang-ru"), "RU", if !lang_is_en { BtnKind::Primary } else { BtnKind::Secondary }).min_w(z(40.)).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.translate_lang = "ru".to_owned(), cx);
    }));
    let en_btn = controls::button_sm(eid("aether-lang-en"), "EN", if lang_is_en { BtnKind::Primary } else { BtnKind::Secondary }).min_w(z(40.)).on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.translate_lang = "en".to_owned(), cx);
    }));

    let perf_card = group_card(
        phoenix_i18n::tr("PERFORMANCE & GAMES", "ПРОИЗВОДИТЕЛЬНОСТЬ И ИГРЫ"),
        vec![
            toggle_row(
                "game-mode-ts3",
                phoenix_i18n::tr("TeamSpeak 3 / Game Mode", "Режим TeamSpeak 3 / Game Mode"),
                phoenix_i18n::tr("~30 ms voice latency, audio thread priority, pause animations when unfocused", "Задержка голоса ~30 мс, приоритет аудио-потоков, пауза анимаций вне фокуса"),
                game_mode_on,
                |p, v| p.bobor.game_mode_ts3 = v,
                cx,
            ),
            toggle_row(
                "anti-telemetry",
                phoenix_i18n::tr("Anti-Telemetry", "Анти-телеметрия"),
                phoenix_i18n::tr("Blocks sending analytics events to Discord", "Блокирует отправку аналитики Discord"),
                b.anti_telemetry,
                |p, v| p.bobor.anti_telemetry = v,
                cx,
            ),
        ],
    );

    let theme_card = group_card(
        phoenix_i18n::tr("THEME & BACKGROUND", "ТЕМА И ФОН"),
        vec![
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Theme Preset", "Пресет темы")))
                .child(div().flex().flex_wrap().items_center().gap(z(6.)).children(preset_buttons))
                .into_any_element(),
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Accent Color", "Акцентный цвет")))
                .child(div().flex().flex_wrap().items_center().gap(z(6.)).children(accent_swatches).child(reset_accent))
                .into_any_element(),
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Live Wallpaper (60 FPS)", "Живые обои 60 FPS")))
                .child(div().flex().flex_wrap().items_center().gap(z(6.)).children(mode_buttons))
                .into_any_element(),
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Background Image", "Фоновый арт")))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(z(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(z(140.))
                                .px(z(10.))
                                .py(z(6.))
                                .rounded(z(8.))
                                .border_1()
                                .border_color(gpui::rgba(0xFFFFFF12))
                                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                                .text_size(z(12.))
                                .text_color(c(tok(if img_path.is_some() { idx::TEXT_DEFAULT } else { idx::TEXT_MUTED })))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(path_label),
                        )
                        .child(pick_btn)
                        .children(reze_left_btn)
                        .children(reze_center_btn)
                        .children(clear_btn),
                )
                .into_any_element(),
            stepper_row(
                "wp-opacity",
                format!("{}: {opacity_pct}%", phoenix_i18n::tr("Background Opacity", "Яркость картинки")),
                phoenix_i18n::tr("How clearly the background image shows behind the UI (10%–100%)", "Насколько ярко видна сама картинка за интерфейсом (10%–100%)"),
                Box::new(|p| p.wallpaper_opacity = (((p.wallpaper_opacity - 0.05) * 100.0).round() / 100.0).clamp(0.10, 1.00)),
                Box::new(|p| p.wallpaper_opacity = (((p.wallpaper_opacity + 0.05) * 100.0).round() / 100.0).clamp(0.10, 1.00)),
                cx,
            ),
            stepper_row(
                "panel-opacity",
                format!("{}: {panel_opacity_pct}%", phoenix_i18n::tr("Panel Opacity", "Прозрачность панелей")),
                phoenix_i18n::tr("Makes chat, channel, and member panels translucent on any theme (20%–95%)", "Делает панели чата, каналов и участников прозрачными на любой теме (20%–95%)"),
                Box::new(|p| p.bobor.panel_opacity = (((p.bobor.panel_opacity - 0.05) * 100.0).round() / 100.0).clamp(0.20, 0.95)),
                Box::new(|p| p.bobor.panel_opacity = (((p.bobor.panel_opacity + 0.05) * 100.0).round() / 100.0).clamp(0.20, 0.95)),
                cx,
            ),
            toggle_row("glass-panels", "Glass Panels", phoenix_i18n::tr("Enable translucent panels over background art", "Включить полупрозрачные панели поверх арта"), b.glass_panels, |p, v| p.bobor.glass_panels = v, cx),
            toggle_row("adaptive-theme", phoenix_i18n::tr("Adaptive Theme from Wallpaper", "Адаптивная тема под цвета картинки"), phoenix_i18n::tr("Automatically picks accent colors from your chosen image", "Автоматически подбирает акценты из выбранного арта"), adaptive_on, |p, v| p.bobor.adaptive_wallpaper_theme = v, cx),
            toggle_row("zen-mode", phoenix_i18n::tr("Zen Mode (Ctrl+Shift+Z)", "Zen-режим (Ctrl+Shift+Z)"), phoenix_i18n::tr("Hides sidebars to focus on chat or a stream", "Скрывает боковые панели, оставляя чат или демку на весь экран"), b.zen_mode, |p, v| p.bobor.zen_mode = v, cx),
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Animation Style", "Стиль анимаций")))
                .child(div().flex().flex_wrap().items_center().gap(z(6.)).children(motion_style_buttons))
                .into_any_element(),
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().text_size(z(14.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Animation Speed", "Скорость анимаций")))
                .child(div().flex().flex_wrap().items_center().gap(z(6.)).children(motion_speed_buttons))
                .into_any_element(),
        ],
    );

    let custom_themes_card = {
        use phoenix_backend::types::custom_themes::{self, CustomThemeEntry};

        let entries = custom_themes::cached_themes();
        let active_name = b.active_custom_theme.clone();
        let themes_dir_display = custom_themes::themes_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "themes/".to_owned());

        let open_folder_btn = controls::button_sm(
            eid("aether-themes-open-dir"),
            phoenix_i18n::tr("Open Themes Folder", "Открыть папку тем"),
            BtnKind::Secondary,
        )
        .on_click(cx.listener(|_, _, _, cx| {
            if let Some(dir) = custom_themes::ensure_themes_dir() {
                cx.open_with_system(&dir);
            }
        }));

        let reload_btn = controls::button_sm(
            eid("aether-themes-reload"),
            phoenix_i18n::tr("Reload", "Обновить"),
            BtnKind::Secondary,
        )
        .on_click(cx.listener(|a, _, _, cx| {
            let _ = custom_themes::reload_themes();
            update_bobor(a, |_| {}, cx);
        }));

        let import_btn = controls::button_sm(
            eid("aether-themes-import"),
            phoenix_i18n::tr("Import .aether-theme.toml", "Импортировать тему"),
            BtnKind::Primary,
        )
        .on_click(cx.listener(|_, _, _, cx| {
            let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: None,
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(paths))) = rx.await {
                    let mut last_valid: Option<String> = None;
                    for p in paths {
                        if let Ok(CustomThemeEntry::Valid { file_name, .. }) = custom_themes::import_theme_file(&p) {
                            last_valid = Some(file_name);
                        }
                    }
                    let _ = this.update(cx, |a, cx| {
                        update_bobor(
                            a,
                            |prefs| {
                                if let Some(name) = last_valid {
                                    prefs.bobor.active_custom_theme = Some(name);
                                }
                            },
                            cx,
                        );
                    });
                }
            })
            .detach();
        }));

        let mut rows: Vec<AnyElement> = vec![
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(z(8.))
                        .child(open_folder_btn)
                        .child(import_btn)
                        .child(reload_btn),
                )
                .child(
                    div()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(format!(
                            "{} ({themes_dir_display})",
                            phoenix_i18n::tr(
                                "Drop any .aether-theme.toml file into the window to import",
                                "Перетащи любой файл .aether-theme.toml в окно для импорта"
                            )
                        )),
                )
                .into_any_element(),
        ];

        if entries.is_empty() {
            rows.push(
                div()
                    .w_full()
                    .py(z(12.))
                    .text_size(z(13.))
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(phoenix_i18n::tr(
                        "No custom themes found yet. Place *.aether-theme.toml files in the themes folder or drag & drop one here.",
                        "Кастомных тем пока нет. Положи файлы *.aether-theme.toml в папку тем или перетащи файл прямо в окно.",
                    ))
                    .into_any_element(),
            );
        } else {
            for (idx_i, entry) in entries.into_iter().enumerate() {
                match entry {
                    CustomThemeEntry::Valid { file_name, theme, .. } => {
                        let is_on = active_name.as_deref() == Some(file_name.as_str());
                        let eff = theme.effective_palette();
                        let preview_colors: Vec<u32> = [eff.accent, eff.bg_chat, eff.surface_high, eff.border]
                            .into_iter()
                            .flatten()
                            .collect();
                        let fname_click = file_name.clone();
                        let meta_line = format!(
                            "v{} · {} · {}",
                            theme.meta.version, theme.meta.author, file_name
                        );
                        rows.push(
                            div()
                                .id(eid(format!("aether-custom-theme-{idx_i}")))
                                .w_full()
                                .min_w_0()
                                .py(z(10.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(z(14.))
                                .cursor_pointer()
                                .group(controls::SWITCH_ROW)
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    let target = fname_click.clone();
                                    update_bobor(
                                        a,
                                        |p| {
                                            if p.bobor.active_custom_theme.as_deref() == Some(target.as_str()) {
                                                p.bobor.active_custom_theme = None;
                                            } else {
                                                p.bobor.active_custom_theme = Some(target);
                                                p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
                                            }
                                        },
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(z(3.))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(z(8.))
                                                .child(
                                                    div()
                                                        .text_size(z(14.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(c(tok(idx::TEXT_STRONG)))
                                                        .child(theme.meta.name),
                                                )
                                                .when(!preview_colors.is_empty(), |d| {
                                                    d.child(
                                                        div().flex().items_center().gap(z(4.)).children(preview_colors.into_iter().map(|rgb| {
                                                            div()
                                                                .size(z(10.))
                                                                .rounded_full()
                                                                .bg(c(rgb))
                                                                .border_1()
                                                                .border_color(c(tok(idx::BORDER_SUBTLE)))
                                                        })),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(z(12.))
                                                .line_height(z(16.))
                                                .text_color(c(tok(idx::TEXT_DEFAULT)))
                                                .child(theme.meta.description),
                                        )
                                        .child(
                                            div()
                                                .text_size(z(11.))
                                                .text_color(c(tok(idx::TEXT_MUTED)))
                                                .child(meta_line),
                                        ),
                                )
                                .child(div().flex_none().child(controls::switch(eid(format!("aether-custom-theme-sw-{idx_i}")), is_on)))
                                .into_any_element(),
                        );
                    }
                    CustomThemeEntry::Invalid { file_name, error, .. } => {
                        rows.push(
                            div()
                                .id(eid(format!("aether-custom-theme-err-{idx_i}")))
                                .w_full()
                                .min_w_0()
                                .py(z(10.))
                                .flex()
                                .items_start()
                                .gap(z(10.))
                                .child(
                                    gpui::svg()
                                        .path(phoenix_theme::icons::path("warning"))
                                        .flex_none()
                                        .mt(z(2.))
                                        .size(z(16.))
                                        .text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(z(2.))
                                        .child(
                                            div()
                                                .text_size(z(13.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(c(tok(idx::TEXT_FEEDBACK_WARNING)))
                                                .child(format!(
                                                    "{file_name} ({})",
                                                    phoenix_i18n::tr("skipped", "пропущена")
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(z(12.))
                                                .line_height(z(16.))
                                                .text_color(c(tok(idx::TEXT_MUTED)))
                                                .child(error),
                                        ),
                                )
                                .into_any_element(),
                        );
                    }
                }
            }
        }

        group_card(
            phoenix_i18n::tr("CUSTOM THEMES (.AETHER-THEME.TOML)", "КАСТОМНЫЕ ТЕМЫ (.AETHER-THEME.TOML)"),
            rows,
        )
    };

    let palette_editor_card = {
        use phoenix_backend::types::custom_themes::{self, CustomPaletteConfig, CustomTheme, CustomThemeMeta};

        let pal = b.custom_palette;
        let has_any = !pal.is_empty();

        type PaletteGetter = fn(&CustomPaletteConfig) -> Option<u32>;
        type PaletteSetter = fn(&mut CustomPaletteConfig, Option<u32>);

        let slots: &[(&'static str, &'static str, &'static str, PaletteGetter, PaletteSetter, &[u32])] = &[
            (
                "accent",
                "Accent",
                "Акцент",
                |p| p.accent,
                |p, v| p.accent = v,
                &[0x8B5CF6, 0xA855F7, 0xF472B6, 0x38BDF8, 0x34D399, 0xFB7185, 0xF59E0B, 0x5865F2],
            ),
            (
                "bg-lowest",
                "App Frame",
                "Рамка окна",
                |p| p.bg_lowest,
                |p, v| p.bg_lowest = v,
                &[0x09090D, 0x0D0814, 0x0B111A, 0x070D0B, 0x140E12, 0x121218, 0x0E131F, 0x1A1B26],
            ),
            (
                "bg-lower",
                "Sidebar",
                "Боковая панель",
                |p| p.bg_lower,
                |p, v| p.bg_lower = v,
                &[0x111216, 0x140D1E, 0x101826, 0x0C1512, 0x1B1218, 0x171821, 0x131A2A, 0x1F2233],
            ),
            (
                "bg-low",
                "Panels & Cards",
                "Панели и карточки",
                |p| p.bg_low,
                |p, v| p.bg_low = v,
                &[0x18191F, 0x1A1128, 0x152033, 0x101C18, 0x241720, 0x1E202B, 0x182236, 0x24283B],
            ),
            (
                "bg-chat",
                "Chat Background",
                "Фон чата",
                |p| p.bg_chat,
                |p, v| p.bg_chat = v,
                &[0x1C1D24, 0x1E142E, 0x182438, 0x13211C, 0x261A24, 0x222430, 0x1C273D, 0x282C3E],
            ),
            (
                "surface-high",
                "Elevated Surface",
                "Карточки и поле ввода",
                |p| p.surface_high,
                |p, v| p.surface_high = v,
                &[0x252730, 0x291C3E, 0x21314A, 0x1A2E27, 0x33222F, 0x2B2E3D, 0x24334F, 0x32374D],
            ),
            (
                "surface-higher",
                "Hover / Active Surface",
                "Наведение и активные блоки",
                |p| p.surface_higher,
                |p, v| p.surface_higher = v,
                &[0x313440, 0x362552, 0x2B3F5E, 0x223B32, 0x422C3D, 0x373B4F, 0x2E4163, 0x3D435E],
            ),
            (
                "border",
                "Borders",
                "Границы",
                |p| p.border,
                |p, v| p.border = v,
                &[0x3F4354, 0x54387D, 0x3E5A82, 0x2E5446, 0x634059, 0x4C516B, 0x476491, 0x565F89],
            ),
            (
                "text-strong",
                "Primary Text",
                "Основной текст",
                |p| p.text_strong,
                |p, v| p.text_strong = v,
                &[0xFFFFFF, 0xFFF5FA, 0xF0F7FF, 0xECFDF5, 0xFEF3C7, 0xE2E8F0, 0xC0CAF5, 0xF5E0DC],
            ),
            (
                "text-default",
                "Message Text",
                "Текст сообщений",
                |p| p.text_default,
                |p, v| p.text_default = v,
                &[0xE3E5E8, 0xEBDCE6, 0xD5E4F2, 0xCFEAE0, 0xE6DFD3, 0xCBD5E1, 0xA9B1D6, 0xCDD6F4],
            ),
            (
                "text-muted",
                "Muted Text",
                "Приглушённый текст",
                |p| p.text_muted,
                |p, v| p.text_muted = v,
                &[0x949BA4, 0xA78EA1, 0x8CA5BF, 0x82A89A, 0xA89B91, 0x94A3B8, 0x787C99, 0xA6ADC8],
            ),
        ];

        let mut rows: Vec<AnyElement> = vec![
            div()
                .w_full()
                .min_w_0()
                .py(z(10.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(
                    div()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(phoenix_i18n::tr(
                            "Customize theme palette colors live inside Aether, paste any #RRGGBB hex from clipboard, or export as a .aether-theme.toml file.",
                            "Меняй палитру темы прямо в приложении, вставляй любой #RRGGBB цвет из буфера или сохрани результат в файл .aether-theme.toml.",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(z(8.))
                        .child(
                            controls::button_sm(
                                eid("aether-palette-export"),
                                phoenix_i18n::tr("Save as .aether-theme.toml", "Сохранить как .aether-theme.toml"),
                                BtnKind::Primary,
                            )
                            .on_click(cx.listener(|a, _, _, cx| {
                                let local = a.prefs().local.clone();
                                let active = local
                                    .bobor
                                    .active_custom_theme
                                    .as_deref()
                                    .and_then(custom_themes::active_theme);
                                let merged = active
                                    .as_ref()
                                    .map(|t| t.effective_palette())
                                    .unwrap_or_default()
                                    .overlay(local.bobor.custom_palette);
                                let export = CustomTheme {
                                    meta: CustomThemeMeta {
                                        name: "My Aether Palette".to_owned(),
                                        author: "User".to_owned(),
                                        description: "Exported from Aether in-app palette editor".to_owned(),
                                        version: "1.0.0".to_owned(),
                                    },
                                    accent: merged.accent.or(local.bobor.custom_accent),
                                    glass_panels: Some(local.bobor.glass_panels),
                                    panel_opacity: Some(local.bobor.panel_opacity),
                                    wallpaper: local.wallpaper_image.clone(),
                                    wallpaper_opacity: Some(local.wallpaper_opacity),
                                    gpu_effect: Some(local.live_wallpaper),
                                    palette: merged,
                                };
                                if let Ok(path) = custom_themes::export_theme_file("my-palette", &export)
                                    && let Some(fname) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned)
                                {
                                    update_bobor(
                                        a,
                                        |p| {
                                            p.bobor.active_custom_theme = Some(fname);
                                        },
                                        cx,
                                    );
                                }
                            })),
                        )
                        .when(has_any, |d| {
                            d.child(
                                controls::button_sm(
                                    eid("aether-palette-reset-all"),
                                    phoenix_i18n::tr("Reset All Colors", "Сбросить всю палитру"),
                                    BtnKind::Secondary,
                                )
                                .on_click(cx.listener(|a, _, _, cx| {
                                    update_bobor(
                                        a,
                                        |p| {
                                            p.bobor.custom_palette = CustomPaletteConfig::default();
                                        },
                                        cx,
                                    );
                                })),
                            )
                        }),
                )
                .into_any_element(),
        ];

        for &(slug, label_en, label_ru, getter, setter, swatches) in slots {
            let current = getter(&pal);
            let hex_label = current
                .map(|rgb| format!("#{:06X}", rgb & 0x00FF_FFFF))
                .unwrap_or_else(|| phoenix_i18n::tr("Auto", "Авто").to_owned());

            let swatch_els = swatches.iter().enumerate().map(|(si, &rgb)| {
                let selected = current == Some(rgb);
                div()
                    .id(eid(format!("aether-pal-{slug}-{si}")))
                    .size(z(20.))
                    .rounded(z(6.))
                    .bg(c(rgb))
                    .border_2()
                    .border_color(if selected { c(tok(idx::WHITE)) } else { c(tok(idx::BORDER_SUBTLE)) })
                    .cursor_pointer()
                    .on_click(cx.listener(move |a, _, _, cx| {
                        update_bobor(
                            a,
                            |p| {
                                setter(&mut p.bobor.custom_palette, Some(rgb));
                                p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
                            },
                            cx,
                        );
                    }))
            });

            let paste_btn = controls::button_sm(
                eid(format!("aether-pal-paste-{slug}")),
                phoenix_i18n::tr("Paste #HEX", "Вставить #HEX"),
                BtnKind::Secondary,
            )
            .on_click(cx.listener(move |a, _, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                    && let Ok(rgb) = custom_themes::parse_hex_color(&text)
                {
                    update_bobor(
                        a,
                        |p| {
                            setter(&mut p.bobor.custom_palette, Some(rgb));
                            p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
                        },
                        cx,
                    );
                }
            }));

            let reset_btn = current.map(|_| {
                controls::button_sm(
                    eid(format!("aether-pal-reset-{slug}")),
                    phoenix_i18n::tr("Reset", "Сброс"),
                    BtnKind::Secondary,
                )
                .on_click(cx.listener(move |a, _, _, cx| {
                    update_bobor(a, |p| setter(&mut p.bobor.custom_palette, None), cx);
                }))
            });

            rows.push(
                div()
                    .w_full()
                    .min_w_0()
                    .py(z(8.))
                    .flex()
                    .flex_col()
                    .gap(z(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(z(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(z(8.))
                                    .child(
                                        div()
                                            .size(z(14.))
                                            .rounded(z(4.))
                                            .bg(current.map(c).unwrap_or_else(|| c(tok(idx::BACKGROUND_SURFACE_HIGH))))
                                            .border_1()
                                            .border_color(c(tok(idx::BORDER_SUBTLE))),
                                    )
                                    .child(
                                        div()
                                            .text_size(z(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(c(tok(idx::TEXT_STRONG)))
                                            .child(phoenix_i18n::tr(label_en, label_ru)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(z(11.))
                                    .text_color(c(tok(idx::TEXT_MUTED)))
                                    .child(hex_label),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(z(6.))
                            .children(swatch_els)
                            .child(paste_btn)
                            .children(reset_btn),
                    )
                    .into_any_element(),
            );
        }

        group_card(
            phoenix_i18n::tr("PALETTE EDITOR (LIVE COLORS)", "РЕДАКТОР ПАЛИТРЫ ТЕМЫ"),
            rows,
        )
    };

    let voice_card = group_card(
        phoenix_i18n::tr("VOICE & STREAMS", "СТРИМЫ И ВОЙС"),
        vec![
            risk_toggle_row("unlock-stream", phoenix_i18n::tr("Unlock Stream Quality", "Разблокировать качество демки"), phoenix_i18n::tr("Choose 720p / 1080p / 1440p / Source and 60 FPS freely", "Свободный выбор 720p / 1080p / 2K / Source и 60 FPS"), b.unlock_stream_quality, |p, v| p.bobor.unlock_stream_quality = v, cx),
            toggle_row("voice-boost", phoenix_i18n::tr("400% Volume Boost", "Усиление громкости до 400%"), phoenix_i18n::tr("Extended per-user volume slider up to 400%", "Расширенный ползунок громкости собеседников"), b.voice_boost_400, |p, v| p.bobor.voice_boost_400 = v, cx),
            toggle_row("voice-equalizer", phoenix_i18n::tr("Call Voice Equalizer", "Эквалайзер голоса в звонке"), phoenix_i18n::tr("Compact live audio level bar (pauses when unfocused)", "Компактная полоса уровня голоса (замирает вне фокуса)"), b.voice_equalizer, |p, v| p.bobor.voice_equalizer = v, cx),
            toggle_row("speaking-overlay", phoenix_i18n::tr("Speaking Indicator", "Индикатор «Кто говорит»"), phoenix_i18n::tr("Highlights the active speaker in the voice panel", "Подсвечивает активного говорящего в панели звонка"), b.speaking_overlay, |p, v| p.bobor.speaking_overlay = v, cx),
            toggle_row("call-timer", phoenix_i18n::tr("Call Duration Timer", "Таймер длительности звонка"), phoenix_i18n::tr("Shows elapsed time for the current call", "Показывает время текущего звонка"), b.call_timer, |p, v| p.bobor.call_timer = v, cx),
            risk_toggle_row("fake-deafen", "Fake Deafen", phoenix_i18n::tr("Shows the Fake Deaf button in the voice panel (auto-mutes your mic and appears deafened while still hearing)", "Показывает кнопку Fake Deaf в панели войса (автоматически выключает микрофон и показывает оглушение, но ты продолжаешь слышать)"), b.fake_deafen, |p, v| p.bobor.fake_deafen = v, cx),
            toggle_row("voice-log", phoenix_i18n::tr("Voice Channel Log", "Лог войс-канала"), phoenix_i18n::tr("Shows a compact join/leave feed (dismissible with X)", "Показывает компактную ленту входов и выходов (скрывается крестиком)"), b.voice_log, |p, v| p.bobor.voice_log = v, cx),
        ],
    );

    let chat_card = group_card(
        phoenix_i18n::tr("CHAT & NITRO TOOLS", "ЧАТ И ФИЧИ"),
        vec![
            risk_toggle_row("fake-nitro", phoenix_i18n::tr("FakeNitro Emojis & Stickers", "FakeNitro эмодзи и стикеры"), phoenix_i18n::tr("Sends custom and animated emojis from other servers", "Отправляет кастомные и анимированные эмодзи с других серверов"), b.fake_nitro, |p, v| p.bobor.fake_nitro = v, cx),
            risk_toggle_row("long-messages", phoenix_i18n::tr("Long Messages (>2000 chars)", "Длинные сообщения (>2000 символов)"), phoenix_i18n::tr("Automatically splits long messages into parts when sending", "Автоматически разбивает длинный текст на части при отправке"), b.long_message_split, |p, v| p.bobor.long_message_split = v, cx),
            toggle_row("layout-converter", phoenix_i18n::tr("Keyboard Layout Converter (Ctrl+Shift+L)", "Конвертер раскладки (Ctrl+Shift+L)"), phoenix_i18n::tr("Fixes mistyped RU/EN keyboard text right in the composer", "Исправляет текст ghbdtn → привет прямо в поле ввода"), b.layout_converter, |p, v| p.bobor.layout_converter = v, cx),
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(z(12.))
                .py(z(10.))
                .child(
                    div()
                        .id(eid("aether-sw-translator"))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(z(2.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |a, _, _, cx| {
                            update_bobor(a, |p| p.bobor.translator = !translator_on, cx);
                        }))
                        .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::tr("Built-in Message Translator", "Встроенный переводчик сообщений")))
                        .child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::tr("Translate messages inline to your selected language", "Перевод прямо в чате на выбранный язык"))),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(z(8.))
                        .child(ru_btn)
                        .child(en_btn)
                        .child(
                            div()
                                .id(eid("aether-sw-knob-wrap-translator"))
                                .cursor_pointer()
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    update_bobor(a, |p| p.bobor.translator = !translator_on, cx);
                                }))
                                .child(controls::switch(eid("aether-sw-knob-translator"), translator_on)),
                        ),
                )
                .into_any_element(),
            toggle_row("double-click", phoenix_i18n::tr("Double-Click: Edit / Reply", "Двойной клик: править / ответить"), phoenix_i18n::tr("Edits your own messages or replies to others", "Своё сообщение редактируется, чужое — цитируется"), b.double_click_action, |p, v| p.bobor.double_click_action = v, cx),
            toggle_row("clean-links", phoenix_i18n::tr("Clean Tracking Links", "Очистка ссылок от трекеров"), phoenix_i18n::tr("Strips utm_/si=/tracking parameters when sending", "Удаляет utm_/si=/tracking-параметры при отправке"), b.clean_links, |p, v| p.bobor.clean_links = v, cx),
            toggle_row("quick-media-download", phoenix_i18n::tr("One-Click Media Download", "Скачивание медиа в 1 клик"), phoenix_i18n::tr("Adds quick save for images, videos, and avatars to Downloads/Aether", "Кнопка сохранения картинок, видео и аватаров в Загрузки/Aether"), b.quick_media_download, |p, v| p.bobor.quick_media_download = v, cx),
        ],
    );

    let privacy_card = group_card(
        phoenix_i18n::tr("PRIVACY, LOGS & PROFILES", "ПРИВАТНОСТЬ, ЛОГИ И ПРОФИЛИ"),
        vec![
            toggle_row("message-logger", phoenix_i18n::tr("Message Logger (Deleted & Edited)", "Лог удалённых и изменённых сообщений"), phoenix_i18n::tr("Keeps edited and deleted message history locally", "Сохраняет историю правок и удалённых сообщений локально"), b.message_logger, |p, v| p.bobor.message_logger = v, cx),
            toggle_row("friend-notifier", phoenix_i18n::tr("Friend Activity Notifier", "Уведомления о друзьях"), phoenix_i18n::tr("Notifies on friend removals, name changes, and avatar updates", "Сообщает об удалении из друзей, смене ника или аватара"), b.friend_notifier, |p, v| p.bobor.friend_notifier = v, cx),
            toggle_row("silent-typing", phoenix_i18n::tr("Silent Typing", "Тихий набор"), phoenix_i18n::tr("Hides the \"is typing...\" indicator", "Не отправляет индикатор «печатает...»"), b.silent_typing, |p, v| p.bobor.silent_typing = v, cx),
            toggle_row("invisible-read", phoenix_i18n::tr("Invisible Read", "Невидимое прочтение"), phoenix_i18n::tr("Disables auto-marking read when opening chats (use Mark as Read manually)", "Не отмечает чаты прочитанными автоматически (только вручную через «Отметить как прочитанным»)"), b.invisible_read, |p, v| p.bobor.invisible_read = v, cx),
            risk_toggle_row("hidden-channels", phoenix_i18n::tr("Show Hidden Channels", "Показывать скрытые каналы"), phoenix_i18n::tr("Displays restricted channels in the server sidebar (local preview only, no API requests)", "Отображает закрытые каналы в списке сервера (только локальный просмотр, без запросов в API)"), b.show_hidden_channels, |p, v| p.bobor.show_hidden_channels = v, cx),
            toggle_row("user-tags", phoenix_i18n::tr("Local User Tags", "Локальные теги к людям"), phoenix_i18n::tr("Colored labels next to usernames (visible only to you)", "Цветные ярлыки рядом с никами (видны только тебе)"), b.user_tags_enabled, |p, v| p.bobor.user_tags_enabled = v, cx),
            toggle_row("identity-history", phoenix_i18n::tr("Local Name & Avatar History", "Локальная история ников и аватарок"), phoenix_i18n::tr("Remembers previous display names in user profiles", "Запоминает старые имена в профиле пользователя"), b.name_history_enabled, |p, v| p.bobor.name_history_enabled = v, cx),
            toggle_row("quick-copy", phoenix_i18n::tr("Quick Copy", "Быстрое копирование"), phoenix_i18n::tr("Name, ID, and avatar URL in context menus", "Имя, ID и ссылка на аватар в контекстном меню"), b.quick_copy, |p, v| p.bobor.quick_copy = v, cx),
            toggle_row("account-dates", phoenix_i18n::tr("Account Creation Dates", "Даты аккаунта и входа"), phoenix_i18n::tr("Shows registration date in user profiles", "Показывает дату регистрации и входа на сервер"), b.account_dates, |p, v| p.bobor.account_dates = v, cx),
        ],
    );

    let sounds_card = group_card(
        phoenix_i18n::tr("CUSTOM SOUNDS (.WAV / .MP3 / .OGG)", "СВОИ ЗВУКИ (.WAV / .MP3 / .OGG)"),
        vec![
            sound_row("ring", phoenix_i18n::tr("Incoming Call", "Звонок"), cx),
            sound_row("voice_join", phoenix_i18n::tr("Voice Join", "Вход в войс"), cx),
            sound_row("voice_leave", phoenix_i18n::tr("Voice Leave", "Выход из войса"), cx),
        ],
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(z(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(24.))
                        .line_height(z(30.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child("Aether"),
                )
                .child(desc_text(SharedString::from(phoenix_i18n::tr("Themes, live wallpapers, TeamSpeak 3 mode, and built-in customizations.", "Темы, живые обои, режим TeamSpeak 3 и все модификации — разложены по группам.")))),
        )
        .child(perf_card)
        .child(theme_card)
        .child(custom_themes_card)
        .child(palette_editor_card)
        .child(voice_card)
        .child(chat_card)
        .child(privacy_card)
        .child(sounds_card)
        .into_any_element()
}

pub fn bobor_mods<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let b = app.prefs().local.bobor.clone();
    let game_mode_on = b.game_mode_ts3;

    let presets = [
        (BoborThemePreset::AetherSky, "aether-sky", "Aether Sky"),
        (BoborThemePreset::BoborPurple, "bobor-purple", "Aether Purple"),
        (BoborThemePreset::MidnightViolet, "midnight-violet", "Midnight Violet"),
        (BoborThemePreset::RezePlum, "reze-plum", "Dusk Plum"),
        (BoborThemePreset::AdaptivePhoto, "adaptive-photo", "Adaptive Photo"),
        (BoborThemePreset::Classic, "classic", "Classic"),
    ];
    let preset_buttons = presets.into_iter().map(|(preset, slug, label)| {
        let kind = if b.theme_preset == preset { BtnKind::Primary } else { BtnKind::Secondary };
        controls::button(eid(format!("bobor-preset-{slug}")), label, kind).on_click(cx.listener(move |a, _, _, cx| {
            update_bobor(a, |p| {
                p.bobor.theme_preset = preset;
                if preset != BoborThemePreset::Classic {
                    p.ui.insert(LOCAL_CLIENT_THEME.into(), 0);
                }
            }, cx);
        }))
    });

    let accents: [(u32, &str); 6] = [
        (0x7CC4FA, "#7CC4FA"),
        (0xBAE6FD, "#BAE6FD"),
        (0x8B5CF6, "#8B5CF6"),
        (0xA855F7, "#A855F7"),
        (0xC084FC, "#C084FC"),
        (0xE879F9, "#E879F9"),
    ];
    let accent_swatches = accents.into_iter().map(|(rgb, label)| {
        let selected = b.custom_accent == Some(rgb);
        div()
            .id(eid(format!("bobor-accent-{rgb:06x}")))
            .flex()
            .items_center()
            .gap(z(6.))
            .px(z(10.))
            .h(z(32.))
            .rounded(z(8.))
            .cursor_pointer()
            .border_1()
            .border_color(if selected { c(tok(idx::BRAND_500)) } else { c(tok(idx::BORDER_SUBTLE)) })
            .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
            .hover(|s| s.opacity(0.9))
            .on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| p.bobor.custom_accent = Some(rgb), cx);
            }))
            .child(div().size(z(14.)).rounded_full().bg(gpui::rgb(rgb)))
            .child(div().text_size(z(12.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(label))
    }).collect::<Vec<_>>();
    let reset_accent = controls::button(
        eid("bobor-accent-reset"),
        phoenix_i18n::tr("Reset", "Сброс"),
        if b.custom_accent.is_none() { BtnKind::Primary } else { BtnKind::Secondary },
    )
    .on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.custom_accent = None, cx);
    }));

    let risk_note = || {
        phoenix_i18n::tr(
            "Violates Discord ToS and may increase the risk of account restrictions.",
            "Нарушает ToS Discord и может повысить риск ограничений аккаунта.",
        )
    };

    let toggle_row = |id: &'static str,
                      label: &'static str,
                      on: bool,
                      setter: fn(&mut LocalPrefs, bool),
                      cx: &mut Context<H>|
     -> AnyElement {
        div()
            .id(eid(format!("bobor-sw-{id}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(z(12.))
            .py(z(6.))
            .cursor_pointer()
            .group(controls::SWITCH_ROW)
            .on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| setter(p, !on), cx);
            }))
            .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(label))
            .child(controls::switch(eid(format!("bobor-sw-knob-{id}")), on))
            .into_any_element()
    };

    let risk_toggle_row = |id: &'static str,
                           label: &'static str,
                           on: bool,
                           setter: fn(&mut LocalPrefs, bool),
                           cx: &mut Context<H>|
     -> AnyElement {
        div()
            .id(eid(format!("bobor-sw-{id}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(z(12.))
            .py(z(6.))
            .cursor_pointer()
            .group(controls::SWITCH_ROW)
            .on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| setter(p, !on), cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(2.))
                    .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(label))
                    .child(div().text_size(z(11.)).line_height(z(14.)).text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))).child(risk_note())),
            )
            .child(controls::switch(eid(format!("bobor-sw-knob-{id}")), on))
            .into_any_element()
    };

    let sound_row = |key: &'static str, label: &'static str, cx: &mut Context<H>| -> AnyElement {
        let current = b.custom_sounds.get(key).cloned();
        let display: SharedString = current
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()))
            .map(|n| SharedString::from(n.to_owned()))
            .or_else(|| current.clone().map(SharedString::from))
            .unwrap_or_else(|| SharedString::from(phoenix_i18n::tr("Default", "По умолчанию")));
        let pick_sound = controls::button(eid(format!("aether-sound-pick-{key}")), phoenix_i18n::tr("Choose", "Выбрать"), BtnKind::Secondary).on_click(cx.listener(move |_, _, _, cx| {
            let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(mut paths))) = rx.await
                    && let Some(p) = paths.pop()
                    && phoenix_backend::file_types::accepts(&p, &["wav", "mp3", "ogg"])
                {
                    let path_str = p.to_string_lossy().into_owned();
                    let _ = this.update(cx, |a, cx| {
                        update_bobor(a, |prefs| {
                            prefs.bobor.custom_sounds.insert(key.to_owned(), path_str);
                        }, cx);
                    });
                }
            })
            .detach();
        }));
        let clear_sound = current.as_ref().map(|_| {
            controls::button(eid(format!("aether-sound-clear-{key}")), phoenix_i18n::tr("Clear", "Очистить"), BtnKind::Secondary).on_click(cx.listener(move |a, _, _, cx| {
                update_bobor(a, |p| {
                    p.bobor.custom_sounds.remove(key);
                }, cx);
            }))
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(z(8.))
            .py(z(4.))
            .child(
                div()
                    .w(z(130.))
                    .flex_none()
                    .text_size(z(13.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(z(10.))
                    .py(z(6.))
                    .rounded(z(6.))
                    .border_1()
                    .border_color(c(tok(idx::BORDER_SUBTLE)))
                    .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                    .text_size(z(12.))
                    .text_color(c(tok(if current.is_some() { idx::TEXT_DEFAULT } else { idx::TEXT_MUTED })))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(display),
            )
            .child(pick_sound)
            .children(clear_sound)
            .into_any_element()
    };

    let translator_on = b.translator;
    let lang_is_en = b.translate_lang.eq_ignore_ascii_case("en");
    let ru_btn = controls::button(
        eid("bobor-lang-ru"),
        "RU",
        if !lang_is_en { BtnKind::Primary } else { BtnKind::Secondary },
    )
    .on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.translate_lang = "ru".to_owned(), cx);
    }));
    let en_btn = controls::button(
        eid("bobor-lang-en"),
        "EN",
        if lang_is_en { BtnKind::Primary } else { BtnKind::Secondary },
    )
    .on_click(cx.listener(|a, _, _, cx| {
        update_bobor(a, |p| p.bobor.translate_lang = "en".to_owned(), cx);
    }));

    div()
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(controls::section_title(phoenix_i18n::tr("Aether — TS3 Mode, Theme & Mods", "Aether — Режим TS3, тема и моды")))
                .child(desc_text(SharedString::from(phoenix_i18n::tr("Low-latency voice, custom presets, translucent panels, and built-in tweaks.", "Низкая задержка голоса, фиолетовые пресеты, прозрачные панели и встроенные модификации.")))),
        )
        .child(
            div()
                .id(eid("aether-sw-game-mode-ts3"))
                .flex()
                .items_center()
                .justify_between()
                .gap(z(12.))
                .p(z(12.))
                .rounded(z(10.))
                .border_1()
                .border_color(if game_mode_on { c(tok(idx::BRAND_500)) } else { c(tok(idx::BORDER_SUBTLE)) })
                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                .cursor_pointer()
                .group(controls::SWITCH_ROW)
                .on_click(cx.listener(move |a, _, _, cx| {
                    update_bobor(a, |p| p.bobor.game_mode_ts3 = !game_mode_on, cx);
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(z(2.))
                        .child(
                            div()
                                .text_size(z(15.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(tok(idx::TEXT_STRONG)))
                                .child(phoenix_i18n::tr("TeamSpeak 3 / Game Mode", "Режим TeamSpeak 3 / Game Mode")),
                        )
                        .child(desc_text(SharedString::from(phoenix_i18n::tr("~30 ms voice latency, audio thread priority, pause animations when unfocused, anti-telemetry", "Задержка голоса ~30 мс, приоритет аудио-потоков, пауза анимаций вне фокуса, анти-телеметрия")))),
                )
                .child(controls::switch(eid("aether-sw-knob-game-mode-ts3"), game_mode_on)),
        )
        .child(div().flex().flex_wrap().items_center().gap(z(8.)).children(preset_buttons))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(6.))
                .child(title_text(SharedString::from(phoenix_i18n::tr("Accent Color", "Акцентный цвет"))))
                .child(div().flex().flex_wrap().items_center().gap(z(8.)).children(accent_swatches).child(reset_accent)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(2.))
                .pt(z(4.))
                .child(toggle_row("glass-panels", phoenix_i18n::tr("Glass Panels (translucent panels over art)", "Glass Panels (прозрачные панели под арт)"), b.glass_panels, |p, v| p.bobor.glass_panels = v, cx))
                .child(risk_toggle_row("unlock-stream", phoenix_i18n::tr("Unlock Stream Quality (720p/1080p/1440p/Source & 60 FPS)", "Unlock Stream Quality (любые 720p/1080p/2K/Source и 60 FPS)"), b.unlock_stream_quality, |p, v| p.bobor.unlock_stream_quality = v, cx))
                .child(risk_toggle_row("fake-nitro", phoenix_i18n::tr("FakeNitro (emojis & stickers from other servers)", "FakeNitro (эмодзи и стикеры с других серверов)"), b.fake_nitro, |p, v| p.bobor.fake_nitro = v, cx))
                .child(risk_toggle_row("long-messages", phoenix_i18n::tr("Long Messages (>2000 chars, auto-split)", "Длинные сообщения (>2000 символов, авто-разбиение)"), b.long_message_split, |p, v| p.bobor.long_message_split = v, cx))
                .child(toggle_row("layout-converter", phoenix_i18n::tr("Layout Converter (Ctrl+Shift+L: RU↔EN)", "Конвертер раскладки (Ctrl+Shift+L: ghbdtn → привет)"), b.layout_converter, |p, v| p.bobor.layout_converter = v, cx))
                .child(toggle_row("anti-telemetry", phoenix_i18n::tr("Anti-Telemetry (block Discord analytics)", "Анти-телеметрия (блокировать аналитику Discord)"), b.anti_telemetry, |p, v| p.bobor.anti_telemetry = v, cx))
                .child(toggle_row("user-tags", phoenix_i18n::tr("Local User Tags", "Локальные теги к людям"), b.user_tags_enabled, |p, v| p.bobor.user_tags_enabled = v, cx))
                .child(toggle_row("identity-history", phoenix_i18n::tr("Local Name & Avatar History", "Локальная история ников и аватарок"), b.name_history_enabled, |p, v| p.bobor.name_history_enabled = v, cx))
                .child(toggle_row("voice-equalizer", phoenix_i18n::tr("Call Voice Equalizer", "Эквалайзер голоса в звонке"), b.voice_equalizer, |p, v| p.bobor.voice_equalizer = v, cx))
                .child(toggle_row("voice-log", phoenix_i18n::tr("Voice Channel Log", "Лог войс-канала"), b.voice_log, |p, v| p.bobor.voice_log = v, cx))
                .child(risk_toggle_row("fake-deafen", phoenix_i18n::tr("Fake Deafen (button in voice panel)", "Fake Deafen (кнопка в панели войса)"), b.fake_deafen, |p, v| p.bobor.fake_deafen = v, cx))
                .child(toggle_row("quick-media-download", phoenix_i18n::tr("One-Click Media Download", "Быстрое скачивание медиа в 1 клик"), b.quick_media_download, |p, v| p.bobor.quick_media_download = v, cx))
                .child(toggle_row("zen-mode", phoenix_i18n::tr("Zen Mode (Ctrl+Shift+Z: hide sidebars)", "Zen-режим (Ctrl+Shift+Z: скрыть боковые панели)"), b.zen_mode, |p, v| p.bobor.zen_mode = v, cx))
                .child(toggle_row("message-logger", phoenix_i18n::tr("Message Logger (deleted & edited)", "Лог удалённых и изменённых сообщений"), b.message_logger, |p, v| p.bobor.message_logger = v, cx))
                .child(toggle_row("friend-notifier", phoenix_i18n::tr("Friend Activity Notifier", "Уведомления о друзьях"), b.friend_notifier, |p, v| p.bobor.friend_notifier = v, cx))
                .child(toggle_row("silent-typing", phoenix_i18n::tr("Silent Typing (hide typing indicator)", "Тихий набор (не отправлять «печатает...»)"), b.silent_typing, |p, v| p.bobor.silent_typing = v, cx))
                .child(toggle_row("invisible-read", phoenix_i18n::tr("Invisible Read (don't auto-mark read)", "Невидимое прочтение (не отмечать автоматически)"), b.invisible_read, |p, v| p.bobor.invisible_read = v, cx))
                .child(toggle_row("double-click", phoenix_i18n::tr("Double-Click: Edit / Reply", "Двойной клик: редактировать / ответить"), b.double_click_action, |p, v| p.bobor.double_click_action = v, cx))
                .child(toggle_row("call-timer", phoenix_i18n::tr("Call Duration Timer", "Таймер длительности звонка"), b.call_timer, |p, v| p.bobor.call_timer = v, cx))
                .child(risk_toggle_row("hidden-channels", phoenix_i18n::tr("Show Hidden Channels", "Показывать скрытые каналы"), b.show_hidden_channels, |p, v| p.bobor.show_hidden_channels = v, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(z(12.))
                        .py(z(6.))
                        .child(
                            div()
                                .id(eid("bobor-sw-translator"))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(z(12.))
                                .cursor_pointer()
                                .group(controls::SWITCH_ROW)
                                .on_click(cx.listener(move |a, _, _, cx| {
                                    update_bobor(a, |p| p.bobor.translator = !translator_on, cx);
                                }))
                                .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::tr("Built-in Message Translator", "Встроенный переводчик сообщений")))
                                .child(controls::switch(eid("bobor-sw-knob-translator"), translator_on)),
                        )
                        .child(div().flex().items_center().gap(z(6.)).child(ru_btn).child(en_btn)),
                )
                .child(toggle_row("voice-boost", phoenix_i18n::tr("400% Volume Boost", "Усиление громкости до 400%"), b.voice_boost_400, |p, v| p.bobor.voice_boost_400 = v, cx))
                .child(toggle_row("speaking-overlay", phoenix_i18n::tr("Speaking Indicator", "Индикатор «Кто говорит»"), b.speaking_overlay, |p, v| p.bobor.speaking_overlay = v, cx))
                .child(toggle_row("clean-links", phoenix_i18n::tr("Clean Tracking Links", "Очистка ссылок от трекеров"), b.clean_links, |p, v| p.bobor.clean_links = v, cx))
                .child(toggle_row("quick-copy", phoenix_i18n::tr("Quick Copy (ID, avatar, name)", "Быстрое копирование (ID, аватар, имя)"), b.quick_copy, |p, v| p.bobor.quick_copy = v, cx))
                .child(toggle_row("account-dates", phoenix_i18n::tr("Account Creation Date in Profile", "Дата создания аккаунта в профиле"), b.account_dates, |p, v| p.bobor.account_dates = v, cx)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(6.))
                .pt(z(8.))
                .child(title_text(SharedString::from(phoenix_i18n::tr("Custom Sounds (.wav / .mp3 / .ogg)", "Свои звуки (.wav / .mp3 / .ogg)"))))
                .child(sound_row("ring", phoenix_i18n::tr("Incoming Call", "Звонок"), cx))
                .child(sound_row("voice_join", phoenix_i18n::tr("Voice Join", "Вход в войс"), cx))
                .child(sound_row("voice_leave", phoenix_i18n::tr("Voice Leave", "Выход из войса"), cx)),
        )
        .into_any_element()
}

#[cfg(test)]
mod limited_tests {
    use super::*;

    #[test]
    fn time_left_rounds_like_the_client_pill() {
        let h = 3_600_000;
        let now = 1_795_617_000_000;
        assert_eq!(limited_time_left(now, LIMITED_THEME_END_NITRO), Some(TimeLeft::Days(88)));
        assert_eq!(limited_time_left(now, LIMITED_THEME_END_ALL), Some(TimeLeft::Days(19)));
        assert_eq!(limited_time_left(0, 2 * 24 * h), Some(TimeLeft::Days(2)));
        assert_eq!(limited_time_left(0, 2 * 24 * h + 1000), Some(TimeLeft::Days(2)));
        assert_eq!(limited_time_left(0, 2 * 24 * h + h), Some(TimeLeft::Days(3)));
        assert_eq!(limited_time_left(0, 5 * h + 50 * 60_000), Some(TimeLeft::Hours(6)));
        assert_eq!(limited_time_left(0, 11 * h + 50 * 60_000), Some(TimeLeft::Days(1)));
        assert_eq!(limited_time_left(0, 50 * 60_000), Some(TimeLeft::Hours(1)));
        assert_eq!(limited_time_left(0, 10 * 60_000), Some(TimeLeft::UnderHour));
        assert_eq!(limited_time_left(10, 10), None);
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::*;
    use phoenix_backend::types::{local_prefs::LocalPrefs, synced::{SettingsPatch, SyncedSettings}};
    use phoenix_theme::AppTheme;
    use serde_json::json;

    #[test]
    fn local_prefs_roundtrip_and_clamp() {
        let p = LocalPrefs { font_size: 20., zoom: 125, desktop_notifications: false, ..Default::default() };
        assert_eq!(LocalPrefs::from_json(&p.to_json()), p);
        let c = LocalPrefs::from_json(&json!({"font_size": 99, "zoom": 10}));
        assert_eq!((c.font_size, c.zoom), (24., 50));
        assert_eq!(LocalPrefs::from_json(&json!(null)), LocalPrefs::default());
    }

    #[test]
    fn patches_apply() {
        let mut s = SyncedSettings::default();
        s.apply(&SettingsPatch::Theme(AppTheme::Onyx));
        s.apply(&SettingsPatch::DeveloperMode(true));
        assert_eq!(s.theme, AppTheme::Onyx);
        assert!(s.developer_mode);
    }

    #[test]
    fn device_theme_and_local_theme() {
        let mut p = Prefs::default();
        p.synced.theme = AppTheme::Onyx;
        assert_eq!(effective_theme(&p, false), AppTheme::Onyx);
        p.local.ui.insert("theme-sync".into(), 1);
        assert_eq!(effective_theme(&p, false), AppTheme::Light);
        assert_eq!(effective_theme(&p, true), AppTheme::Onyx);
        p.synced.theme = AppTheme::Light;
        assert_eq!(effective_theme(&p, true), AppTheme::Dark);
        p.local.ui.insert("theme-sync".into(), 0);
        p.local.ui.insert(LOCAL_THEME.into(), 1);
        assert_eq!(effective_theme(&p, true), AppTheme::Light);
        p.local.ui.insert("theme-devices".into(), 0);
        assert_eq!(effective_theme(&p, true), AppTheme::Ash);
    }
}
