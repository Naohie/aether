pub mod account;
pub use phoenix_settings_ui::nested;
pub use phoenix_settings_ui::sessions;
pub use phoenix_settings_ui::art;
pub use phoenix_settings_ui::authorized_apps;
pub use phoenix_settings_ui::connections;
pub use phoenix_settings_ui::billing;
use phoenix_settings_ui::boost;
use phoenix_settings_ui::games;
mod pages;
pub mod subscriptions;
pub mod synced_map;
pub mod game_draft;
pub mod widget_add;
pub mod effects;
pub use phoenix_settings_ui::emoticons;
pub(crate) mod profile_editor;
pub mod collectibles;
pub use phoenix_settings_ui::profile_activity;
pub mod profile_widgets;
pub(crate) mod view;
pub(crate) mod voice;

use gpui::{Context, actions};

use crate::app::PhoenixApp;

pub use view::render;

actions!(phoenix_settings, [OpenSettings]);

pub use crate::theme::AppTheme;
pub use phoenix_backend::types::synced::{SyncedSettings, SettingsPatch};

pub use phoenix_backend::types::local_prefs::{LocalPrefs, PROTECTED_WRITES};

pub use phoenix_settings_ui::appearance::{LOCAL_CLIENT_THEME, LOCAL_THEME, client_preset, client_source, effective_theme};

pub use phoenix_settings_ui::state::Prefs;

