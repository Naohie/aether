use std::cell::RefCell;
use std::time::{Duration, Instant};

use super::*;
use phoenix_shell_ui::frame::FrameHost;

const POST_READY_SWEEP: Duration = Duration::from_secs(10);
const IDLE_SWEEP_INTERVAL: Duration = Duration::from_secs(30);
const COLD_PRUNE_INTERVAL: Duration = Duration::from_secs(60);
const MEM_DIAG_DELAY: Duration = Duration::from_secs(25);
const MEM_DIAG_INTERVAL: Duration = Duration::from_secs(300);

struct MemHooks {
    started: Instant,
    was_active: bool,
    last_sweep: Option<Instant>,
    last_cold_prune: Option<Instant>,
    last_diag: Option<Instant>,
    boot_spinner_released: bool,
}

thread_local! {
    static MEM_HOOKS: RefCell<MemHooks> = RefCell::new(MemHooks {
        started: Instant::now(),
        was_active: true,
        last_sweep: None,
        last_cold_prune: None,
        last_diag: None,
        boot_spinner_released: false,
    });
}

fn mem_diag_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("PHX_MEM_DIAG").is_some_and(|v| !v.is_empty() && v != "0"))
}

impl FrameHost for PhoenixApp {
    fn frame_begin(&mut self, cx: &mut Context<Self>) -> bool {
        let full = ui::region::begin_frame();
        crate::media::lru::next_frame(self.sel.channel.map_or(0, |c| c.0), full);
        if full {
            ui::profile_fx::sweep(cx);
        }
        crate::perf::frame_painted();
        crate::automation::frame();
        crate::perf::on_render(self.sel.channel.map(|c| c.0), self.sel.channel.and_then(|c| self.messages.get(&c)).is_some_and(|e| e.loaded_once));
        self.arm_second_tick(cx);
        full
    }

    fn frame_caches(&mut self, full: bool) {
        ui::context_menu::begin_frame();
        if full {
            ui::states::begin_frame();
            crate::voice::start_time::begin_frame();
        }
        ui::chat::selection::begin_frame(self.sel.channel.map(|c| c.0), ui::region::kept);
    }

