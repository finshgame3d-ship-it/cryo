//! Tests du moteur de rendu (pixel par pixel) et des animations.
//!     cargo test -p cryo-rendu --release

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use cryo_rendu::animation::{self, Animation, OptionsVideo};
use cryo_rendu::horloge::formater;
use cryo_rendu::theme::{Calque, Contenu, Fond};
use cryo_rendu::{Couleur, Moteur, Theme, ValeursCapteurs};
use image::{Delay, Frame, Rgba, RgbaImage};

fn racine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn givre() -> PathBuf {
    racine().join("assets/themes/givre/theme.json")
}

fn heure() -> chrono::NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 12).unwrap().and_hms_opt(13, 5, 9).unwrap()
}

fn capteurs() -> ValeursCapteurs {
    ValeursCapteurs::default()
        .avec("cpu.temperature", 54.0)
        .avec("gpu.temperature", 91.0)
        .avec("ram.pourcentage", 61.0)
}

fn proche(p: [u8; 3], attendu: [u8; 3], tol: u8) -> bool {
    p.iter().zip(attendu).all(|(a, b)| a.abs_diff(b) <= tol)
}

fn point(cx: f32, cy: f32, r: f32, deg: f32) -> (u32, u32) {
    let a = deg.to_radians();
    ((cx + r * a.cos()).round() as u32, (cy + r * a.sin()).round() as u32)
}

fn theme_simple(fond: Fond, calques: Vec<Calque>) -> Theme {
    Theme { nom: "test".into(), version: 1, largeur: 320, hauteur: 240, fond, calques }
}

fn noir() -> Fond {
    Fond::Couleur { couleur: Couleur::NOIR }
}

#[test]
fn theme_givre_se_charge_et_se_dessine() {
    let mut m = Moteur::charger(&givre()).unwrap();
    assert!(m.avertissements.is_empty(), "{:?}", m.avertissements);
    assert!(!m.est_anime());
    let img = m.rendre(0, &capteurs(), heure()).unwrap();
    assert_eq!((img.largeur, img.hauteur), (320, 240));
    // Fond : dégradé qui part de #16324f en haut (entre deux panneaux)
    assert!(proche(img.pixel(160, 0), [0x16, 0x32, 0x4f], 2), "{:?}", img.pixel(160, 0));
    // Anneau CPU : 54° sur 20-100 → 42 % ; le début est coloré (#7fd8ff),
    // la fin ne l'est pas (piste grise)
    let (x, y) = point(82.5, 85.0, 52.0, 150.0);
    let p = img.pixel(x, y);
    assert!(p[2] > 200 && p[1] > 180 && p[0] < 160, "début de l'anneau CPU : {p:?}");
    let (x, y) = point(82.5, 85.0, 52.0, 390.0);
    let q = img.pixel(x, y);
    assert!(q[2] < 200 && q[0].abs_diff(q[1]) < 40, "fin de l'anneau CPU (piste) : {q:?}");
    // Anneau GPU : 91° dépasse le seuil de 85 → rouge
    let (x, y) = point(237.5, 85.0, 52.0, 150.0);
    let r = img.pixel(x, y);
    assert!(r[0] > 220 && r[1] < 120, "anneau GPU rouge attendu : {r:?}");
}

#[test]
fn capteur_absent_affiche_des_tirets_sans_planter() {
    let mut m = Moteur::charger(&givre()).unwrap();
    let img = m.rendre(0, &ValeursCapteurs::default(), heure()).unwrap();
    // Aucun arc coloré au début de l'anneau CPU
    let (x, y) = point(82.5, 85.0, 52.0, 150.0);
    let p = img.pixel(x, y);
    assert!(p[2] < 200, "{p:?}");
}

