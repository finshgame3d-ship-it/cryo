//! Palettes : recolorer un thème entier vers une teinte (bleu, vert…).
//!
//! On trouve la teinte dominante des couleurs vives du thème, puis on tourne
//! toutes les teintes du même angle : les rapports entre les couleurs (accent,
//! secondaire, dégradé) sont gardés, les gris et blancs ne bougent pas, ni les
//! couleurs d'alerte (seuils orange/rouge des capteurs).

use crate::theme::{Contenu, Fond, Theme};
use crate::Couleur;

/// Palettes proposées : (nom, couleur).
pub const PALETTES: [(&str, Couleur); 10] = [
    ("Bleu", Couleur::rgb(0x3d, 0x8b, 0xff)),
    ("Cyan", Couleur::rgb(0x2f, 0xd4, 0xe6)),
    ("Vert", Couleur::rgb(0x3d, 0xdc, 0x84)),
    ("Citron", Couleur::rgb(0xc6, 0xe6, 0x3a)),
    ("Jaune", Couleur::rgb(0xff, 0xd2, 0x3f)),
    ("Orange", Couleur::rgb(0xff, 0x8a, 0x2b)),
    ("Rouge", Couleur::rgb(0xff, 0x4d, 0x4d)),
    ("Rose", Couleur::rgb(0xff, 0x5c, 0xb8)),
    ("Violet", Couleur::rgb(0x9b, 0x6b, 0xff)),
    ("Lavande", Couleur::rgb(0xb4, 0xa2, 0xff)),
];

/// (teinte 0-360, saturation 0-1, luminosité 0-1)
pub fn en_tsl(c: Couleur) -> (f32, f32, f32) {
    let (r, g, b) = (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
    let h = if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s.min(1.0), l)
}

pub fn depuis_tsl(h: f32, s: f32, l: f32, a: u8) -> Couleur {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let v = |t: f32| ((t + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Couleur::rgba(v(r), v(g), v(b), a)
}

/// Toutes les couleurs « de décor » du thème (sans les seuils d'alerte).
fn couleurs_mut(t: &mut Theme) -> Vec<&mut Couleur> {
    let mut v: Vec<&mut Couleur> = Vec::new();
    match &mut t.fond {
        Fond::Couleur { couleur } => v.push(couleur),
        Fond::Degrade { haut, bas } => {
            v.push(haut);
            v.push(bas);
        }
        _ => {}
    }
    for c in &mut t.calques {
        match &mut c.contenu {
            Contenu::Texte { style, .. } | Contenu::Horloge { style, .. } => v.push(&mut style.couleur),
            Contenu::Capteur { couleur, couleur_piste, texte, .. } => {
                v.push(couleur);
                v.push(couleur_piste);
                v.push(&mut texte.couleur);
            }
            Contenu::Rectangle { couleur, couleur_contour, .. } => {
                v.push(couleur);
                v.push(couleur_contour);
            }
            Contenu::Vocal { couleur_parole, texte, .. } => {
                v.push(couleur_parole);
                v.push(&mut texte.couleur);
            }
            Contenu::Image { .. } | Contenu::Animation { .. } | Contenu::Pochette { .. } => {}
        }
    }
    v
}

/// Teinte dominante des couleurs vives (pondérée par la saturation).
pub fn teinte_dominante(t: &Theme) -> Option<f32> {
    let mut copie = t.clone();
    let mut cases = [0f32; 36];
    for c in couleurs_mut(&mut copie) {
        let (h, s, l) = en_tsl(*c);
        if s > 0.25 && l > 0.12 && l < 0.92 && c.a > 20 {
            cases[(h / 10.0) as usize % 36] += s * (c.a as f32 / 255.0);
        }
    }
    let (i, poids) = cases.iter().enumerate().fold((0, 0.0), |m, (i, p)| if *p > m.1 { (i, *p) } else { m });
    (poids > 0.0).then_some(i as f32 * 10.0 + 5.0)
}

/// Copie du thème tournée vers la teinte de `cible`. Un thème sans couleur
/// vive (tout gris) reçoit la cible sur ses couleurs déjà un peu teintées.
pub fn recolorer(t: &Theme, cible: Couleur) -> Theme {
    let (hc, sc, _) = en_tsl(cible);
    let mut r = t.clone();
    let dominante = teinte_dominante(t);
    for c in couleurs_mut(&mut r) {
        let (h, s, l) = en_tsl(*c);
        if s < 0.12 || c.a == 0 {
            continue; // gris, blancs, noirs, transparents : inchangés
        }
        let nh = match dominante {
            Some(d) => h + (hc - d),
            None => hc,
        };
        // Saturation : on garde l'intensité de l'original, un peu vers la cible
        let ns = (s * 0.7 + sc * 0.3).min(1.0);
        *c = depuis_tsl(nh, ns, l, c.a);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Alignement, Calque, Police, StyleTexte};

    #[test]
    fn tsl_aller_retour() {
        for c in [Couleur::rgb(0x3d, 0x8b, 0xff), Couleur::rgb(10, 200, 30), Couleur::rgb(255, 0, 128), Couleur::rgb(128, 128, 128)] {
            let (h, s, l) = en_tsl(c);
            let r = depuis_tsl(h, s, l, 255);
            assert!((r.r as i32 - c.r as i32).abs() <= 1 && (r.g as i32 - c.g as i32).abs() <= 1 && (r.b as i32 - c.b as i32).abs() <= 1, "{c:?} -> {r:?}");
        }
    }

    #[test]
    fn un_theme_cyan_devient_vert_sans_toucher_aux_gris() {
        let texte = |couleur| Contenu::Texte { texte: "x".into(), style: StyleTexte { taille: 12.0, couleur, police: Police::Normale, alignement: Alignement::Gauche } };
        let calque = |contenu| Calque { nom: String::new(), visible: true, x: 0.0, y: 0.0, opacite: 1.0, groupe: 0, contenu };
        let t = Theme { nom: "t".into(), version: 1, largeur: 320, hauteur: 240,
                        fond: Fond::Degrade { haut: Couleur::rgb(10, 40, 60), bas: Couleur::rgb(5, 10, 20) },
                        calques: vec![calque(texte(Couleur::rgb(0x2f, 0xd4, 0xe6))), calque(texte(Couleur::rgb(220, 220, 220)))] };
        assert!((teinte_dominante(&t).unwrap() - 185.0).abs() < 10.0);
        let v = recolorer(&t, PALETTES[2].1);
        let couleur = |t: &Theme, i: usize| match &t.calques[i].contenu { Contenu::Texte { style, .. } => style.couleur, _ => unreachable!() };
        let (h, _, _) = en_tsl(couleur(&v, 0));
        assert!((h - 147.0).abs() < 15.0, "vert attendu : {h}");
        assert_eq!(couleur(&v, 1), Couleur::rgb(220, 220, 220), "le gris ne change pas");
        let Fond::Degrade { haut, .. } = v.fond else { unreachable!() };
        assert!(en_tsl(haut).0 > 120.0 && en_tsl(haut).0 < 175.0, "le fond suit");
    }
}
