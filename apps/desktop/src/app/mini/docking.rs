//! Mini-window geometry, critically damped corner spring, momentum-filtered
//! two-finger swipe, 6-spot magnetic pill snap, and edge-aware expansion.
use super::{Cmd, Rect, SIZE, Vec2, egui, vec2};
use serde::{Deserialize, Serialize};

pub(super) const PILL_REST: Vec2 = vec2(216., 56.);
pub(super) const PILL_OPEN: Vec2 = vec2(394., 56.);
pub(super) const CARD_SIZE: Vec2 = vec2(356., 252.);
pub(super) const CARD_RADIUS: f32 = 22.;
const GAP: f32 = 16.;
const IDLE: f64 = 0.9;
const SNAP_DELAY: f64 = 0.30;
const SNAP_REACH: f32 = 24.;
const SPRING_RATE: f32 = 40.0; // 1.0 / 0.025 s settling constant

/// Saved physical position for a mini-window mode, surviving restarts and DPI changes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedPlace {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

#[derive(Default)]
pub(super) struct Dock {
    /// True when the window is in pill mode (shrunk or hovered-open capsule).
    pub pill: bool,
    /// True when the pill capsule is currently expanded to reveal controls (`PILL_OPEN`).
    pub pill_open: bool,
    /// True when the pill has expanded into the full floating `CARD_SIZE` card.
    pub card: bool,
    /// True when the card anchors its bottom edge (opens upward away from bottom taskbar).
    pub card_up: bool,
    /// Continuous horizontal anchor: `0.0` (left edge), `0.5` (center), `1.0` (right edge).
    pub alignment: f32,
    /// Smoothed pill expansion progress (`0.0` rest .. `1.0` open).
    pub pill_t: f32,
    /// Smoothed card morph progress (`0.0` capsule .. `1.0` card).
    pub card_t: f32,
    outside_since: Option<f64>,
    still_since: Option<(Rect, f64)>,
    landed: Option<(egui::Pos2, egui::Pos2)>,
    landed_now: bool,
    swipe: Swipe,
    slide: Option<CornerSlide>,
    last_frame: Option<f64>,
    /// Grace timestamp after programmatic resize/move so initial pre-move coords are not persisted.
    settle_until: f64,
    /// Last saved target position to avoid redundant DB writes.
    pub last_saved_strip: Option<SavedPlace>,
    pub last_saved_pill: Option<SavedPlace>,
}

struct CornerSlide {
    pos: egui::Pos2,
    to: egui::Pos2,
    velocity: Vec2,
    updated: f64,
    snapping: bool,
}

impl CornerSlide {
    fn new(pos: egui::Pos2, to: egui::Pos2, flick: Vec2, rate: f32, now: f64, snapping: bool) -> Self {
        let travel = to - pos;
        let len = travel.length();
        let speed = if len > 0.001 {
            let axis = travel / len;
            flick.dot(axis).clamp(0.0, (rate * len).min(3000.0))
        } else {
            0.0
        };
        let velocity = if len > 0.001 { (travel / len) * speed } else { Vec2::ZERO };
        Self {
            pos,
            to,
            velocity,
            updated: now,
            snapping,
        }
    }

    fn advance(&mut self, now: f64, rate: f32) {
        let dt = (now - self.updated).max(0.0) as f32;
        let offset = self.pos - self.to;
        // Exact critically damped spring solution sampled by elapsed time.
        let drift = (self.velocity + rate * offset) * dt;
        let decay = (-rate * dt).exp();
        self.pos = self.to + (offset + drift) * decay;
        self.velocity = (self.velocity - rate * drift) * decay;
        self.updated = now;
    }
}

#[derive(Default)]
struct Swipe {
    delta: Vec2,
    started: f64,
    last: Option<f64>,
    fired: bool,
}

impl Swipe {
    /// Fires at most once per touchpad gesture, ignoring jitter and momentum coast.
    fn push(&mut self, delta: Vec2, now: f64) -> Option<(Vec2, Vec2)> {
        let fresh = self.last.is_none_or(|t| now - t > 0.2);
        if fresh {
            self.delta = Vec2::ZERO;
            self.started = now;
            self.fired = false;
        }
        self.last = Some(now);
        self.delta += delta;
        let distance = self.delta.length();
        if self.fired || distance < 40. {
            return None;
        }
        self.fired = true;
        let elapsed = (now - self.started).max(1.0 / 60.0) as f32;
        let flick = self.delta / elapsed;
        // Cross-axis dead zone: straight swipes change only one axis; diagonals pick both.
        let axis = |along: f32, across: f32| {
            if along.abs() < across.abs() * 0.4 {
                0.
            } else {
                along.signum()
            }
        };
        let dir = vec2(
            axis(self.delta.x, self.delta.y),
            -axis(self.delta.y, self.delta.x),
        );
        Some((dir, flick))
    }
}

