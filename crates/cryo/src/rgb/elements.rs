//! Ce qu'on place sur la toile.
//!
//! OpenRGB voit des « contrôleurs » ; l'utilisateur, lui, voit des objets :
//! - une souris branchée en filaire **et** par son dongle sans fil apparaît
//!   deux fois dans OpenRGB : on en fait un seul élément (même couleurs) ;
//! - une carte mère (ou un Commander Corsair) a plusieurs connecteurs ARGB,
//!   sur lesquels sont branchés l'AIO, les ventilateurs du boîtier… : chaque
//!   connecteur devient un élément à part, qu'on place où il est dans le PC.

use super::openrgb::Appareil;
use super::Placement;

/// Une suite de LED d'un appareil OpenRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct Partie {
    /// Indice dans la liste des appareils.
    pub appareil: usize,
    /// Première LED de la partie dans l'appareil, et nombre de LED.
    pub debut: usize,
    pub leds: usize,
    /// Zone de l'appareil (None : l'appareil entier).
    pub zone: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub cle: String,
    pub nom: String,
    /// Type OpenRGB (pour la forme par défaut).
    pub genre: i32,
    /// Nom de la zone (connecteur) pour un élément découpé.
    pub zone: String,
    /// Plusieurs appareils fusionnés (filaire + sans fil) : même couleurs.
    pub parties: Vec<Partie>,
    /// Connecteur dont on choisit le nombre de LED : (clé de taille, min, max).
    pub reglable: Option<(String, u32, u32)>,
}

impl Element {
    pub fn leds(&self) -> usize {
        self.parties.first().map(|p| p.leds).unwrap_or(0)
    }
}

