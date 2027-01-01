use super::*;

impl Focusable for PhoenixApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PhoenixApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        phoenix_shell_ui::frame::sync(self, window, cx);
        self.sync_referer_route();
        let live_mode = ui::live_wallpaper::effective_live_mode(&self.prefs.local);
        let live_reduced = self.prefs.local.reduced_motion || crate::ui::settings::effects::reduced_motion();
        self.particle_layer.update(cx, |layer, cx| layer.sync(live_mode, live_reduced, cx));
        let body = self.root_body(window, cx);
        let body = phoenix_shell_ui::layout::shaken(body, ui::shake::offset(window, crate::ui::settings::effects::reduced_motion()));
        let boot = ui::boot::render(self, window, cx);
        let root = div()
            .id("phoenix-root")
            .when(ui::a11y::on(), |d| d.role(gpui::Role::Application).aria_label("Discord"))
            .on_drop(cx.listener(|a, paths: &gpui::ExternalPaths, _, cx| {
                a.import_dropped_themes(paths.paths(), cx);
            }));
        let root = self
            .wire_root(root, window, cx)
            .size_full()
            .relative()
            .map(crate::fonts::ui_root)
            .text_color(c(Palette::TEXT_NORMAL))
            .bg(c(Palette::BG_TERTIARY))
            .children(crate::theme::client_theme::backdrop(window))
            .children(ui::live_wallpaper::backdrop(&self.prefs.local, window, cx))
            .child({
                let (dx, dy) = ui::easter::shake_offset(window);
                ui::popout_motion::base(div().size_full().relative().left(gpui::px(dx)).top(gpui::px(dy)).child(body))
            })
            .when(live_mode != phoenix_backend::types::local_prefs::LiveWallpaperMode::Off, |d| {
                d.child(
                    self.particle_layer
                        .clone()
                        .cached(gpui::StyleRefinement::default().absolute().inset_0().size_full()),
                )
            })
            .children(self.root_layers(boot, window, cx));
        crate::media::lru::scope(root)
    }
}

thread_local! {
    static REFERER_ROUTE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub(crate) fn referer_route(guild: Option<Id>, channel: Option<Id>) -> String {
    match (guild, channel) {
        (Some(g), Some(c)) => format!("/channels/{}/{}", g.0, c.0),
        (None, Some(c)) => format!("/channels/@me/{}", c.0),
        (Some(g), None) => format!("/channels/{}", g.0),
        (None, None) => "/channels/@me".to_owned(),
    }
}

impl PhoenixApp {
    fn sync_referer_route(&self) {
        let route = referer_route(self.sel.guild, self.sel.channel);
        REFERER_ROUTE.with(|last| {
            if *last.borrow() != route {
                self.backend.set_route(&route);
                *last.borrow_mut() = route;
            }
        });
    }

    pub fn import_dropped_themes(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) -> bool {
        use phoenix_backend::types::custom_themes::{self, CustomThemeEntry};
        let theme_paths: Vec<&std::path::PathBuf> = paths.iter().filter(|p| custom_themes::is_theme_file(p)).collect();
        if theme_paths.is_empty() {
            return false;
        }
        let mut imported_name: Option<(String, String)> = None;
        let mut last_error: Option<String> = None;
        for path in theme_paths {
            match custom_themes::import_theme_file(path) {
                Ok(CustomThemeEntry::Valid { file_name, theme, .. }) => {
                    imported_name = Some((file_name, theme.meta.name));
                }
                Ok(CustomThemeEntry::Invalid { file_name, error, .. }) => {
                    last_error = Some(format!("{file_name}: {error}"));
                }
                Err(e) => {
                    last_error = Some(e);
                }
            }
        }
        if let Some((file_name, name)) = imported_name {
            self.prefs.local.bobor.active_custom_theme = Some(file_name);
            crate::ui::settings::sync_bobor(&self.prefs.local);
            crate::ui::settings::local_prefs_changed(self, cx);
            let msg = format!(
                "{}: {name}",
                phoenix_i18n::tr("Theme imported", "Тема импортирована")
            );
            self.parity_toast(msg, cx);
        } else if let Some(err) = last_error {
            let msg = format!(
                "{}: {err}",
                phoenix_i18n::tr("Theme import error", "Ошибка импорта темы")
            );
            self.parity_toast(msg, cx);
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod referer_tests {
    use super::*;

    #[test]
    fn routes_match_the_client_paths() {
        assert_eq!(referer_route(None, None), "/channels/@me");
        assert_eq!(referer_route(None, Some(Id(5))), "/channels/@me/5");
        assert_eq!(referer_route(Some(Id(1)), Some(Id(2))), "/channels/1/2");
        assert_eq!(referer_route(Some(Id(1)), None), "/channels/1");
    }
}
