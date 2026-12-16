//! Rendu image par image d'un thème.

use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

use crate::animation::{ajuster, Animation};
use crate::capteurs::Capteurs;
use crate::couleur::Couleur;
use crate::dessin;
use crate::erreur::{Erreur, Resultat};
use crate::horloge;
use crate::texte::Polices;
use crate::theme::{Alignement, Calque, Contenu, Fond, Police, StyleCapteur, Theme};

enum FondPret {
    /// Couleur, dégradé ou image : calculé une fois.
    Fixe(Pixmap),
    Anime(Animation),
    /// Aux couleurs de la pochette : recalculé quand elle change.
    Pochette { source: String, style: StylePochette, version: Option<u64>, pm: Pixmap },
}

pub struct Moteur {
    pub theme: Theme,
    dossier: PathBuf,
    polices: Polices,
    fond: FondPret,
    /// Images des calques « image », déjà à la bonne taille (même ordre que les calques).
    images: Vec<Option<Pixmap>>,
    /// Animations des calques « animation » et leur image courante.
    animations: Vec<Option<(Animation, Pixmap)>>,
    /// Images externes converties (source -> version, image)
    pochettes: std::collections::HashMap<String, (u64, Pixmap)>,
    /// Aperçu de l'éditeur : les calques « vocal » montrent des membres fictifs
    /// quand personne n'est en vocal, pour voir la mise en page.
    pub demonstration: bool,
    canevas: Pixmap,
    /// Facteur de définition : 1 pour l'écran, 2 ou 3 pour un aperçu net dans l'interface.
    echelle: u32,
    /// Image de l'animation agrandie (si échelle > 1)
    tampon_anime: Option<Pixmap>,
    /// 0.1 à 1.0 : assombrit l'image (l'écran n'a pas de réglage matériel connu).
    pub luminosite: f32,
    /// Problèmes non bloquants rencontrés au chargement (fichier manquant…).
    pub avertissements: Vec<String>,
}

fn pixmap_opaque(l: u32, h: u32, c: Couleur) -> Pixmap {
    let mut pm = Pixmap::new(l, h).expect("taille valide");
    pm.fill(Couleur { a: 255, ..c }.skia());
    pm
}

/// Image RGBA (non prémultipliée) -> Pixmap tiny-skia (prémultipliée).
fn vers_pixmap(img: &image::RgbaImage) -> Option<Pixmap> {
    let mut data = img.as_raw().clone();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, IntSize::from_wh(img.width(), img.height())?)
}

impl Moteur {
    /// Charge un thème depuis son fichier JSON (ressources relatives à son dossier).
    pub fn charger(chemin: &Path) -> Resultat<Self> {
        let theme = Theme::charger(chemin)?;
        let dossier = chemin.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::nouveau(theme, &dossier)
    }

    /// Comme [`Moteur::charger`], en haute définition (aperçu de l'interface).
    pub fn charger_hd(chemin: &Path, echelle: u32) -> Resultat<Self> {
        let theme = Theme::charger(chemin)?;
        let dossier = chemin.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::nouveau_hd(theme, &dossier, echelle)
    }

    pub fn nouveau(theme: Theme, dossier: &Path) -> Resultat<Self> {
        Self::nouveau_hd(theme, dossier, 1)
    }

