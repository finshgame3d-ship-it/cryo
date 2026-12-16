//! Thèmes installés : vignettes, création, copie, suppression, import de médias.

use std::path::{Path, PathBuf};

use cryo::config;
use cryo_rendu::animation::{self, OptionsVideo};
use cryo_rendu::theme::{Alignement, Calque, Contenu, Fond, Police, Seuil, StyleCapteur, StyleTexte};
use cryo_rendu::{Couleur, Moteur, Theme};

use super::editeur::valeurs_demo;

/// Thème de départ : dégradé givré, deux jauges, heure et date.
pub fn theme_modele(nom: &str) -> Theme {
    let blanc = Couleur::BLANC;
    let gris = Couleur::rgb(0xc8, 0xd2, 0xe0);
    let st = |taille: f32, couleur: Couleur, alignement: Alignement| StyleTexte { taille, couleur, police: Police::Grasse, alignement };
    let calque = |x: f32, y: f32, contenu: Contenu| Calque { nom: String::new(), visible: true, x, y, opacite: 1.0, groupe: 0, contenu };
    let panneau = |x: f32, y: f32, l: f32, h: f32| calque(x, y, Contenu::Rectangle { largeur: l, hauteur: h, couleur: Couleur::rgba(255, 255, 255, 20), rayon: 16.0, contour: 0.0, couleur_contour: Couleur::rgba(0, 0, 0, 0) });
    let anneau = |id: &str, libelle: &str, couleur: Couleur| Contenu::Capteur {
        capteur: id.into(), rendu: StyleCapteur::Anneau { rayon: 46.0, epaisseur: 9.0 }, min: 20.0, max: 100.0, decimales: 0,
        suffixe: "°".into(), libelle: libelle.into(), couleur, couleur_piste: Couleur::rgba(255, 255, 255, 40),
        seuils: vec![Seuil { a_partir_de: 70.0, couleur: Couleur::rgb(0xff, 0xb4, 0x54) }, Seuil { a_partir_de: 85.0, couleur: Couleur::rgb(0xff, 0x6b, 0x6b) }],
        texte: st(30.0, blanc, Alignement::Centre),
    };
    Theme {
        nom: nom.into(), version: 1, largeur: 320, hauteur: 240,
        fond: Fond::Degrade { haut: Couleur::rgb(0x16, 0x32, 0x4f), bas: Couleur::rgb(5, 7, 12) },
        calques: vec![
            panneau(10.0, 10.0, 145.0, 140.0),
            panneau(165.0, 10.0, 145.0, 140.0),
            panneau(10.0, 160.0, 300.0, 70.0),
            calque(82.5, 80.0, anneau("cpu.temperature", "CPU", Couleur::rgb(0x7f, 0xd8, 0xff))),
            calque(237.5, 80.0, anneau("gpu.temperature", "GPU", Couleur::rgb(0xa9, 0x8b, 0xff))),
            calque(296.0, 172.0, Contenu::Horloge { format: "HH:mm".into(), style: st(30.0, blanc, Alignement::Droite) }),
            calque(296.0, 207.0, Contenu::Horloge { format: "ddd d MMMM".into(), style: st(12.0, gris, Alignement::Droite) }),
            calque(26.0, 205.0, Contenu::Capteur {
                capteur: "ram.pourcentage".into(), rendu: StyleCapteur::Barre { largeur: 140.0, hauteur: 8.0 }, min: 0.0, max: 100.0,
                decimales: 0, suffixe: " %".into(), libelle: "RAM".into(), couleur: Couleur::rgb(0x7f, 0xd8, 0xff),
                couleur_piste: Couleur::rgba(255, 255, 255, 40), seuils: vec![], texte: st(12.0, gris, Alignement::Gauche),
            }),
        ],
    }
}

/// Calques posés sur un fond importé : heure et date sur un bandeau de verre.
/// Mises en page proposées quand on crée un thème depuis un GIF ou une
/// vidéo : (clé, nom affiché). La première est celle par défaut.
pub const MISES_EN_PAGE: [(&str, &str); 4] = [
    ("seul", "GIF seul"),
    ("horloge", "Horloge"),
    ("capteurs", "Températures"),
    ("terminal", "Terminal"),
];

pub fn cle_mise_en_page(i: i32) -> &'static str {
    MISES_EN_PAGE.get(i.max(0) as usize).map(|m| m.0).unwrap_or("seul")
}

