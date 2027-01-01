//! Original ambient visual effects, frosted surface frames, soft shadows,
//! and motion helpers for MeldHop Desktop.

use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, pos2, vec2};

use super::theme::{BgMode, Palette, ThemeLook, glass_effects_enabled, high_contrast_enabled};

static MOTION_SPEED: AtomicU32 = AtomicU32::new(f32::to_bits(1.0));
static MOTION_FADE: AtomicU32 = AtomicU32::new(f32::to_bits(1.0));

/// Sets the global motion multiplier (0.0 when Reduce Motion is enabled).
pub fn set_motion_speed(speed: f32) {
    MOTION_SPEED.store(f32::to_bits(speed.clamp(0.0, 2.0)), Ordering::Relaxed);
}

/// Sets the active theme's motion fade factor (0.3 to 1.0).
pub fn set_motion_fade(fade: f32) {
    MOTION_FADE.store(f32::to_bits(fade.clamp(0.3, 1.0)), Ordering::Relaxed);
}

/// Combined motion multiplier (`speed * theme_fade`).
pub fn motion() -> f32 {
    let speed = f32::from_bits(MOTION_SPEED.load(Ordering::Relaxed));
    let fade = f32::from_bits(MOTION_FADE.load(Ordering::Relaxed));
    speed * fade
}

/// Smooth cubic ease-out curve.
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// State passed to the ambient backdrop renderer.
#[derive(Clone, Copy, Debug, Default)]
pub struct BackdropState {
    /// Elapsed wall time in seconds for slow ambient drift.
    pub time_secs: f64,
    /// Whether ambient drift is allowed this frame.
    pub animate: bool,
}

/// Returns true when the ambient wash should schedule periodic repaints.
pub fn backdrop_should_animate(look: &ThemeLook, reduce_motion: bool, tint_enabled: bool) -> bool {
    tint_enabled
        && !reduce_motion
        && !high_contrast_enabled()
        && look.bg_mode == BgMode::Ambient
        && look.motion_fade > 0.0
}

/// Paints the window backdrop according to the active `ThemeLook`.
/// Uses a smooth, multi-lobe CPU mesh with subtle vignette and corner-safe
/// interpolation so it runs natively on wgpu/DX12 without custom shader state.
pub fn paint_backdrop(
    painter: &egui::Painter,
    rect: Rect,
    p: &Palette,
    look: &ThemeLook,
    state: BackdropState,
) {
    let base = look.canvas(p);
    painter.rect_filled(rect, 0, base);

    if high_contrast_enabled() || look.bg_mode == BgMode::Solid {
        return;
    }

    let (cool_base, warm_base, strength) = if p.is_dark {
        (look.cool_dark, look.warm_dark, look.wash_dark)
    } else {
        (look.cool_light, look.warm_light, look.wash_light)
    };
    if strength <= 0.001 {
        return;
    }

    let moving = state.animate && look.bg_mode == BgMode::Ambient && motion() > 0.0;
    let phase = if moving {
        (state.time_secs * 0.14 * look.motion_fade as f64) as f32
    } else {
        0.0
    };

    // Three slowly drifting atmospheric lobes inspired by frosted media windows.
    let drift = |freq: f32, offset: f32| (phase * freq + offset).sin();
    let cool_center = pos2(
        0.24 + 0.09 * drift(0.85, 0.0),
        0.22 + 0.07 * drift(0.62, 1.4),
    );
    let warm_center = pos2(
        0.74 + 0.08 * drift(0.71, 2.2),
        0.30 + 0.08 * drift(0.54, 0.7),
    );
    let bloom_center = pos2(
        0.48 + 0.12 * drift(0.47, 4.1),
        0.76 + 0.07 * drift(0.79, 3.0),
    );

    let cool = cool_base.lerp_to_gamma(p.primary_container, if p.is_dark { 0.28 } else { 0.16 });
    let warm = warm_base.lerp_to_gamma(p.secondary_container, if p.is_dark { 0.36 } else { 0.22 });
    let bloom = p.primary_container.lerp_to_gamma(warm_base, 0.35);

    let cols = if moving { 18u32 } else { 14u32 };
    let rows = if moving { 12u32 } else { 10u32 };
    let mut mesh = egui::Mesh::default();

    for y in 0..=rows {
        let v = y as f32 / rows as f32;
        for x in 0..=cols {
            let u = x as f32 / cols as f32;

            let lobe = |center: Pos2, rx: f32, ry: f32| -> f32 {
                let dx = (u - center.x) / rx;
                let dy = (v - center.y) / ry;
                (-1.35 * (dx * dx + dy * dy)).exp()
            };

            let w_cool = lobe(cool_center, 0.56, 0.62);
            let w_warm = lobe(warm_center, 0.52, 0.58);
            let w_bloom = lobe(bloom_center, 0.60, 0.52) * 0.45;
            let total = (w_cool + w_warm + w_bloom).max(0.0001);

            let mixed = cool
                .lerp_to_gamma(warm, (w_warm / total).clamp(0.0, 1.0))
                .lerp_to_gamma(bloom, (w_bloom / total).clamp(0.0, 1.0));

            let coverage = (w_cool * 0.85 + w_warm * 0.78 + w_bloom * 0.65).clamp(0.0, 1.0);
            // Gentle edge vignette keeps titles and controls calm near the corners.
            let cx = (u - 0.5) * 2.0;
            let cy = (v - 0.42) * 2.0;
            let vignette = (1.0 - (cx * cx + cy * cy) * 0.14).clamp(0.72, 1.0);

            let mut color =
                base.lerp_to_gamma(mixed, (coverage * strength * vignette).clamp(0.0, 0.92));

            // Tiny deterministic ±1 LSB dither to soften 8-bit banding.
            if look.dither {
                let hash = ((x.wrapping_mul(73) ^ y.wrapping_mul(151)) & 3) as i16 - 1;
                let bump = |ch: u8| (ch as i16 + hash).clamp(0, 255) as u8;
                color = Color32::from_rgb(bump(color.r()), bump(color.g()), bump(color.b()));
            }

            mesh.colored_vertex(rect.min + vec2(rect.width() * u, rect.height() * v), color);
            if x > 0 && y > 0 {
                let stride = cols + 1;
                let i = y * stride + x;
                mesh.add_triangle(i - stride - 1, i - stride, i);
                mesh.add_triangle(i - stride - 1, i, i - 1);
            }
        }
    }
    painter.add(mesh);
}