    /// Comme [`Moteur::nouveau`], mais dessine `echelle` fois plus grand (aperçu net
    /// dans l'interface). Les coordonnées du thème ne changent pas.
    pub fn nouveau_hd(theme: Theme, dossier: &Path, echelle: u32) -> Resultat<Self> {
        theme.verifier()?;
        let k = echelle.clamp(1, 4);
        let (l, h) = (theme.largeur * k, theme.hauteur * k);
        let mut avertissements = Vec::new();
        let chemin = |f: &str| dossier.join(f);

        let fond = match &theme.fond {
            Fond::Couleur { couleur } => FondPret::Fixe(pixmap_opaque(l, h, *couleur)),
            Fond::Degrade { haut, bas } => {
                let mut pm = pixmap_opaque(l, h, Couleur::NOIR);
                dessin::degrade(&mut pm, *haut, *bas);
                FondPret::Fixe(pm)
            }
            Fond::Image { fichier } => match image::open(chemin(fichier)) {
                Ok(img) => {
                    let mut pm = pixmap_opaque(l, h, Couleur::NOIR);
                    if let Some(p) = vers_pixmap(&ajuster(&img.to_rgba8(), l, h)) {
                        pm.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                    }
                    FondPret::Fixe(pm)
                }
                Err(e) => {
                    avertissements.push(format!("fond « {fichier} » illisible : {e}"));
                    FondPret::Fixe(pixmap_opaque(l, h, Couleur::rgb(13, 16, 23)))
                }
            },
            Fond::Pochette { source, style } => FondPret::Pochette {
                source: format!("{}.pochette", source.trim_end_matches(".pochette")),
                style: match style.as_str() {
                    "flou" => StylePochette::Flou,
                    "lumiere" => StylePochette::Lumiere,
                    _ => StylePochette::Degrade,
                },
                version: Some(u64::MAX), // force le premier calcul
                pm: pixmap_opaque(l, h, Couleur::NOIR),
            },
            Fond::Animation { fichier } => match Animation::charger(&chemin(fichier)) {
                Ok(a) if (a.largeur, a.hauteur) == (theme.largeur, theme.hauteur) => FondPret::Anime(a),
                Ok(a) => {
                    avertissements.push(format!("animation « {fichier} » en {}x{} au lieu de {}x{}", a.largeur, a.hauteur, theme.largeur, theme.hauteur));
                    FondPret::Fixe(pixmap_opaque(l, h, Couleur::rgb(13, 16, 23)))
                }
                Err(e) => {
                    avertissements.push(e.to_string());
                    FondPret::Fixe(pixmap_opaque(l, h, Couleur::rgb(13, 16, 23)))
                }
            },
        };

        let images = theme.calques.iter().map(|c| match &c.contenu {
            Contenu::Image { fichier, largeur, hauteur } => match image::open(chemin(fichier)) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    let (lo, ho) = (img.width() as f32, img.height() as f32);
                    let (lc, hc) = match (largeur, hauteur) {
                        (Some(a), Some(b)) => (*a, *b),
                        (Some(a), None) => (*a, ho * a / lo),
                        (None, Some(b)) => (lo * b / ho, *b),
                        (None, None) => (lo, ho),
                    };
                    let (lc, hc) = ((lc * k as f32).round().max(1.0) as u32, (hc * k as f32).round().max(1.0) as u32);
                    let img = if (lc, hc) == img.dimensions() { img } else {
                        image::imageops::resize(&img, lc, hc, image::imageops::FilterType::Lanczos3)
                    };
                    vers_pixmap(&img)
                }
                Err(e) => {
                    avertissements.push(format!("image « {fichier} » illisible : {e}"));
                    None
                }
            },
            _ => None,
        }).collect();

        let animations = theme.calques.iter().map(|c| match &c.contenu {
            Contenu::Animation { fichier, .. } => match Animation::charger(&chemin(fichier)) {
                Ok(a) => Pixmap::new(a.largeur, a.hauteur).map(|p| (a, p)),
                Err(e) => {
                    avertissements.push(e.to_string());
                    None
                }
            },
            _ => None,
        }).collect();

        for a in &avertissements {
            log::warn!("{a}");
        }
        let tampon_anime = match (&fond, k) {
            (FondPret::Anime(_), 2..) => Pixmap::new(theme.largeur, theme.hauteur),
            _ => None,
        };
        Ok(Self {
            canevas: Pixmap::new(l, h).ok_or_else(|| Erreur::Theme("taille invalide".into()))?,
            theme, dossier: dossier.to_path_buf(), polices: Polices::integrees(), fond, images, animations, pochettes: Default::default(), demonstration: false,
            echelle: k, tampon_anime, luminosite: 1.0, avertissements,
        })
    }

    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Vrai si le fond bouge (il faut alors rafraîchir au rythme de l'animation).
    pub fn est_anime(&self) -> bool {
        matches!(&self.fond, FondPret::Anime(a) if a.nb_images() > 1)
            || self.animations.iter().flatten().any(|(a, _)| a.nb_images() > 1)
    }

    /// Dessine l'image du temps `t_ms` (depuis le début de la lecture).
    pub fn rendre(&mut self, t_ms: u64, capteurs: &dyn Capteurs, heure: NaiveDateTime)
        -> Resultat<cryo_core::Image>
    {
        self.composer(t_ms, capteurs, heure)?;
        let lum = self.luminosite.clamp(0.0, 1.0);
        let data = self.canevas.data();
        let mut rgb = Vec::with_capacity(data.len() / 4 * 3);
        if lum >= 0.999 {
            for p in data.chunks_exact(4) {
                rgb.extend_from_slice(&p[..3]);
            }
        } else {
            let k = (lum * 256.0) as u32;
            for p in data.chunks_exact(4) {
                rgb.extend(p[..3].iter().map(|&c| ((c as u32 * k) >> 8) as u8));
            }
        }
        Ok(cryo_core::Image { largeur: self.canevas.width(), hauteur: self.canevas.height(), rgb })
    }

    /// Le canevas après le dernier rendu (pour l'aperçu de l'interface).
    pub fn canevas(&self) -> &Pixmap {
        &self.canevas
    }

    /// Polices du moteur (pour mesurer un texte, ex. le cadre de sélection de l'éditeur).
    pub fn polices(&self) -> &Polices {
        &self.polices
    }

    /// Taille (en pixels de l'écran) de l'image du calque `i`, si c'en est une.
    pub fn taille_image(&self, i: usize) -> Option<(u32, u32)> {
        let k = self.echelle;
        self.images.get(i)?.as_ref().map(|p| ((p.width() + k / 2) / k, (p.height() + k / 2) / k))
    }

    pub fn echelle(&self) -> u32 {
        self.echelle
    }

    /// Dessine les calques seuls sur un fond transparent (superposition pour
    /// un aperçu de l'interface). Pixels RGBA prémultipliés.
    pub fn rendre_calques(&mut self, capteurs: &dyn Capteurs, heure: NaiveDateTime) -> &Pixmap {
        self.canevas.fill(tiny_skia::Color::TRANSPARENT);
        self.dessiner_calques(0, capteurs, heure);
        &self.canevas
    }

    fn composer(&mut self, t_ms: u64, capteurs: &dyn Capteurs, heure: NaiveDateTime) -> Resultat<()> {
        match &mut self.fond {
            FondPret::Fixe(pm) => self.canevas.data_mut().copy_from_slice(pm.data()),
            FondPret::Pochette { source, style, version, pm } => {
                let img = crate::externes::image(source);
                let v = img.as_ref().map(|i| i.version);
                if v != *version {
                    *version = v;
                    fond_pochette(pm, img.as_deref(), *style);
                }
                self.canevas.data_mut().copy_from_slice(pm.data());
            }
            FondPret::Anime(anim) => {
                let i = anim.indice(t_ms);
                let rgb = anim.image(i)?;
                let cible = match self.tampon_anime.as_mut() { Some(t) => t, None => &mut self.canevas };
                for (d, s) in cible.data_mut().chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                    d[..3].copy_from_slice(s);
                    d[3] = 255;
                }
                if let Some(t) = &self.tampon_anime {
                    let k = self.echelle as f32;
                    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
                    self.canevas.draw_pixmap(0, 0, t.as_ref(), &paint, Transform::from_scale(k, k), None);
                }
            }
        }
        self.dessiner_calques(t_ms, capteurs, heure);
        Ok(())
    }

    fn dessiner_calques(&mut self, t_ms: u64, capteurs: &dyn Capteurs, heure: NaiveDateTime) {
        let k = self.echelle as f32;
        for (i, calque) in self.theme.calques.iter().enumerate() {
            if !calque.visible || calque.opacite <= 0.0 {
                continue;
            }
            // Calque animé : on décode l'image du moment dans son tampon
            if let Some(Some((anim, trame))) = self.animations.get_mut(i) {
                let n = anim.indice(t_ms);
                if let Ok(rgb) = anim.image(n) {
                    for (d, s) in trame.data_mut().chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                        d[..3].copy_from_slice(s);
                        d[3] = 255;
                    }
                }
            }
            if let Contenu::Pochette { source, .. } = &calque.contenu {
                maj_pochette(&mut self.pochettes, source);
            }
            if let Contenu::Vocal { max, .. } = &calque.contenu {
                for m in 0..*max {
                    maj_pochette(&mut self.pochettes, &format!("discord.membre.{m}.avatar"));
                }
                let c = if k != 1.0 { agrandir(calque, k) } else { calque.clone() };
                dessiner_vocal(&mut self.canevas, &self.polices, &c, &self.pochettes, self.demonstration);
                continue;
            }
            let image = match (&self.animations[i], &calque.contenu) {
                (Some((_, trame)), _) => Some(trame),
                (None, Contenu::Pochette { source, .. }) => self.pochettes.get(source).map(|p| &p.1),
                (None, _) => self.images[i].as_ref(),
            };
            if self.echelle == 1 {
                dessiner_calque(&mut self.canevas, &self.polices, calque, image, capteurs, heure, k);
            } else {
                let c = agrandir(calque, k);
                dessiner_calque(&mut self.canevas, &self.polices, &c, image, capteurs, heure, k);
            }
        }
    }
}