pub(super) fn window(ctx: &egui::Context) -> Rect {
    ctx.input(|i| i.viewport().outer_rect)
        .unwrap_or_else(|| ctx.viewport_rect())
}

pub(super) fn work_area(ctx: &egui::Context) -> Rect {
    let win = window(ctx);
    crate::system::monitor_work_area(win, ctx.pixels_per_point()).unwrap_or_else(|| {
        ctx.input(|i| i.viewport().monitor_size)
            .map(|size| Rect::from_min_size(egui::Pos2::ZERO, size))
            .unwrap_or(win)
    })
}

fn limit(pos: egui::Pos2, work: Rect, size: Vec2) -> egui::Pos2 {
    pos.clamp(work.min, (work.max - size).max(work.min))
}

fn origin_bounds(work: Rect, size: Vec2) -> Rect {
    let space = (work.size() - size).max(Vec2::ZERO);
    let inset = Vec2::splat(GAP).min(space * 0.5);
    Rect::from_min_max(work.min + inset, work.min + (space - inset))
}

/// Computes the 6 magnetic anchor positions: 4 corners plus top-center and bottom-center.
fn nearest_anchor(work: Rect, win: Rect, size: Vec2, reach: f32) -> Option<(egui::Pos2, bool)> {
    let bounds = origin_bounds(work, size);
    [bounds.left(), bounds.center().x, bounds.right()]
        .into_iter()
        .flat_map(|x| [egui::pos2(x, bounds.top()), egui::pos2(x, bounds.bottom())])
        .filter(|place| place.distance(win.min) <= reach)
        .min_by(|a, b| a.distance(win.min).total_cmp(&b.distance(win.min)))
        .map(|place| (place, win.center().y >= work.center().y))
}

/// Straight swipe moves one axis only; diagonal selects both corners.
pub(super) fn corner(work: Rect, win: Rect, size: Vec2, dir: Vec2) -> egui::Pos2 {
    let side = |axis: f32, center: f32, mid: f32| axis > 0. || (axis == 0. && center >= mid);
    let bounds = origin_bounds(work, size);
    let pos = egui::pos2(
        if side(dir.x, win.center().x, work.center().x) {
            bounds.right()
        } else {
            bounds.left()
        },
        if side(dir.y, win.center().y, work.center().y) {
            bounds.bottom()
        } else {
            bounds.top()
        },
    );
    limit(pos, work, size)
}

/// Computes horizontal edge alignment (`0.0` left, `0.5` center, `1.0` right).
pub(super) fn horizontal_alignment(work: Rect, win: Rect) -> f32 {
    let bounds = origin_bounds(work, win.size());
    if bounds.width() <= 1.0 {
        return 1.0;
    }
    ((win.left() - bounds.left()) / bounds.width()).clamp(0.0, 1.0)
}

fn resize_origin(work: Rect, win: Rect, size: Vec2) -> egui::Pos2 {
    let mut pos = win.min;
    // Preserve the two outer edges closest to the screen sides.
    for i in 0..2 {
        if win.center()[i] >= work.center()[i] {
            pos[i] = win.max[i] - size[i];
        }
    }
    limit(pos, work, size)
}

/// Rounds requested dimensions to whole device pixels so repeated resizes do not drift.
pub(super) fn native_size(size: Vec2, scale: f32) -> Vec2 {
    (size * scale).round() / scale
}

fn resize(ctx: &egui::Context, size: Vec2, pos: egui::Pos2) {
    ctx.send_viewport_cmd(Cmd::MinInnerSize(size));
    ctx.send_viewport_cmd(Cmd::InnerSize(size));
    ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
    ctx.request_repaint();
}

/// Returns the visible capsule rect inside the `PILL_OPEN` window, anchored by `alignment`.
pub(super) fn pill_rect(viewport: Rect, width: f32, alignment: f32) -> Rect {
    let left = egui::lerp(viewport.left()..=(viewport.right() - width).max(viewport.left()), alignment);
    Rect::from_min_size(egui::pos2(left, viewport.top()), vec2(width, PILL_REST.y))
}

