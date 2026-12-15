//! Texte lissé dessiné directement dans le canevas tiny-skia.

use fontdue::{Font, FontSettings};
use tiny_skia::Pixmap;

use crate::couleur::Couleur;
use crate::theme::{Alignement, Police};

static NORMALE: &[u8] = include_bytes!("../../../assets/polices/DejaVuSans.ttf");
static GRASSE: &[u8] = include_bytes!("../../../assets/polices/DejaVuSans-Bold.ttf");
static MONO: &[u8] = include_bytes!("../../../assets/polices/DejaVuSansMono.ttf");

pub struct Polices {
    normale: Font,
    grasse: Font,
    mono: Font,
}

/// Police « pixel » : 3 × 5 cases par caractère (# = case allumée).
fn glyphe_pixel(c: char) -> [&'static str; 5] {
    match c.to_ascii_uppercase() {
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => [".#.", "##.", ".#.", ".#.", "###"],
        '2' => ["###", "..#", "###", "#..", "###"],
        '3' => ["###", "..#", ".##", "..#", "###"],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "###", "..#", "###"],
        '6' => ["###", "#..", "###", "#.#", "###"],
        '7' => ["###", "..#", "..#", ".#.", ".#."],
        '8' => ["###", "#.#", "###", "#.#", "###"],
        '9' => ["###", "#.#", "###", "..#", "###"],
        'A' => ["###", "#.#", "###", "#.#", "#.#"],
        'B' => ["##.", "#.#", "##.", "#.#", "##."],
        'C' => ["###", "#..", "#..", "#..", "###"],
        'D' => ["##.", "#.#", "#.#", "#.#", "##."],
        'E' => ["###", "#..", "##.", "#..", "###"],
        'F' => ["###", "#..", "##.", "#..", "#.."],
        'G' => ["###", "#..", "#.#", "#.#", "###"],
        'H' => ["#.#", "#.#", "###", "#.#", "#.#"],
        'I' => ["###", ".#.", ".#.", ".#.", "###"],
        'J' => ["..#", "..#", "..#", "#.#", "###"],
        'K' => ["#.#", "#.#", "##.", "#.#", "#.#"],
        'L' => ["#..", "#..", "#..", "#..", "###"],
        'M' => ["#.#", "###", "###", "#.#", "#.#"],
        'N' => ["##.", "#.#", "#.#", "#.#", "#.#"],
        'O' => ["###", "#.#", "#.#", "#.#", "###"],
        'P' => ["###", "#.#", "###", "#..", "#.."],
        'Q' => ["###", "#.#", "#.#", "###", "..#"],
        'R' => ["##.", "#.#", "##.", "#.#", "#.#"],
        'S' => ["###", "#..", "###", "..#", "###"],
        'T' => ["###", ".#.", ".#.", ".#.", ".#."],
        'U' => ["#.#", "#.#", "#.#", "#.#", "###"],
        'V' => ["#.#", "#.#", "#.#", "#.#", ".#."],
        'W' => ["#.#", "#.#", "###", "###", "#.#"],
        'X' => ["#.#", "#.#", ".#.", "#.#", "#.#"],
        'Y' => ["#.#", "#.#", ".#.", ".#.", ".#."],
        'Z' => ["###", "..#", ".#.", "#..", "###"],
        'É' | 'È' | 'Ê' => [".#.", "###", "#..", "##.", "###"],
        ':' => ["...", ".#.", "...", ".#.", "..."],
        '.' => ["...", "...", "...", "...", ".#."],
        ',' => ["...", "...", "...", ".#.", "#.."],
        '-' => ["...", "...", "###", "...", "..."],
        '+' => ["...", ".#.", "###", ".#.", "..."],
        '/' => ["..#", "..#", ".#.", "#..", "#.."],
        '%' => ["#.#", "..#", ".#.", "#..", "#.#"],
        '°' => ["###", "#.#", "###", "...", "..."],
        '!' => [".#.", ".#.", ".#.", "...", ".#."],
        '?' => ["###", "..#", ".##", "...", ".#."],
        '(' => [".#.", "#..", "#..", "#..", ".#."],
        ')' => [".#.", "..#", "..#", "..#", ".#."],
        _ => ["...", "...", "...", "...", "..."],
    }
}

impl Polices {
    pub fn integrees() -> Self {
        let f = |b| Font::from_bytes(b, FontSettings::default()).expect("police intégrée valide");
        Self { normale: f(NORMALE), grasse: f(GRASSE), mono: f(MONO) }
    }