/// Calques posés sur le média selon la mise en page choisie (écran 320×240).
/// Chaque bloc forme un groupe, pour se déplacer d'un coup dans l'éditeur.
pub fn calques_mise_en_page(cle: &str, l: f32, h: f32) -> Vec<Calque> {
    let calque = |groupe: u32, x: f32, y: f32, contenu: Contenu| Calque { nom: String::new(), visible: true, x, y, opacite: 1.0, groupe, contenu };
    let clair = Couleur::rgb(0xdc, 0xe6, 0xf8);
    let gris = Couleur::rgb(0xb4, 0xc2, 0xd8);
    let accent = Couleur::rgb(0x8f, 0xe0, 0xe6);
    let voile = |x: f32, y: f32, lp: f32, hp: f32, rayon: f32, groupe: u32| calque(groupe, x, y, Contenu::Rectangle {
        largeur: lp, hauteur: hp, couleur: Couleur::rgba(6, 9, 16, 135), rayon,
        contour: 1.0, couleur_contour: Couleur::rgba(0xdc, 0xe6, 0xf8, 0x50) });
    let texte = |taille: f32, couleur: Couleur, police: Police, alignement: Alignement| StyleTexte { taille, couleur, police, alignement };
    let jauge = |id: &str, libelle: &str| Contenu::Capteur {
        capteur: id.into(), rendu: StyleCapteur::Anneau { rayon: 38.0, epaisseur: 7.0 }, min: 20.0, max: 100.0, decimales: 0,
        suffixe: "°".into(), libelle: libelle.into(), couleur: accent, couleur_piste: Couleur::rgba(255, 255, 255, 40),
        seuils: vec![Seuil { a_partir_de: 70.0, couleur: Couleur::rgb(0xff, 0xb4, 0x54) },
                     Seuil { a_partir_de: 85.0, couleur: Couleur::rgb(0xff, 0x6b, 0x6b) }],
        texte: texte(24.0, clair, Police::Grasse, Alignement::Centre),
    };
    let cx = l / 2.0;
    match cle {
        "horloge" => vec![
            voile(cx - 100.0, h / 2.0 - 58.0, 200.0, 112.0, 10.0, 1),
            calque(1, cx, h / 2.0 - 50.0, Contenu::Horloge { format: "HH:mm".into(), style: texte(56.0, clair, Police::Grasse, Alignement::Centre) }),
            calque(1, cx, h / 2.0 + 20.0, Contenu::Horloge { format: "ddd d MMMM".into(), style: texte(15.0, gris, Police::Grasse, Alignement::Centre) }),
        ],
        "capteurs" => vec![
            voile(cx - 52.0, 8.0, 104.0, 34.0, 8.0, 1),
            calque(1, cx, 13.0, Contenu::Horloge { format: "HH:mm".into(), style: texte(22.0, clair, Police::Grasse, Alignement::Centre) }),
            voile(14.0, h - 106.0, 96.0, 96.0, 48.0, 2),
            calque(2, 62.0, h - 58.0, jauge("cpu.temperature", "CPU")),
            voile(l - 110.0, h - 106.0, 96.0, 96.0, 48.0, 3),
            calque(3, l - 62.0, h - 58.0, jauge("gpu.temperature", "GPU")),
        ],
        "terminal" => vec![
            voile(8.0, h - 90.0, 232.0, 82.0, 6.0, 1),
            calque(1, 16.0, h - 82.0, Contenu::Texte {
                texte: "~ $ cryo --capteurs\ncpu → {cpu.temperature}° · {cpu.charge}%\ngpu → {gpu.temperature}° · {gpu.charge}%\n{heure:HH:mm} · ram {ram.pourcentage}%".into(),
                style: texte(12.0, clair, Police::Mono, Alignement::Gauche) }),
        ],
        _ => vec![],
    }
}

/// Superposition d'une mise en page (calques seuls, fond transparent), pour
/// l'aperçu par-dessus le GIF choisi. Pixels RGBA prémultipliés.
pub fn apercu_mise_en_page(cle: &str) -> Option<(u32, u32, Vec<u8>)> {
    let theme = Theme { nom: String::new(), version: 1, largeur: 320, hauteur: 240,
                        fond: Fond::Couleur { couleur: Couleur::NOIR }, calques: calques_mise_en_page(cle, 320.0, 240.0) };
    let mut m = Moteur::nouveau(theme, Path::new(".")).ok()?;
    let pm = m.rendre_calques(&valeurs_demo(), cryo_rendu::horloge::maintenant());
    Some((pm.width(), pm.height(), pm.data().to_vec()))
}

