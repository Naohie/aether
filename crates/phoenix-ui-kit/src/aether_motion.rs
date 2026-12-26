use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Corners, Div, ElementId, Hsla, IntoElement,
    ParentElement, Pixels, Point, PresentTransitionExt, SpringConfig, Styled, Transition,
    canvas, div, fill, point, px, size,
};
use phoenix_theme::z;

const STYLE_SPRINGY: u8 = 0;
const STYLE_CALM: u8 = 1;
const STYLE_OFF: u8 = 2;

const SPEED_RELAXED: u8 = 0;
const SPEED_NORMAL: u8 = 1;
const SPEED_SNAPPY: u8 = 2;

static MOTION_STYLE: AtomicU8 = AtomicU8::new(STYLE_SPRINGY);
static MOTION_SPEED: AtomicU8 = AtomicU8::new(SPEED_NORMAL);

pub fn configure(style: u8, speed: u8) {
    MOTION_STYLE.store(style.min(STYLE_OFF), Ordering::Relaxed);
    MOTION_SPEED.store(speed.min(SPEED_SNAPPY), Ordering::Relaxed);
}

pub fn enabled() -> bool {
    MOTION_STYLE.load(Ordering::Relaxed) != STYLE_OFF && !phoenix_base::prefs::reduced_motion()
}

pub fn springy() -> bool {
    enabled() && MOTION_STYLE.load(Ordering::Relaxed) == STYLE_SPRINGY
}

pub fn speed_scale() -> f32 {
    match MOTION_SPEED.load(Ordering::Relaxed) {
        SPEED_RELAXED => 0.72,
        SPEED_SNAPPY => 1.4,
        _ => 1.0,
    }
}

