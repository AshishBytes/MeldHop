//! Mini-window geometry in egui points. The monitor work area is queried
//! only when moving or resizing. A manual drag remains under Windows control.
use super::{Cmd, Rect, SIZE, Vec2, egui, vec2};

pub(super) const PILL: Vec2 = vec2(196., 48.);
const GAP: f32 = 16.;
const IDLE: f64 = 0.9;

#[derive(Default)]
pub(super) struct Dock {
    pub pill: bool,
    outside_since: Option<f64>,
    swipe: Swipe,
    slide: Option<Slide>,
}

struct Slide {
    from: egui::Pos2,
    to: egui::Pos2,
    start: f64,
}

#[derive(Default)]
struct Swipe {
    delta: Vec2,
    last: Option<f64>,
    fired: bool,
}

impl Swipe {
    // A precision touchpad emits a burst, often followed by momentum.
    // Fire once per burst, with a dead zone for cross-axis movement.
    fn push(&mut self, delta: Vec2, now: f64) -> Option<Vec2> {
        if self.last.is_none_or(|t| now - t > 0.2) {
            self.delta = Vec2::ZERO;
            self.fired = false;
        }
        self.last = Some(now);
        self.delta += delta;
        let distance = self.delta.abs().max_elem();
        if self.fired || distance < 48. {
            return None;
        }
        self.fired = true;
        let axis = |x: f32| {
            if x.abs() >= distance * 0.45 {
                x.signum()
            } else {
                0.
            }
        };
        Some(vec2(axis(self.delta.x), -axis(self.delta.y)))
    }
}

