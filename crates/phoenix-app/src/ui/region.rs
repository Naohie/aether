use std::cell::RefCell;

use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, WeakEntity, Window, div};

use crate::app::PhoenixApp;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rail,
    Sidebar,
    Pane,
    Messages,
    Picker,
    Members,
    Header,
    Composer,
    Panels,
    Title,
}

pub struct Region {
    app: WeakEntity<PhoenixApp>,
    kind: Kind,
    _watch: Subscription,
}

pub struct Regions {
    rail: Entity<Region>,
    sidebar: Entity<Region>,
    pane: Entity<Region>,
    messages: Entity<Region>,
    picker: Entity<Region>,
    members: Entity<Region>,
    header: Entity<Region>,
    composer: Entity<Region>,
    panels: Entity<Region>,
    title: Entity<Region>,
}

thread_local! {
    static USED: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static RENDERED: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static KEPT: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static RENDER_STACK: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    static CHILDREN: RefCell<std::collections::HashMap<EntityId, Vec<EntityId>>> = RefCell::new(std::collections::HashMap::new());
}

struct RenderScope;

impl Drop for RenderScope {
    fn drop(&mut self) {
        RENDER_STACK.with_borrow_mut(|s| {
            s.pop();
        });
    }
}

fn record_used(id: EntityId) {
    USED.with_borrow_mut(|u| {
        if !u.contains(&id) {
            u.push(id);
        }
    });
    if let Some(parent) = RENDER_STACK.with_borrow(|s| s.last().copied()) {
        CHILDREN.with_borrow_mut(|c| {
            let list = c.entry(parent).or_default();
            if !list.contains(&id) {
                list.push(id);
            }
        });
    }
}

fn region(app: &Entity<PhoenixApp>, kind: Kind, cx: &mut Context<PhoenixApp>) -> Entity<Region> {
    let weak = app.downgrade();
    let app = app.clone();
    cx.new(move |cx| Region { app: weak, kind, _watch: cx.observe(&app, |_, _, cx| cx.notify()) })
}

impl Regions {
    pub fn new(cx: &mut Context<PhoenixApp>) -> Self {
        let app = cx.entity();
        Self {
            rail: region(&app, Kind::Rail, cx),
            sidebar: region(&app, Kind::Sidebar, cx),
            pane: region(&app, Kind::Pane, cx),
            messages: region(&app, Kind::Messages, cx),
            picker: region(&app, Kind::Picker, cx),
            members: region(&app, Kind::Members, cx),
            header: region(&app, Kind::Header, cx),
            composer: region(&app, Kind::Composer, cx),
            panels: region(&app, Kind::Panels, cx),
            title: region(&app, Kind::Title, cx),
        }
    }

    pub fn rail(&self) -> AnyElement {
        if phoenix_chat_ui::bobor::zen_mode() {
            return div().into_any_element();
        }
        let w = crate::theme::m::server_bar_w();
        place(&self.rail, StyleRefinement::default().w(crate::theme::z(w)).flex_none().h_full())
    }

    pub fn sidebar(&self) -> AnyElement {
        if phoenix_chat_ui::bobor::zen_mode() {
            return div().into_any_element();
        }
        let w = crate::ui::sidebar_resize::width() + crate::theme::m::sidebar_extra_w();
        place(&self.sidebar, StyleRefinement::default().w(crate::theme::z(w)).flex_none().h_full())
    }

    pub fn pane(&self) -> AnyElement {
        place(&self.pane, StyleRefinement::default().flex_1().min_w_0().h_full())
    }

    pub fn messages(&self) -> AnyElement {
        place(&self.messages, StyleRefinement::default().size_full())
    }

    pub fn members(&self) -> AnyElement {
        if phoenix_chat_ui::bobor::zen_mode() {
            return div().into_any_element();
        }
        let w = crate::theme::z(crate::theme::m::member_list_w() + phoenix_ui_kit::viewport::hairline_css());
        place(&self.members, StyleRefinement::default().w(w).flex_none().h_full())
    }