pub fn scaled_duration(base_ms: f32) -> Duration {
    if !enabled() {
        return Duration::ZERO;
    }
    Duration::from_secs_f32((base_ms / 1000.0 / speed_scale()).max(0.01))
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Analytic solution of the damped harmonic oscillator x'' + 2*zeta*omega*x' + omega^2*(x - target) = 0.
pub fn sample_ode(origin: f32, velocity: f32, target: f32, omega: f32, zeta: f32, t: f32) -> (f32, f32) {
    if t <= 0.0 || omega <= 0.0 {
        return (origin, velocity);
    }
    let disp = origin - target;
    if (zeta - 1.0).abs() <= 0.001 {
        let slope = velocity + omega * disp;
        let decay = (-omega * t).exp();
        let next_disp = (disp + slope * t) * decay;
        let next_vel = (slope - omega * (disp + slope * t)) * decay;
        (target + next_disp, next_vel)
    } else if zeta < 1.0 {
        let damped_omega = omega * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * omega * t).exp();
        let b = (velocity + zeta * omega * disp) / damped_omega;
        let (sin_t, cos_t) = (damped_omega * t).sin_cos();
        let next_disp = decay * (disp * cos_t + b * sin_t);
        let next_vel = -zeta * omega * next_disp + decay * damped_omega * (b * cos_t - disp * sin_t);
        (target + next_disp, next_vel)
    } else {
        let root_delta = omega * (zeta * zeta - 1.0).sqrt();
        let r1 = -zeta * omega + root_delta;
        let r2 = -zeta * omega - root_delta;
        let c2 = (velocity - r1 * disp) / (r2 - r1);
        let c1 = disp - c2;
        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();
        (target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }
}

pub fn settle_secs(omega: f32, zeta: f32) -> f32 {
    if omega <= 0.0 {
        return 0.0;
    }
    let decay_rate = if zeta <= 1.0 {
        (zeta * omega).max(0.5)
    } else {
        (omega * (zeta - (zeta * zeta - 1.0).sqrt())).max(0.5)
    };
    (-(0.0008f32).ln() / decay_rate).clamp(0.05, 2.5)
}

#[derive(Clone, Copy, Debug)]
pub struct SpringTracker {
    origin: f32,
    velocity: f32,
    target: f32,
    omega: f32,
    zeta: f32,
    started: Instant,
    settled: bool,
}

impl SpringTracker {
    pub fn new(initial: f32) -> Self {
        Self {
            origin: initial,
            velocity: 0.0,
            target: initial,
            omega: 20.0,
            zeta: 1.0,
            started: Instant::now(),
            settled: true,
        }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn evaluate(&self, now: Instant) -> (f32, f32) {
        if self.settled {
            return (self.target, 0.0);
        }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f32();
        if elapsed >= settle_secs(self.omega, self.zeta) {
            return (self.target, 0.0);
        }
        sample_ode(self.origin, self.velocity, self.target, self.omega, self.zeta, elapsed)
    }

    pub fn is_settled(&self, now: Instant) -> bool {
        self.settled || now.saturating_duration_since(self.started).as_secs_f32() >= settle_secs(self.omega, self.zeta)
    }

    pub fn retarget(&mut self, now: Instant, target: f32, omega: f32, zeta: f32) {
        self.retarget_with_mode(now, target, omega, zeta, enabled(), springy(), speed_scale());
    }

    pub(crate) fn retarget_with_mode(
        &mut self,
        now: Instant,
        target: f32,
        omega: f32,
        zeta: f32,
        is_enabled: bool,
        is_springy: bool,
        scale: f32,
    ) {
        if !is_enabled {
            *self = Self {
                origin: target,
                velocity: 0.0,
                target,
                omega,
                zeta,
                started: now,
                settled: true,
            };
            return;
        }
        let (x, v) = self.evaluate(now);
        let eff_omega = omega * scale;
        let eff_zeta = if is_springy { zeta } else { zeta.max(1.0) };
        let already_there = (x - target).abs() < 1e-3 && v.abs() < 1e-2;
        *self = Self {
            origin: if already_there { target } else { x },
            velocity: if already_there { 0.0 } else { v },
            target,
            omega: eff_omega,
            zeta: eff_zeta,
            started: now,
            settled: already_there,
        };
    }
}

thread_local! {
    static SCALARS: RefCell<HashMap<(&'static str, u64), SpringTracker>> = RefCell::new(HashMap::new());
    static BLOOMS: RefCell<HashMap<u64, (Point<Pixels>, Instant)>> = RefCell::new(HashMap::new());
    static HOPS: RefCell<HashMap<u64, Instant>> = RefCell::new(HashMap::new());
}

pub fn spring_scalar(slot: &'static str, key: u64, target: f32, omega: f32, zeta: f32) -> (f32, bool) {
    let now = Instant::now();
    SCALARS.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() > 256 {
            map.retain(|_, t| !t.settled);
        }
        let tracker = map.entry((slot, key)).or_insert_with(|| SpringTracker::new(target));
        if (tracker.target() - target).abs() > 0.01 {
            tracker.retarget(now, target, omega, zeta);
        } else if !enabled() && !tracker.settled {
            tracker.retarget(now, target, omega, zeta);
        }
        let val = tracker.evaluate(now).0;
        let active = !tracker.is_settled(now);
        if !active {
            tracker.settled = true;
            tracker.origin = target;
            tracker.velocity = 0.0;
        }
        (val, active)
    })
}

pub fn rail_pill_bar(key: u64, target_h: f32, color: Hsla) -> AnyElement {
    let _ = spring_scalar("rail-pill", key, target_h, 24.0, 0.80);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (cur_h, animating) = spring_scalar("rail-pill", key, target_h, 24.0, 0.80);
            let h = cur_h.max(0.0);
            if h > 0.25 {
                let ph = z(h);
                let y = bounds.origin.y + (bounds.size.height - ph) * 0.5;
                let quad = Bounds::new(point(bounds.origin.x, y), size(z(4.0), ph));
                let radii = Corners {
                    top_left: px(0.0),
                    top_right: z(4.0),
                    bottom_right: z(4.0),
                    bottom_left: px(0.0),
                };
                window.paint_quad(fill(quad, color).corner_radii(radii));
            }
            if animating && window.is_window_active() {
                window.request_animation_frame();
            }
        },
    )
    .size_full()
    .into_any_element()
}

pub fn panel_spring() -> SpringConfig {
    let omega = 19.0 * speed_scale();
    let zeta = if springy() { 0.80 } else { 1.0 };
    SpringConfig::new(omega * omega, 2.0 * zeta * omega, 1.0)
}

pub fn retreat_spring() -> SpringConfig {
    let omega = 23.0 * speed_scale();
    SpringConfig::new(omega * omega, 2.0 * omega, 1.0)
}

