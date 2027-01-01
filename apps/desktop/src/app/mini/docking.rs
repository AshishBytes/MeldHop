//! Mini-window geometry using a fixed padded HWND (`PILL_WINDOW`) clipped live
//! via Win32 `SetWindowRgn` so hover expansion, card morphing, and drag-and-drop
//! expansion never resize or flicker the OS window. Includes a critically damped
//! corner spring, momentum-filtered two-finger swipe, 6-spot magnetic pill snap,
//! and per-mode saved placement anchored to the visible pill rect.
use super::{Cmd, Rect, SIZE, Vec2, egui, vec2};
use serde::{Deserialize, Serialize};

pub(super) const PILL_REST: Vec2 = vec2(216., 56.);
pub(super) const PILL_OPEN: Vec2 = vec2(394., 56.);
pub(super) const CARD_SIZE: Vec2 = vec2(356., 252.);
pub(super) const CARD_RADIUS: f32 = 22.;
pub(super) const CARD_TRAVEL: f32 = CARD_SIZE.y - PILL_REST.y;
pub(super) const PILL_PAD: f32 = CARD_TRAVEL;
pub(super) const PILL_WINDOW: Vec2 = vec2(PILL_OPEN.x + 2., PILL_REST.y + 2. + 2. * PILL_PAD);

const PILL_OUTER_SIZE: Vec2 = vec2(PILL_WINDOW.x, PILL_REST.y + 2.);
const GAP: f32 = 16.;
const IDLE: f64 = 0.9;
const HOVER_DWELL: f64 = 0.42;
const DRAG_LEAVE_DWELL: f64 = 0.35;
const SNAP_DELAY: f64 = 0.30;
const SNAP_REACH: f32 = 24.;
const SPRING_RATE: f32 = 40.0; // 1.0 / 0.025 s settling constant

/// Saved physical position of the visible strip or visible pill (excluding `PILL_PAD`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedPlace {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