    pub fn header(&self) -> AnyElement {
        place(&self.header, StyleRefinement::default().w_full().h(crate::theme::z(crate::theme::m::HEADER_H + 1.)).flex_none())
    }

    pub fn composer(&self) -> AnyElement {
        record_used(self.composer.entity_id());
        self.composer.clone().cached_fit(fit_style(StyleRefinement::default())).into_any_element()
    }

    pub fn title(&self) -> AnyElement {
        place(&self.title, StyleRefinement::default().w_full().h(crate::theme::z(crate::theme::m::TITLE_BAR_H)).flex_none())
    }

    pub fn panels(&self) -> AnyElement {
        if phoenix_chat_ui::bobor::zen_mode() {
            return div().into_any_element();
        }
        record_used(self.panels.entity_id());
        crate::ui::sidebar::panels_frame(div())
            .child(self.panels.clone().cached_fit(fit_style(StyleRefinement::default())))
            .into_any_element()
    }

    pub fn picker(&self) -> AnyElement {
        place(&self.picker, StyleRefinement::default().absolute().inset_0())
    }
}

fn fit_style<S: Styled>(s: S) -> S {
    s.w_full().flex_none().flex().flex_col()
}

fn place(view: &Entity<Region>, style: StyleRefinement) -> AnyElement {
    record_used(view.entity_id());
    view.clone().cached(style).into_any_element()
}

pub fn begin_frame() -> bool {
    let mut expanded = USED.with_borrow(|u| u.clone());
    CHILDREN.with_borrow(|children| {
        let mut i = 0;
        while i < expanded.len() {
            let parent = expanded[i];
            if let Some(kids) = children.get(&parent) {
                for &kid in kids {
                    if !expanded.contains(&kid) {
                        expanded.push(kid);
                    }
                }
            }
            i += 1;
        }
    });
    let full = RENDERED.with_borrow(|r| expanded.iter().all(|id| r.contains(id)));
    KEPT.with_borrow_mut(|k| *k = expanded);
    USED.with_borrow_mut(|u| u.clear());
    RENDERED.with_borrow_mut(|r| r.clear());
    full
}

pub fn notify_pane(app: &Entity<PhoenixApp>, cx: &mut App) {
    let views = app.read(cx).regions.as_ref().map(|r| (r.pane.clone(), r.messages.clone(), r.header.clone(), r.composer.clone()));
    match views {
        Some((pane, messages, header, composer)) => {
            messages.update(cx, |_, cx| cx.notify());
            header.update(cx, |_, cx| cx.notify());
            composer.update(cx, |_, cx| cx.notify());
            pane.update(cx, |_, cx| cx.notify());
        }
        None => app.update(cx, |_, cx| cx.notify()),
    }
}

pub fn notify_members(app: &Entity<PhoenixApp>, cx: &mut App) {
    let members = app.read(cx).regions.as_ref().map(|r| r.members.clone());
    match members {
        Some(members) => members.update(cx, |_, cx| cx.notify()),
        None => app.update(cx, |_, cx| cx.notify()),
    }
}

pub fn notify_picker(app: &PhoenixApp, cx: &mut App) -> bool {
    let Some(picker) = app.regions.as_ref().map(|r| r.picker.clone()) else { return false };
    picker.update(cx, |_, cx| cx.notify());
    true
}

pub fn kept(view: EntityId) -> bool {
    KEPT.with_borrow(|k| k.contains(&view))
}