impl Dock {
    pub fn open(
        &mut self,
        ctx: &egui::Context,
        work: Rect,
        prefer_pill: bool,
        saved_strip: Option<SavedPlace>,
        saved_pill: Option<SavedPlace>,
    ) {
        let scale = ctx.pixels_per_point();
        let now = ctx.input(|i| i.time);
        *self = Self {
            pill: prefer_pill,
            pill_open: false,
            card: false,
            alignment: 1.0,
            settle_until: now + 0.6,
            last_saved_strip: saved_strip,
            last_saved_pill: saved_pill,
            ..Self::default()
        };
        let target_size = if prefer_pill { PILL_OPEN } else { SIZE };
        let physical = native_size(target_size, scale);
        let saved = if prefer_pill { saved_pill } else { saved_strip };
        let pos = saved
            .map(|p| {
                let pt = egui::pos2(p.x / scale, p.y / scale);
                limit(pt, work, physical)
            })
            .unwrap_or_else(|| corner(work, window(ctx), physical, Vec2::splat(1.)));
        self.alignment = horizontal_alignment(work, Rect::from_min_size(pos, physical));
        self.card_up = pos.y + physical.y * 0.5 >= work.center().y;
        resize(ctx, target_size, pos);
    }

    pub fn snap_to_corner(&mut self, ctx: &egui::Context, dir: Vec2, motion: bool) {
        let win = window(ctx);
        let work = work_area(ctx);
        let target_size = self.window_size();
        let to = corner(work, win, native_size(target_size, ctx.pixels_per_point()), dir);
        self.alignment = horizontal_alignment(work, Rect::from_min_size(to, win.size()));
        self.card_up = to.y + win.height() * 0.5 >= work.center().y;
        if motion {
            self.slide = Some(CornerSlide::new(
                win.min,
                to,
                Vec2::ZERO,
                SPRING_RATE,
                ctx.input(|i| i.time),
                false,
            ));
        } else {
            self.slide = None;
            ctx.send_viewport_cmd(Cmd::OuterPosition(to));
        }
        ctx.request_repaint();
    }

    pub fn window_size(&self) -> Vec2 {
        if self.card {
            CARD_SIZE
        } else if self.pill {
            PILL_OPEN
        } else {
            SIZE
        }
    }

    pub fn can_save_place(&self, now: f64) -> bool {
        self.slide.is_none() && now >= self.settle_until
    }

    pub fn set_pill_mode(&mut self, ctx: &egui::Context, pill: bool) {
        if self.pill == pill && !self.card {
            return;
        }
        self.pill = pill;
        self.card = false;
        self.pill_open = false;
        self.pill_t = 0.0;
        self.card_t = 0.0;
        self.outside_since = None;
        self.still_since = None;
        self.landed = None;
        self.settle_until = ctx.input(|i| i.time) + 0.6;
        let size = if pill { PILL_OPEN } else { SIZE };
        let work = work_area(ctx);
        let win = window(ctx);
        let physical = native_size(size, ctx.pixels_per_point());
        let pos = resize_origin(work, win, physical);
        self.alignment = horizontal_alignment(work, Rect::from_min_size(pos, physical));
        self.card_up = pos.y + physical.y * 0.5 >= work.center().y;
        resize(ctx, size, pos);
    }

    pub fn set_card(&mut self, ctx: &egui::Context, open: bool) {
        if !self.pill || self.card == open {
            return;
        }
        let work = work_area(ctx);
        let win = window(ctx);
        self.card_up = win.center().y >= work.center().y;
        self.card = open;
        self.pill_open = false;
        self.outside_since = None;
        self.still_since = None;
        self.slide = None;
        self.settle_until = ctx.input(|i| i.time) + 0.6;
        let size = if open { CARD_SIZE } else { PILL_OPEN };
        let physical = native_size(size, ctx.pixels_per_point());
        let pos = resize_origin(work, win, physical);
        self.alignment = horizontal_alignment(work, Rect::from_min_size(pos, physical));
        resize(ctx, size, pos);
    }