#[derive(Default)]
pub(super) struct Dock {
    /// True when the window is in the padded pill/card mode (`PILL_WINDOW`).
    pub pill: bool,
    /// True when the pill capsule is expanded horizontally (`PILL_OPEN`).
    pub pill_open: bool,
    /// True when the user explicitly opened the card (or dropped files onto the pill).
    pub card: bool,
    /// True while a dragged file is hovering over the pill/card to auto-expand it.
    pub drag_card: bool,
    /// True when the card opens upward from the pill (toward the top of the screen).
    pub card_up: bool,
    /// Continuous horizontal anchor: `0.0` (left), `0.5` (center), `1.0` (right).
    pub alignment: f32,
    /// Raw pill horizontal expansion (`0.0` rest .. `1.0` open).
    pub pill_t: f32,
    /// Raw card morph progress (`0.0` pill .. `1.0` card).
    pub card_t: f32,
    /// Timestamp when the card was explicitly opened (used for click-guard settling).
    pub card_opened_at: f64,
    outside_since: Option<f64>,
    drag_left_since: Option<f64>,
    still_since: Option<(Rect, f64)>,
    landed: Option<(egui::Pos2, egui::Pos2)>,
    landed_now: bool,
    swipe: Swipe,
    slide: Option<CornerSlide>,
    last_frame: Option<f64>,
    /// Grace timestamp after programmatic resize/move so pre-move coords are never saved.
    settle_until: f64,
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
    fn new(
        pos: egui::Pos2,
        to: egui::Pos2,
        flick: Vec2,
        rate: f32,
        now: f64,
        snapping: bool,
    ) -> Self {
        let travel = to - pos;
        let len = travel.length();
        let speed = if len > 0.001 {
            let axis = travel / len;
            flick.dot(axis).clamp(0.0, (rate * len).min(3000.0))
        } else {
            0.0
        };
        let velocity = if len > 0.001 {
            (travel / len) * speed
        } else {
            Vec2::ZERO
        };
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

/// Converts a padded `PILL_WINDOW` outer rect to the visible pill outer rect (removing `PILL_PAD`).
fn visible_pill_outer(win: Rect) -> Rect {
    Rect::from_min_max(win.min + vec2(0., PILL_PAD), win.max - vec2(0., PILL_PAD))
}

/// 6 magnetic anchors: 4 corners + top-center + bottom-center, evaluated on the visible pill.
fn nearest_anchor(work: Rect, visible: Rect, size: Vec2, reach: f32) -> Option<(egui::Pos2, bool)> {
    let bounds = origin_bounds(work, size);
    [bounds.left(), bounds.center().x, bounds.right()]
        .into_iter()
        .flat_map(|x| [egui::pos2(x, bounds.top()), egui::pos2(x, bounds.bottom())])
        .filter(|place| place.distance(visible.min) <= reach)
        .min_by(|a, b| a.distance(visible.min).total_cmp(&b.distance(visible.min)))
        .map(|place| (place, visible.center().y >= work.center().y))
}

/// Straight swipe changes one axis only; diagonal selects both corners.
pub(super) fn corner(work: Rect, visible: Rect, size: Vec2, dir: Vec2) -> egui::Pos2 {
    let side = |axis: f32, center: f32, mid: f32| axis > 0. || (axis == 0. && center >= mid);
    let bounds = origin_bounds(work, size);
    let pos = egui::pos2(
        if side(dir.x, visible.center().x, work.center().x) {
            bounds.right()
        } else {
            bounds.left()
        },
        if side(dir.y, visible.center().y, work.center().y) {
            bounds.bottom()
        } else {
            bounds.top()
        },
    );
    limit(pos, work, size)
}

/// Horizontal anchor: `0.0` left edge (grows right), `0.5` center, `1.0` right edge (grows left).
pub(super) fn horizontal_alignment(work: Rect, visible: Rect) -> f32 {
    let bounds = origin_bounds(work, visible.size());
    if bounds.width() <= 1.0 {
        return 1.0;
    }
    ((visible.left() - bounds.left()) / bounds.width()).clamp(0.0, 1.0)
}

/// Decides whether the card opens upward from the pill (true unless only below has room).
pub(super) fn opens_up(work: Rect, win: Rect) -> bool {
    let pill_top = win.min.y + 1.0 + PILL_PAD;
    let fits_up = pill_top - CARD_TRAVEL >= work.top();
    let fits_down = pill_top + CARD_SIZE.y <= work.bottom();
    fits_up || !fits_down
}

fn resize_origin(work: Rect, visible: Rect, size: Vec2) -> egui::Pos2 {
    let mut pos = visible.min;
    for i in 0..2 {
        if visible.center()[i] >= work.center()[i] {
            pos[i] = visible.max[i] - size[i];
        }
    }
    limit(pos, work, size)
}

pub(super) fn native_size(size: Vec2, scale: f32) -> Vec2 {
    (size * scale).round() / scale
}

fn resize(ctx: &egui::Context, size: Vec2, pos: egui::Pos2) {
    ctx.send_viewport_cmd(Cmd::MinInnerSize(size));
    ctx.send_viewport_cmd(Cmd::InnerSize(size));
    ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
    ctx.request_repaint();
}

/// Visible capsule rect inside the `PILL_WINDOW` viewport, vertically centered in `PILL_PAD`.
pub(super) fn pill_rect(viewport: Rect, width: f32, alignment: f32) -> Rect {
    let left = egui::lerp(
        (viewport.left() + 1.0)..=(viewport.right() - 1.0 - width).max(viewport.left() + 1.0),
        alignment,
    );
    Rect::from_min_size(
        egui::pos2(left, viewport.top() + 1.0 + PILL_PAD),
        vec2(width, PILL_REST.y),
    )
}

/// Expanded card rect inside the `PILL_WINDOW` viewport, anchored above or below the pill.
pub(super) fn card_rect(viewport: Rect, up: bool, alignment: f32) -> Rect {
    let left = egui::lerp(
        (viewport.left() + 1.0)..=(viewport.right() - 1.0 - CARD_SIZE.x).max(viewport.left() + 1.0),
        alignment,
    );
    let top = viewport.top() + 1.0 + if up { 0.0 } else { PILL_PAD };
    Rect::from_min_size(egui::pos2(left, top), CARD_SIZE)
}

/// Live morphed `(rect, corner_radius)` inside `viewport` from smoothed `pill_t` and `card_t`.
pub(super) fn morph_geometry(
    viewport: Rect,
    open_t: f32,
    grow_t: f32,
    up: bool,
    alignment: f32,
) -> (Rect, f32) {
    let width = egui::lerp(PILL_REST.x..=PILL_OPEN.x, open_t);
    let small = pill_rect(viewport, width, alignment);
    let card = card_rect(viewport, up, alignment);
    let rect = Rect::from_min_max(
        small.min.lerp(card.min, grow_t),
        small.max.lerp(card.max, grow_t),
    );
    let radius = egui::lerp((PILL_REST.y * 0.5)..=CARD_RADIUS, grow_t);
    (rect, radius)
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
            alignment: 1.0,
            settle_until: now + 0.6,
            last_saved_strip: saved_strip,
            last_saved_pill: saved_pill,
            ..Self::default()
        };
        let pad_vec = vec2(0., if prefer_pill { PILL_PAD } else { 0. });
        let vis_size = native_size(if prefer_pill { PILL_OUTER_SIZE } else { SIZE }, scale);
        let saved = if prefer_pill { saved_pill } else { saved_strip };
        let vis_pos = saved
            .map(|p| limit(egui::pos2(p.x / scale, p.y / scale), work, vis_size))
            .unwrap_or_else(|| corner(work, window(ctx), vis_size, Vec2::splat(1.)));
        let win_pos = vis_pos - pad_vec;
        let win_size = if prefer_pill { PILL_WINDOW } else { SIZE };
        self.alignment = horizontal_alignment(work, Rect::from_min_size(vis_pos, vis_size));
        self.card_up = opens_up(work, win_pos_rect(win_pos, win_size));
        resize(ctx, win_size, win_pos);
    }