    fn frame_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ui::a11y::sync(window);
        crate::ui::modals::add_account::sync(self, window, cx);
    }

    fn frame_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::auth::ensure_qr(self, cx);
        crate::auth::sync(self, window, cx);
        crate::auth::gate::sync(self, window, cx);
        crate::theme::sync(&self.prefs, window, cx);
    }

    fn frame_services(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = window.is_window_active();
        self.set_window_focused(active, cx);
        crate::sounds::set_focused(active);
        phoenix_api::props::set_app_skeleton(self.screen == Screen::Main);
        self.backend.set_activity(active, self.voice.status == crate::voice::VoiceStatus::Connected);
        let at_bottom = self.chat.at_bottom && !self.sel.channel.and_then(|c| self.messages.get(&c)).is_some_and(|e| e.detached);
        self.backend.set_chat_at_bottom(at_bottom);
        crate::notifications::sync_focus(active, self.sel.channel.map(|c| c.0));
        crate::media::emoji::sync_motion(self.prefs.synced.flag("anim-emoji"), active);
        crate::ui::settings::effects::sync(self, cx);
        crate::tts::sync(self);
        let boot_showing = self.boot.showing();
        let is_main = self.screen == Screen::Main;
        let (release_boot, do_sweep, do_cold_prune, do_diag) = MEM_HOOKS.with_borrow_mut(|m| {
            let now = Instant::now();
            let release_boot = !boot_showing && !m.boot_spinner_released;
            if release_boot {
                m.boot_spinner_released = true;
            }
            let became_inactive = m.was_active && !active;
            m.was_active = active;
            let cooldown_ok = m.last_sweep.is_none_or(|t| now.duration_since(t) >= IDLE_SWEEP_INTERVAL);
            let post_ready_ok = m.last_sweep.is_none() && now.duration_since(m.started) >= POST_READY_SWEEP;
            let sweep = post_ready_ok
                || (became_inactive && m.last_sweep.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(2)))
                || (!active && cooldown_ok)
                || (now.duration_since(m.started) >= IDLE_SWEEP_INTERVAL && cooldown_ok);
            if sweep {
                m.last_sweep = Some(now);
            }
            let cold_prune = is_main
                && match m.last_cold_prune {
                    None => now.duration_since(m.started) >= COLD_PRUNE_INTERVAL,
                    Some(t) => now.duration_since(t) >= COLD_PRUNE_INTERVAL,
                };
            if cold_prune {
                m.last_cold_prune = Some(now);
            }
            let diag = mem_diag_enabled()
                && match m.last_diag {
                    None => now.duration_since(m.started) >= MEM_DIAG_DELAY,
                    Some(t) => now.duration_since(t) >= MEM_DIAG_INTERVAL,
                };
            if diag {
                m.last_diag = Some(now);
            }
            (release_boot, sweep, cold_prune, diag)
        });
        if release_boot {
            if let Some(img) = phoenix_desktop::splash::release_spinner() {
                cx.release_image_asset(&img, window);
            }
            crate::memory::trim_current_thread();
            crate::memory::release_soon();
        }
        if do_cold_prune {
            self.prune_cold_state();
        }
        if do_sweep || do_cold_prune {
            if do_sweep {
                cx.sweep_image_assets(window);
                crate::media::lru::sweep_idle(window, cx);
            }
            crate::memory::trim_current_thread();
            for _ in 0..2 {
                cx.background_executor()
                    .spawn(async move {
                        crate::memory::trim_current_thread();
                    })
                    .detach();
            }
            let rt = phoenix_api::net::handle();
            for _ in 0..2 {
                rt.spawn(async move {
                    crate::memory::trim_current_thread();
                });
            }
            crate::memory::release_soon();
        }
        if do_diag {
            let (shown, left, packed, items) = crate::media::lru::chat()
                .map(|c| {
                    let g = c.read(cx);
                    let (s, l, p) = g.footprint();
                    (s, l, p, g.len())
                })
                .unwrap_or((0, 0, 0, 0));
            let (gpui_img_bytes, gpui_img_items) = cx.image_asset_cache_stats();
            let msg_channels = self.messages.len();
            let msg_total: usize = self.messages.values().map(|e| e.msgs.len()).sum();
            let members_total: usize = self.members.values().map(Vec::len).sum();
            let (api_users, api_members, api_msgs) = self.backend.cache_diag();
            let sb_bytes = crate::voice::soundboard::cache_bytes();
            let wp_bytes = crate::ui::live_wallpaper::cached_wallpaper_bytes();
            let mib = |b: u64| b as f64 / (1024.0 * 1024.0);
            eprintln!(
                "PHX_MEM_DIAG lru_shown_mib={:.1} lru_left_mib={:.1} lru_packed_mib={:.1} lru_items={} gpui_img_mib={:.1} gpui_img_items={} guilds={} channels={} users={} members={} msg_channels={} msg_total={} presences={} profiles={} soundboard_mib={:.2} wallpaper_mib={:.2} api_users={} api_members={} api_msgs={}",
                mib(shown),
                mib(left),
                mib(packed),
                items,
                mib(gpui_img_bytes),
                gpui_img_items,
                self.guilds.len(),
                self.channels.len(),
                self.users.len(),
                members_total,
                msg_channels,
                msg_total,
                self.presences.len(),
                self.people.profiles.len(),
                mib(sb_bytes),
                mib(wp_bytes),
                api_users,
                api_members,
                api_msgs
            );
        }
    }

    fn frame_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if ui::chat::rich_input::needs_sync(self, cx) {
            let e = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = e.update(cx, ui::chat::rich_input::sync);
            });
        }
        self.chat_sync_style();
        if ui::focus_ring::sync(window, cx) {
            phoenix_shell_ui::frame::defer_notify(cx);
        }
    }
}