/// Hauteur d'une ligne de texte, en multiple de la taille.
pub const INTERLIGNE: f32 = 1.25;

/// Remplace dans un texte `{capteur}` par sa valeur (`{cpu.temperature}`,
/// `{cpu.charge:1}` pour une décimale) et `{heure:FORMAT}` par la date
/// (`{heure:HH:mm}`). `{{` et `}}` donnent des accolades.
/// Taille (largeur, hauteur) de la grille d'un calque vocal pour `n` membres.
pub fn taille_vocal(taille: f32, colonnes: u32, espacement: f32, noms: bool, taille_texte: f32, n: u32,
                    liste: bool, largeur_ligne: f32) -> (f32, f32) {
    if liste {
        let cols = colonnes.max(1).min(n.max(1));
        let lignes = n.max(1).div_ceil(colonnes.max(1));
        return (cols as f32 * (largeur_ligne + espacement) - espacement, lignes as f32 * (taille + espacement) - espacement);
    }
    let cols = colonnes.max(1).min(n.max(1));
    let lignes = n.max(1).div_ceil(colonnes.max(1));
    let case_h = taille + if noms { taille_texte * 1.6 } else { 0.0 };
    (cols as f32 * (taille + espacement) - espacement, lignes as f32 * (case_h + espacement) - espacement)
}