    pub fn card_target_open(&self) -> bool {
        self.card || self.drag_card
    }

    pub fn morphed_rect(&self, viewport: Rect) -> (Rect, f32) {
        let open = super::visual::ease_out_cubic(self.pill_t);
        let grow = super::visual::ease_out_cubic(self.card_t);
        morph_geometry(viewport, open, grow, self.card_up, self.alignment)
    }

    pub fn can_save_place(&self, now: f64) -> bool {
        self.slide.is_none() && now >= self.settle_until
    }

    pub fn current_place(ctx: &egui::Context, is_pill: bool) -> Option<SavedPlace> {
        let scale = ctx.pixels_per_point();
        let outer = ctx.input(|i| i.viewport().outer_rect)?;
        let y_pt = if is_pill {
            outer.min.y + PILL_PAD
        } else {
            outer.min.y
        };
        Some(SavedPlace {
            x: outer.min.x * scale,
            y: y_pt * scale,
            scale,
        })
    }

    pub fn snap_to_corner(&mut self, ctx: &egui::Context, dir: Vec2, motion: bool) {
        let win = window(ctx);
        let work = work_area(ctx);
        let scale = ctx.pixels_per_point();
        let pad_vec = vec2(0., if self.pill { PILL_PAD } else { 0. });
        let visible = if self.pill {
            visible_pill_outer(win)
        } else {
            win
        };
        let vis_size = native_size(if self.pill { PILL_OUTER_SIZE } else { SIZE }, scale);
        let vis_to = corner(work, visible, vis_size, dir);
        let to = vis_to - pad_vec;
        self.alignment = horizontal_alignment(work, Rect::from_min_size(vis_to, vis_size));
        self.card_up = opens_up(work, Rect::from_min_size(to, win.size()));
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

    pub fn set_pill_mode(&mut self, ctx: &egui::Context, pill: bool) {
        if self.pill == pill {
            return;
        }
        let work = work_area(ctx);
        let win = window(ctx);
        let scale = ctx.pixels_per_point();
        let current_visible = if self.pill {
            visible_pill_outer(win)
        } else {
            win
        };
        let target_visible = native_size(if pill { PILL_OUTER_SIZE } else { SIZE }, scale);
        let vis_pos = resize_origin(work, current_visible, target_visible);
        let pad_vec = vec2(0., if pill { PILL_PAD } else { 0. });
        let win_pos = vis_pos - pad_vec;
        let win_size = if pill { PILL_WINDOW } else { SIZE };

        self.pill = pill;
        self.pill_open = false;
        self.card = false;
        self.drag_card = false;
        self.pill_t = 0.0;
        self.card_t = 0.0;
        self.outside_since = None;
        self.drag_left_since = None;
        self.still_since = None;
        self.landed = None;
        self.slide = None;
        self.settle_until = ctx.input(|i| i.time) + 0.6;
        self.alignment = horizontal_alignment(work, Rect::from_min_size(vis_pos, target_visible));
        self.card_up = opens_up(work, Rect::from_min_size(win_pos, win_size));
        resize(ctx, win_size, win_pos);
    }

    pub fn set_card(&mut self, ctx: &egui::Context, open: bool) {
        if !self.pill {
            return;
        }
        if open {
            if !self.card && !self.drag_card {
                let win = window(ctx);
                let work = work_area(ctx);
                self.card_up = opens_up(work, win);
            }
            self.card = true;
            self.drag_card = false;
            self.card_opened_at = ctx.input(|i| i.time);
            self.outside_since = None;
            self.drag_left_since = None;
        } else {
            self.card = false;
            self.drag_card = false;
            self.drag_left_since = None;
        }
        ctx.request_repaint();
    }

    fn direction(
        &mut self,
        ctx: &egui::Context,
        allow_swipe: bool,
        now: f64,
    ) -> Option<(Vec2, Vec2)> {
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
        let scale = ctx.pixels_per_point();
        let visible = if self.pill {
            visible_pill_outer(win)
        } else {
            win
        };
        self.alignment = horizontal_alignment(work, visible);
        if self.card_t <= 0.01 && !self.card && !self.drag_card {
            self.card_up = opens_up(work, win);
        }

        if !pill_enabled && self.pill {
            self.set_pill_mode(ctx, false);
        }

        // Never call `Popup::is_any_open` inside `ctx.input` (non-reentrant RwLock).
        let menu_open = egui::Popup::is_any_open(ctx);
        let (hit_rect, _) = if self.pill {
            self.morphed_rect(viewport)
        } else {
            (viewport, 16.0)
        };
        let (hovering, dragging, hovering_files, dropped_files, keys) = ctx.input(|i| {
            (
                i.pointer
                    .hover_pos()
                    .is_some_and(|pos| hit_rect.contains(pos)),
                i.pointer.any_down(),
                !i.raw.hovered_files.is_empty(),
                !i.raw.dropped_files.is_empty(),
                i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::Enter),
            )
        });

        // File drag-over / drop expansion (stays inside the fixed padded HWND — zero resize flash).
        if self.pill {
            if dropped_files {
                self.set_card(ctx, true);
            } else if hovering_files {
                if !self.drag_card && !self.card {
                    self.card_up = opens_up(work, win);
                    self.card_opened_at = now;
                }
                self.drag_card = true;
                self.drag_left_since = None;
                self.pill_open = true;
            } else if self.drag_card {
                let since = *self.drag_left_since.get_or_insert(now);
                let left = DRAG_LEAVE_DWELL - (now - since);
                if left > 0. {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                } else {
                    self.drag_card = false;
                    self.drag_left_since = None;
                }
            }
        }

        let drop_active = hovering_files || dropped_files;
        if review || dragging || drop_active || menu_open {
            self.slide = None;
            self.swipe = Swipe::default();
            self.still_since = None;
        } else if let Some((dir, flick)) = self.direction(ctx, swipe, now) {
            let pad_vec = vec2(0., if self.pill { PILL_PAD } else { 0. });
            let vis_size = native_size(if self.pill { PILL_OUTER_SIZE } else { SIZE }, scale);
            let vis_to = corner(work, visible, vis_size, dir);
            let to = vis_to - pad_vec;
            self.card_up = opens_up(work, Rect::from_min_size(to, win.size()));
            if let Some(slide) = &mut self.slide {
                slide.to = to;
                slide.snapping = false;
            } else if win.min != to {
                self.slide = Some(CornerSlide::new(
                    win.min,
                    to,
                    flick,
                    SPRING_RATE,
                    now,
                    false,
                ));
            }
        }

        // Magnetic 6-spot snap for pill mode (evaluated on visible pill rect, not padded HWND).
        if self.slide.is_none()
            && pill_snap
            && self.pill
            && !self.card_target_open()
            && !dragging
            && !menu_open
            && !review
            && !drop_active
        {
            let landed_now = std::mem::take(&mut self.landed_now);
            let half_px = 0.5 / scale;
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
            let vis_size = native_size(PILL_OUTER_SIZE, scale);
            if let Some((vis_to, bottom)) = nearest_anchor(work, visible, vis_size, SNAP_REACH) {
                let to = vis_to - vec2(0., PILL_PAD);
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
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                            wait.max(0.05),
                        ));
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
        } else if dragging || menu_open || drop_active {
            self.still_since = None;
        }