#[test]
fn json_aller_retour() {
    let t = Theme::charger(&givre()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("t.json");
    t.enregistrer(&f).unwrap();
    assert_eq!(Theme::charger(&f).unwrap(), t);
}

#[test]
fn erreurs_de_theme_lisibles() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("t.json");
    std::fs::write(&f, r##"{"nom":"x","largeur":800,"hauteur":600,"fond":{"type":"couleur","couleur":"#000"}}"##).unwrap();
    assert!(Theme::charger(&f).unwrap_err().to_string().contains("320x240 ou 240x320"));
    std::fs::write(&f, r##"{"nom":"x","fond":{"type":"couleur","couleur":"bleu"}}"##).unwrap();
    assert!(Theme::charger(&f).unwrap_err().to_string().contains("couleur invalide"));
}

#[test]
fn dates_en_francais() {
    assert_eq!(formater("dddd d MMMM yyyy HH:mm:ss", heure()), "samedi 12 décembre 2026 13:05:09");
    assert_eq!(formater("ddd dd/MM", heure()), "sam. 12/12");
    assert_eq!(formater("HH:mm", heure()), "13:05");
}

#[test]
fn superposition_png_avec_transparence() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("rouge.png");
    RgbaImage::from_pixel(20, 20, Rgba([255, 0, 0, 128])).save(&png).unwrap();
    let calque = |l| Calque {
        nom: "png".into(), visible: true, x: 100.0, y: 100.0, opacite: 1.0, groupe: 0,
        contenu: Contenu::Image { fichier: "rouge.png".into(), largeur: l, hauteur: None },
    };
    let mut m = Moteur::nouveau(theme_simple(noir(), vec![calque(None)]), dir.path()).unwrap();
    let img = m.rendre(0, &ValeursCapteurs::default(), heure()).unwrap();
    assert!(proche(img.pixel(110, 110), [128, 0, 0], 2), "{:?}", img.pixel(110, 110));
    assert_eq!(img.pixel(130, 110), [0, 0, 0]);
    // Agrandie à 40 px de large
    let mut m = Moteur::nouveau(theme_simple(noir(), vec![calque(Some(40.0))]), dir.path()).unwrap();
    let img = m.rendre(0, &ValeursCapteurs::default(), heure()).unwrap();
    assert!(proche(img.pixel(135, 135), [128, 0, 0], 2));
    assert_eq!(img.pixel(145, 110), [0, 0, 0]);
}

#[test]
fn fond_image_recadre_au_centre() {
    let dir = tempfile::tempdir().unwrap();
    // 640x240 : moitié gauche rouge, moitié droite bleue
    let img = RgbaImage::from_fn(640, 240, |x, _| if x < 320 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
    img.save(dir.path().join("fond.png")).unwrap();
    let mut m = Moteur::nouveau(theme_simple(Fond::Image { fichier: "fond.png".into() }, vec![]), dir.path()).unwrap();
    let r = m.rendre(0, &ValeursCapteurs::default(), heure()).unwrap();
    assert!(proche(r.pixel(60, 120), [255, 0, 0], 3));
    assert!(proche(r.pixel(260, 120), [0, 0, 255], 3));
}

#[test]
fn fichier_manquant_ne_bloque_pas_l_affichage() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Moteur::nouveau(theme_simple(Fond::Image { fichier: "absent.png".into() }, vec![]), dir.path()).unwrap();
    assert_eq!(m.avertissements.len(), 1);
    assert!(m.rendre(0, &ValeursCapteurs::default(), heure()).is_ok());
}

fn gif_test(chemin: &Path) {
    let f = std::fs::File::create(chemin).unwrap();
    let mut enc = image::codecs::gif::GifEncoder::new(f);
    for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let img = RgbaImage::from_pixel(100, 80, Rgba([c[0], c[1], c[2], 255]));
        enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(100, 1))).unwrap();
    }
}

#[test]
fn gif_converti_lu_et_rejoue() {
    let dir = tempfile::tempdir().unwrap();
    gif_test(&dir.path().join("t.gif"));
    let mut a = animation::convertir_gif(&dir.path().join("t.gif"), 320, 240).unwrap();
    assert_eq!(a.nb_images(), 3);
    assert_eq!(a.durees_ms, [100, 100, 100]);
    assert_eq!((a.indice(50), a.indice(150), a.indice(250), a.indice(350)), (0, 1, 2, 0));
    assert!(proche(a.image(1).unwrap()[..3].try_into().unwrap(), [0, 255, 0], 4));
    // Enregistrement puis relecture
    let f = dir.path().join("t.cryoanim");
    a.enregistrer(&f).unwrap();
    let mut b = Animation::charger(&f).unwrap();
    assert_eq!(b.nb_images(), 3);
    assert_eq!(b.image(2).unwrap(), a.image(2).unwrap());
    // Dans un thème : à 250 ms, on voit la 3e image (bleue)
    let mut m = Moteur::nouveau(theme_simple(Fond::Animation { fichier: "t.cryoanim".into() }, vec![]), dir.path()).unwrap();
    assert!(m.est_anime());
    let img = m.rendre(250, &ValeursCapteurs::default(), heure()).unwrap();
    assert!(proche(img.pixel(160, 120), [0, 0, 255], 4));
}

#[test]
fn fichier_cryoanim_tronque_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("x.cryoanim");
    std::fs::write(&f, b"CRYOANIM\x01\x00").unwrap();
    assert!(Animation::charger(&f).unwrap_err().to_string().contains("tronqué"));
}

#[test]
fn video_convertie_avec_ffmpeg() {
    if animation::trouver_ffmpeg().is_none() {
        eprintln!("ffmpeg absent : test ignoré");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mp4 = dir.path().join("t.mp4");
    // 2 s rouges puis 2 s bleues, en 16:9 et 30 img/s
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=640x360:d=2:r=30",
               "-f", "lavfi", "-i", "color=c=blue:s=640x360:d=2:r=30",
               "-filter_complex", "[0][1]concat=n=2:v=1", "-pix_fmt", "yuv420p"])
        .arg(&mp4).status().unwrap().success();
    assert!(ok);
    let mut vues = 0;
    let mut a = animation::convertir_video(&mp4, 320, 240, &OptionsVideo::default(), |n| vues = n).unwrap();
    assert!((46..=50).contains(&a.nb_images()), "{} images", a.nb_images());
    assert_eq!(vues, a.nb_images());
    assert!(a.durees_ms.iter().all(|&d| d == 83));
    let debut: [u8; 3] = a.image(2).unwrap()[..3].try_into().unwrap();
    let fin: [u8; 3] = a.image(a.nb_images() - 3).unwrap()[..3].try_into().unwrap();
    assert!(debut[0] > 200 && debut[2] < 60, "{debut:?}");
    assert!(fin[2] > 200 && fin[0] < 60, "{fin:?}");
    println!("vidéo 4 s → {} images, {} Ko en mémoire", a.nb_images(), a.taille_octets() / 1024);
}