fn window(ctx: &egui::Context) -> Rect {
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

// A straight swipe changes one axis only. On the other axis keep the
// nearest row/column, including after a free drag.
fn corner(work: Rect, win: Rect, size: Vec2, dir: Vec2) -> egui::Pos2 {
    let side = |axis: f32, center: f32, mid: f32| axis > 0. || (axis == 0. && center >= mid);
    let low = work.min + Vec2::splat(GAP);
    let high = work.max - Vec2::splat(GAP) - size;
    let pos = egui::pos2(
        if side(dir.x, win.center().x, work.center().x) {
            high.x
        } else {
            low.x
        },
        if side(dir.y, win.center().y, work.center().y) {
            high.y
        } else {
            low.y
        },
    );
    limit(pos, work, size)
}

fn resize_origin(work: Rect, win: Rect, size: Vec2) -> egui::Pos2 {
    let mut pos = win.min;
    // Preserve the two outer edges, including arbitrary offsets from a drag.
    for i in 0..2 {
        if win.center()[i] >= work.center()[i] {
            pos[i] = win.max[i] - size[i];
        }
    }
    limit(pos, work, size)
}

// Win32 rounds each requested dimension to a whole device pixel. Account
// for that before subtracting it from a fixed edge, or the window drifts
// by one pixel on each hover cycle at 125% and 175% display scaling.
fn native_size(size: Vec2, scale: f32) -> Vec2 {
    (size * scale).round() / scale
}

fn resize(ctx: &egui::Context, size: Vec2, pos: egui::Pos2) {
    ctx.send_viewport_cmd(Cmd::MinInnerSize(size));
    ctx.send_viewport_cmd(Cmd::InnerSize(size));
    ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
    ctx.request_repaint();
}

impl Dock {
    pub fn open(&mut self, ctx: &egui::Context, work: Rect) {
        *self = Self::default();
        resize(
            ctx,
            SIZE,
            corner(
                work,
                window(ctx),
                native_size(SIZE, ctx.pixels_per_point()),
                Vec2::splat(1.),
            ),
        );
    }

    fn direction(&mut self, ctx: &egui::Context, allow_swipe: bool, now: f64) -> Option<Vec2> {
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
                    return Some(dir);
                }
            }
            if allow_swipe && input.pointer.hover_pos().is_some() && input.modifiers.is_none() {
                for event in &input.events {
                    if let egui::Event::MouseWheel { unit, delta, .. } = event {
                        let scale = match unit {
                            egui::MouseWheelUnit::Point => 1.,
                            egui::MouseWheelUnit::Line => 18.,
                            egui::MouseWheelUnit::Page => continue,
                        };
                        if let Some(dir) = self.swipe.push(*delta * scale, now) {
                            return Some(dir);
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
        collapse: bool,
        swipe: bool,
        motion: bool,
        review: bool,
    ) {
        let now = ctx.input(|i| i.time);
        let viewport = ctx.viewport_rect();
        let (hovering, dragging, drop, keys) = ctx.input(|i| {
            (
                i.pointer
                    .hover_pos()
                    .is_some_and(|pos| viewport.contains(pos)),
                i.pointer.any_down(),
                !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty(),
                i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::Enter),
            )
        });
        if review || dragging || drop {
            self.slide = None;
            self.swipe = Swipe::default();
        } else if let Some(dir) = self.direction(ctx, swipe, now) {
            let win = window(ctx);
            let to = corner(
                work_area(ctx),
                win,
                native_size(if self.pill { PILL } else { SIZE }, ctx.pixels_per_point()),
                dir,
            );
            let from = win.min;
            self.slide = Some(Slide {
                from,
                to,
                start: now,
            });
        }
        if let Some(slide) = &self.slide {
            let t = if motion {
                ((now - slide.start) / 0.19).clamp(0., 1.) as f32
            } else {
                1.
            };
            let pos = slide.from.lerp(slide.to, egui::emath::easing::cubic_out(t));
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
            if t >= 1. {
                self.slide = None;
            }
            self.outside_since = None;
            ctx.request_repaint();
            return;
        }
        let want_pill = if !collapse
            || review
            || hovering
            || dragging
            || drop
            || keys
            || ctx.memory(|m| m.focused().is_some())
        {
            self.outside_since = None;
            false
        } else {
            let since = *self.outside_since.get_or_insert(now);
            let left = IDLE - (now - since);
            if left > 0. {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            left <= 0.
        };
        if want_pill != self.pill {
            self.pill = want_pill;
            let size = if self.pill { PILL } else { SIZE };
            let physical = native_size(size, ctx.pixels_per_point());
            resize(
                ctx,
                size,
                resize_origin(work_area(ctx), window(ctx), physical),
            );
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
        let pill = Rect::from_min_size(resize_origin(work, strip, PILL), PILL);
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
            for size in [PILL, SIZE].into_iter().cycle().take(100) {
                let target = native_size(size, scale);
                let origin = resize_origin(work, current, target);
                current = Rect::from_min_size((origin * scale).round() / scale, target);
                assert!((current.max - expected).abs().max_elem() < 0.01);
            }
        }
    }

    #[test]
    fn idle_pill_opens_on_pointer_entry_and_stays_open_during_review() {
        let ctx = egui::Context::default();
        let mut dock = Dock::default();
        let mut frame = |time, size, events, review| {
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
            ctx.run(raw, |ctx| dock.update(ctx, true, false, true, review))
                .viewport_output
                .remove(&egui::ViewportId::ROOT)
                .unwrap()
                .commands
        };
        assert!(frame(0., SIZE, vec![], false).is_empty());
        assert!(frame(0.6, SIZE, vec![], false).is_empty());
        assert!(frame(1., SIZE, vec![], false).contains(&Cmd::InnerSize(PILL)));
        assert!(
            frame(
                1.1,
                PILL,
                vec![egui::Event::PointerMoved(pos2(10., 20.))],
                false
            )
            .contains(&Cmd::InnerSize(SIZE))
        );
        frame(1.2, SIZE, vec![egui::Event::PointerGone], true);
        assert!(frame(3., SIZE, vec![], true).is_empty());
        assert!(frame(3.1, SIZE, vec![], false).is_empty());
        assert!(frame(4.2, SIZE, vec![], false).contains(&Cmd::InnerSize(PILL)));
    }

    #[test]
    fn swipe_ignores_jitter_and_momentum() {
        let mut s = Swipe::default();
        assert_eq!(s.push(vec2(-14., 5.), 0.), None);
        assert_eq!(s.push(vec2(-44., 0.), 0.04), Some(vec2(-1., 0.)));
        assert_eq!(s.push(vec2(-100., 60.), 0.1), None);
        assert_eq!(s.push(vec2(57., 72.), 0.35), Some(vec2(1., -1.)));
        assert_eq!(s.push(vec2(2., -64.), 0.7), Some(vec2(0., 1.)));
    }
}