impl Render for Region {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        CHILDREN.with_borrow_mut(|c| {
            if let Some(v) = c.get_mut(&id) {
                v.clear();
            }
        });
        RENDER_STACK.with_borrow_mut(|s| s.push(id));
        let _scope = RenderScope;
        RENDERED.with_borrow_mut(|r| r.push(id));
        crate::ui::chat::selection::begin_view(id);
        crate::ui::context_menu::begin_view(id);
        let Some(app) = self.app.upgrade() else { return div().into_any_element() };
        let kind = self.kind;
        let el = app.update(cx, |app, cx| match kind {
            Kind::Rail => crate::ui::server_bar::render(app, cx).into_any_element(),
            Kind::Sidebar => div().size_full().child(crate::ui::sidebar::render(app, cx)).into_any_element(),
            Kind::Pane => {
                let is_call = crate::ui::call_view::active(app) || phoenix_voice_ui::call_access::lobby_channel(app).is_some();
                let is_non_chat = is_call
                    || crate::ui::discovery::current().is_some()
                    || (app.sel.guild.is_none() && app.nav.home != crate::ui::home::data::HomeView::Dm);
                let pane = div().size_full().flex().child(crate::ui::home::main_pane(app, window, cx));
                if is_non_chat {
                    let pane_key = (app.sel.guild.map_or(0, |g| g.0)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ app.sel.channel.map_or(0, |c| c.0)
                        ^ ((app.nav.home as u64) << 40);
                    phoenix_ui_kit::hover::ios_enter("main-pane-enter", pane_key, 14.0, 260, pane)
                } else {
                    pane.into_any_element()
                }
            }
            Kind::Messages => {
                let key = (app.sel.guild.map_or(0, |g| g.0)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ app.sel.channel.map_or(0, |c| c.0);
                phoenix_ui_kit::hover::ios_enter(
                    "chat-pane-enter",
                    key,
                    16.0,
                    280,
                    div().size_full().child(crate::ui::chat::message_list(app, cx)),
                )
            }
            Kind::Members => crate::ui::members::render(app, cx).into_any_element(),
            Kind::Header => phoenix_chat_ui::header::header(app, cx, false).into_any_element(),
            Kind::Composer => fit_style(div()).child(crate::ui::chat::composer::render(app, window, cx)).into_any_element(),
            Kind::Picker => div().size_full().children(crate::ui::pickers::cached_picker(app, window, cx)).into_any_element(),
            Kind::Panels => crate::ui::sidebar::panels_body(app, cx).into_any_element(),
            Kind::Title => crate::ui::title_bar::render(app, window, cx).into_any_element(),
        });
        let el = match kind {
            Kind::Composer => match crate::media::lru::chat() {
                Some(cache) => fit_style(gpui::image_cache(cache)).child(el).into_any_element(),
                None => el,
            },
            Kind::Panels => match crate::media::lru::chat() {
                Some(cache) => fit_style(gpui::image_cache(cache)).child(el).into_any_element(),
                None => fit_style(div()).child(el).into_any_element(),
            },
            _ => crate::media::lru::scope(el),
        };
        crate::media::lru::tracked(kind as usize + 1, el).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Bounds, Pixels, Render, Window, px};

    use super::*;

    struct FitChild {
        renders: Rc<Cell<usize>>,
        tall: bool,
        inner_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    }

    impl Render for FitChild {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            let h = if self.tall { 141. } else { 101. };
            let inner_bounds = self.inner_bounds.clone();
            fit_style(div())
                .h(px(h))
                .child(
                    div()
                        .w_full()
                        .h(px(31.))
                        .relative()
                        .child(
                            gpui::canvas(
                                move |b, _, _| inner_bounds.set(Some(b)),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        ),
                )
        }
    }

    struct FitRoot {
        child: Entity<FitChild>,
        outer_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    }

    impl Render for FitRoot {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let outer_bounds = self.outer_bounds.clone();
            div()
                .w(px(400.))
                .h(px(600.))
                .flex()
                .flex_col()
                .child(div().flex_1())
                .child(
                    fit_style(div())
                        .relative()
                        .child(
                            gpui::canvas(
                                move |b, _, _| outer_bounds.set(Some(b)),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .child(
                            self.child
                                .clone()
                                .cached_fit(fit_style(StyleRefinement::default())),
                        ),
                )
        }
    }

    fn draw_frame(window: gpui::WindowHandle<FitRoot>, cx: &mut gpui::TestAppContext) -> usize {
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx)
        })
        .expect("draw window")
    }

    #[gpui::test]
    fn cached_fit_does_not_jitter_at_fractional_scale_factors(cx: &mut gpui::TestAppContext) {
        for scale in [1.25_f32, 1.5_f32] {
            let renders = Rc::new(Cell::new(0));
            let inner_bounds = Rc::new(Cell::new(None));
            let outer_bounds = Rc::new(Cell::new(None));
            let child = cx.new(|_| FitChild {
                renders: renders.clone(),
                tall: false,
                inner_bounds: inner_bounds.clone(),
            });
            let window = cx.add_window(|_, _| FitRoot {
                child: child.clone(),
                outer_bounds: outer_bounds.clone(),
            });
            cx.simulate_window_scale_factor_change(window.into(), scale);

            // Frame 1 at target scale factor: inline layout (add_window also draws at the
            // default test scale factor before simulate_window_scale_factor_change runs).
            let pending = draw_frame(window, cx);
            assert_eq!(pending, 0, "scale {scale}: frame 1 should not schedule a follow-up frame");
            let base_renders = renders.get();
            assert!(base_renders >= 1, "scale {scale}: child must have rendered at least once");
            let initial_inner = inner_bounds.get().expect("inner bounds recorded");
            let initial_outer = outer_bounds.get().expect("outer bounds recorded");

            // Frame 2: notify only root; child is clean and must hit cache with identical bounds.
            window.update(cx, |_, _, cx| cx.notify()).unwrap();
            let pending = draw_frame(window, cx);
            assert_eq!(
                renders.get(),
                base_renders,
                "scale {scale}: clean root redraw must reuse cached_fit child without re-rendering"
            );
            assert_eq!(
                pending, 0,
                "scale {scale}: clean root redraw must not schedule a spurious follow-up notify"
            );
            assert_eq!(
                outer_bounds.get(),
                Some(initial_outer),
                "scale {scale}: outer bounds must match frame 1"
            );

            // Frame 3: notify only root again to confirm stability.
            window.update(cx, |_, _, cx| cx.notify()).unwrap();
            let pending = draw_frame(window, cx);
            assert_eq!(renders.get(), base_renders, "scale {scale}: frame 3 must still reuse cached_fit");
            assert_eq!(pending, 0, "scale {scale}: frame 3 must not schedule a follow-up frame");

            // Frame 4: notify child directly; inner bounds must not shift vs frame 1.
            child.update(cx, |_, cx| cx.notify());
            let pending = draw_frame(window, cx);
            assert_eq!(renders.get(), base_renders + 1, "scale {scale}: dirty child re-renders");
            assert_eq!(pending, 0, "scale {scale}: frame 4 should not schedule a follow-up frame");
            assert_eq!(
                inner_bounds.get(),
                Some(initial_inner),
                "scale {scale}: inner bounds must not shift between clean and dirty frames"
            );

            // Content height change resizes and then hits cache cleanly.
            child.update(cx, |c, cx| {
                c.tall = true;
                cx.notify();
            });
            let pending = draw_frame(window, cx);
            assert_eq!(renders.get(), base_renders + 2, "scale {scale}: tall child re-renders");
            assert_eq!(pending, 0, "scale {scale}: tall frame should settle");
            let tall_outer = outer_bounds.get().expect("tall outer bounds");
            assert!(
                tall_outer.size.height > initial_outer.size.height,
                "scale {scale}: outer height must grow when content grows"
            );

            window.update(cx, |_, _, cx| cx.notify()).unwrap();
            let pending = draw_frame(window, cx);
            assert_eq!(
                renders.get(),
                base_renders + 2,
                "scale {scale}: clean root redraw after resize must reuse cached_fit"
            );
            assert_eq!(pending, 0, "scale {scale}: clean root redraw after resize must settle");
            assert_eq!(outer_bounds.get(), Some(tall_outer));
        }

        // Scale factor change (1.25 -> 1.5) settles cleanly and hits cache afterward.
        let renders = Rc::new(Cell::new(0));
        let inner_bounds = Rc::new(Cell::new(None));
        let outer_bounds = Rc::new(Cell::new(None));
        let child = cx.new(|_| FitChild {
            renders: renders.clone(),
            tall: false,
            inner_bounds,
        });
        let window = cx.add_window(|_, _| FitRoot {
            child: child.clone(),
            outer_bounds: outer_bounds.clone(),
        });
        cx.simulate_window_scale_factor_change(window.into(), 1.25);
        assert_eq!(draw_frame(window, cx), 0);
        let before = renders.get();

        cx.simulate_window_scale_factor_change(window.into(), 1.5);
        let mut pending = draw_frame(window, cx);
        for _ in 0..2 {
            if pending == 0 {
                break;
            }
            pending = draw_frame(window, cx);
        }
        assert_eq!(pending, 0, "scale change must settle");
        let after_scale = renders.get();
        assert!(after_scale >= before);

        window.update(cx, |_, _, cx| cx.notify()).unwrap();
        let pending = draw_frame(window, cx);
        assert_eq!(renders.get(), after_scale, "clean redraw after scale change must hit cache");
        assert_eq!(pending, 0);
    }

    struct Leaf {
        marker: u32,
    }
    impl Render for Leaf {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let _ = self.marker;
            div()
        }
    }

    #[gpui::test]
    fn nested_cached_region_stays_kept_across_root_redraws(cx: &mut gpui::TestAppContext) {
        let pane = cx.new(|_| Leaf { marker: 1 }).entity_id();
        let messages = cx.new(|_| Leaf { marker: 2 }).entity_id();

        CHILDREN.with_borrow_mut(|c| c.clear());
        USED.with_borrow_mut(|u| u.clear());
        RENDERED.with_borrow_mut(|r| r.clear());
        KEPT.with_borrow_mut(|k| k.clear());

        // Frame 1: root places pane, pane renders and places messages.
        record_used(pane);
        {
            CHILDREN.with_borrow_mut(|c| {
                if let Some(v) = c.get_mut(&pane) {
                    v.clear();
                }
            });
            RENDER_STACK.with_borrow_mut(|s| s.push(pane));
            let _scope = RenderScope;
            RENDERED.with_borrow_mut(|r| r.push(pane));
            record_used(messages);
        }
        RENDERED.with_borrow_mut(|r| r.push(messages));
        assert!(begin_frame(), "frame 1 rendered both pane and messages");
        assert!(kept(pane));
        assert!(kept(messages));

        // Frame 2 & 3: root redraws and places pane only; pane hits cache and does not re-render.
        for frame in 2..=3 {
            record_used(pane);
            assert!(!begin_frame(), "frame {frame}: pane was cached");
            assert!(kept(pane), "frame {frame}: pane stays kept");
            assert!(kept(messages), "frame {frame}: nested messages region must stay kept");
        }

        // Frame 4: pane re-renders without placing messages (e.g. switched to call view).
        record_used(pane);
        {
            CHILDREN.with_borrow_mut(|c| {
                if let Some(v) = c.get_mut(&pane) {
                    v.clear();
                }
            });
            RENDER_STACK.with_borrow_mut(|s| s.push(pane));
            let _scope = RenderScope;
            RENDERED.with_borrow_mut(|r| r.push(pane));
        }
        assert!(begin_frame(), "frame 4 rendered pane");
        assert!(kept(pane));
        assert!(!kept(messages), "frame 4: messages dropped once pane no longer places it");
    }
}