#[test]
fn video_illisible_message_clair() {
    if animation::trouver_ffmpeg().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("faux.mp4");
    std::fs::write(&f, b"pas une video").unwrap();
    let e = animation::convertir_video(&f, 320, 240, &OptionsVideo::default(), |_| {}).unwrap_err();
    assert!(e.to_string().starts_with("conversion vidéo ratée"), "{e}");
}

#[test]
fn luminosite() {
    let t = theme_simple(Fond::Couleur { couleur: Couleur::rgb(200, 100, 50) }, vec![]);
    let mut m = Moteur::nouveau(t, Path::new(".")).unwrap();
    m.luminosite = 0.5;
    let img = m.rendre(0, &ValeursCapteurs::default(), heure()).unwrap();
    assert_eq!(img.pixel(0, 0), [100, 50, 25]);
}

#[test]
fn performance_rendu() {
    let mut m = Moteur::charger(&givre()).unwrap();
    let c = capteurs();
    let t0 = std::time::Instant::now();
    for i in 0..200 {
        std::hint::black_box(m.rendre(i, &c, heure()).unwrap());
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / 200.0;
    println!("rendu du thème Givre : {ms:.2} ms par image");
    assert!(ms < 15.0, "rendu trop lent : {ms:.2} ms");
}


#[test]
fn animation_lue_depuis_le_disque_rapidement() {
    if animation::trouver_ffmpeg().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mp4 = dir.path().join("f.mp4");
    // Pire cas : fractale très détaillée qui change à chaque image
    assert!(std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "mandelbrot=s=640x360:rate=30", "-t", "6", "-pix_fmt", "yuv420p"])
        .arg(&mp4).status().unwrap().success());
    let a = animation::convertir_video(&mp4, 320, 240, &OptionsVideo::default(), |_| {}).unwrap();
    let f = dir.path().join("f.cryoanim");
    a.enregistrer(&f).unwrap();
    let ko = std::fs::metadata(&f).unwrap().len() / 1024;
    let mut b = Animation::charger(&f).unwrap();
    assert_eq!(b.nb_images(), 72);
    let t0 = std::time::Instant::now();
    for i in 0..b.nb_images() {
        std::hint::black_box(b.image(i).unwrap());
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / b.nb_images() as f64;
    println!("fractale 6 s : {ko} Ko sur disque, {ms:.2} ms pour lire + décoder une image");
    assert!(ko < 3000, "{ko} Ko");
    assert!(ms < 8.0, "{ms:.2} ms");
}

#[test]
fn rendu_haute_definition() {
    use cryo_rendu::Moteur;
    let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/themes/givre");
    let mut m1 = Moteur::charger(&dossier.join("theme.json")).unwrap();
    let theme = m1.theme.clone();
    let mut m2 = Moteur::nouveau_hd(theme, &dossier, 2).unwrap();
    let v = cryo_rendu::ValeursCapteurs::default().avec("cpu.temperature", 50.0);
    let h = cryo_rendu::horloge::maintenant();
    let a = m1.rendre(0, &v, h).unwrap();
    let b = m2.rendre(0, &v, h).unwrap();
    assert_eq!((b.largeur, b.hauteur), (640, 480));
    // Réduite de moitié, l'image 2× doit ressembler à l'image 1×
    let mut ecart = 0u64;
    for y in 0..240u32 {
        for x in 0..320u32 {
            for c in 0..3 {
                let p1 = a.rgb[((y * 320 + x) * 3 + c) as usize] as i32;
                let mut s = 0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    s += b.rgb[(((y * 2 + dy) * 640 + x * 2 + dx) * 3 + c) as usize] as i32;
                }
                ecart += (p1 - s / 4).unsigned_abs() as u64;
            }
        }
    }
    let moyen = ecart as f64 / (320.0 * 240.0 * 3.0);
    assert!(moyen < 4.0, "écart moyen {moyen}");
}

#[test]
fn textes_externes_dans_les_thèmes() {
    use cryo_rendu::{externes, moteur::substituer, Capteurs, ValeursCapteurs};
    externes::definir_texte("musique.titre", "Daft Punk — One More Time");
    externes::definir_nombre("musique.progression", Some(42.0));
    let v = ValeursCapteurs::default();
    let h = cryo_rendu::horloge::maintenant();
    assert_eq!(substituer("♪ {musique.titre}", &v, h), "♪ Daft Punk — One More Time");
    assert_eq!(v.valeur("musique.progression"), Some(42.0));
    assert_eq!(substituer("{musique.titre:12}", &v, h), "Daft Punk...");
    externes::effacer("musique.");
    assert_eq!(substituer("{musique.titre}", &v, h), "--");
}
