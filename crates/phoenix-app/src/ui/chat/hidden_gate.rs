use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, generated::idx, icons, tok, z};

use crate::app::PhoenixApp;

fn kind_label(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Text => phoenix_i18n::tr("Text channel", "Текстовый канал"),
        ChannelKind::Voice => phoenix_i18n::tr("Voice channel", "Голосовой канал"),
        ChannelKind::Stage => phoenix_i18n::tr("Stage channel", "Трибуна"),
        ChannelKind::Forum => phoenix_i18n::tr("Forum channel", "Форум"),
        ChannelKind::Announcement => phoenix_i18n::tr("Announcement channel", "Канал объявлений"),
        ChannelKind::Category => phoenix_i18n::tr("Category", "Категория"),
    }
}

fn kind_icon(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Voice => "speaker",
        ChannelKind::Stage => "stage",
        ChannelKind::Forum => "forum",
        ChannelKind::Announcement => "megaphone",
        _ => "hash",
    }
}

pub fn render(app: &PhoenixApp, id: Id) -> Option<AnyElement> {
    if !app.is_hidden_channel(id) {
        return None;
    }
    let ch = app.channels.get(&id)?;
    let info = app.backend.channel_access_info(id);
    let extra = app.nav.extras.get(&id);
    let accent = c(tok(idx::TEXT_FEEDBACK_WARNING));
    let topic = ch
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| SharedString::from(s.to_owned()))
        .unwrap_or_else(|| SharedString::from(phoenix_i18n::tr("No channel description.", "Описание канала не указано.")));

    let everyone_text = match info.as_ref().map(|i| i.everyone_can_view) {
        Some(true) => phoenix_i18n::tr("@everyone: allowed", "@everyone: разрешён"),
        Some(false) => phoenix_i18n::tr("@everyone: denied", "@everyone: запрещён"),
        None => phoenix_i18n::tr("@everyone: restricted", "@everyone: ограничен"),
    };

    let nsfw = info.as_ref().map_or_else(|| extra.is_some_and(|e| e.nsfw), |i| i.nsfw);
    let slowmode = info.as_ref().map_or_else(|| extra.map_or(0, |e| e.slowmode), |i| i.slowmode);
    let perm_bits = info.as_ref().map_or(0, |i| i.permissions_bits);

    let allowed_roles = info.as_ref().map(|i| i.allowed_roles.as_slice()).unwrap_or(&[]);
    let denied_roles = info.as_ref().map(|i| i.denied_roles.as_slice()).unwrap_or(&[]);
    let allowed_members = info.as_ref().map_or(0, |i| i.allowed_members.len());

    let role_pill = |name: &SharedString, color: Option<u32>, denied: bool| {
        let dot = color.map(c).unwrap_or_else(|| c(tok(if denied { idx::ICON_FEEDBACK_CRITICAL } else { idx::TEXT_MUTED })));
        div()
            .px(z(8.))
            .py(z(3.))
            .rounded(z(6.))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .flex()
            .items_center()
            .gap(z(6.))
            .child(div().size(z(8.)).rounded_full().bg(dot))
            .child(div().text_size(z(12.)).text_color(c(tok(idx::TEXT_STRONG))).child(format!("@{name}")))
    };

    let mut perms_box = div()
        .w_full()
        .p(z(14.))
        .rounded(z(10.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .text_size(z(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::tr("CHANNEL PERMISSIONS (LOCAL CACHE)", "ПРАВА КАНАЛА (ЛОКАЛЬНЫЙ КЭШ)")),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(z(8.))
                .child(
                    div()
                        .px(z(8.))
                        .py(z(3.))
                        .rounded(z(6.))
                        .bg(accent.opacity(0.14))
                        .text_size(z(12.))
                        .text_color(accent)
                        .child(phoenix_i18n::tr("VIEW_CHANNEL: Denied", "VIEW_CHANNEL: запрещён")),
                )
                .child(
                    div()
                        .px(z(8.))
                        .py(z(3.))
                        .rounded(z(6.))
                        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                        .text_size(z(12.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(everyone_text),
                )
                .when(nsfw, |d| {
                    d.child(
                        div()
                            .px(z(8.))
                            .py(z(3.))
                            .rounded(z(6.))
                            .bg(c(Palette::RED).opacity(0.16))
                            .text_size(z(12.))
                            .text_color(c(Palette::RED))
                            .child("NSFW"),
                    )
                })
                .when(slowmode > 0, |d| {
                    d.child(
                        div()
                            .px(z(8.))
                            .py(z(3.))
                            .rounded(z(6.))
                            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                            .text_size(z(12.))
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .child(format!(
                                "{}: {slowmode}s",
                                phoenix_i18n::tr("Slowmode", "Медленный режим")
                            )),
                    )
                }),
        );

    if !allowed_roles.is_empty() {
        perms_box = perms_box.child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(12.))
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(phoenix_i18n::tr("Roles with access:", "Роли с доступом:")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(z(6.))
                        .children(allowed_roles.iter().map(|(_, name, color)| role_pill(name, *color, false))),
                ),
        );
    }

    if !denied_roles.is_empty() {
        perms_box = perms_box.child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div()
                        .text_size(z(12.))
                        .text_color(c(tok(idx::TEXT_MUTED)))
                        .child(phoenix_i18n::tr("Explicitly denied roles:", "Явно запрещённые роли:")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(z(6.))
                        .children(denied_roles.iter().map(|(_, name, color)| role_pill(name, *color, true))),
                ),
        );
    }

    if allowed_members > 0 {
        perms_box = perms_box.child(
            div()
                .text_size(z(12.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(format!(
                    "{}: {allowed_members}",
                    phoenix_i18n::tr("Member-specific allow overwrites", "Персональные разрешения для участников")
                )),
        );
    }

    perms_box = perms_box.child(
        div()
            .text_size(z(11.))
            .text_color(c(tok(idx::TEXT_MUTED)))
            .child(format!(
                "{}: 0x{perm_bits:X} · ID {}",
                phoenix_i18n::tr("Effective permission bitmask", "Маска твоих прав"),
                ch.id.0
            )),
    );

    Some(
        div()
            .id("hidden-channel-gate")
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(crate::theme::client_theme::surface(
                crate::theme::client_theme::Level::Chat,
                Some(crate::theme::client_theme::Level::AppFrame),
                Palette::BG_PRIMARY,
            ))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(z(24.))
            .child(
                div()
                    .w(z(520.))
                    .max_w_full()
                    .p(z(22.))
                    .rounded(z(14.))
                    .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
                    .border_1()
                    .border_color(c(tok(idx::BORDER_SUBTLE)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(z(12.))
                    .child(
                        div()
                            .size(z(52.))
                            .rounded_full()
                            .bg(accent.opacity(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(svg().path(icons::path("lock")).size(z(26.)).text_color(accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(8.))
                            .child(svg().path(icons::path(kind_icon(ch.kind))).size(z(18.)).text_color(c(tok(idx::TEXT_MUTED))))
                            .child(
                                div()
                                    .text_size(z(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(tok(idx::TEXT_STRONG)))
                                    .child(ch.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px(z(10.))
                            .py(z(3.))
                            .rounded(z(999.))
                            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                            .text_size(z(12.))
                            .text_color(c(tok(idx::TEXT_MUTED)))
                            .child(format!(
                                "{} · {}",
                                kind_label(ch.kind),
                                phoenix_i18n::tr("No access", "Нет доступа")
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(z(12.))
                            .rounded(z(10.))
                            .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                            .border_1()
                            .border_color(c(tok(idx::BORDER_SUBTLE)))
                            .flex()
                            .flex_col()
                            .gap(z(4.))
                            .child(
                                div()
                                    .text_size(z(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(tok(idx::TEXT_MUTED)))
                                    .child(phoenix_i18n::tr("DESCRIPTION", "ОПИСАНИЕ")),
                            )
                            .child(div().text_size(z(13.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(topic)),
                    )
                    .child(perms_box)
                    .child(
                        div()
                            .text_size(z(11.))
                            .text_color(c(tok(idx::TEXT_MUTED)))
                            .text_center()
                            .child(phoenix_i18n::tr(
                                "Local preview only — no GET /messages or voice join requests were sent to Discord.",
                                "Только локальный просмотр — запросы GET /messages и вход в войс в Discord не отправлялись.",
                            )),
                    ),
            )
            .into_any_element(),
    )
}