/// Nom sans ce qui distingue les modes de connexion d'un même appareil.
pub fn nom_commun(nom: &str) -> String {
    let mut s = nom.to_lowercase();
    // Ce qui est entre parenthèses ou crochets : « (Wireless) », « [Dongle] »
    for (a, b) in [('(', ')'), ('[', ']')] {
        while let (Some(i), Some(j)) = (s.find(a), s.find(b)) {
            if j <= i {
                break;
            }
            s.replace_range(i..=j, " ");
        }
    }
    let mots = ["wireless", "wired", "dongle", "receiver", "récepteur", "sans fil", "filaire", "bluetooth", "2.4ghz", "2.4 ghz", "usb", "mode"];
    for m in mots {
        s = s.replace(m, " ");
    }
    s.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Découpe un appareil en connecteurs ? (cartes mères, contrôleurs de
/// ventilateurs, rubans : plusieurs zones linéaires indépendantes).
fn decoupable(a: &Appareil) -> bool {
    a.zones.len() > 1 && matches!(a.genre, 0 | 3 | 4 | 15 | 17) && a.zones.iter().all(|z| z.matrice.is_none())
}

pub fn cle_taille(a: &Appareil, zone: usize) -> String {
    format!("{}#{}", a.cle(), a.zones.get(zone).map(|z| z.nom.as_str()).unwrap_or(""))
}

/// Les éléments de la toile, dans un ordre stable.
pub fn elements(appareils: &[Appareil]) -> Vec<Element> {
    let mut v: Vec<Element> = Vec::new();
    for (ia, a) in appareils.iter().enumerate() {
        if decoupable(a) {
            let mut debut = 0usize;
            for (iz, z) in a.zones.iter().enumerate() {
                let reglable = (z.min < z.max).then(|| (cle_taille(a, iz), z.min, z.max));
                // Connecteur vide et non réglable : rien à montrer
                if z.leds > 0 || reglable.is_some() {
                    v.push(Element {
                        cle: format!("{}#{}", a.cle(), z.nom),
                        nom: z.nom.clone(),
                        genre: a.genre,
                        zone: a.nom.clone(),
                        parties: vec![Partie { appareil: ia, debut, leds: z.leds as usize, zone: Some(iz) }],
                        reglable,
                    });
                }
                debut += z.leds as usize;
            }
            continue;
        }
        let partie = Partie { appareil: ia, debut: 0, leds: a.leds as usize, zone: None };
        let commun = nom_commun(&a.nom);
        // Même appareil déjà vu sous un autre mode de connexion ?
        if let Some(e) = v.iter_mut().find(|e| {
            e.zone.is_empty() && e.genre == a.genre && !commun.is_empty()
                && e.parties.first().map(|p| {
                    let autre = &appareils[p.appareil].nom;
                    // Noms identiques (deux barrettes de RAM) : deux appareils,
                    // sauf pour les périphériques (souris, clavier, casque…)
                    nom_commun(autre) == commun && (autre.trim() != a.nom.trim() || matches!(a.genre, 5 | 6 | 7 | 8 | 10))
                }).unwrap_or(false)
        }) {
            // L'élément garde le nom le plus court (« Aerox 3 »)
            if a.nom.len() < e.nom.len() {
                e.nom = a.nom.clone();
            }
            e.cle = format!("groupe|{commun}");
            e.parties.push(partie);
            continue;
        }
        // Un seul mode de connexion : le zone_reglable d'un ruban seul
        let reglable = (a.zones.len() == 1 && a.zones[0].min < a.zones[0].max)
            .then(|| (cle_taille(a, 0), a.zones[0].min, a.zones[0].max));
        v.push(Element {
            cle: a.cle(),
            nom: a.nom.clone(),
            genre: a.genre,
            zone: String::new(),
            parties: vec![partie],
            reglable,
        });
    }
    v
}

/// Formes proposées : (identifiant, nom).
pub const FORMES: &[(&str, &str)] = &[
    ("auto", "Auto"),
    ("ventilateur", "Ventilateur"),
    ("aio", "Pompe AIO"),
    ("ruban", "Ruban"),
    ("ram", "RAM"),
    ("gpu", "GPU"),
    ("clavier", "Clavier"),
    ("souris", "Souris"),
    ("tapis", "Tapis"),
    ("casque", "Casque"),
    ("boite", "Boîtier"),
];

/// Forme dessinée pour un élément (choisie, ou devinée).
pub fn forme(e: &Element, p: &Placement) -> &'static str {
    if let Some((id, _)) = FORMES.iter().find(|(id, _)| *id == p.forme && *id != "auto") {
        return id;
    }
    if !e.zone.is_empty() {
        let n = e.nom.to_lowercase();
        return if n.contains("pump") || n.contains("pompe") || n.contains("aio") || n.contains("cpu") {
            "aio"
        } else if n.contains("fan") || n.contains("ventil") {
            "ventilateur"
        } else {
            "ruban"
        };
    }
    match e.genre {
        1 => "ram",
        2 => "gpu",
        3 => "aio",
        5 | 18 => "clavier",
        6 => "souris",
        7 => "tapis",
        8 | 9 => "casque",
        0 | 15 | 19 => "boite",
        _ => "ruban",
    }
}

/// Taille de départ d'un élément sur la toile (largeur, hauteur en 0..1).
pub fn taille_defaut(forme: &str, nombre: u32) -> (f32, f32) {
    let carre = |l: f32| (l, l * super::RAPPORT);
    match forme {
        "ventilateur" => {
            let (l, h) = carre(0.1);
            (l * nombre.max(1) as f32, h)
        }
        "aio" => carre(0.12),
        "ram" => (0.035, 0.32),
        "gpu" => (0.36, 0.14),
        "clavier" => (0.36, 0.17),
        "souris" => (0.06, 0.2),
        "tapis" => (0.3, 0.2),
        "casque" => (0.15, 0.22),
        "boite" => (0.18, 0.36),
        _ => (0.3, 0.05),
    }
}

/// Centres des ventilateurs d'un élément « ventilateur » (×nombre), et leur rayon.
pub fn ventilateurs(p: &Placement) -> (Vec<(f32, f32)>, f32) {
    let n = p.nombre.max(1) as usize;
    // En pixels de toile « carrés » : x * RAPPORT
    let (lx, hy) = (p.l * super::RAPPORT, p.h);
    let horizontal = lx >= hy;
    let (cl, ch) = if horizontal { (lx / n as f32, hy) } else { (lx, hy / n as f32) };
    let r = cl.min(ch) * 0.5;
    let centres = (0..n).map(|i| {
        let (cx, cy) = if horizontal { (cl * (i as f32 + 0.5), ch / 2.0) } else { (cl / 2.0, ch * (i as f32 + 0.5)) };
        (p.x + cx / super::RAPPORT, p.y + cy)
    }).collect();
    (centres, r)
}

/// Position de chaque LED d'une partie, selon la forme de l'élément.
pub fn positions(a: &Appareil, partie: &Partie, forme: &str, p: &Placement) -> Vec<(f32, f32)> {
    let v = positions_droites(a, partie, forme, p);
    if p.angle.rem_euclid(360.0) == 0.0 {
        return v;
    }
    // Rotation autour du centre, dans le repère de l'écran (16:9)
    let (cx, cy) = (p.x + p.l / 2.0, p.y + p.h / 2.0);
    let (s, c) = p.angle.to_radians().sin_cos();
    v.into_iter().map(|(x, y)| {
        let (dx, dy) = ((x - cx) * super::RAPPORT, y - cy);
        (cx + (dx * c - dy * s) / super::RAPPORT, cy + dx * s + dy * c)
    }).collect()
}

fn positions_droites(a: &Appareil, partie: &Partie, forme: &str, p: &Placement) -> Vec<(f32, f32)> {
    let n = partie.leds;
    let centre = (p.x + p.l / 2.0, p.y + p.h / 2.0);
    if n == 0 {
        return Vec::new();
    }
    let ligne = |x0: f32, y0: f32, x1: f32, y1: f32| -> Vec<(f32, f32)> {
        (0..n).map(|i| {
            let t = if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
            (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
        }).collect()
    };
    // Anneau autour de (cx, cy), rayon r en unités « hauteur »
    let anneau = |cx: f32, cy: f32, r: f32, k: usize| -> Vec<(f32, f32)> {
        (0..k).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / k.max(1) as f32;
            (cx + r * a.cos() / super::RAPPORT, cy + r * a.sin())
        }).collect()
    };
    let (x, y, l, h) = (p.x, p.y, p.l, p.h);
    match forme {
        "ventilateur" => {
            let (centres, r) = ventilateurs(p);
            let k = centres.len();
            let mut v = Vec::with_capacity(n);
            for (i, &(cx, cy)) in centres.iter().enumerate() {
                let part = n / k + usize::from(i < n % k);
                v.extend(anneau(cx, cy, r * 0.78, part));
            }
            v
        }
        "aio" => {
            let r = (l * super::RAPPORT).min(h) * 0.5;
            anneau(centre.0, centre.1, r * 0.8, n)
        }
        "ram" | "ruban" => {
            if l * super::RAPPORT >= h {
                ligne(x + l * 0.06, centre.1, x + l * 0.94, centre.1)
            } else {
                ligne(centre.0, y + h * 0.05, centre.0, y + h * 0.95)
            }
        }
        "gpu" => ligne(x + l * 0.3, y + h * 0.16, x + l * 0.95, y + h * 0.16),
        "souris" => ligne(centre.0, y + h * 0.22, centre.0, y + h * 0.82),
        "casque" => {
            let (g, d) = (n / 2 + n % 2, n / 2);
            let r = (l * super::RAPPORT * 0.25).min(h * 0.3);
            let mut v = anneau(x + l * 0.2, y + h * 0.65, r, g);
            v.extend(anneau(x + l * 0.8, y + h * 0.65, r, d));
            v
        }
        "tapis" => {
            // Le tour du tapis
            let per = 2.0 * (l + h);
            (0..n).map(|i| {
                let d = per * (i as f32 + 0.5) / n as f32;
                if d < l { (x + d, y + h * 0.04) }
                else if d < l + h { (x + l * 0.98, y + (d - l)) }
                else if d < 2.0 * l + h { (x + l - (d - l - h), y + h * 0.96) }
                else { (x + l * 0.02, y + h - (d - 2.0 * l - h)) }
            }).collect()
        }
        _ => grille(a, partie, p),
    }
}

