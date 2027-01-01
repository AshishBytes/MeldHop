//! MeldHop line icons. Coordinates share a 24-unit canvas and rounded stroke ends.
use super::*;
use egui::{Painter, Rect, vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Workspace,
    Files,
    Remote,
    Devices,
    Settings,
    Search,
    Filter,
    Plus,
    Clipboard,
    Pin,
    Bookmark,
    Grid,
    List,
    Refresh,
    Folder,
    File,
    Photo,
    Video,
    Check,
    Menu,
    Close,
    Keyboard,
    Colors,
    Layout,
    Accessibility,
    Info,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Mini,
    Expand,
    Send,
    History,
    Attach,
    Stop,
}

pub fn paint_icon(p: &Painter, r: Rect, kind: IconKind, color: Color32) {
    use IconKind::*;
    let s = r.width().min(r.height()) / 24.;
    let pt = |x: f32, y: f32| r.center() + vec2(x - 12., y - 12.) * s;
    let pen = Stroke::new((1.95 * s).clamp(1.25, 2.7), color);
    let dot = |x, y, r: f32| {
        p.circle_filled(pt(x, y), r * s, color);
    };
    let ring = |x, y, r: f32| {
        p.circle_stroke(pt(x, y), r * s, pen);
    };
    let rect = |x, y, w: f32, h: f32, r: f32| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h) * s),
            r * s,
            pen,
            egui::StrokeKind::Middle,
        );
    };
    let line = |xy: &[(f32, f32)]| {
        let points = xy.iter().map(|&(x, y)| pt(x, y)).collect::<Vec<_>>();
        if points.first() == points.last() {
            p.add(egui::Shape::closed_line(
                points[..points.len() - 1].to_vec(),
                pen,
            ));
        } else {
            p.circle_filled(points[0], pen.width / 2., color);
            p.circle_filled(points[points.len() - 1], pen.width / 2., color);
            p.add(egui::Shape::line(points, pen));
        }
    };
    match kind {
        Workspace => {
            line(&[
                (3.3, 10.8),
                (3.6, 9.6),
                (4.4, 8.7),
                (10.6, 3.7),
                (11.5, 3.2),
                (12.5, 3.2),
                (13.4, 3.7),
                (19.6, 8.7),
                (20.4, 9.6),
                (20.7, 10.8),
                (20.7, 18.6),
                (20.3, 20.),
                (19., 20.7),
                (5., 20.7),
                (3.7, 20.),
                (3.3, 18.6),
                (3.3, 10.8),
            ]);
            line(&[
                (9.1, 20.),
                (9.1, 14.),
                (9.6, 13.1),
                (10.4, 12.9),
                (13.6, 12.9),
                (14.4, 13.1),
                (14.9, 14.),
                (14.9, 20.),
            ]);
        }
        Files | Folder => {
            line(&[
                (5., 4.4),
                (9.2, 4.4),
                (10.2, 4.7),
                (12.3, 7.),
                (19., 7.),
                (20.2, 7.3),
                (21.1, 8.2),
                (21.4, 9.5),
                (21.4, 17.),
                (21.1, 18.2),
                (20.2, 19.1),
                (19., 19.5),
                (5., 19.5),
                (3.8, 19.1),
                (2.9, 18.2),
                (2.6, 17.),
                (2.6, 7.),
                (2.9, 5.7),
                (3.8, 4.8),
                (5., 4.4),
            ]);
            if kind == Files {
                line(&[(3.2, 10.), (20.8, 10.)]);
            }
        }
        Devices => {
            line(&[
                (10.6, 16.6),
                (4.7, 16.6),
                (3.5, 16.3),
                (2.5, 15.4),
                (2.2, 14.2),
                (2.2, 6.1),
                (2.5, 4.9),
                (3.4, 4.),
                (4.6, 3.7),
                (16.7, 3.7),
                (18., 4.1),
                (18.8, 5.),
                (19., 5.9),
            ]);
            line(&[(8., 16.6), (8., 20.)]);
            line(&[(5.5, 20.), (10.5, 20.)]);
            rect(13.6, 8.8, 8.3, 12.1, 2.);
            dot(17.75, 18.2, 0.75);
        }
        Remote => {
            rect(5., 2., 14., 20., 4.);
            ring(12., 9., 3.);
            for x in [9., 15.] {
                dot(x, 16.5, 1.1);
            }
        }
        Settings => {
            // A six-lobed gear with softened shoulders, legible at 16 px.
            let path = (0..72)
                .map(|i| {
                    let theta = i as f32 * std::f32::consts::TAU / 72.;
                    let r = 8.7 + 1.2 * (6. * theta).cos();
                    pt(12. + r * theta.sin(), 12. - r * theta.cos())
                })
                .collect();
            p.add(egui::Shape::closed_line(path, pen));
            ring(12., 12., 3.2);
        }
        Search => {
            ring(10.5, 10.5, 7.2);
            line(&[(16., 16.), (21., 21.)]);
        }
        Filter => {
            for (y, x) in [(5., 15.), (12., 8.), (19., 15.)] {
                line(&[(3., y), (x - 2.3, y)]);
                ring(x, y, 2.3);
                line(&[(x + 2.3, y), (21., y)]);
            }
        }
        Plus => {
            line(&[(4., 12.), (20., 12.)]);
            line(&[(12., 4.), (12., 20.)]);
        }
        Clipboard => {
            rect(8., 2.5, 8., 5., 1.8);
            line(&[
                (8., 5.),
                (5.5, 5.),
                (4., 6.5),
                (4., 20.),
                (5.5, 21.5),
                (18.5, 21.5),
                (20., 20.),
                (20., 6.5),
                (18.5, 5.),
                (16., 5.),
            ]);
            line(&[(8., 12.), (16., 12.)]);
            line(&[(8., 16.), (13., 16.)]);
        }
        Pin => {
            line(&[
                (10., 6.),
                (14., 2.),
                (22., 10.),
                (18., 14.),
                (16., 13.),
                (12., 17.),
                (11., 20.),
                (4., 13.),
                (7., 12.),
                (11., 8.),
                (10., 6.),
            ]);
            line(&[(8., 16.), (2.5, 21.5)]);
        }
        Bookmark => line(&[
            (5., 21.),
            (5., 5.),
            (5.5, 3.5),
            (7., 3.),
            (17., 3.),
            (18.5, 3.5),
            (19., 5.),
            (19., 21.),
            (12., 16.3),
            (5., 21.),
        ]),
        Grid => {
            for y in [3., 14.] {
                for x in [3., 14.] {
                    rect(x, y, 7., 7., 1.6);
                }
            }
        }
        List => {
            for y in [5., 12., 19.] {
                dot(4., y, 1.15);
                line(&[(9., y), (21., y)]);
            }
        }
        Refresh | History => {
            let arc: Vec<_> = (0..=31)
                .map(|i| {
                    let x = if kind == Refresh {
                        -0.5 - i as f32 * (5.5 / 31.)
                    } else {
                        3.64 + i as f32 * (5.5 / 31.)
                    };
                    (12. + 8.9 * x.cos(), 12. + 8.9 * x.sin())
                })
                .collect();
            if kind == History {
                line(&[(3., 3.), (3., 8.5), (8.5, 8.5)]);
                line(&[(12., 7.5), (12., 12.5), (15.5, 14.5)]);
            } else {
                line(&[(20.7, 2.8), (20.7, 8.5), (15., 8.5)]);
            }
            line(&arc);
        }
        Photo => {
            rect(2.5, 3., 19., 18., 3.);
            ring(8., 8.5, 1.6);
            line(&[(3., 18.), (8., 13.), (11., 16.), (16., 10.5), (21., 15.5)]);
        }
        Video => {
            rect(2.5, 4.5, 19., 15., 3.);
            line(&[(10., 9.), (15., 12.), (10., 15.), (10., 9.)]);
        }
        File => {
            line(&[
                (14., 2.),
                (6., 2.),
                (4., 4.),
                (4., 20.),
                (6., 22.),
                (18., 22.),
                (20., 20.),
                (20., 8.),
                (14., 2.),
                (14., 8.),
                (20., 8.),
            ]);
            line(&[(8., 13.), (16., 13.)]);
            line(&[(8., 17.), (13., 17.)]);
        }
        Check => line(&[(4., 12.4), (9.6, 18.), (20., 6.5)]),
        Menu => {
            for y in [5.5, 12., 18.5] {
                line(&[(3.8, y), (20.2, y)]);
            }
        }
        Close => {
            line(&[(5., 5.), (19., 19.)]);
            line(&[(5., 19.), (19., 5.)]);
        }
        Keyboard => {
            rect(2., 5., 20., 14., 2.4);
            for x in [6., 10., 14., 18.] {
                for y in [9., 12.] {
                    dot(x, y, 0.82);
                }
            }
            line(&[(9., 15.6), (15., 15.6)]);
        }
        Colors => {
            line(&[
                (12., 21.5),
                (8., 20.7),
                (4.8, 18.3),
                (3., 15.),
                (2.5, 11.),
                (4., 7.),
                (7.5, 4.),
                (12., 2.5),
                (16., 3.),
                (19.6, 5.2),
                (21.6, 9.),
                (21., 12.),
                (19., 14.),
                (15., 14.),
                (13.6, 15.),
                (13.4, 16.5),
                (14.6, 19.),
                (14., 20.9),
                (12., 21.5),
            ]);
            for (x, y) in [(6.9, 13.), (8.5, 8.), (13.2, 6.5), (17.3, 9.)] {
                dot(x, y, 1.3);
            }
        }
        Layout => {
            rect(2., 4., 20., 16., 2.6);
            line(&[(9., 4.), (9., 20.)]);
        }
        Accessibility => {
            ring(12., 4., 2.2);
            line(&[(3., 8.), (12., 9.5), (21., 8.)]);
            line(&[(12., 9.5), (12., 14.)]);
            line(&[(7., 21.5), (12., 14.), (17., 21.5)]);
        }
        Info => {
            ring(12., 12., 9.4);
            dot(12., 8., 1.2);
            line(&[(12., 11.5), (12., 16.5)]);
        }
        ChevronLeft => line(&[(15., 5.7), (8.7, 12.), (15., 18.3)]),
        ChevronRight => line(&[(9., 5.7), (15.3, 12.), (9., 18.3)]),
        ChevronUp => line(&[(5.7, 15.), (12., 8.7), (18.3, 15.)]),
        ChevronDown => line(&[(5.7, 9.), (12., 15.3), (18.3, 9.)]),
        Mini => {
            line(&[
                (8., 20.),
                (4.8, 20.),
                (3.2, 19.4),
                (2.6, 18.),
                (2.6, 6.),
                (3.3, 4.6),
                (5., 4.),
                (19., 4.),
                (20.5, 4.5),
                (21.4, 6.),
                (21.4, 8.),
            ]);
            p.rect_filled(
                Rect::from_min_max(pt(10., 11.), pt(22., 20.5)),
                1.9 * s,
                color,
            );
        }
        Expand => {
            line(&[(4., 10.), (4., 4.), (10., 4.)]);
            line(&[(14., 20.), (20., 20.), (20., 14.)]);
            line(&[(4., 4.), (10., 10.)]);
            line(&[(20., 20.), (14., 14.)]);
        }
        Send => {
            line(&[
                (3., 10.8),
                (3.4, 10.1),
                (20., 3.),
                (20.8, 3.2),
                (21., 4.),
                (13.9, 20.6),
                (13.2, 21.),
                (12.4, 20.4),
                (9.9, 14.1),
                (3.6, 11.6),
                (3., 10.8),
            ]);
            line(&[(9.9, 14.1), (20., 4.)]);
        }
        Attach => line(&[
            (20.6, 11.),
            (11., 20.6),
            (8., 21.7),
            (5.1, 21.),
            (3., 18.8),
            (2.4, 16.),
            (3.5, 13.),
            (13.7, 2.8),
            (16., 2.),
            (18.4, 2.8),
            (19.5, 5.),
            (18.6, 7.5),
            (9., 17.1),
            (7.6, 17.4),
            (6.6, 16.4),
            (6.9, 15.),
            (15., 6.9),
        ]),
        Stop => {
            p.rect_filled(
                Rect::from_center_size(pt(12., 12.), Vec2::splat(12. * s)),
                2. * s,
                color,
            );
        }
    }
}