    pub fn current_place(ctx: &egui::Context) -> Option<SavedPlace> {
        let scale = ctx.pixels_per_point();
        let outer = ctx.input(|i| i.viewport().outer_rect)?;
        Some(SavedPlace {
            x: outer.min.x * scale,
            y: outer.min.y * scale,
            scale,
        })
    }

    fn direction(&mut self, ctx: &egui::Context, allow_swipe: bool, now: f64) -> Option<(Vec2, Vec2)> {
        use egui::{Key, Modifiers};
        ctx.input_mut(|input| {
            for (key, dir) in [
                (Key::End, vec2(1., 1.)),
                (Key::ArrowLeft, vec2(-1., 0.)),
                (Key::ArrowRight, vec2(1., 0.)),
                (Key::ArrowUp, vec2(0., -1.)),
                (Key::ArrowDown, vec2(0., 1.)),
            ] {
                if input.consume_key(Modifiers::COMMAND, key) {
                    return Some((dir, Vec2::ZERO));
                }
            }
            if allow_swipe && input.pointer.hover_pos().is_some() && input.modifiers.is_none() {
                for event in &input.events {
                    if let egui::Event::MouseWheel { unit, delta, .. } = event {
                        let scale = match unit {
                            egui::MouseWheelUnit::Point => 1.,
                            egui::MouseWheelUnit::Line
                                if delta.x.fract() != 0. || delta.y.fract() != 0. =>
                            {
                                18.
                            }
                            _ => continue,
                        };
                        if let Some(res) = self.swipe.push(*delta * scale, now) {
                            return Some(res);
                        }
                    }
                }
            }
            None
        })
    }