/// Disposition « naturelle » : les matrices d'OpenRGB (claviers) gardent
/// leur grille, les zones linéaires sont des lignes empilées.
fn grille(a: &Appareil, partie: &Partie, p: &Placement) -> Vec<(f32, f32)> {
    let mut v = vec![(p.x + p.l / 2.0, p.y + p.h / 2.0); partie.leds];
    let zones: Vec<(usize, &super::openrgb::Zone)> = match partie.zone {
        Some(iz) => a.zones.get(iz).map(|z| vec![(0usize, z)]).unwrap_or_default(),
        None => {
            let mut d = 0;
            a.zones.iter().map(|z| { let r = (d, z); d += z.leds as usize; r }).collect()
        }
    };
    let nz = zones.len().max(1) as f32;
    let (mx, my) = (p.l * 0.05, p.h * 0.08);
    let (x, y, l, h) = (p.x + mx, p.y + my, p.l - 2.0 * mx, p.h - 2.0 * my);
    for (iz, (debut, z)) in zones.iter().enumerate() {
        let (y0, hz) = (y + h * iz as f32 / nz, h / nz);
        match &z.matrice {
            Some((mh, ml, cases)) if *mh > 0 && *ml > 0 => {
                for (k, &led) in cases.iter().enumerate() {
                    if led == u32::MAX {
                        continue;
                    }
                    let (r, c) = (k as u32 / ml, k as u32 % ml);
                    if let Some(pos) = v.get_mut(debut + led as usize) {
                        *pos = (x + l * (c as f32 + 0.5) / *ml as f32, y0 + hz * (r as f32 + 0.5) / *mh as f32);
                    }
                }
            }
            _ => {
                let k = z.leds as usize;
                // Beaucoup de LED sans matrice (clavier) : en plusieurs rangées
                let rangs = if k > 30 { ((k as f32 / (l / hz * super::RAPPORT).max(1.0)).sqrt().ceil() as usize).max(1) } else { 1 };
                let par_rang = k.div_ceil(rangs);
                for i in 0..k {
                    let (r, c) = (i / par_rang, i % par_rang);
                    if let Some(pos) = v.get_mut(debut + i) {
                        *pos = (x + l * (c as f32 + 0.5) / par_rang as f32, y0 + hz * (r as f32 + 0.5) / rangs as f32);
                    }
                }
            }
        }
    }
    v
}