        if let Some(slide) = &mut self.slide {
            let half_px = 0.5 / scale;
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

        let focused = ctx.memory(|m| m.focused().is_some());
        let keep_open =
            review || hovering || dragging || drop_active || keys || menu_open || focused;

        if !pill_enabled {
            self.outside_since = None;
            self.pill_open = false;
            self.pill_t = 0.0;
            self.card_t = 0.0;
            return;
        }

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
            return;
        }

        // Pill mode: smoothly drive `pill_t` (hover expand 0.18 s) and `card_t` (card morph 0.28 s).
        let want_open = keep_open || self.card_target_open();
        if want_open {
            self.outside_since = None;
            self.pill_open = true;
        } else if self.pill_open {
            let since = *self.outside_since.get_or_insert(now);
            let left = HOVER_DWELL - (now - since);
            if left > 0. {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            } else {
                self.pill_open = false;
            }
        }

        let open_target = if self.pill_open || self.card_target_open() {
            1.0
        } else {
            0.0
        };
        let card_target = if self.card_target_open() { 1.0 } else { 0.0 };
        let open_step = if motion { dt / 0.18 } else { 1.0 };
        let card_step = if motion {
            dt / if self.drag_card { 0.22 } else { 0.28 }
        } else {
            1.0
        };

        let mut animating = false;
        if (self.pill_t - open_target).abs() > 0.002 {
            self.pill_t = move_toward(self.pill_t, open_target, open_step);
            animating = true;
        } else {
            self.pill_t = open_target;
        }
        if (self.card_t - card_target).abs() > 0.002 {
            self.card_t = move_toward(self.card_t, card_target, card_step);
            animating = true;
        } else {
            self.card_t = card_target;
        }
        if animating {
            ctx.request_repaint();
        }
    }
}