/// Copie colorée d'un thème : « Givre · Vert ». Renvoie le nouveau dossier.
pub fn copie_coloree(dossier: &str, cible: Couleur, nom_couleur: &str) -> Result<String, String> {
    let d = config::dossier_libre(&format!("{dossier}-{}", nom_couleur.to_lowercase()));
    config::copier_theme(dossier, &d).map_err(|e| e.to_string())?;
    let chemin = config::chemin_theme(&d);
    let t = Theme::charger(&chemin).map_err(|e| e.to_string())?;
    let mut t = cryo_rendu::palette::recolorer(&t, cible);
    let base = t.nom.split(" · ").next().unwrap_or(&t.nom).trim_end_matches(" (copie)").to_string();
    t.nom = format!("{base} · {nom_couleur}");
    t.enregistrer(&chemin).map_err(|e| e.to_string())?;
    Ok(d)
}

/// Image d'aperçu d'un thème (au temps 0, avec des valeurs de démonstration).
pub fn vignette(dossier: &str) -> Option<(cryo_core::Image, bool, Vec<&'static str>)> {
    let mut m = Moteur::charger(&config::chemin_theme(dossier)).ok()?;
    // Vocal Discord : membres fictifs, pour voir le rendu sans être en vocal
    m.demonstration = true;
    let anime = m.est_anime();
    let img = m.rendre(0, &valeurs_demo(), cryo_rendu::horloge::maintenant()).ok()?;
    let cat = categories(dossier, &m.theme);
    Some((img, anime, cat))
}

pub fn date_theme(dossier: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(config::chemin_theme(dossier)).ok()?.modified().ok()
}

pub fn nouveau() -> Result<String, String> {
    let d = config::dossier_libre("nouveau-theme");
    std::fs::create_dir_all(config::dossier_themes().join(&d)).map_err(|e| e.to_string())?;
    theme_modele("Nouveau thème").enregistrer(&config::chemin_theme(&d)).map_err(|e| e.to_string())?;
    Ok(d)
}

pub fn dupliquer(source: &str) -> Result<String, String> {
    let mut t = Theme::charger(&config::chemin_theme(source)).map_err(|e| e.to_string())?;
    let d = config::dossier_libre(&format!("{source}-copie"));
    config::copier_theme(source, &d).map_err(|e| e.to_string())?;
    t.nom = format!("{} (copie)", t.nom);
    t.enregistrer(&config::chemin_theme(&d)).map_err(|e| e.to_string())?;
    Ok(d)
}

pub fn supprimer(dossier: &str) -> Result<(), String> {
    if dossier.is_empty() || dossier.contains(['/', '\\']) || dossier.contains("..") {
        return Err("nom de thème invalide".into());
    }
    std::fs::remove_dir_all(config::dossier_themes().join(dossier)).map_err(|e| e.to_string())
}

pub fn est_image(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(),
             Some("png" | "jpg" | "jpeg" | "webp" | "bmp"))
}

/// Convertit un média (GIF, vidéo) en animation dans `dossier`, sous un nom libre.
/// Renvoie le nom du fichier .cryoanim.
pub fn convertir_dans(source: &Path, dossier: &Path, l: u32, h: u32, progression: impl FnMut(usize)) -> Result<String, String> {
    let anim = animation::convertir(source, l, h, &OptionsVideo::default(), progression).map_err(|e| e.to_string())?;
    let mut nom = "fond.cryoanim".to_string();
    let mut n = 2;
    while dossier.join(&nom).exists() {
        nom = format!("fond-{n}.cryoanim");
        n += 1;
    }
    anim.enregistrer(&dossier.join(&nom)).map_err(|e| e.to_string())?;
    Ok(nom)
}

