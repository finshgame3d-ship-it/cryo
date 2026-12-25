//! Aperçu de la toile RGB : l'effet en fond, et par-dessus la silhouette de
//! chaque appareil avec ses LED allumées de la couleur envoyée.

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use super::elements::{self, Element};
use super::{ConfigRgb, EtatRgb, Placement, TOILE_H, TOILE_L};

fn peinture(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(r, g, b, a));
    p.anti_alias = true;
    p
}

/// Rectangle aux coins arrondis.
fn arrondi(x: f32, y: f32, l: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(l / 2.0).min(h / 2.0).max(0.0);
    let k = 0.552_284_8 * r;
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

fn cercle(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    PathBuilder::from_circle(cx, cy, r.max(0.5))
}

struct Pinceau<'a> {
    pm: &'a mut Pixmap,
    /// Opacité de la silhouette (appareil désactivé : plus transparent).
    alpha: u8,
    /// Rotation de l'élément.
    t: Transform,
}

impl Pinceau<'_> {
    fn remplir(&mut self, chemin: Option<tiny_skia::Path>, c: [u8; 3]) {
        if let Some(p) = chemin {
            self.pm.fill_path(&p, &peinture(c[0], c[1], c[2], self.alpha), FillRule::Winding, self.t, None);
        }
    }

    fn contour(&mut self, chemin: Option<tiny_skia::Path>, c: [u8; 4], epaisseur: f32) {
        if let Some(p) = chemin {
            let s = Stroke { width: epaisseur, ..Stroke::default() };
            self.pm.stroke_path(&p, &peinture(c[0], c[1], c[2], c[3]), &s, self.t, None);
        }
    }
}

const CORPS: [u8; 3] = [18, 21, 27];
const SOMBRE: [u8; 3] = [10, 12, 16];
const DETAIL: [u8; 3] = [34, 39, 48];
const BORD: [u8; 4] = [255, 255, 255, 34];