/// Membres du salon vocal : avatars ronds, anneau quand ils parlent, pseudos.
fn dessiner_vocal(pm: &mut Pixmap, polices: &Polices, c: &Calque,
                  images: &std::collections::HashMap<String, (u64, Pixmap)>, demonstration: bool) {
    let Contenu::Vocal { taille, colonnes, max, espacement, couleur_parole, noms, texte, liste, largeur_ligne } = &c.contenu else { return };
    let op = c.opacite.clamp(0.0, 1.0);
    let mut n = crate::externes::nombre("discord.nombre").unwrap_or(0.0).max(0.0) as u32;
    let fictifs = n == 0 && demonstration;
    if fictifs {
        n = 3.min(*max);
    }
    let n = n.min(*max);
    let cols = (*colonnes).max(1);
    let case_h = taille + if *noms { texte.taille * 1.6 } else { 0.0 };
    for i in 0..n {
        let (col, ligne) = (i % cols, i / cols);
        let (x, y) = if *liste {
            (c.x + col as f32 * (largeur_ligne + espacement), c.y + ligne as f32 * (taille + espacement))
        } else {
            (c.x + col as f32 * (taille + espacement), c.y + ligne as f32 * (case_h + espacement))
        };
        let (cx, cy, r) = (x + taille / 2.0, y + taille / 2.0, taille / 2.0);
        // Avatar rond (recadré) ou disque gris
        match images.get(&format!("discord.membre.{i}.avatar")).filter(|_| !fictifs) {
            Some((_, img)) => {
                let e = (taille / img.width() as f32).max(taille / img.height() as f32);
                let motif = tiny_skia::Pattern::new(img.as_ref(), tiny_skia::SpreadMode::Pad, FilterQuality::Bilinear, op,
                                                    Transform::from_row(e, 0.0, 0.0, e, x, y));
                let paint = tiny_skia::Paint { shader: motif, anti_alias: true, ..Default::default() };
                if let Some(cercle) = tiny_skia::PathBuilder::from_circle(cx, cy, r) {
                    pm.fill_path(&cercle, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
                }
            }
            None => dessin::rectangle(pm, x, y, *taille, *taille, r, Couleur::rgb(0x4e, 0x50, 0x58).avec_opacite(op)),
        }
        let parle = if fictifs { i == 0 } else {
            crate::externes::nombre(&format!("discord.membre.{i}.parle")).unwrap_or(0.0) > 0.5
        };
        if parle {
            let ep = (taille * 0.06).max(2.0);
            dessin::arc(pm, cx, cy, r + ep * 0.9, -90.0, 359.9, ep, couleur_parole.avec_opacite(op));
        }
        // Micro coupé : pastille rouge en bas à droite
        if !fictifs && crate::externes::nombre(&format!("discord.membre.{i}.muet")).unwrap_or(0.0) > 0.5 {
            let p = taille * 0.28;
            dessin::rectangle(pm, x + taille - p, y + taille - p, p, p, p / 2.0, Couleur::rgb(0xf2, 0x3f, 0x43).avec_opacite(op));
        }
        if *noms {
            let nom = if fictifs { (if crate::horloge::anglais() { ["You", "Friend", "Friend 2"] } else { ["Toi", "Ami", "Ami 2"] })[i as usize % 3].to_string() } else {
                crate::externes::texte(&format!("discord.membre.{i}.nom")).unwrap_or_default()
            };
            if *liste {
                // Pseudo à droite de l'avatar, coupé à la largeur de la ligne
                let place = (largeur_ligne - taille - texte.taille * 0.6).max(texte.taille);
                let max = ((place / (texte.taille * 0.58)) as usize).max(3);
                let nom: String = if nom.chars().count() > max { format!("{}...", nom.chars().take(max - 2).collect::<String>()) } else { nom };
                let couleur = if parle { *couleur_parole } else { texte.couleur };
                polices.ecrire(pm, &nom, x + taille + texte.taille * 0.6, cy - texte.taille * 0.62, texte.taille,
                               couleur.avec_opacite(op), texte.police, crate::theme::Alignement::Gauche, false);
            } else {
                // coupé à la largeur de sa case, pour ne pas mordre sur le voisin
                let max = (((taille + espacement * 0.8) / (texte.taille * 0.6)) as usize).clamp(3, 14);
                let nom: String = if nom.chars().count() > max { format!("{}...", nom.chars().take(max - 2).collect::<String>().trim_end()) } else { nom };
                polices.ecrire(pm, &nom, cx, y + taille + texte.taille * 0.3, texte.taille, texte.couleur.avec_opacite(op),
                               texte.police, crate::theme::Alignement::Centre, false);
            }
        }
    }
}

/// Couleur la plus marquante d'une image : les pixels sont rangés par teinte
/// (12 tranches), chaque tranche pèse le nombre de pixels × leur saturation ;
/// on garde la moyenne de la tranche gagnante. Image grise : sa moyenne.
pub fn couleur_dominante(rgba: &[u8]) -> Couleur {
    let mut tranches = [(0f32, 0f32, 0f32, 0f32); 12]; // poids, r, g, b
    let (mut sr, mut sg, mut sb, mut n) = (0f32, 0f32, 0f32, 0f32);
    for p in rgba.chunks_exact(4).step_by(3) {
        if p[3] < 128 { continue; }
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        sr += r; sg += g; sb += b; n += 1.0;
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        if sat < 0.2 || mx < 0.12 { continue; }
        let d = mx - mn;
        let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } * 60.0;
        let t = &mut tranches[((h / 30.0) as usize).min(11)];
        let w = sat * (0.4 + mx);
        t.0 += w; t.1 += r * w; t.2 += g * w; t.3 += b * w;
    }
    let meilleure = tranches.iter().cloned().fold((0f32, 0f32, 0f32, 0f32), |a, b| if b.0 > a.0 { b } else { a });
    let (r, g, b) = if n > 0.0 && meilleure.0 > n * 0.015 {
        (meilleure.1 / meilleure.0, meilleure.2 / meilleure.0, meilleure.3 / meilleure.0)
    } else if n > 0.0 {
        (sr / n, sg / n, sb / n)
    } else {
        (0.2, 0.25, 0.35)
    };
    Couleur::rgb((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

/// Ramène une couleur à une luminosité où un texte blanc reste lisible.
fn assombrir_vers(c: Couleur, cible: f32) -> Couleur {
    let lum = (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32) / 255.0;
    let k = if lum > 0.0 { (cible / lum).min(1.6) } else { 1.0 };
    let f = |v: u8| ((v as f32 * k).clamp(0.0, 255.0)) as u8;
    Couleur::rgb(f(c.r), f(c.g), f(c.b))
}

/// Fond « aux couleurs de la pochette ».
/// Façon de remplir l'écran avec une image externe (pochette, toile RGB).
#[derive(Clone, Copy, Debug, PartialEq)]
enum StylePochette {
    /// Dégradé de la couleur dominante.
    Degrade,
    /// L'image très floutée et assombrie.
    Flou,
    /// L'image agrandie en douceur, presque pleine lumière (toile RGB).
    Lumiere,
}

fn fond_pochette(pm: &mut Pixmap, img: Option<&crate::externes::ImageExterne>, style: StylePochette) {
    let (l, h) = (pm.width(), pm.height());
    let Some(img) = img.filter(|i| i.largeur > 0 && i.hauteur > 0 && i.rgba.len() >= (i.largeur * i.hauteur * 4) as usize) else {
        pm.fill(tiny_skia::Color::BLACK);
        dessin::degrade(pm, Couleur::rgb(0x2a, 0x2f, 0x3a), Couleur::rgb(0x12, 0x12, 0x12));
        return;
    };
    let dominante = couleur_dominante(&img.rgba);
    if style == StylePochette::Lumiere {
        let source = image::RgbaImage::from_raw(img.largeur, img.hauteur, img.rgba.clone());
        if let Some(source) = source {
            let grande = image::imageops::resize(&source, l, h, image::imageops::FilterType::Triangle);
            for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(grande.chunks_exact(4)) {
                d[0] = (s[0] as f32 * 0.82) as u8;
                d[1] = (s[1] as f32 * 0.82) as u8;
                d[2] = (s[2] as f32 * 0.82) as u8;
                d[3] = 255;
            }
            return;
        }
    }
    if style == StylePochette::Flou {
        // La pochette réduite à quelques pixels puis agrandie : un flou très doux
        let source = image::RgbaImage::from_raw(img.largeur, img.hauteur, img.rgba.clone());
        if let Some(source) = source {
            let petite = ajuster(&source, 12, (12 * h / l).max(6));
            let grande = image::imageops::resize(&petite, l, h, image::imageops::FilterType::Triangle);
            // assombri pour que le texte reste lisible, davantage vers le bas
            let lw = l as usize;
            for (i, (d, s)) in pm.data_mut().chunks_exact_mut(4).zip(grande.chunks_exact(4)).enumerate() {
                let t = (i / lw) as f32 / h.max(1) as f32;
                let k = 0.58 - 0.33 * t;
                d[0] = (s[0] as f32 * k) as u8;
                d[1] = (s[1] as f32 * k) as u8;
                d[2] = (s[2] as f32 * k) as u8;
                d[3] = 255;
            }
            return;
        }
    }
    let haut = assombrir_vers(dominante, 0.34);
    let bas = assombrir_vers(dominante, 0.07);
    pm.fill(tiny_skia::Color::BLACK);
    dessin::degrade(pm, haut, bas);
}

/// Met à jour l'image d'une source externe si elle a changé.
fn maj_pochette(cache: &mut std::collections::HashMap<String, (u64, Pixmap)>, source: &str) {
    match crate::externes::image(source) {
        None => { cache.remove(source); }
        Some(img) => {
            if cache.get(source).map(|c| c.0) == Some(img.version) {
                return;
            }
            let Some(mut pm) = Pixmap::new(img.largeur, img.hauteur) else { return };
            // tiny-skia travaille en prémultiplié
            for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(img.rgba.chunks_exact(4)) {
                let a = s[3] as u16;
                d[0] = (s[0] as u16 * a / 255) as u8;
                d[1] = (s[1] as u16 * a / 255) as u8;
                d[2] = (s[2] as u16 * a / 255) as u8;
                d[3] = s[3];
            }
            cache.insert(source.to_string(), (img.version, pm));
        }
    }
}

/// `musique.titre` ou `musique.titre:22` (au plus 22 caractères, puis « ... »).
fn texte_externe(dedans: &str) -> Option<String> {
    if let Some(t) = crate::externes::texte(dedans) {
        return Some(t);
    }
    let (id, max) = dedans.rsplit_once(':')?;
    let max: usize = max.trim().parse().ok()?;
    let t = crate::externes::texte(id.trim())?;
    if t.chars().count() <= max {
        return Some(t);
    }
    let coupe: String = t.chars().take(max.saturating_sub(3)).collect();
    Some(format!("{}...", coupe.trim_end()))
}

pub fn substituer(s: &str, capteurs: &dyn Capteurs, heure: NaiveDateTime) -> String {
    if !s.contains('{') {
        return s.to_string();
    }
    let mut r = String::with_capacity(s.len() + 16);
    let mut reste = s;
    while let Some(i) = reste.find('{') {
        r.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        if let Some(a) = apres.strip_prefix('{') {
            r.push('{');
            reste = a;
            continue;
        }
        let Some(j) = apres.find('}') else {
            r.push_str(&reste[i..]);
            reste = "";
            break;
        };
        let dedans = &apres[..j];
        if let Some(fmt) = dedans.strip_prefix("heure:") {
            r.push_str(&horloge::formater(fmt, heure));
        } else if let Some(t) = texte_externe(dedans.trim()) {
            // Texte venu d'ailleurs : {musique.titre}, {musique.titre:22} (coupé)
            r.push_str(&t);
        } else {
            let (id, dec) = match dedans.rsplit_once(':') {
                Some((id, d)) if d.parse::<u8>().is_ok() => (id, d.parse::<u8>().unwrap_or(0)),
                _ => (dedans, 0),
            };
            r.push_str(&formater_valeur(capteurs.valeur(id.trim()), dec, ""));
        }
        reste = &apres[j + 1..];
    }
    r.push_str(&reste.replace("}}", "}"));
    r
}

/// Copie d'un calque dont toutes les mesures sont multipliées par `k`.
fn agrandir(c: &Calque, k: f32) -> Calque {
    let mut c = c.clone();
    c.x *= k;
    c.y *= k;
    match &mut c.contenu {
        Contenu::Image { largeur, hauteur, .. } => {
            *largeur = largeur.map(|v| v * k);
            *hauteur = hauteur.map(|v| v * k);
        }
        Contenu::Animation { largeur, hauteur, .. } => {
            *largeur *= k;
            *hauteur *= k;
        }
        Contenu::Pochette { largeur, hauteur, rayon, .. } => {
            *largeur *= k;
            *hauteur *= k;
            *rayon *= k;
        }
        Contenu::Vocal { taille, espacement, texte, largeur_ligne, .. } => {
            *taille *= k;
            *espacement *= k;
            *largeur_ligne *= k;
            texte.taille *= k;
        }
        Contenu::Rectangle { largeur, hauteur, rayon, contour, .. } => {
            *largeur *= k;
            *hauteur *= k;
            *rayon *= k;
            *contour *= k;
        }
        Contenu::Texte { style, .. } | Contenu::Horloge { style, .. } => style.taille *= k,
        Contenu::Capteur { rendu, texte, .. } => {
            texte.taille *= k;
            match rendu {
                StyleCapteur::Anneau { rayon, epaisseur } => { *rayon *= k; *epaisseur *= k; }
                StyleCapteur::Barre { largeur, hauteur } | StyleCapteur::Colonne { largeur, hauteur } => { *largeur *= k; *hauteur *= k; }
                StyleCapteur::Texte => {}
            }
        }
    }
    c
}

fn formater_valeur(v: Option<f32>, decimales: u8, suffixe: &str) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{v:.prec$}{suffixe}", prec = decimales as usize),
        _ => "--".to_string(),
    }
}

fn dessiner_calque(pm: &mut Pixmap, polices: &Polices, c: &Calque, image: Option<&Pixmap>,
                   capteurs: &dyn Capteurs, heure: NaiveDateTime, k: f32) {
    let op = c.opacite.clamp(0.0, 1.0);
    match &c.contenu {
        Contenu::Image { .. } => {
            if let Some(img) = image {
                let paint = PixmapPaint { opacity: op, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
                pm.draw_pixmap(c.x.round() as i32, c.y.round() as i32, img.as_ref(), &paint, Transform::identity(), None);
            }
        }
        Contenu::Animation { largeur, hauteur, .. } => {
            if let Some(img) = image {
                let paint = PixmapPaint { opacity: op, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
                let t = Transform::from_row(largeur / img.width() as f32, 0.0, 0.0, hauteur / img.height() as f32, c.x.round(), c.y.round());
                pm.draw_pixmap(0, 0, img.as_ref(), &paint, t, None);
            }
        }
        Contenu::Vocal { .. } => {} // dessiné à part (dessiner_vocal)
        Contenu::Pochette { largeur, hauteur, rayon, .. } => {
            let (x, y) = (c.x.round(), c.y.round());
            match image {
                Some(img) => {
                    // Remplit le cadre en gardant les proportions (recadrage au centre)
                    let (il, ih) = (img.width() as f32, img.height() as f32);
                    let e = (largeur / il).max(hauteur / ih);
                    let (dx, dy) = (x + (largeur - il * e) / 2.0, y + (hauteur - ih * e) / 2.0);
                    let motif = tiny_skia::Pattern::new(img.as_ref(), tiny_skia::SpreadMode::Pad, FilterQuality::Bilinear,
                                                        op, Transform::from_row(e, 0.0, 0.0, e, dx, dy));
                    let paint = tiny_skia::Paint { shader: motif, anti_alias: true, ..Default::default() };
                    if let Some(chemin) = dessin::chemin_arrondi(x, y, *largeur, *hauteur, *rayon) {
                        pm.fill_path(&chemin, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
                    }
                }
                // Rien ne joue : un cadre discret à la place
                None => dessin::rectangle(pm, x, y, *largeur, *hauteur, *rayon, Couleur::rgba(255, 255, 255, 20).avec_opacite(op)),
            }
        }
        Contenu::Rectangle { largeur, hauteur, couleur, rayon, contour, couleur_contour } => {
            dessin::rectangle(pm, c.x, c.y, *largeur, *hauteur, *rayon, couleur.avec_opacite(op));
            dessin::contour(pm, c.x, c.y, *largeur, *hauteur, *rayon, *contour, couleur_contour.avec_opacite(op));
        }
        Contenu::Texte { texte, style } => {
            let s = substituer(texte, capteurs, heure);
            for (i, ligne) in s.lines().enumerate() {
                polices.ecrire(pm, ligne, c.x, c.y + i as f32 * style.taille * INTERLIGNE, style.taille,
                               style.couleur.avec_opacite(op), style.police, style.alignement, false);
            }
        }
        Contenu::Horloge { format, style } => {
            polices.ecrire(pm, &horloge::formater(format, heure), c.x, c.y, style.taille,
                           style.couleur.avec_opacite(op), style.police, style.alignement, false);
        }
        Contenu::Capteur { capteur, rendu, min, max, decimales, suffixe, libelle, couleur,
                           couleur_piste, seuils, texte } => {
            let v = capteurs.valeur(capteur);
            let etendue = (max - min).abs().max(f32::EPSILON);
            let frac = v.map(|v| ((v - min) / etendue).clamp(0.0, 1.0)).unwrap_or(0.0);
            let mut coul = *couleur;
            if let Some(v) = v {
                for s in seuils {
                    if v >= s.a_partir_de {
                        coul = s.couleur;
                    }
                }
            }
            let coul = coul.avec_opacite(op);
            let piste = couleur_piste.avec_opacite(op);
            let txt = formater_valeur(v, *decimales, suffixe);
            let ct = texte.couleur.avec_opacite(op);
            let gris = Couleur { a: (ct.a as f32 * 0.75) as u8, ..ct };
            match rendu {
                StyleCapteur::Texte => {
                    polices.ecrire(pm, &txt, c.x, c.y, texte.taille, ct, texte.police, texte.alignement, false);
                }
                StyleCapteur::Anneau { rayon, epaisseur } => {
                    dessin::arc(pm, c.x, c.y, *rayon, 135.0, 270.0, *epaisseur, piste);
                    if frac > 0.0 {
                        dessin::arc(pm, c.x, c.y, *rayon, 135.0, 270.0 * frac, *epaisseur, coul);
                    }
                    let dy = if libelle.is_empty() { 0.0 } else { texte.taille * 0.12 };
                    polices.ecrire(pm, &txt, c.x, c.y - dy, texte.taille, ct, texte.police, Alignement::Centre, true);
                    if !libelle.is_empty() {
                        polices.ecrire(pm, libelle, c.x, c.y + texte.taille * 0.62, texte.taille * 0.42, gris,
                                       Police::Grasse, Alignement::Centre, true);
                    }
                }
                StyleCapteur::Barre { largeur, hauteur } => {
                    let r = hauteur / 2.0;
                    dessin::rectangle(pm, c.x, c.y, *largeur, *hauteur, r, piste);
                    if frac > 0.0 {
                        dessin::rectangle(pm, c.x, c.y, (largeur * frac).max(*hauteur), *hauteur, r, coul);
                    }
                    let yt = c.y - texte.taille - 3.0 * k;
                    if !libelle.is_empty() {
                        polices.ecrire(pm, libelle, c.x, yt, texte.taille, gris, Police::Grasse, Alignement::Gauche, false);
                    }
                    polices.ecrire(pm, &txt, c.x + largeur, yt, texte.taille, ct, texte.police, Alignement::Droite, false);
                }
                StyleCapteur::Colonne { largeur, hauteur } => {
                    let r = (largeur / 2.0).min(3.0 * k);
                    dessin::rectangle(pm, c.x, c.y, *largeur, *hauteur, r, piste);
                    if frac > 0.0 {
                        let h = (hauteur * frac).max(largeur.min(*hauteur));
                        dessin::rectangle(pm, c.x, c.y + hauteur - h, *largeur, h, r, coul);
                    }
                    if !libelle.is_empty() {
                        polices.ecrire(pm, libelle, c.x + largeur / 2.0, c.y + hauteur + 3.0 * k, texte.taille, gris,
                                       texte.police, Alignement::Centre, false);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod essais_pochette {
    use super::*;

    #[test]
    fn couleur_dominante_d_une_pochette() {
        // 70 % de gris, 30 % de rouge vif : le rouge l'emporte
        let mut px = Vec::new();
        for i in 0..1000 {
            px.extend_from_slice(if i % 10 < 3 { &[220, 30, 40, 255] } else { &[120, 120, 120, 255] });
        }
        let c = couleur_dominante(&px);
        assert!(c.r > 180 && c.g < 70 && c.b < 70, "{c:?}");
        // Image toute grise : sa moyenne
        let gris: Vec<u8> = (0..400).flat_map(|_| [90u8, 90, 90, 255]).collect();
        assert_eq!(couleur_dominante(&gris), Couleur::rgb(90, 90, 90));
    }

    #[test]
    fn fond_qui_suit_la_pochette() {
        let theme: Theme = serde_json::from_str(r#"{"nom":"t","largeur":320,"hauteur":240,
            "fond":{"type":"pochette","source":"essai-fond"},"calques":[]}"#).unwrap();
        let mut m = Moteur::nouveau(theme, Path::new(".")).unwrap();
        let heure = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let rouge: Vec<u8> = (0..64).flat_map(|_| [230u8, 20, 30, 255]).collect();
        crate::externes::definir_image("essai-fond.pochette", Some((8, 8, rouge)));
        let img = m.rendre(0, &crate::capteurs::ValeursCapteurs::default(), heure).unwrap();
        let (r, g, b) = (img.rgb[0], img.rgb[1], img.rgb[2]);
        assert!(r > g * 2 && r > b * 2, "haut rougeâtre : {r} {g} {b}");
        let bleu: Vec<u8> = (0..64).flat_map(|_| [20u8, 40, 230, 255]).collect();
        crate::externes::definir_image("essai-fond.pochette", Some((8, 8, bleu)));
        let img = m.rendre(0, &crate::capteurs::ValeursCapteurs::default(), heure).unwrap();
        assert!(img.rgb[2] > img.rgb[0] * 2, "la couleur suit la nouvelle pochette");
        crate::externes::definir_image("essai-fond.pochette", None);
    }
}