pub fn sliding_vertical_bar(
    slot: &'static str,
    key: u64,
    target_y: f32,
    bar_h: f32,
    bar_w: f32,
    color: Hsla,
) -> AnyElement {
    let (cur_y, animating) = spring_scalar(slot, key, target_y, 24.0, 0.84);
    let corner = bar_w * 0.5;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let quad = Bounds::new(
                point(bounds.origin.x, bounds.origin.y + z(cur_y)),
                size(z(bar_w), z(bar_h)),
            );
            window.paint_quad(fill(quad, color).corner_radii(Corners::all(z(corner))));
            if animating && window.is_window_active() {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

pub fn trigger_bloom(key: u64, window_pos: Point<Pixels>) {
    if !enabled() {
        return;
    }
    BLOOMS.with(|cell| {
        cell.borrow_mut().insert(key, (window_pos, Instant::now()));
    });
}

pub fn bloom_layer(key: u64, radius: f32, tint: Hsla) -> Option<AnyElement> {
    if !enabled() {
        return None;
    }
    let has_bloom = BLOOMS.with(|cell| cell.borrow().contains_key(&key));
    if !has_bloom {
        return None;
    }
    let dur = scaled_duration(320.0);
    if dur.is_zero() {
        return None;
    }
    Some(
        div()
            .absolute()
            .inset_0()
            .size_full()
            .rounded(z(radius))
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let entry = BLOOMS.with(|cell| cell.borrow().get(&key).copied());
                        let Some((win_pt, started)) = entry else { return };
                        let elapsed = started.elapsed();
                        if elapsed >= dur {
                            BLOOMS.with(|cell| {
                                let mut map = cell.borrow_mut();
                                if map.get(&key).is_some_and(|(_, at)| *at == started) {
                                    map.remove(&key);
                                }
                            });
                            return;
                        }
                        let p = (elapsed.as_secs_f32() / dur.as_secs_f32().max(0.001)).clamp(0.0, 1.0);
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        let lx = (f32::from(win_pt.x - bounds.origin.x)).clamp(0.0, w);
                        let ly = (f32::from(win_pt.y - bounds.origin.y)).clamp(0.0, h);
                        let dx = lx.max(w - lx);
                        let dy = ly.max(h - ly);
                        let max_r = ((dx * dx + dy * dy).sqrt() * 1.05).min(180.0);
                        let r = (max_r * (0.14 + 0.86 * ease_out_cubic(p))).max(4.0);
                        let alpha = (1.0 - p).powf(1.5) * 0.20;
                        let ox = f32::from(bounds.origin.x) + lx;
                        let oy = f32::from(bounds.origin.y) + ly;
                        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                            for (scale, weight) in [(1.0f32, 0.20f32), (0.72, 0.26), (0.46, 0.28), (0.24, 0.26)] {
                                let ri = r * scale;
                                let mut c = tint;
                                c.a = (alpha * weight).clamp(0.0, 1.0);
                                let q = Bounds::new(point(px(ox - ri), px(oy - ri)), size(px(ri * 2.0), px(ri * 2.0)));
                                window.paint_quad(fill(q, c).corner_radii(Corners::all(px(ri))));
                            }
                        });
                        if window.is_window_active() {
                            window.request_animation_frame();
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

pub fn trigger_hop(key: u64) {
    if !springy() {
        return;
    }
    HOPS.with(|cell| {
        cell.borrow_mut().insert(key, Instant::now());
    });
}

pub fn hop_curve(t: f32) -> f32 {
    if t <= 0.0 || t >= 1.0 {
        return 0.0;
    }
    let lerp = |a: f32, b: f32, u: f32| a + (b - a) * u;
    if t < 0.10 {
        let u = t / 0.10;
        lerp(0.0, 1.5, u * u)
    } else if t < 0.38 {
        let u = (t - 0.10) / 0.28;
        lerp(1.5, -4.5, ease_out_cubic(u))
    } else if t < 0.68 {
        let u = (t - 0.38) / 0.30;
        lerp(-4.5, 0.0, u * u)
    } else if t < 0.84 {
        let u = (t - 0.68) / 0.16;
        lerp(0.0, -0.9, (std::f32::consts::PI * u * 0.5).sin())
    } else {
        let u = (t - 0.84) / 0.16;
        lerp(-0.9, 0.0, u * u)
    }
}

pub fn hop_wrap(key: u64, el: AnyElement) -> AnyElement {
    let dur = scaled_duration(380.0);
    if dur.is_zero() || !springy() {
        return el;
    }
    let started = HOPS.with(|cell| cell.borrow().get(&key).copied());
    let Some(at) = started else { return el };
    let elapsed = at.elapsed();
    if elapsed >= dur {
        HOPS.with(|cell| {
            let mut map = cell.borrow_mut();
            if map.get(&key).is_some_and(|t| *t == at) {
                map.remove(&key);
            }
        });
        return el;
    }
    let rem = dur.saturating_sub(elapsed);
    let done = elapsed.as_secs_f32() / dur.as_secs_f32().max(0.001);
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let base = *EPOCH.get_or_init(Instant::now);
    let stamp = at.saturating_duration_since(base).as_nanos() as u64;
    div()
        .child(el)
        .with_animation(
            ElementId::NamedInteger("aether-hop".into(), key ^ stamp),
            Animation::new(rem),
            move |d, t| {
                let p = (done + (1.0 - done) * t).clamp(0.0, 1.0);
                d.mt(z(hop_curve(p)))
            },
        )
        .into_any_element()
}

pub fn menu_enter(id: impl Into<ElementId>, generation: u64, el: Div) -> AnyElement {
    if !enabled() {
        return el.into_any_element();
    }
    let _ = id.into();
    el.present_transition(
        ElementId::NamedInteger("aether-menu-enter".into(), generation),
        Some(
            Transition::spring(panel_spring())
                .origin(0.5, 0.0)
                .scale(0.95, 1.0)
                .opacity(0.0, 1.0),
        ),
    )
    .into_any_element()
}

pub fn stagger_delay_ms(index: usize) -> f32 {
    (index.min(8)) as f32 * 12.0
}

pub fn stagger_item(generation: u64, index: usize, el: AnyElement) -> AnyElement {
    if !enabled() || index >= 12 {
        return el;
    }
    let dur = scaled_duration(140.0);
    let delay = scaled_duration(stagger_delay_ms(index));
    let id = ElementId::NamedInteger("menu-wave".into(), generation.wrapping_mul(31).wrapping_add(index as u64));
    div()
        .child(el)
        .present_transition(
            id,
            Some(
                Transition::ease(dur, crate::hover::IOS_EASE)
                    .delay(delay)
                    .opacity(0.0, 1.0)
                    .translate(point(px(0.), z(5.0)), point(px(0.), px(0.))),
            ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_retarget_preserves_position_and_velocity() {
        let t0 = Instant::now();
        let mut tracker = SpringTracker::new(0.0);
        tracker.retarget_with_mode(t0, 100.0, 18.0, 0.8, true, true, 1.0);
        let mid = t0 + Duration::from_millis(75);
        let (x_before, v_before) = tracker.evaluate(mid);
        assert!(x_before > 10.0 && x_before < 120.0);
        assert!(v_before.abs() > 1.0);

        tracker.retarget_with_mode(mid, 25.0, 22.0, 1.0, true, false, 1.0);
        let (x_after, v_after) = tracker.evaluate(mid);
        assert!((x_before - x_after).abs() < 1e-3);
        assert!((v_before - v_after).abs() < 1e-2);
    }

    #[test]
    fn calm_style_never_overshoots_and_off_snaps() {
        let t0 = Instant::now();
        let mut calm = SpringTracker::new(0.0);
        calm.retarget_with_mode(t0, 50.0, 19.0, 0.72, true, false, 1.0);
        for ms in (0..800).step_by(5) {
            let (x, _) = calm.evaluate(t0 + Duration::from_millis(ms));
            assert!(x <= 50.01, "calm overshot to {x} at {ms}ms");
        }
        let mut off = SpringTracker::new(0.0);
        off.retarget_with_mode(t0, 50.0, 19.0, 0.72, false, false, 1.0);
        assert_eq!(off.evaluate(t0).0, 50.0);
        assert!(off.is_settled(t0));
    }

    #[test]
    fn hop_curve_dips_hops_and_settles_to_zero() {
        assert_eq!(hop_curve(0.0), 0.0);
        assert!(hop_curve(0.10) > 1.0);
        assert!(hop_curve(0.38) < -4.0);
        assert!((hop_curve(0.68)).abs() < 1e-3);
        assert!(hop_curve(0.84) < -0.5);
        assert_eq!(hop_curve(1.0), 0.0);
    }

    #[test]
    fn stagger_delay_caps_cleanly() {
        assert_eq!(stagger_delay_ms(0), 0.0);
        assert_eq!(stagger_delay_ms(3), 36.0);
        assert_eq!(stagger_delay_ms(8), 96.0);
        assert_eq!(stagger_delay_ms(20), 96.0);
    }
}