    /// Returns `(current_visible_pill_rect_or_viewport, pill_or_strip_changed_pos)`.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        pill_enabled: bool,
        swipe: bool,
        pill_snap: bool,
        motion: bool,
        review: bool,
    ) {
        let now = ctx.input(|i| i.time);
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |prev| (now - prev).clamp(0.0, 0.1)) as f32;
        self.last_frame = Some(now);

        let viewport = ctx.viewport_rect();
        let win = window(ctx);
        let work = work_area(ctx);
        self.alignment = horizontal_alignment(work, win);
        if !self.card {
            self.card_up = win.center().y >= work.center().y;
        }

        // Sync mode toggle from Settings › Layout.
        if !pill_enabled && (self.pill || self.card) {
            self.set_pill_mode(ctx, false);
        }

        // Calculate the visible hit rect inside the viewport (for pill mode, only the active capsule).
        let active_capsule_w = egui::lerp(PILL_REST.x..=PILL_OPEN.x, self.pill_t);
        let hit_rect = if self.pill && !self.card {
            pill_rect(viewport, active_capsule_w, self.alignment)
        } else {
            viewport
        };

        let menu_open = egui::Popup::is_any_open(ctx);
        let (hovering, dragging, drop, keys) = ctx.input(|i| {
            (
                i.pointer.hover_pos().is_some_and(|pos| hit_rect.contains(pos)),
                i.pointer.any_down(),
                !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty(),
                i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::Enter),
            )
        });

        if review || dragging || drop || menu_open {
            self.slide = None;
            self.swipe = Swipe::default();
            self.still_since = None;
        } else if let Some((dir, flick)) = self.direction(ctx, swipe, now) {
            let to = corner(
                work,
                win,
                native_size(self.window_size(), ctx.pixels_per_point()),
                dir,
            );
            self.card_up = to.y + win.height() * 0.5 >= work.center().y;
            if let Some(slide) = &mut self.slide {
                slide.to = to;
                slide.snapping = false;
            } else if win.min != to {
                self.slide = Some(CornerSlide::new(win.min, to, flick, SPRING_RATE, now, false));
            }
        }

        // Magnetic 6-spot snap for pill mode when idle after a drag.
        if self.slide.is_none()
            && pill_snap
            && self.pill
            && !self.card
            && !dragging
            && !menu_open
            && !review
        {
            let landed_now = std::mem::take(&mut self.landed_now);
            let half_px = 0.5 / ctx.pixels_per_point();
            let since = match self.still_since {
                Some((at, since))
                    if at.min.distance(win.min) < half_px
                        && (at.size() - win.size()).length() < half_px =>
                {
                    since
                }
                _ => {
                    self.still_since = Some((win, now));
                    now
                }
            };
            if let Some((to, bottom)) =
                nearest_anchor(work, win, native_size(self.window_size(), ctx.pixels_per_point()), SNAP_REACH)
            {
                if landed_now {
                    self.landed = Some((win.min, to));
                }
                let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) <= half_px;
                if !near(win.min, to)
                    && !self
                        .landed
                        .is_some_and(|(at, sent)| near(at, win.min) && near(sent, to))
                {
                    let wait = SNAP_DELAY - (now - since);
                    if wait > 0.0 {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait.max(0.05)));
                    } else {
                        self.card_up = bottom;
                        self.slide = Some(CornerSlide::new(
                            win.min,
                            to,
                            Vec2::ZERO,
                            SPRING_RATE,
                            now,
                            true,
                        ));
                    }
                }
            }
        } else if dragging || menu_open {
            self.still_since = None;
        }

        if let Some(slide) = &mut self.slide {
            let half_px = 0.5 / ctx.pixels_per_point();
            let rate = if motion { SPRING_RATE } else { 1000.0 };
            slide.advance(now, rate);
            let settled = !motion
                || (slide.pos.distance(slide.to) <= half_px
                    && slide.velocity.length() <= rate * half_px);
            let pos = if settled {
                let to = slide.to;
                self.landed_now = slide.snapping;
                self.slide = None;
                to
            } else {
                ctx.request_repaint();
                slide.pos
            };
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
            self.outside_since = None;
            return;
        }

        // Collapse / expand state transitions.
        let keep_open = review
            || hovering
            || dragging
            || drop
            || keys
            || menu_open
            || ctx.memory(|m| m.focused().is_some());

        if !pill_enabled {
            self.outside_since = None;
            self.pill_open = false;
            self.pill_t = 0.0;
            self.card_t = 0.0;
            return;
        }

        if self.card {
            // Card stays open until user clicks back-to-pill or expands to full window.
            self.outside_since = None;
            let step = if motion { dt / 0.18 } else { 1.0 };
            if self.card_t < 1.0 {
                self.card_t = (self.card_t + step).min(1.0);
                ctx.request_repaint();
            }
            return;
        }

        self.card_t = 0.0;
        if !self.pill {
            if keep_open {
                self.outside_since = None;
            } else {
                let since = *self.outside_since.get_or_insert(now);
                let left = IDLE - (now - since);
                if left > 0. {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                } else {
                    self.set_pill_mode(ctx, true);
                }
            }
        } else {
            // In pill mode: smoothly expand capsule on hover, collapse back after short dwell.
            if keep_open {
                self.outside_since = None;
                self.pill_open = true;
            } else if self.pill_open {
                let since = *self.outside_since.get_or_insert(now);
                let left = 0.45 - (now - since);
                if left > 0. {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                } else {
                    self.pill_open = false;
                }
            }
            let target = if self.pill_open { 1.0 } else { 0.0 };
            let speed = if motion { dt / 0.17 } else { 1.0 };
            if (self.pill_t - target).abs() > 0.002 {
                if self.pill_t < target {
                    self.pill_t = (self.pill_t + speed).min(target);
                } else {
                    self.pill_t = (self.pill_t - speed).max(target);
                }
                ctx.request_repaint();
            } else {
                self.pill_t = target;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn uses_work_area_including_negative_origins_and_side_taskbars() {
        let work = Rect::from_min_max(pos2(-1536., 32.), pos2(-48., 864.));
        let win = Rect::from_min_size(pos2(-1500., 130.), vec2(800., 500.));
        let lower_right = corner(work, win, SIZE, vec2(1., 1.));
        assert_eq!(lower_right, pos2(-472., 730.));
        assert_eq!(corner(work, win, SIZE, vec2(1., 0.)), pos2(-472., 48.));
        let strip = Rect::from_min_size(lower_right, SIZE);
        let pill = Rect::from_min_size(resize_origin(work, strip, PILL_OPEN), PILL_OPEN);
        assert_eq!(strip.max, pill.max);
        assert_eq!(resize_origin(work, pill, SIZE), lower_right);
        assert_eq!(corner(work, strip, SIZE, vec2(-1., 0.)), pos2(-1520., 730.));
        assert_eq!(corner(work, strip, SIZE, vec2(0., -1.)), pos2(-472., 48.));
    }

    #[test]
    fn repeated_pill_resizes_keep_the_outer_corner_at_fractional_dpi() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let work = Rect::from_min_max(pos2(0., 0.), pos2(1920., 1020.) / scale);
            let mut current = Rect::from_min_size(
                work.max - Vec2::splat(GAP) - native_size(SIZE, scale),
                native_size(SIZE, scale),
            );
            let expected = current.max;
            for size in [PILL_OPEN, CARD_SIZE, SIZE].into_iter().cycle().take(60) {
                let target = native_size(size, scale);
                let origin = resize_origin(work, current, target);
                current = Rect::from_min_size((origin * scale).round() / scale, target);
                assert!((current.max - expected).abs().max_elem() < 0.01);
            }
        }
    }

    #[test]
    fn idle_strip_becomes_pill_and_stays_open_during_review() {
        let ctx = egui::Context::default();
        let mut dock = Dock::default();
        let frame = |dock: &mut Dock, time, size, events, review| {
            let mut raw = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            raw.viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .outer_rect = Some(Rect::from_min_size(pos2(80., 60.), size));
            ctx.run(raw, |ctx| dock.update(ctx, true, false, true, true, review))
                .viewport_output
                .remove(&egui::ViewportId::ROOT)
                .unwrap()
                .commands
        };
        assert!(frame(&mut dock, 0., SIZE, vec![], false).is_empty());
        assert!(frame(&mut dock, 0.6, SIZE, vec![], false).is_empty());
        assert!(frame(&mut dock, 1., SIZE, vec![], false).contains(&Cmd::InnerSize(PILL_OPEN)));
        assert!(dock.pill);
        // Hovering the visible rest pill expands capsule without resizing OS window.
        let hover_pt = pill_rect(
            Rect::from_min_size(egui::Pos2::ZERO, PILL_OPEN),
            PILL_REST.x,
            dock.alignment,
        )
        .center();
        assert!(
            frame(
                &mut dock,
                1.1,
                PILL_OPEN,
                vec![egui::Event::PointerMoved(hover_pt)],
                false
            )
            .is_empty()
        );
        assert!(dock.pill_open);
        // Returning to strip keeps it open during review.
        dock.set_pill_mode(&ctx, false);
        frame(&mut dock, 1.2, SIZE, vec![egui::Event::PointerGone], true);
        assert!(frame(&mut dock, 3., SIZE, vec![], true).is_empty());
        assert!(!dock.pill);
        frame(&mut dock, 3.1, SIZE, vec![], false);
        assert!(frame(&mut dock, 4.2, SIZE, vec![], false).contains(&Cmd::InnerSize(PILL_OPEN)));
    }

    #[test]
    fn spring_flick_brakes_smoothly_and_redirects_with_velocity() {
        let mut slide = CornerSlide::new(pos2(0., 0.), pos2(10., 0.), vec2(5000., 10.), 40., 0., false);
        assert_eq!(slide.velocity, vec2(400., 0.));
        let mut prev = slide.pos.x;
        for step in 1..=30 {
            slide.advance(step as f64 / 120., 40.);
            assert!((prev..=10.).contains(&slide.pos.x));
            prev = slide.pos.x;
        }
        assert!(slide.pos.distance(slide.to) < 0.01);
    }

    #[test]
    fn magnetic_snap_targets_corners_and_edge_middles_only() {
        let work = Rect::from_min_max(pos2(-1200., 50.), pos2(-200., 850.));
        let size = vec2(300., 56.);
        let snap = |from| nearest_anchor(work, Rect::from_min_size(from, size), size, 24.);
        assert_eq!(snap(pos2(-1170., 70.)), Some((pos2(-1184., 66.), false)));
        assert_eq!(snap(pos2(-860., 770.)), Some((pos2(-850., 778.), true)));
        assert_eq!(snap(pos2(-500., 785.)), Some((pos2(-516., 778.), true)));
        assert_eq!(snap(pos2(-900., 400.)), None);
    }

    #[test]
    fn swipe_ignores_jitter_and_momentum() {
        let mut s = Swipe::default();
        assert_eq!(s.push(vec2(-14., 5.), 0.), None);
        assert_eq!(s.push(vec2(-44., 0.), 0.04).map(|r| r.0), Some(vec2(-1., 0.)));
        assert_eq!(s.push(vec2(-100., 60.), 0.1), None);
        assert_eq!(s.push(vec2(57., 72.), 0.35).map(|r| r.0), Some(vec2(1., -1.)));
        assert_eq!(s.push(vec2(2., -64.), 0.7).map(|r| r.0), Some(vec2(0., 1.)));
    }
}