/// Crée un thème dont le fond est ce média (image, GIF ou vidéo).
/// Appelé dans un fil à part : la conversion d'une vidéo prend du temps.
pub fn creer_depuis_media(source: &Path, nom: &str, mise_en_page: &str, progression: impl FnMut(usize)) -> Result<String, String> {
    let d = config::dossier_libre(nom);
    let dossier = config::dossier_themes().join(&d);
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let resultat = (|| {
        // Le média devient un calque (déplaçable, redimensionnable dans
        // l'éditeur), posé sur un fond noir, sous la mise en page choisie.
        let media = if est_image(source) {
            let img = image::open(source).map_err(|e| e.to_string())?;
            // Taille qui couvre tout l'écran, centrée
            let (lo, ho) = (img.width() as f32, img.height() as f32);
            let e = (320.0 / lo).max(240.0 / ho);
            let (lc, hc) = ((lo * e).round(), (ho * e).round());
            // Copie réduite (au plus 3× la taille affichée) : redimensionner reste fluide
            let max = (lc.max(hc) * 3.0) as u32;
            let img = if img.width().max(img.height()) > max { img.thumbnail(max, max) } else { img };
            img.save(dossier.join("image.png")).map_err(|e| e.to_string())?;
            Calque { nom: "Image".into(), visible: true, x: ((320.0 - lc) / 2.0).round(), y: ((240.0 - hc) / 2.0).round(),
                     opacite: 1.0, groupe: 0,
                     contenu: Contenu::Image { fichier: "image.png".into(), largeur: Some(lc), hauteur: Some(hc) } }
        } else {
            let fichier = convertir_dans(source, &dossier, 320, 240, progression)?;
            Calque { nom: "GIF / vidéo".into(), visible: true, x: 0.0, y: 0.0, opacite: 1.0, groupe: 0,
                     contenu: Contenu::Animation { fichier, largeur: 320.0, hauteur: 240.0 } }
        };
        let mut calques = vec![media];
        calques.extend(calques_mise_en_page(mise_en_page, 320.0, 240.0));
        let theme = Theme { nom: nom.into(), version: 1, largeur: 320, hauteur: 240,
                            fond: Fond::Couleur { couleur: Couleur::NOIR }, calques };
        theme.enregistrer(&dossier.join("theme.json")).map_err(|e| e.to_string())
    })();
    if let Err(e) = resultat {
        let _ = std::fs::remove_dir_all(&dossier);
        return Err(e);
    }
    Ok(d)
}

/// Nom de thème lisible tiré d'un nom de fichier.
pub fn nom_depuis_fichier(p: &Path) -> String {
    let s = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Import").replace(['_', '-'], " ");
    let s = s.trim();
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => "Import".into(),
    }
}

pub fn temporaire(nom: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cryo-{}-{nom}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mises_en_page_dessinees() {
        for (cle, _) in MISES_EN_PAGE {
            let (l, h, px) = apercu_mise_en_page(cle).unwrap();
            assert_eq!((l, h), (320, 240));
            let opaques = px.chunks_exact(4).filter(|p| p[3] > 0).count();
            if cle == "seul" {
                assert_eq!(opaques, 0);
            } else {
                assert!(opaques > 1000, "{cle} : rien de dessiné");
                assert!(opaques < 320 * 240 / 2, "{cle} : le GIF doit rester visible");
            }
            let png = std::env::temp_dir().join(format!("mep-{cle}.png"));
            let _ = image::save_buffer(&png, &px, l, h, image::ExtendedColorType::Rgba8);
        }
    }

    #[test]
    fn modele_valide() {
        let t = theme_modele("X");
        t.verifier().unwrap();
        let mut m = Moteur::nouveau(t, Path::new(".")).unwrap();
        m.rendre(0, &valeurs_demo(), cryo_rendu::horloge::maintenant()).unwrap();
    }

    #[test]
    fn import_gif_cree_un_theme_anime() {
        let _v = crate::ui::DOSSIER_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("CRYO_DOSSIER", d.path());
        // GIF de 3 images
        let gif = d.path().join("essai.gif");
        {
            let f = std::fs::File::create(&gif).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            for k in 0..3u8 {
                let img = image::RgbaImage::from_pixel(64, 48, image::Rgba([k * 80, 100, 200, 255]));
                enc.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).unwrap();
            }
        }
        let dossier = creer_depuis_media(&gif, "Essai GIF", "horloge", |_| {}).unwrap();
        assert_eq!(dossier, "essai-gif");
        let (img, anime, _) = vignette(&dossier).unwrap();
        assert!(anime);
        assert_eq!((img.largeur, img.hauteur), (320, 240));
        // Le GIF est un calque redimensionnable, sous la mise en page
        let t = Theme::charger(&config::chemin_theme(&dossier)).unwrap();
        assert!(matches!(&t.calques[0].contenu, Contenu::Animation { largeur, hauteur, .. } if (*largeur, *hauteur) == (320.0, 240.0)));
        assert!(t.calques.len() > 1, "mise en page « horloge » ajoutée");
        // Une image large : calque qui couvre l'écran, centré, copie réduite
        let png = d.path().join("large.png");
        image::RgbaImage::from_pixel(3200, 1800, image::Rgba([200, 60, 40, 255])).save(&png).unwrap();
        let di = creer_depuis_media(&png, "Photo", "seul", |_| {}).unwrap();
        let t = Theme::charger(&config::chemin_theme(&di)).unwrap();
        assert_eq!(t.calques.len(), 1);
        match &t.calques[0].contenu {
            Contenu::Image { largeur, hauteur, .. } => assert_eq!((*largeur, *hauteur), (Some(427.0), Some(240.0))),
            c => panic!("calque inattendu : {c:?}"),
        }
        assert_eq!((t.calques[0].x, t.calques[0].y), (-54.0, 0.0));
        let copie = image::open(config::dossier_themes().join(&di).join("image.png")).unwrap();
        assert!(copie.width() <= 1281, "image réduite : {}", copie.width());
        let (img, _, _) = vignette(&di).unwrap();
        assert_eq!(&img.rgb[160 * 3 + 120 * 320 * 3..][..3], &[200, 60, 40]);
        // Nom libre pour un deuxième import du même nom
        assert_eq!(config::dossier_libre("Essai GIF"), "essai-gif-2");
        let copie = dupliquer(&dossier).unwrap();
        assert!(config::chemin_theme(&copie).exists());
        supprimer(&copie).unwrap();
        assert!(supprimer("../x").is_err());
    }

    #[test]
    fn nom_lisible() {
        assert_eq!(nom_depuis_fichier(Path::new("C:/x/mon_fond-pluie.gif")), "Mon fond pluie");
    }
}