/// Dessine la silhouette d'un élément dans son rectangle (en pixels).
fn silhouette(pi: &mut Pinceau, forme: &str, p: &Placement, l: f32, h: f32) {
    let (x, y, w, hh) = (p.x * l, p.y * h, p.l * l, p.h * h);
    match forme {
        "ventilateur" => {
            let (centres, r) = elements::ventilateurs(p);
            for (cx, cy) in centres {
                let (cx, cy, r) = (cx * l, cy * h, r * h);
                pi.remplir(arrondi(cx - r, cy - r, 2.0 * r, 2.0 * r, r * 0.22), CORPS);
                pi.contour(arrondi(cx - r, cy - r, 2.0 * r, 2.0 * r, r * 0.22), BORD, 1.0);
                pi.remplir(cercle(cx, cy, r * 0.92), SOMBRE);
                // Pales
                for i in 0..7 {
                    let a = std::f32::consts::TAU * i as f32 / 7.0;
                    let (ca, sa) = (a.cos(), a.sin());
                    let (cb, sb) = ((a + 0.55).cos(), (a + 0.55).sin());
                    let mut pb = PathBuilder::new();
                    pb.move_to(cx + ca * r * 0.25, cy + sa * r * 0.25);
                    pb.quad_to(cx + cb * r * 0.5, cy + sb * r * 0.5, cx + (a + 0.9).cos() * r * 0.72, cy + (a + 0.9).sin() * r * 0.72);
                    pb.line_to(cx + (a + 0.35).cos() * r * 0.72, cy + (a + 0.35).sin() * r * 0.72);
                    pb.close();
                    pi.remplir(pb.finish(), DETAIL);
                }
                pi.remplir(cercle(cx, cy, r * 0.26), [26, 30, 38]);
            }
        }
        "aio" => {
            let r = (w.min(hh)) * 0.5;
            let (cx, cy) = (x + w / 2.0, y + hh / 2.0);
            pi.remplir(cercle(cx, cy, r), CORPS);
            pi.contour(cercle(cx, cy, r), BORD, 1.0);
            pi.remplir(cercle(cx, cy, r * 0.64), SOMBRE);
            pi.contour(cercle(cx, cy, r * 0.64), [255, 255, 255, 18], 1.0);
        }
        "ram" => {
            pi.remplir(arrondi(x, y, w, hh, 3.0), CORPS);
            pi.contour(arrondi(x, y, w, hh, 3.0), BORD, 1.0);
            if w >= hh {
                pi.remplir(arrondi(x + w * 0.03, y + hh * 0.3, w * 0.94, hh * 0.4, 2.0), DETAIL);
            } else {
                pi.remplir(arrondi(x + w * 0.3, y + hh * 0.02, w * 0.4, hh * 0.96, 2.0), DETAIL);
            }
        }
        "gpu" => {
            pi.remplir(arrondi(x, y, w, hh, 6.0), CORPS);
            pi.contour(arrondi(x, y, w, hh, 6.0), BORD, 1.0);
            pi.remplir(Rect::from_xywh(x, y + hh * 0.08, w * 0.035, hh * 0.84).map(PathBuilder::from_rect), [58, 64, 76]);
            pi.remplir(arrondi(x + w * 0.28, y + hh * 0.09, w * 0.69, hh * 0.14, 3.0), DETAIL);
            let r = (hh * 0.33).min(w * 0.16);
            for fx in [0.4, 0.75] {
                let (cx, cy) = (x + w * fx, y + hh * 0.62);
                pi.remplir(cercle(cx, cy, r), SOMBRE);
                pi.remplir(cercle(cx, cy, r * 0.3), DETAIL);
            }
        }
        "clavier" => {
            pi.remplir(arrondi(x, y, w, hh, 8.0), CORPS);
            pi.contour(arrondi(x, y, w, hh, 8.0), BORD, 1.0);
        }
        "souris" => {
            let r = w.min(hh) * 0.5;
            pi.remplir(arrondi(x, y, w, hh, r), CORPS);
            pi.contour(arrondi(x, y, w, hh, r), BORD, 1.0);
            let mut pb = PathBuilder::new();
            pb.move_to(x + w / 2.0, y + 2.0);
            pb.line_to(x + w / 2.0, y + hh * 0.36);
            pi.contour(pb.finish(), [255, 255, 255, 30], 1.0);
            pi.remplir(arrondi(x + w * 0.42, y + hh * 0.12, w * 0.16, hh * 0.13, w * 0.08), DETAIL);
        }
        "tapis" => {
            pi.remplir(arrondi(x, y, w, hh, 10.0), [14, 16, 21]);
            pi.contour(arrondi(x, y, w, hh, 10.0), BORD, 1.0);
        }
        "casque" => {
            let mut pb = PathBuilder::new();
            pb.move_to(x + w * 0.2, y + hh * 0.55);
            pb.cubic_to(x + w * 0.2, y - hh * 0.05, x + w * 0.8, y - hh * 0.05, x + w * 0.8, y + hh * 0.55);
            pi.contour(pb.finish(), [40, 45, 55, 255], (w * 0.07).max(3.0));
            for fx in [0.2, 0.8] {
                let r = (w * 0.25).min(hh * 0.3);
                pi.remplir(cercle(x + w * fx, y + hh * 0.65, r), CORPS);
                pi.contour(cercle(x + w * fx, y + hh * 0.65, r), BORD, 1.0);
            }
        }
        "boite" => {
            pi.remplir(arrondi(x, y, w, hh, 6.0), CORPS);
            pi.contour(arrondi(x, y, w, hh, 6.0), BORD, 1.0);
            pi.remplir(arrondi(x + w * 0.1, y + hh * 0.08, w * 0.8, hh * 0.84, 4.0), SOMBRE);
        }
        _ => {
            let r = w.min(hh) * 0.5;
            pi.remplir(arrondi(x, y, w, hh, r), CORPS);
            pi.contour(arrondi(x, y, w, hh, r), BORD, 1.0);
        }
    }
}

/// Fond : l'effet sur toute la toile, agrandi en douceur et un peu assombri.
fn fond(pm: &mut Pixmap, toile: &[[u8; 3]]) {
    let (l, h) = (pm.width() as usize, pm.height() as usize);
    let data = pm.data_mut();
    if toile.len() != TOILE_L * TOILE_H {
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&[7, 9, 13, 255]);
        }
        return;
    }
    for j in 0..h {
        let fy = ((j as f32 + 0.5) * TOILE_H as f32 / h as f32 - 0.5).clamp(0.0, (TOILE_H - 1) as f32);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(TOILE_H - 1);
        for i in 0..l {
            let fx = ((i as f32 + 0.5) * TOILE_L as f32 / l as f32 - 0.5).clamp(0.0, (TOILE_L - 1) as f32);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(TOILE_L - 1);
            let (a, b, c, d) = (toile[y0 * TOILE_L + x0], toile[y0 * TOILE_L + x1], toile[y1 * TOILE_L + x0], toile[y1 * TOILE_L + x1]);
            let o = (j * l + i) * 4;
            for k in 0..3 {
                let haut = a[k] as f32 + (b[k] as f32 - a[k] as f32) * tx;
                let bas = c[k] as f32 + (d[k] as f32 - c[k] as f32) * tx;
                data[o + k] = ((haut + (bas - haut) * ty) * 0.55) as u8;
            }
            data[o + 3] = 255;
        }
    }
}