fn move_toward(cur: f32, target: f32, max_delta: f32) -> f32 {
    if cur < target {
        (cur + max_delta).min(target)
    } else {
        (cur - max_delta).max(target)
    }
}

fn win_pos_rect(pos: egui::Pos2, size: Vec2) -> Rect {
    Rect::from_min_size(pos, size)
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
        let pill =
            Rect::from_min_size(resize_origin(work, strip, PILL_OUTER_SIZE), PILL_OUTER_SIZE);
        assert_eq!(strip.max, pill.max);
        assert_eq!(resize_origin(work, pill, SIZE), lower_right);
    }

    #[test]
    fn padded_morph_keeps_pill_anchored_to_edge() {
        let vp = Rect::from_min_size(pos2(0., 0.), PILL_WINDOW);
        let (rest, r0) = morph_geometry(vp, 0.0, 0.0, true, 1.0);
        let (open, r1) = morph_geometry(vp, 1.0, 0.0, true, 1.0);
        let (card, r2) = morph_geometry(vp, 1.0, 1.0, true, 1.0);
        assert!((rest.right() - open.right()).abs() < 0.01);
        assert!((open.right() - card.right()).abs() < 0.01);
        assert!((open.bottom() - card.bottom()).abs() < 0.01);
        assert_eq!((r0, r1, r2), (28.0, 28.0, CARD_RADIUS));
        let (card_down, _) = morph_geometry(vp, 1.0, 1.0, false, 0.0);
        assert!((rest.top() - card_down.top()).abs() < 0.01);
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
            for size in [PILL_OUTER_SIZE, SIZE].into_iter().cycle().take(60) {
                let target = native_size(size, scale);
                let origin = resize_origin(work, current, target);
                current = Rect::from_min_size((origin * scale).round() / scale, target);
                assert!((current.max - expected).abs().max_elem() < 0.01);
            }
        }
    }

    #[test]
    fn idle_strip_becomes_padded_pill_and_drag_hover_expands_card_without_resizing() {
        let ctx = egui::Context::default();
        let mut dock = Dock::default();
        let frame = |dock: &mut Dock, time, size, events, hovered_files, review| {
            let mut raw = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                hovered_files,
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
        assert!(frame(&mut dock, 0., SIZE, vec![], vec![], false).is_empty());
        assert!(
            frame(&mut dock, 1., SIZE, vec![], vec![], false)
                .contains(&Cmd::InnerSize(PILL_WINDOW))
        );
        assert!(dock.pill);
        // Hovering a dragged file over the pill auto-expands into the drop card with zero resize.
        let dragged = vec![egui::HoveredFile::default()];
        let cmds = frame(&mut dock, 1.1, PILL_WINDOW, vec![], dragged, false);
        assert!(cmds.iter().all(|c| !matches!(c, Cmd::InnerSize(_))));
        assert!(dock.drag_card);
        // Dragging away clears `drag_card` after the leave dwell.
        frame(&mut dock, 1.2, PILL_WINDOW, vec![], vec![], false);
        assert!(dock.drag_card);
        frame(&mut dock, 1.7, PILL_WINDOW, vec![], vec![], false);
        assert!(!dock.drag_card);
    }

    #[test]
    fn spring_flick_brakes_smoothly_and_magnetic_snap_works() {
        let mut slide = CornerSlide::new(
            pos2(0., 0.),
            pos2(10., 0.),
            vec2(5000., 10.),
            40.,
            0.,
            false,
        );
        assert_eq!(slide.velocity, vec2(400., 0.));
        for step in 1..=30 {
            slide.advance(step as f64 / 120., 40.);
        }
        assert!(slide.pos.distance(slide.to) < 0.01);

        let work = Rect::from_min_max(pos2(-1200., 50.), pos2(-200., 850.));
        let size = PILL_OUTER_SIZE;
        assert_eq!(
            nearest_anchor(
                work,
                Rect::from_min_size(pos2(-1170., 70.), size),
                size,
                24.
            ),
            Some((pos2(-1184., 66.), false))
        );
        assert_eq!(
            nearest_anchor(
                work,
                Rect::from_min_size(pos2(-900., 400.), size),
                size,
                24.
            ),
            None
        );
    }
}