/// Place les éléments qui n'ont pas encore de place : en rangées, sous
/// ceux déjà placés, sans chevauchement (place pour le nom au-dessus).
pub fn placer_nouveaux(elements: &[Element], placements: &mut Vec<Placement>) {
    const MARGE: f32 = 0.03;
    const ECART: f32 = 0.025;
    const ETIQUETTE: f32 = 0.065;
    let mut y = placements.iter().map(|p| p.y + p.h).fold(0.0f32, f32::max);
    y = if placements.is_empty() { ETIQUETTE } else { y + ETIQUETTE + 0.02 };
    let (mut x, mut hauteur_rang) = (MARGE, 0.0f32);
    for e in elements {
        if placements.iter().any(|p| p.cle == e.cle) {
            continue;
        }
        let mut p = Placement { cle: e.cle.clone(), actif: true, x: 0.0, y: 0.0, l: 0.2, h: 0.1, forme: String::new(), nombre: 1, angle: 0.0 };
        let f = forme(e, &p);
        // Un connecteur de ventilateurs avec beaucoup de LED : sans doute plusieurs ventilateurs chaînés
        if f == "ventilateur" && e.leds() >= 24 {
            p.nombre = 3;
        }
        let (l, h) = taille_defaut(f, p.nombre);
        if x + l > 1.0 - MARGE + 1e-4 && x > MARGE {
            x = MARGE;
            y += hauteur_rang + ETIQUETTE + 0.01;
            hauteur_rang = 0.0;
        }
        p.l = l.min(1.0 - 2.0 * MARGE);
        p.h = h;
        p.x = x;
        p.y = y.min(1.0 - h).max(0.0);
        x += p.l + ECART;
        hauteur_rang = hauteur_rang.max(h);
        placements.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rgb::openrgb::Zone;

    fn z(nom: &str, leds: u32, min: u32, max: u32) -> Zone {
        Zone { nom: nom.into(), genre: 1, leds, min, max, matrice: None }
    }

    fn app(genre: i32, nom: &str, zones: Vec<Zone>) -> Appareil {
        let leds = zones.iter().map(|z| z.leds).sum();
        Appareil { index: 0, genre, nom: nom.into(), vendeur: String::new(), emplacement: format!("loc {nom}"), zones, leds, modes: vec![] }
    }

    #[test]
    fn souris_filaire_et_sans_fil_fusionnees() {
        assert_eq!(nom_commun("SteelSeries Aerox 3 Wireless"), nom_commun("SteelSeries Aerox 3"));
        assert_eq!(nom_commun("Aerox 3 (2.4GHz Dongle)"), "aerox 3");
        let a = [app(6, "SteelSeries Aerox 3", vec![z("Logo", 3, 3, 3)]),
                 app(6, "SteelSeries Aerox 3 Wireless", vec![z("Logo", 3, 3, 3)]),
                 app(5, "Clavier", vec![z("Touches", 80, 80, 80)])];
        let e = elements(&a);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].nom, "SteelSeries Aerox 3");
        // Deux barrettes identiques restent deux appareils
        let r = [app(1, "Patriot Viper RGB", vec![z("Barre", 5, 5, 5)]), app(1, "Patriot Viper RGB", vec![z("Barre", 5, 5, 5)])];
        assert_eq!(elements(&r).len(), 2);
        assert_eq!(e[0].parties.len(), 2);
    }

    #[test]
    fn carte_mere_en_connecteurs() {
        let a = [app(0, "MSI B650 GAMING PLUS WIFI", vec![z("JRAINBOW1", 0, 0, 120), z("JRAINBOW2", 24, 0, 120), z("Onboard", 6, 6, 6)])];
        let e = elements(&a);
        assert_eq!(e.len(), 3, "connecteur vide mais réglable gardé");
        assert_eq!(e[1].parties[0].debut, 0);
        assert_eq!(e[2].parties[0].debut, 24);
        assert!(e[0].reglable.is_some());
        assert!(e[2].reglable.is_none());
        let mut pl = Vec::new();
        placer_nouveaux(&e, &mut pl);
        assert_eq!(pl.len(), 3);
        placer_nouveaux(&e, &mut pl);
        assert_eq!(pl.len(), 3, "déjà placés");
    }

    #[test]
    fn positions_par_forme() {
        let a = app(3, "AIO", vec![z("Pompe", 8, 8, 8)]);
        let e = &elements(std::slice::from_ref(&a))[0];
        let p = Placement { cle: e.cle.clone(), actif: true, x: 0.4, y: 0.4, l: 0.1, h: 0.1 * crate::rgb::RAPPORT, forme: String::new(), nombre: 1, angle: 0.0 };
        assert_eq!(forme(e, &p), "aio");
        let v = positions(&a, &e.parties[0], "aio", &p);
        assert_eq!(v.len(), 8);
        // en haut du cercle pour la première LED
        assert!((v[0].0 - 0.45).abs() < 1e-4 && v[0].1 < 0.45 + 0.08);
        for f in FORMES {
            let mut q = p.clone();
            q.nombre = 3;
            assert_eq!(positions(&a, &e.parties[0], f.0, &q).len(), 8, "forme {}", f.0);
        }
    }
}