/// L'aperçu complet, en RGBA (l × h).
pub fn dessiner(cfg: &ConfigRgb, etat: &EtatRgb, selection: &str, l: u32, h: u32) -> Vec<u8> {
    let Some(mut pm) = Pixmap::new(l, h) else { return vec![0; (l * h * 4) as usize] };
    fond(&mut pm, &etat.toile);
    let (lf, hf) = (l as f32, h as f32);
    for e in &etat.elements {
        let Some(p) = cfg.placements.iter().find(|p| p.cle == e.cle) else { continue };
        // Un élément décoché n'est pas dessiné (seulement entouré s'il est choisi)
        if !p.actif && selection != e.cle {
            continue;
        }
        dessiner_element(&mut pm, cfg, etat, e, p, selection == e.cle, lf, hf);
    }
    pm.take()
}

#[allow(clippy::too_many_arguments)]
fn dessiner_element(pm: &mut Pixmap, cfg: &ConfigRgb, etat: &EtatRgb, e: &Element, p: &Placement, choisi: bool, l: f32, h: f32) {
    let allume = p.actif && (cfg.solo.is_empty() || cfg.solo == e.cle);
    let f = elements::forme(e, p);
    let t = Transform::from_rotate_at(p.angle, (p.x + p.l / 2.0) * l, (p.y + p.h / 2.0) * h);
    let mut pi = Pinceau { pm, alpha: if allume { 240 } else { 150 }, t };
    silhouette(&mut pi, f, p, l, h);
    let Some(partie) = e.parties.first() else { return };
    let Some(a) = etat.appareils.get(partie.appareil) else { return };
    let pos = elements::positions(a, partie, f, p);
    let n = pos.len().max(1) as f32;
    let (w, hh) = (p.l * l, p.h * h);
    // Taille d'une LED : selon la place disponible par LED
    let mut r = ((w * hh / n).sqrt() * 0.22).clamp(1.6, 6.0);
    if matches!(f, "ventilateur" | "aio") {
        r = r.min(4.5);
    }
    let couleurs = etat.couleurs.get(&e.cle);
    // Touches du clavier sous les LED
    if f == "clavier" {
        let s = ((w * hh / n).sqrt() * 0.78).clamp(3.0, 40.0);
        let t = pi.t;
        for &(x, y) in &pos {
            // Touche tournée comme le clavier, autour de son centre
            pi.t = Transform::from_rotate_at(p.angle, x * l, y * h);
            pi.remplir(arrondi(x * l - s / 2.0, y * h - s / 2.0, s, s, s * 0.18), [27, 31, 40]);
        }
        pi.t = t;
    }
    for (i, &(x, y)) in pos.iter().enumerate() {
        let c = match (allume, couleurs.and_then(|c| c.get(i))) {
            (true, Some(c)) => *c,
            (true, None) => [70, 78, 92],
            (false, _) => [36, 40, 48],
        };
        let (cx, cy) = (x * l, y * h);
        if allume {
            // Halo
            pi.pm.fill_path(&cercle(cx, cy, r * 2.8).unwrap(), &peinture(c[0], c[1], c[2], 46), FillRule::Winding, Transform::identity(), None);
            pi.pm.fill_path(&cercle(cx, cy, r * 1.7).unwrap(), &peinture(c[0], c[1], c[2], 90), FillRule::Winding, Transform::identity(), None);
        }
        let coeur = c.map(|v| v.saturating_add(((255 - v) as f32 * 0.25) as u8));
        pi.pm.fill_path(&cercle(cx, cy, r).unwrap(), &peinture(coeur[0], coeur[1], coeur[2], 255), FillRule::Winding, Transform::identity(), None);
    }
    if choisi {
        let (x, y) = (p.x * l, p.y * h);
        pi.contour(arrondi(x - 3.0, y - 3.0, w + 6.0, hh + 6.0, 8.0), [127, 216, 255, 230], 2.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rgb::openrgb::{Appareil, Zone};

    #[test]
    fn apercu_sans_planter() {
        let z = |n: &str, leds| Zone { nom: n.into(), genre: 1, leds, min: leds, max: leds, matrice: None };
        let appareils = vec![
            Appareil { index: 0, genre: 6, nom: "Souris".into(), vendeur: String::new(), emplacement: "a".into(), zones: vec![z("Logo", 3)], leds: 3, modes: vec![] },
            Appareil { index: 1, genre: 5, nom: "Clavier".into(), vendeur: String::new(), emplacement: "b".into(), zones: vec![z("Touches", 90)], leds: 90, modes: vec![] },
        ];
        let els = elements::elements(&appareils);
        let mut cfg = ConfigRgb::default();
        elements::placer_nouveaux(&els, &mut cfg.placements);
        for (i, (id, _)) in elements::FORMES.iter().enumerate() {
            cfg.placements[i % 2].forme = id.to_string();
            cfg.placements[i % 2].nombre = 3;
            let etat = EtatRgb { elements: els.clone(), appareils: appareils.clone(), toile: vec![[200, 10, 90]; TOILE_L * TOILE_H], ..Default::default() };
            let img = dessiner(&cfg, &etat, &els[0].cle, 320, 180);
            assert_eq!(img.len(), 320 * 180 * 4);
        }
    }
}