pub fn sync_bobor(local: &LocalPrefs) {
    use phoenix_backend::types::custom_themes;
    use phoenix_backend::types::local_prefs::BoborThemePreset;
    let preset = match local.bobor.theme_preset {
        BoborThemePreset::AetherSky => phoenix_theme::PurplePreset::AetherSky,
        BoborThemePreset::BoborPurple => phoenix_theme::PurplePreset::BoborPurple,
        BoborThemePreset::MidnightViolet => phoenix_theme::PurplePreset::MidnightViolet,
        BoborThemePreset::RezePlum => phoenix_theme::PurplePreset::RezePlum,
        BoborThemePreset::AdaptivePhoto => phoenix_theme::PurplePreset::AdaptivePhoto,
        BoborThemePreset::Classic => phoenix_theme::PurplePreset::Off,
    };
    let active_theme = local
        .bobor
        .active_custom_theme
        .as_deref()
        .and_then(custom_themes::active_theme);
    let theme_wallpaper = active_theme
        .as_ref()
        .and_then(|t| t.wallpaper.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let local_wallpaper = local.wallpaper_image.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let wallpaper_path = theme_wallpaper.or(local_wallpaper);
    let has_wallpaper = wallpaper_path.is_some();
    if let Some(path) = wallpaper_path
        && !path.starts_with("http://")
        && !path.starts_with("https://")
        && (local.bobor.adaptive_wallpaper_theme || local.bobor.theme_preset == BoborThemePreset::AdaptivePhoto)
    {
        crate::ui::live_wallpaper::extract_and_apply_palette(path);
    }
    let glass = active_theme.as_ref().and_then(|t| t.glass_panels).unwrap_or(local.bobor.glass_panels);
    let panel_opacity = active_theme.as_ref().and_then(|t| t.panel_opacity).unwrap_or(local.bobor.panel_opacity);
    let accent = local
        .bobor
        .custom_palette
        .accent
        .or(local.bobor.custom_accent)
        .or_else(|| active_theme.as_ref().and_then(|t| t.palette.accent.or(t.accent)));
    let merged_palette = active_theme
        .as_ref()
        .map(|t| t.effective_palette())
        .unwrap_or_default()
        .overlay(local.bobor.custom_palette);
    phoenix_theme::set_bobor_theme(preset, glass, accent);
    phoenix_theme::set_custom_palette(merged_palette.to_theme_palette());
    phoenix_theme::set_panel_translucency(has_wallpaper || glass, panel_opacity);
    phoenix_ui_kit::aether_motion::configure(
        local.bobor.motion_style.as_u8(),
        local.bobor.motion_speed.as_u8(),
    );
    phoenix_voice::audio::set_low_latency_mode(local.bobor.game_mode_ts3);
    if !local.bobor.fake_deafen && phoenix_voice::audio::fake_deafen() {
        phoenix_voice::audio::set_fake_deafen(false);
        phoenix_voice_session::call::sync_fake_deafen();
    }
    phoenix_api::rest::science::set_anti_telemetry(local.bobor.anti_telemetry || local.bobor.game_mode_ts3);
    phoenix_backend::types::stream::set_unlock_quality(local.bobor.unlock_stream_quality);
    phoenix_backend::types::stream::set_custom_bitrate_mbps(local.bobor.custom_stream_bitrate_mbps);
    phoenix_desktop::sounds::set_custom_sounds(local.bobor.custom_sounds.clone());
    crate::discord_backend::SILENT_TYPING.store(local.bobor.silent_typing, std::sync::atomic::Ordering::Relaxed);
    crate::discord_backend::INVISIBLE_READ.store(local.bobor.invisible_read, std::sync::atomic::Ordering::Relaxed);
    crate::discord_backend::NO_ACKS.store(
        phoenix_api::rest::guard::env_agent_session(),
        std::sync::atomic::Ordering::Relaxed,
    );
    phoenix_chat_ui::bobor::sync_flags(
        local.bobor.message_logger,
        local.bobor.double_click_action,
        local.bobor.translator,
        local.bobor.translate_lang.clone(),
        local.bobor.clean_links,
        local.bobor.quick_copy,
    );
    phoenix_chat_ui::bobor::sync_aether_flags(
        local.bobor.fake_nitro,
        local.bobor.long_message_split,
        local.bobor.layout_converter,
        local.bobor.user_tags_enabled,
        local.bobor.name_history_enabled,
        local.bobor.quick_media_download,
        local.bobor.zen_mode,
    );
    phoenix_chat_ui::bobor::set_user_tags(local.bobor.user_tags.clone());
    phoenix_voice_ui::panel_ui::set_bobor_voice_flags(
        local.bobor.call_timer,
        local.bobor.voice_boost_400,
        local.bobor.speaking_overlay,
    );
    phoenix_voice_ui::panel_ui::set_aether_voice_extras(
        local.bobor.voice_equalizer,
        local.bobor.voice_log,
        local.bobor.fake_deafen,
    );
    phoenix_menus_ui::user_menu::set_quick_copy(local.bobor.quick_copy);
    phoenix_profile_ui::sections::set_show_account_dates(local.bobor.account_dates);
    crate::ui::sidebar::set_show_hidden_channels(local.bobor.show_hidden_channels);
}

pub fn load_prefs() -> Prefs {
    let mut local = LocalPrefs::load();
    if local.wallpaper_image.is_none()
        && let Some(p) = crate::ui::live_wallpaper::reze_left_path()
    {
        local.wallpaper_image = Some(p);
        local.live_wallpaper = phoenix_backend::types::local_prefs::LiveWallpaperMode::RezeDusk;
        local.bobor.glass_panels = true;
        local.wallpaper_opacity = 0.85;
    }
    let _ = phoenix_backend::types::custom_themes::reload_themes();
    phoenix_settings_ui::appearance::set_bobor_sync_hook(|p| sync_bobor(p));
    phoenix_settings_ui::appearance::set_reze_preset_hook(|left| {
        if left {
            crate::ui::live_wallpaper::reze_left_path()
        } else {
            crate::ui::live_wallpaper::reze_center_path()
        }
    });
    sync_bobor(&local);
    crate::notifications::set_enabled(local.notifications_on());
    crate::sounds::sync_prefs(&local);
    crate::voice::dave_key::sync_prefs(&local);
    Prefs { synced: SyncedSettings::default(), local }
}

pub use phoenix_settings_ui::state::{NAV, Page};

pub use phoenix_settings_ui::state::SettingsState;

pub fn set_proto_bool(app: &mut PhoenixApp, id: &'static str, v: bool, cx: &mut Context<PhoenixApp>) {
    pages::set_proto_bool(app, id, v, cx);
}

pub fn open(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if app.screen == crate::app::Screen::Main {
        app.settings = Some(SettingsState::default());
        nested::reset();
        view::reset_nav();
        account::fetch_sessions(app, cx);
        billing::fetch(app, cx);
        subscriptions::fetch(app, cx);
        authorized_apps::fetch(app, cx);
        connections::fetch(app, cx);
        boost::fetch(app, cx);
        cx.notify();
    }
}

pub fn open_action(app: &mut PhoenixApp, _: &OpenSettings, _: &mut gpui::Window, cx: &mut Context<PhoenixApp>) {
    open(app, cx);
}

pub fn on_escape(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    let Some(s) = app.settings.as_mut() else { return false };
    if widget_add::close() {
        cx.notify();
        return true;
    }
    if s.page == Page::Profiles {
        if profile_editor::on_escape(s) {
            app.settings = None;
        }
        cx.notify();
        return true;
    }
    if authorized_apps::close_confirm() {
        cx.notify();
        return true;
    }
    if s.confirm_hwaccel.is_some() {
        s.confirm_hwaccel = None;
    } else if s.show_changelog {
        s.show_changelog = false;
    } else if s.confirm_logout {
        s.confirm_logout = false;
    } else if s.open_select.is_some() {
        s.open_select = None;
    } else {
        app.settings = None;
    }
    cx.notify();
    true
}

pub fn on_ready(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let fut = app.backend.load_settings();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            if let Ok(s) = res {
                let before = crate::i18n::locale();
                crate::i18n::set_locale(&s.locale);
                if crate::i18n::locale() != before {
                    this.people.relocalize();
                    for m in this.members.values_mut().flatten() {
                        if let Some(acts) = this.people.activities.get(&m.user) {
                            m.activity = crate::presence::summary(acts);
                        }
                    }
                }
                this.prefs.synced = s;
                this.chat.style_gen = u32::MAX;
                cx.notify();
            }
        });
    })
    .detach();
}

pub use phoenix_settings_ui::blocks::{save, update_local};

pub fn local_prefs_changed(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if app.clips.active() && !app.prefs.local.flag(crate::clips::ENABLED, false) {
        app.clips.stop();
    }
    if crate::ui::game_overlay::is_open() && !app.prefs.local.flag(crate::ui::game_overlay::ENABLED, false) {
        crate::ui::game_overlay::close(cx);
    }
    crate::notifications::set_enabled(app.prefs.local.notifications_on());
    crate::sounds::sync_prefs(&app.prefs.local);
    crate::voice::dave_key::sync_prefs(&app.prefs.local);
    crate::automation::sync(app.prefs.local.mcp_automation(), cx);
    app.backend.set_show_hidden_channels(app.prefs.local.bobor.show_hidden_channels);
    app.prefs.local.save();
    cx.notify();
}
