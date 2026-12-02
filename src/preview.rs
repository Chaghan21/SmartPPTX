//! Animerad förhandsvisning av vald övergång mellan två exempelbilder.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::app::theme;
use crate::transitions::{PreviewKind, Transition};

const HOLD: f32 = 1.2;

struct Slide {
    bg: Color32,
    fg: Color32,
    num: &'static str,
}

const A: Slide = Slide { bg: Color32::from_rgb(0x1f, 0x4f, 0xb8), fg: Color32::from_rgb(0xdb, 0xe6, 0xff), num: "1" };
const B: Slide = Slide { bg: Color32::from_rgb(0x7a, 0x3c, 0xc8), fg: Color32::from_rgb(0xf0, 0xe2, 0xff), num: "2" };

pub fn show(ui: &mut egui::Ui, t: Transition, trans_secs: f32, animate: bool) {
    let w = ui.available_width().min(360.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
    let painter = ui.painter_at(rect);

    // En cykel: visa A, övergång A->B, visa B, övergång B->A.
    let d = trans_secs.max(0.05);
    let period = 2.0 * (HOLD + d);
    let time = ui.ctx().input(|i| i.time) as f32 % period;
    let (from, to, local) = if time < period / 2.0 { (&A, &B, time) } else { (&B, &A, time - period / 2.0) };
    let p = ((local - HOLD) / d).clamp(0.0, 1.0);
    let p = p * p * (3.0 - 2.0 * p); // mjuk start/slut

    draw(&painter, rect, from, to, t.preview_kind(), p);
    painter.rect_stroke(rect, 8.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    painter.text(rect.left_bottom() + vec2(8.0, -6.0), Align2::LEFT_BOTTOM, "Förhandsvisning", FontId::proportional(11.0), Color32::from_white_alpha(150));

    if animate {
        ui.ctx().request_repaint();
    }
}

fn draw(painter: &egui::Painter, rect: Rect, from: &Slide, to: &Slide, kind: PreviewKind, p: f32) {
    match kind {
        PreviewKind::Cut => slide(painter, rect, rect, if p < 0.5 { from } else { to }, 1.0),
        PreviewKind::Fade => {
            slide(painter, rect, rect, from, 1.0);
            slide(painter, rect, rect, to, p);
        }
        PreviewKind::FadeThrough { white } => {
            let c = if white { Color32::WHITE } else { Color32::BLACK };
            let (s, a) = if p < 0.5 { (from, p * 2.0) } else { (to, (1.0 - p) * 2.0) };
            slide(painter, rect, rect, s, 1.0);
            painter.rect_filled(rect, 8.0, c.gamma_multiply(a));
        }
        PreviewKind::Wipe { dx, dy } => {
            slide(painter, rect, rect, from, 1.0);
            let (w, h) = (rect.width(), rect.height());
            let reveal = match (dx, dy) {
                (x, _) if x < 0.0 => Rect::from_min_max(pos2(rect.right() - w * p, rect.top()), rect.max),
                (x, _) if x > 0.0 => Rect::from_min_max(rect.min, pos2(rect.left() + w * p, rect.bottom())),
                (_, y) if y < 0.0 => Rect::from_min_max(pos2(rect.left(), rect.bottom() - h * p), rect.max),
                _ => Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + h * p)),
            };
            slide(&painter.with_clip_rect(reveal.intersect(rect)), rect, rect, to, 1.0);
        }
        PreviewKind::Slide { dx } => {
            let shift = Vec2::new(dx * rect.width() * p, 0.0);
            slide(painter, rect, rect.translate(shift), from, 1.0);
            slide(painter, rect, rect.translate(shift - Vec2::new(dx * rect.width(), 0.0)), to, 1.0);
        }
        PreviewKind::Circle { open } => {
            let max_r = rect.size().length() / 2.0;
            let (base, top, r) = if open { (from, to, p * max_r) } else { (to, from, (1.0 - p) * max_r) };
            slide(painter, rect, rect, base, 1.0);
            painter.circle_filled(rect.center(), r, top.bg);
            if r > rect.height() * 0.3 {
                big_number(painter, rect, top, 1.0);
            }
        }
    }
}

/// Ritar en stiliserad "bild" i `r` (kan ligga utanför `clip` vid skjut-övergångar).
fn slide(painter: &egui::Painter, clip: Rect, r: Rect, s: &Slide, alpha: f32) {
    if alpha <= 0.0 || !clip.intersects(r) {
        return;
    }
    let painter = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    painter.rect_filled(r, 8.0, s.bg.gamma_multiply(alpha));
    let fg = s.fg.gamma_multiply(alpha);
    // rubrik + textrader
    let x0 = r.left() + r.width() * 0.08;
    let line = |y: f32, w: f32, h: f32| {
        painter.rect_filled(Rect::from_min_size(Pos2::new(x0, r.top() + r.height() * y), vec2(r.width() * w, r.height() * h)), 3.0, fg.gamma_multiply(0.85));
    };
    line(0.14, 0.45, 0.08);
    for (i, w) in [0.6, 0.52, 0.57].iter().enumerate() {
        line(0.36 + i as f32 * 0.12, *w, 0.04);
    }
    big_number(&painter, r, s, alpha);
}

fn big_number(painter: &egui::Painter, r: Rect, s: &Slide, alpha: f32) {
    painter.text(
        pos2(r.right() - r.width() * 0.14, r.bottom() - r.height() * 0.2),
        Align2::CENTER_CENTER,
        s.num,
        FontId::proportional(r.height() * 0.32),
        s.fg.gamma_multiply(alpha),
    );
}