/// Paints a soft layered shadow behind rounded artwork tiles or floating pills.
pub fn paint_soft_shadow(painter: &egui::Painter, rect: Rect, radius: f32, strength: f32) {
    if high_contrast_enabled() || strength <= 0.01 {
        return;
    }
    let layers = [(10.0, 4.0, 0.14), (5.0, 2.0, 0.22), (2.0, 1.0, 0.26)];
    for (spread, dy, alpha) in layers {
        let a = (alpha * strength * 255.0).clamp(0.0, 255.0) as u8;
        painter.rect_filled(
            rect.expand(spread).translate(vec2(0.0, dy)),
            radius + spread * 0.75,
            Color32::from_black_alpha(a),
        );
    }
}

/// Subtle top specular rim highlight drawn over translucent dark/glass cards.
pub fn paint_specular_border(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    p: &Palette,
    border_alpha: f32,
) {
    if high_contrast_enabled() {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, p.outline),
            egui::StrokeKind::Inside,
        );
        return;
    }
    if border_alpha <= 0.001 {
        return;
    }
    let border = if p.is_dark {
        Color32::from_white_alpha((border_alpha * 255.0).clamp(0.0, 255.0) as u8)
    } else {
        Color32::from_black_alpha((border_alpha * 140.0).clamp(0.0, 255.0) as u8)
    };
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
}

/// Soft elevation shadow calibrated for floating menus, drawers, and dialogs.
pub fn soft_shadow(p: &Palette, strength: f32) -> egui::epaint::Shadow {
    if high_contrast_enabled() || strength <= 0.01 {
        return egui::epaint::Shadow::NONE;
    }
    let base_alpha = if p.is_dark { 120.0 } else { 44.0 };
    egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 1,
        color: Color32::from_black_alpha((base_alpha * strength).clamp(0.0, 255.0) as u8),
    }
}

/// Builds a translucent frosted-surface fill preserving strong readability.
pub fn frosted_fill(base: Color32, alpha: f32, is_dark: bool) -> Color32 {
    let eff = if glass_effects_enabled() && !high_contrast_enabled() {
        alpha.clamp(0.42, 1.0)
    } else {
        1.0
    };
    let tint = if is_dark {
        Color32::from_rgb(base.r(), base.g(), base.b())
    } else {
        base
    };
    Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (eff * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_functions_are_bounded() {
        for t in [-0.5, 0.0, 0.5, 1.0, 1.5] {
            let cubic = ease_out_cubic(t);
            assert!(
                (0.0..=1.0).contains(&cubic),
                "ease_out_cubic({t}) = {cubic}"
            );
        }
    }

    #[test]
    fn motion_multiplier_respects_speed_and_fade() {
        set_motion_speed(0.5);
        set_motion_fade(0.8);
        assert!((motion() - 0.4).abs() < 0.001);
        set_motion_speed(0.0);
        assert_eq!(motion(), 0.0);
        set_motion_speed(1.0);
        set_motion_fade(1.0);
        assert_eq!(motion(), 1.0);
    }

    #[test]
    fn backdrop_animation_policy() {
        let mut look = ThemeLook::atmosphere();
        assert!(backdrop_should_animate(&look, false, true));
        assert!(!backdrop_should_animate(&look, true, true));
        assert!(!backdrop_should_animate(&look, false, false));
        look.bg_mode = BgMode::Solid;
        assert!(!backdrop_should_animate(&look, false, true));
    }
}