    fn police(&self, p: Police) -> &Font {
        match p {
            Police::Normale => &self.normale,
            Police::Grasse | Police::Pixel => &self.grasse,
            Police::Mono => &self.mono,
        }
    }

    pub fn largeur(&self, s: &str, px: f32, p: Police) -> f32 {
        if p == Police::Pixel {
            let n = s.chars().count() as f32;
            let case = px / 5.0;
            return (n * 4.0 - 1.0).max(0.0) * case;
        }
        let f = self.police(p);
        s.chars().map(|c| f.metrics(c, px).advance_width).sum()
    }

    /// Police pixel : chaque case allumée est un carré plein ; un caractère
    /// fait `px` de haut.
    #[allow(clippy::too_many_arguments)]
    fn ecrire_pixel(&self, pm: &mut Pixmap, s: &str, x: f32, y: f32, px: f32, coul: Couleur,
                    align: Alignement, centre_v: bool) {
        let case = px / 5.0;
        let l = self.largeur(s, px, Police::Pixel);
        let mut cx = match align {
            Alignement::Gauche => x,
            Alignement::Centre => x - l / 2.0,
            Alignement::Droite => x - l,
        };
        let haut = if centre_v { y - px / 2.0 } else { y };
        for c in s.chars() {
            for (j, ligne) in glyphe_pixel(c).iter().enumerate() {
                // Cases contiguës d'une ligne = un seul rectangle
                let b = ligne.as_bytes();
                let mut i = 0;
                while i < 3 {
                    if b[i] != b'#' {
                        i += 1;
                        continue;
                    }
                    let debut = i;
                    while i < 3 && b[i] == b'#' {
                        i += 1;
                    }
                    let (y0, y1) = (haut + j as f32 * case, haut + (j + 1) as f32 * case);
                    crate::dessin::case(pm, cx + debut as f32 * case, y0, cx + i as f32 * case, y1, coul);
                }
            }
            cx += 4.0 * case;
        }
    }

    /// Dessine `s`. `(x, y)` = point d'ancrage horizontal selon `align`, et
    /// haut du texte si `centre_v` est faux, milieu sinon.
    #[allow(clippy::too_many_arguments)]
    pub fn ecrire(&self, pm: &mut Pixmap, s: &str, x: f32, y: f32, px: f32, coul: Couleur,
                  p: Police, align: Alignement, centre_v: bool) {
        if s.is_empty() || coul.a == 0 {
            return;
        }
        if p == Police::Pixel {
            return self.ecrire_pixel(pm, s, x, y, px, coul, align, centre_v);
        }
        let f = self.police(p);
        let lm = f.horizontal_line_metrics(px).expect("métriques horizontales");
        let l = self.largeur(s, px, p);
        let mut cx = match align {
            Alignement::Gauche => x,
            Alignement::Centre => x - l / 2.0,
            Alignement::Droite => x - l,
        };
        let base = if centre_v { y + (lm.ascent + lm.descent) / 2.0 } else { y + lm.ascent };
        let (w, h) = (pm.width() as i32, pm.height() as i32);
        let data = pm.data_mut();
        for c in s.chars() {
            let (m, cov) = f.rasterize(c, px);
            let gx = cx.round() as i32 + m.xmin;
            let gy = base.round() as i32 - m.ymin - m.height as i32;
            for j in 0..m.height as i32 {
                let py = gy + j;
                if py < 0 || py >= h {
                    continue;
                }
                for i in 0..m.width as i32 {
                    let px_ = gx + i;
                    let c8 = cov[(j * m.width as i32 + i) as usize] as u32;
                    if px_ < 0 || px_ >= w || c8 == 0 {
                        continue;
                    }
                    melanger(&mut data[((py * w + px_) * 4) as usize..][..4], coul, c8);
                }
            }
            cx += m.advance_width;
        }
    }
}

/// Mélange « source par-dessus » en RGBA prémultiplié (format de tiny-skia).
#[inline]
fn melanger(dst: &mut [u8], c: Couleur, couverture: u32) {
    let sa = c.a as u32 * couverture / 255;
    let inv = 255 - sa;
    let m = |s: u8, d: u8| ((s as u32 * sa + d as u32 * inv + 127) / 255) as u8;
    dst[0] = m(c.r, dst[0]);
    dst[1] = m(c.g, dst[1]);
    dst[2] = m(c.b, dst[2]);
    dst[3] = (sa + (dst[3] as u32 * inv + 127) / 255).min(255) as u8;
}
