//! Formes anticrénelées : panneaux arrondis, arcs, barres.

use std::f32::consts::PI;

use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::couleur::Couleur;

fn peinture(c: Couleur) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.skia());
    p.anti_alias = true;
    p
}

/// Contour d'un rectangle arrondi (trait d'épaisseur `ep`, à l'intérieur du cadre).
pub fn contour(pm: &mut Pixmap, x: f32, y: f32, l: f32, h: f32, r: f32, ep: f32, c: Couleur) {
    if ep <= 0.0 || c.a == 0 || l <= ep || h <= ep {
        return;
    }
    let d = ep / 2.0;
    if let Some(ch) = chemin_arrondi(x + d, y + d, l - ep, h - ep, (r - d).max(0.0)) {
        let trait_ = Stroke { width: ep, ..Stroke::default() };
        pm.stroke_path(&ch, &peinture(c), &trait_, Transform::identity(), None);
    }
}

pub fn chemin_arrondi(x: f32, y: f32, l: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.clamp(0.0, l.min(h) / 2.0);
    if r <= 0.0 {
        return Rect::from_xywh(x, y, l, h).map(PathBuilder::from_rect);
    }
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + l - r, y);
    pb.cubic_to(x + l - r + k, y, x + l, y + r - k, x + l, y + r);
    pb.line_to(x + l, y + h - r);
    pb.cubic_to(x + l, y + h - r + k, x + l - r + k, y + h, x + l - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Rectangle net (sans lissage), calé sur les pixels : des cases voisines se
/// touchent sans liseré (police pixel).
pub fn case(pm: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, c: Couleur) {
    let (x0, y0, x1, y1) = (x0.round(), y0.round(), x1.round(), y1.round());
    if x1 <= x0 || y1 <= y0 || c.a == 0 {
        return;
    }
    if let Some(r) = Rect::from_ltrb(x0, y0, x1, y1) {
        let mut p = peinture(c);
        p.anti_alias = false;
        pm.fill_rect(r, &p, Transform::identity(), None);
    }
}

/// Rectangle plein, coins arrondis de rayon `r`.
pub fn rectangle(pm: &mut Pixmap, x: f32, y: f32, l: f32, h: f32, r: f32, c: Couleur) {
    if l <= 0.0 || h <= 0.0 || c.a == 0 {
        return;
    }
    let r = r.clamp(0.0, l.min(h) / 2.0);
    let chemin = if r <= 0.0 {
        Rect::from_xywh(x, y, l, h).map(PathBuilder::from_rect)
    } else {
        // Coins en courbes de Bézier (k = 0,5523 ≈ quart de cercle)
        let k = r * 0.552_284_8;
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + l - r, y);
        pb.cubic_to(x + l - r + k, y, x + l, y + r - k, x + l, y + r);
        pb.line_to(x + l, y + h - r);
        pb.cubic_to(x + l, y + h - r + k, x + l - r + k, y + h, x + l - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        pb.finish()
    };
    if let Some(ch) = chemin {
        pm.fill_path(&ch, &peinture(c), FillRule::Winding, Transform::identity(), None);
    }
}

/// Arc de cercle (degrés, 0° = droite, sens horaire à l'écran) tracé avec
/// des extrémités arrondies.
pub fn arc(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, debut: f32, balayage: f32, ep: f32, c: Couleur) {
    if balayage.abs() < 0.01 || c.a == 0 {
        return;
    }
    let mut pb = PathBuilder::new();
    let n = (balayage.abs() / 90.0).ceil().max(1.0) as usize;
    let pas = balayage / n as f32 * PI / 180.0;
    let mut a = debut * PI / 180.0;
    pb.move_to(cx + r * a.cos(), cy + r * a.sin());
    for _ in 0..n {
        let b = a + pas;
        let k = 4.0 / 3.0 * (pas / 4.0).tan();
        let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
        pb.cubic_to(
            cx + r * (ca - k * sa), cy + r * (sa + k * ca),
            cx + r * (cb + k * sb), cy + r * (sb - k * cb),
            cx + r * cb, cy + r * sb,
        );
        a = b;
    }
    if let Some(ch) = pb.finish() {
        let trait_ = Stroke { width: ep, line_cap: LineCap::Round, ..Stroke::default() };
        pm.stroke_path(&ch, &peinture(c), &trait_, Transform::identity(), None);
    }
}

/// Dégradé vertical plein écran.
pub fn degrade(pm: &mut Pixmap, haut: Couleur, bas: Couleur) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let data = pm.data_mut();
    for y in 0..h {
        let t = if h > 1 { y as f32 / (h - 1) as f32 } else { 0.0 };
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        let px = [m(haut.r, bas.r), m(haut.g, bas.g), m(haut.b, bas.b), 255];
        for x in 0..w {
            data[(y * w + x) * 4..][..4].copy_from_slice(&px);
        }
    }
}