/// Filtres de la bibliothèque : (libellé, catégorie).
pub const FILTRES: &[(&str, &str)] = &[
    ("Tous", ""), ("Capteurs", "capteurs"), ("Musique", "musique"), ("Vidéo", "video"),
    ("Discord", "discord"), ("RGB", "rgb"), ("Terminal", "terminal"), ("Mes thèmes", "perso"),
];

/// Catégories d'un thème, devinées d'après ce qu'il affiche.
pub fn categories(dossier: &str, t: &cryo_rendu::Theme) -> Vec<&'static str> {
    use cryo_rendu::theme::{Contenu, Fond, Police};
    let mut v = Vec::new();
    let (mut musique, mut video, mut discord, mut capteurs, mut rgb) = (false, false, false, false, false);
    let (mut mono, mut textes) = (0, 0);
    if let Fond::Pochette { source, .. } = &t.fond {
        if source.starts_with("video") { video = true } else if source.starts_with("rgb") { rgb = true } else { musique = true }
    }
    for c in &t.calques {
        match &c.contenu {
            Contenu::Texte { texte, style } => {
                musique |= texte.contains("{musique.");
                video |= texte.contains("{video.");
                discord |= texte.contains("{discord.");
                textes += 1;
                if style.police == Police::Mono { mono += 1; }
                capteurs |= texte.contains("{cpu.") || texte.contains("{gpu.") || texte.contains("{ram.");
            }
            Contenu::Horloge { style, .. } => { textes += 1; if style.police == Police::Mono { mono += 1; } }
            Contenu::Pochette { source, .. } => {
                if source.starts_with("video") { video = true } else { musique = true }
            }
            Contenu::Vocal { .. } => discord = true,
            Contenu::Capteur { capteur, texte, .. } => {
                if capteur.starts_with("musique.") { musique = true }
                else if capteur.starts_with("video.") { video = true }
                else { capteurs = true }
                textes += 1;
                if texte.police == Police::Mono { mono += 1; }
            }
            _ => {}
        }
    }
    let nom = t.nom.to_lowercase();
    if capteurs && !musique && !video && !discord { v.push("capteurs"); }
    if musique { v.push("musique"); }
    if rgb || nom.starts_with("rgb") { v.push("rgb"); }
    if video { v.push("video"); }
    if discord || nom.contains("discord") { v.push("discord"); }
    if (textes > 0 && mono * 2 >= textes) || nom.contains("terminal") || nom.contains("cmd") { v.push("terminal"); }
    // Thèmes fournis avec Cryo : marqués par .fourni ; les autres sont à toi
    if !config::dossier_themes().join(dossier).join(".fourni").exists() { v.push("perso"); }
    v
}
