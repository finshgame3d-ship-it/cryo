//! cryo-test : vérifie que Cryo pilote bien l'écran (équivalent Rust de
//! test_ecran.py). Ferme TRCC avant de le lancer.
//!
//!   cryo-test                    test complet (couleurs puis mire)
//!   cryo-test --liste            liste les interfaces USB de l'écran
//!   cryo-test --mire grille      grille numérotée (diagnostic de décalage)
//!   cryo-test --orientation 180  écran monté à l'envers
//!   cryo-test --simulation       sans matériel : faux écran + aperçu en BMP

use std::process::ExitCode;
use std::time::{Duration, Instant};

use cryo_core::encodage::Orientation;
use cryo_core::faux::FauxEcran;
use cryo_core::transport::Transport;
use cryo_core::{Image, OptionsEncodage, PanneauHidType2};
use fontdue::{Font, FontSettings};

static POLICE: &[u8] = include_bytes!("../../../assets/DejaVuSans-Bold.ttf");

// ---------------------------------------------------------------------------
// Arguments
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Args {
    liste: bool,
    grille: bool,
    orientation: Orientation,
    duree: u64,
    forcer: bool,
    sans_poignee: bool,
    zero_fin_ligne: bool,
    pause_rapport_ms: u64,
    simulation: bool,
    theme: Option<std::path::PathBuf>,
    apercu: Option<String>,
    convertir: Option<(String, String)>,
    demo: bool,
    capteurs: bool,
}

fn lire_args() -> Result<Args, String> {
    let mut a = Args {
        liste: false, grille: false, orientation: Orientation::Paysage, duree: 20, forcer: false,
        sans_poignee: false, zero_fin_ligne: false, pause_rapport_ms: 0, simulation: false,
        theme: None, apercu: None, convertir: None, demo: false, capteurs: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut valeur = |nom: &str| it.next().ok_or(format!("{nom} attend une valeur"));
        match arg.as_str() {
            "--liste" => a.liste = true,
            "--mire" => match valeur("--mire")?.as_str() {
                "grille" => a.grille = true,
                "barres" => a.grille = false,
                v => return Err(format!("mire inconnue : {v} (barres ou grille)")),
            },
            "--orientation" => {
                let d: u32 = valeur("--orientation")?.parse().map_err(|_| "orientation : 0, 90, 180 ou 270")?;
                a.orientation = Orientation::depuis_degres(d).ok_or("orientation : 0, 90, 180 ou 270")?;
            }
            "--duree" => a.duree = valeur("--duree")?.parse().map_err(|_| "durée en secondes")?,
            "--pause-rapport" => a.pause_rapport_ms = valeur("--pause-rapport")?.parse().map_err(|_| "pause en ms")?,
            "--forcer" => a.forcer = true,
            "--sans-poignee" => a.sans_poignee = true,
            "--zero-fin-ligne" => a.zero_fin_ligne = true,
            "--simulation" => a.simulation = true,
            "--theme" => a.theme = Some(valeur("--theme")?.into()),
            "--apercu" => a.apercu = Some(valeur("--apercu")?),
            "--demo-capteurs" => a.demo = true,
            "--capteurs" => a.capteurs = true,
            "--convertir" => {
                let e = valeur("--convertir")?;
                let s = it.next().ok_or("--convertir attend une entrée et une sortie")?;
                a.convertir = Some((e, s));
            }
            "-h" | "--help" | "/?" => {
                println!("{}", include_str!("aide.txt"));
                std::process::exit(0);
            }
            autre => return Err(format!("option inconnue : {autre} (voir --help)")),
        }
    }
    Ok(a)
}

// ---------------------------------------------------------------------------
// Dessin des mires
// ---------------------------------------------------------------------------

struct Texte {
    police: Font,
}

impl Texte {
    fn nouveau() -> Self {
        Self { police: Font::from_bytes(POLICE, FontSettings::default()).expect("police intégrée") }
    }

    fn largeur(&self, s: &str, px: f32) -> f32 {
        s.chars().map(|c| self.police.metrics(c, px).advance_width).sum()
    }

    /// Dessine `s` ; (x, y) = coin haut gauche, ou centre si `centre`.
    fn ecrire(&self, img: &mut Image, s: &str, x: f32, y: f32, px: f32, coul: [u8; 3], centre: bool) {
        let lm = self.police.horizontal_line_metrics(px).expect("métriques");
        let (mut cx, base) = if centre {
            (x - self.largeur(s, px) / 2.0, y + (lm.ascent + lm.descent) / 2.0)
        } else {
            (x, y + lm.ascent)
        };
        for c in s.chars() {
            let (m, cov) = self.police.rasterize(c, px);
            let gx = cx.round() as i32 + m.xmin;
            let gy = base.round() as i32 - m.ymin - m.height as i32;
            for j in 0..m.height {
                for i in 0..m.width {
                    img.melanger(gx + i as i32, gy + j as i32, coul, cov[j * m.width + i]);
                }
            }
            cx += m.advance_width;
        }
    }
}

fn mire_barres(t: &Texte, (l, h): (u32, u32), n: u32) -> Image {
    let mut img = Image::unie(l, h, [0, 0, 0]);
    let couleurs = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [255, 255, 0], [0, 255, 255], [255, 0, 255]];
    let lb = l as f32 / couleurs.len() as f32;
    for (i, c) in couleurs.iter().enumerate() {
        img.rectangle((i as f32 * lb) as i32, (h as f32 * 0.55) as i32, ((i + 1) as f32 * lb) as i32, h as i32, *c);
    }
    t.ecrire(&mut img, "HAUT GAUCHE", 8.0, 6.0, 18.0, [255, 255, 255], false);
    t.ecrire(&mut img, "R  V  B  Bl  J  C  M", 8.0, 30.0, 14.0, [170, 170, 170], false);
    t.ecrire(&mut img, &format!("Cryo  #{n}"), l as f32 / 2.0, h as f32 * 0.38, 26.0, [62, 199, 255], true);
    // triangle dans le coin haut droit
    for y in 0..24 {
        img.rectangle(l as i32 - 30 + y, 6 + y, l as i32 - 6, 7 + y, [62, 199, 255]);
    }
    img
}

fn mire_grille(t: &Texte, (l, h): (u32, u32), n: u32) -> Image {
    const COUL: [[u8; 3]; 12] = [
        [0xc0, 0x39, 0x2b], [0x27, 0xae, 0x60], [0x29, 0x80, 0xb9], [0x8e, 0x44, 0xad],
        [0xd3, 0x54, 0x00], [0x16, 0xa0, 0x85], [0x7f, 0x8c, 0x8d], [0xf1, 0xc4, 0x0f],
        [0xe8, 0x43, 0x93], [0x00, 0xce, 0xc9], [0xfd, 0xcb, 0x6e], [0xdf, 0xe6, 0xe9],
    ];
    let mut img = Image::unie(l, h, [0x20, 0x20, 0x20]);
    let (cl, ch) = (l as f32 / 4.0, h as f32 / 3.0);
    for j in 0..3 {
        for i in 0..4 {
            let k = j * 4 + i;
            img.rectangle((i as f32 * cl) as i32 + 2, (j as f32 * ch) as i32 + 2,
                          ((i + 1) as f32 * cl) as i32 - 3, ((j + 1) as f32 * ch) as i32 - 3, COUL[k]);
            let coul = if k == 11 { [0, 0, 0] } else { [255, 255, 255] };
            t.ecrire(&mut img, &(k + 1).to_string(), (i as f32 + 0.5) * cl, (j as f32 + 0.5) * ch,
                     cl.min(ch) * 0.5, coul, true);
        }
    }
    t.ecrire(&mut img, &format!("#{n}"), 4.0, h as f32 - 16.0, 12.0, [255, 255, 255], false);
    img
}

/// Enregistre une image en BMP 24 bits (ouvrable partout sous Windows).
fn ecrire_bmp(chemin: &str, img: &Image) -> std::io::Result<()> {
    let (w, h) = (img.largeur as usize, img.hauteur as usize);
    let ligne = (w * 3 + 3) & !3;
    let taille = 54 + ligne * h;
    let mut d = Vec::with_capacity(taille);
    d.extend_from_slice(b"BM");
    d.extend_from_slice(&(taille as u32).to_le_bytes());
    d.extend_from_slice(&[0; 4]);
    d.extend_from_slice(&54u32.to_le_bytes());
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(h as i32).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&24u16.to_le_bytes());
    d.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b] = img.pixel(x as u32, y as u32);
            d.extend_from_slice(&[b, g, r]);
        }
        d.resize(d.len() + ligne - w * 3, 0);
    }
    std::fs::write(chemin, d)
}

// ---------------------------------------------------------------------------
// Journal minimal (pas de dépendance)
// ---------------------------------------------------------------------------

struct Journal;
impl log::Log for Journal {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            println!("{} {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}

// ---------------------------------------------------------------------------
// Test
// ---------------------------------------------------------------------------

fn derouler<T: Transport>(p: &mut PanneauHidType2<T>, a: &Args, t: &Texte) -> Result<Option<Image>, String> {
    if let Some(i) = &p.infos {
        println!("Réponse poignée de main ({} o) : {}", i.reponse.len(),
                 i.reponse.iter().take(24).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
        println!("PM={}  SUB={}  → {}", i.pm, i.sub, i.nom_modele());
    }
    let taille = a.orientation.taille_canevas();
    let pause = |ms| if a.simulation { Duration::ZERO } else { Duration::from_millis(ms) };

    println!("Plein écran rouge / vert / bleu…");
    for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let t0 = Instant::now();
        let img = Image::unie(taille.0, taille.1, c);
        loop {
            p.afficher(&img).map_err(|e| e.to_string())?;
            std::thread::sleep(pause(100));
            if t0.elapsed() >= pause(1500) {
                break; // en simulation : une seule image par couleur
            }
        }
    }

    if let Some(chemin) = &a.theme {
        return jouer_theme(p, a, chemin).map(|_| None);
    }

    let nom = if a.grille { "grille" } else { "barres" };
    let duree = if a.simulation { Duration::from_millis(300) } else { Duration::from_secs(a.duree) };
    println!("Mire « {nom} » pendant {} s (Ctrl+C pour arrêter)…", duree.as_secs());
    let (debut, mut n, mut derniere) = (Instant::now(), 0u32, None);
    while debut.elapsed() < duree {
        let img = if a.grille { mire_grille(t, taille, n) } else { mire_barres(t, taille, n) };
        p.afficher(&img).map_err(|e| e.to_string())?;
        derniere = Some(img);
        n += 1;
        std::thread::sleep(pause(100));
    }
    let s = debut.elapsed().as_secs_f64();
    println!("{n} images en {s:.1} s ({:.1} img/s)", n as f64 / s);
    Ok(derniere)
}

/// Valeurs de démonstration qui bougent (avant l'étape 3 et ses vrais capteurs).
fn capteurs_demo(t: f32, base: cryo_rendu::ValeursCapteurs) -> cryo_rendu::ValeursCapteurs {
    // Musique et vidéo de démonstration (thèmes « Musique · … », « Vidéo · … »)
    use cryo_rendu::externes::{definir_nombre, definir_texte};
    for (id, v) in [("musique.titre", "Get Lucky (feat. Pharrell Williams)"), ("musique.artiste", "Daft Punk"),
                    ("musique.album", "Random Access Memories"), ("musique.appli", "Spotify"), ("musique.etat", "lecture"),
                    ("musique.temps", "2:14"), ("musique.duree", "6:09"),
                    ("video.titre", "Comment refroidir son PC"), ("video.chaine", "Hardware FR"), ("video.appli", "YouTube"),
                    ("video.etat", "lecture"), ("video.temps", "4:02"), ("video.duree", "12:45")] {
        definir_texte(id, v);
    }
    definir_nombre("musique.progression", Some(36.0));
    // Pochettes de démonstration : dégradés
    let degrade = |a: [u8; 3], b: [u8; 3], l: u32, h: u32| {
        let mut v = Vec::with_capacity((l * h * 4) as usize);
        for y in 0..h {
            for x in 0..l {
                let t = (x + y) as f32 / (l + h) as f32;
                for i in 0..3 {
                    v.push((a[i] as f32 * (1.0 - t) + b[i] as f32 * t) as u8);
                }
                v.push(255);
            }
        }
        (l, h, v)
    };
    cryo_rendu::externes::definir_image("musique.pochette", Some(degrade([255, 120, 40], [120, 30, 160], 64, 64)));
    cryo_rendu::externes::definir_image("video.pochette", Some(degrade([30, 120, 200], [20, 200, 140], 160, 90)));
    // Salon vocal de démonstration
    definir_texte("discord.salon", "Général");
    definir_nombre("discord.nombre", Some(5.0));
    let couleurs = [([88, 101, 242], [235, 69, 158]), ([35, 165, 90], [254, 231, 92]), ([237, 66, 69], [88, 101, 242]),
                    ([254, 231, 92], [235, 69, 158]), ([88, 101, 242], [35, 165, 90])];
    for (i, nom) in ["Alex", "Sam", "Camille", "Lucas", "Maxime le magnifique"].iter().enumerate() {
        definir_texte(&format!("discord.membre.{i}.nom"), *nom);
        definir_nombre(&format!("discord.membre.{i}.parle"), Some(if i == 1 || i == 3 { 1.0 } else { 0.0 }));
        definir_nombre(&format!("discord.membre.{i}.muet"), Some(if i == 2 { 1.0 } else { 0.0 }));
        cryo_rendu::externes::definir_image(&format!("discord.membre.{i}.avatar"), Some(degrade(couleurs[i].0, couleurs[i].1, 64, 64)));
    }
    definir_nombre("video.progression", Some(32.0));
    base.avec("cpu.temperature", 55.0 + 25.0 * (t * 0.5).sin())
        .avec("gpu.temperature", 60.0 + 30.0 * (t * 0.35).cos())
        .avec("gpu.charge", 50.0 + 50.0 * (t * 0.8).sin())
        .avec("ventilateur.1", 1200.0 + 300.0 * (t * 0.3).sin())
}

fn moteur_pour(a: &Args, chemin: &std::path::Path) -> Result<cryo_rendu::Moteur, String> {
    let m = cryo_rendu::Moteur::charger(chemin).map_err(|e| e.to_string())?;
    for w in &m.avertissements {
        println!("(i) {w}");
    }
    let attendu = a.orientation.taille_canevas();
    if (m.theme.largeur, m.theme.hauteur) != attendu {
        return Err(format!(
            "le thème fait {}x{} mais l'orientation {}° attend {}x{} (ajoute --orientation {})",
            m.theme.largeur, m.theme.hauteur, a.orientation.degres(), attendu.0, attendu.1,
            if m.theme.largeur == 240 { 90 } else { 0 }));
    }
    Ok(m)
}

fn jouer_theme<T: Transport>(p: &mut PanneauHidType2<T>, a: &Args, chemin: &std::path::Path) -> Result<(), String> {
    let mut m = moteur_pour(a, chemin)?;
    println!("Thème « {} » pendant {} s{} (Ctrl+C pour arrêter)…", m.theme.nom, a.duree,
             if a.demo { ", capteurs de démonstration" } else { "" });
    let mut source = cryo_rendu::capteurs::SourceCapteurs::nouvelle();
    if source.auxiliaire().is_none() && !a.demo {
        println!("(i) Auxiliaire capteurs absent : pas de températures (outils\\capteurs\\construire.ps1).");
    } else if let Some(l) = source.lhm() {
        l.attendre_premiere(Duration::from_secs(8));
    }
    let mut valeurs = source.lire();
    let (debut, mut derniere_lecture, mut n) = (Instant::now(), Instant::now(), 0u32);
    let duree = if a.simulation { Duration::from_millis(500) } else { Duration::from_secs(a.duree) };
    // Fond animé : ~12 img/s (limite de l'écran) ; sinon 4 img/s suffisent
    let periode = Duration::from_millis(if m.est_anime() { 80 } else { 250 });
    while debut.elapsed() < duree {
        let t0 = Instant::now();
        if derniere_lecture.elapsed() >= Duration::from_secs(1) {
            valeurs = source.lire();
            derniere_lecture = Instant::now();
        }
        let v = if a.demo { capteurs_demo(debut.elapsed().as_secs_f32(), valeurs.clone()) } else { valeurs.clone() };
        let img = m.rendre(debut.elapsed().as_millis() as u64, &v, cryo_rendu::horloge::maintenant())
            .map_err(|e| e.to_string())?;
        p.afficher(&img).map_err(|e| e.to_string())?;
        n += 1;
        if !a.simulation {
            std::thread::sleep(periode.saturating_sub(t0.elapsed()));
        }
    }
    let s = debut.elapsed().as_secs_f64();
    println!("{n} images en {s:.1} s ({:.1} img/s)", n as f64 / s);
    Ok(())
}

/// Affiche tout ce que les capteurs donnent sur cette machine.
fn lister_capteurs() -> ExitCode {
    use cryo_rendu::capteurs::{SourceCapteurs, CATALOGUE};
    let mut source = SourceCapteurs::nouvelle();
    let Some(aux) = source.auxiliaire().map(|p| p.display().to_string()) else {
        println!("Auxiliaire cryo-capteurs.exe introuvable.");
        println!("Construis-le (une seule fois) :");
        println!("   powershell -ExecutionPolicy Bypass -File outils\\capteurs\\construire.ps1");
        println!("\nSans lui, seuls la charge CPU et la RAM sont disponibles :");
        std::thread::sleep(Duration::from_millis(500));
        let v = source.lire();
        let mut cles: Vec<_> = v.0.iter().collect();
        cles.sort_by(|a, b| a.0.cmp(b.0));
        for (k, x) in cles {
            println!("  {k:<28} {x:>10.1}");
        }
        return ExitCode::FAILURE;
    };
    println!("Auxiliaire : {aux}");
    let lhm = source.lhm().expect("auxiliaire lancé");
    if !lhm.attendre_premiere(Duration::from_secs(15)) {
        let e = lhm.erreur.clone().unwrap_or_else(|| "aucune lecture en 15 s".into());
        eprintln!("Erreur : {e}");
        return ExitCode::FAILURE;
    }
    if let Some(i) = &lhm.info {
        println!("LibreHardwareMonitor {}  |  administrateur : {}  |  pilote PawnIO : {}",
                 i.lhm, if i.admin { "oui" } else { "non" }, i.pawnio);
    }
    let brut = lhm.derniere.clone().unwrap_or_default();
    let info = lhm.info.clone();
    let v = source.lire();

    println!("\nIdentifiants Cryo (à utiliser dans les thèmes) :");
    let mut vus = std::collections::HashSet::new();
    for (id, nom, unite) in CATALOGUE {
        vus.insert(id.to_string());
        match v.0.get(*id) {
            Some(x) => println!("  {id:<28} {x:>10.1} {unite:<7} {nom}"),
            None => println!("  {id:<28} {:>10} {unite:<7} {nom}", "--"),
        }
    }
    let mut autres: Vec<_> = v.0.iter().filter(|(k, _)| !vus.contains(*k) && !k.starts_with("lhm:")).collect();
    autres.sort_by(|a, b| a.0.cmp(b.0));
    for (k, x) in autres {
        println!("  {k:<28} {x:>10.1}");
    }

    if v.0.get("cpu.temperature").is_none() || (v.0.get("pompe").is_none() && v.0.get("ventilateur.1").is_none()) {
        println!("\n/!\\ Température CPU ou ventilateurs indisponibles :");
        if info.as_ref().map(|i| !i.admin).unwrap_or(true) {
            println!("   → relance PowerShell en administrateur (clic droit → Exécuter en tant qu'administrateur)");
        }
        if info.as_ref().map(|i| i.pawnio != "oui").unwrap_or(true) {
            println!("   → installe le pilote PawnIO : https://pawnio.eu");
        }
    }

    println!("\nTous les capteurs bruts ({}) — utilisables avec \"capteur\": \"lhm:<id>\" :", brut.len());
    let mut materiel = String::new();
    for c in &brut {
        if c.materiel != materiel {
            materiel = c.materiel.clone();
            println!("  [{}] {}", c.type_materiel, materiel);
        }
        let x = c.valeur.map(|x| format!("{x:.1}")).unwrap_or_else(|| "--".into());
        println!("     {:<12} {:<26} {:>9}   {}", c.genre, c.nom, x, c.id);
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let _ = log::set_logger(&Journal).map(|()| log::set_max_level(log::LevelFilter::Info));
    let a = match lire_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Erreur : {e}");
            return ExitCode::from(2);
        }
    };
    println!("cryo-test {} — écran Thermalright 0416:5302", env!("CARGO_PKG_VERSION"));
    let t = Texte::nouveau();
    let opts = OptionsEncodage { orientation: a.orientation, gros_boutiste: false, zero_fin_ligne: a.zero_fin_ligne };

    if a.capteurs {
        return lister_capteurs();
    }

    if let Some((entree, sortie)) = &a.convertir {
        let (l, h) = a.orientation.taille_canevas();
        println!("Conversion de {entree} en {l}x{h}…");
        let t0 = Instant::now();
        let res = cryo_rendu::animation::convertir(std::path::Path::new(entree), l, h,
            &cryo_rendu::animation::OptionsVideo::default(), |n| if n % 24 == 0 {
                print!("\r  {n} images…");
                let _ = std::io::Write::flush(&mut std::io::stdout());
            });
        return match res.and_then(|anim| anim.enregistrer(std::path::Path::new(sortie)).map(|_| anim)) {
            Ok(anim) => {
                println!("\r{} images, {:.1} s d'animation, {} Ko → {sortie} (en {:.1} s)", anim.nb_images(),
                         anim.duree_totale_ms() as f64 / 1000.0, anim.taille_octets() / 1024, t0.elapsed().as_secs_f64());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("\nErreur : {e}");
                ExitCode::FAILURE
            }
        };
    }

    if let (Some(chemin), Some(sortie)) = (&a.theme, &a.apercu) {
        let res = moteur_pour(&a, chemin).and_then(|mut m| {
            let mut source = cryo_rendu::capteurs::SourceCapteurs::nouvelle();
            if let Some(l) = source.lhm() {
                l.attendre_premiere(Duration::from_secs(8));
            }
            std::thread::sleep(Duration::from_millis(300));
            let v = if a.demo { capteurs_demo(1.0, source.lire()) } else { source.lire() };
            m.rendre(1000, &v, cryo_rendu::horloge::maintenant()).map_err(|e| e.to_string())
        });
        return match res {
            Ok(img) => {
                let _ = ecrire_bmp(sortie, &img);
                println!("Aperçu enregistré : {sortie}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Erreur : {e}");
                ExitCode::FAILURE
            }
        };
    }

    if a.simulation {
        println!("Mode simulation : faux écran, rien n'est envoyé en USB.");
        let (faux, etat) = FauxEcran::nouveau();
        let mut p = PanneauHidType2::nouveau(faux, opts);
        if !a.sans_poignee {
            if let Err(e) = p.poignee_de_main() {
                eprintln!("Erreur : {e}");
                return ExitCode::FAILURE;
            }
        }
        if let Err(e) = derouler(&mut p, &a, &t) {
            eprintln!("Erreur : {e}");
            return ExitCode::FAILURE;
        }
        let e = etat.lock().unwrap();
        println!("Le faux écran a reçu {} images, {} erreur(s).", e.images.len(), e.erreurs.len());
        for err in &e.erreurs {
            println!("  ✗ {err}");
        }
        if let Some(img) = e.images.last() {
            let _ = ecrire_bmp("cryo-test-apercu.bmp", img);
            println!("Image vue par l'écran : cryo-test-apercu.bmp");
        }
        return if e.erreurs.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }

    #[cfg(feature = "materiel")]
    {
        use cryo_core::{conflits, hid_type2::materiel};
        let analyse = conflits::scanner();
        if !analyse.bloquants.is_empty() {
            println!("\n/!\\ Ces programmes écrivent sur l'écran en même temps que Cryo :");
            for c in &analyse.bloquants {
                println!("     {:<28} PID {:<7} {}", c.processus, c.pid, c.description);
            }
            println!("   Leurs images se mélangent aux nôtres → image décalée et bandes brouillées.");
            println!("   Ferme-les (PowerShell admin) :  Stop-Process -Id <PID> -Force");
            if !a.forcer {
                println!("   (ou relance avec --forcer pour tester quand même)\n");
                return ExitCode::FAILURE;
            }
        }
        for c in &analyse.a_surveiller {
            println!("(i) {} tourne (PID {}) — {}.", c.processus, c.pid, c.description);
        }
        match materiel::interfaces() {
            Ok(liste) => {
                println!("{} interface(s) HID 0416:5302 :", liste.len());
                for i in &liste {
                    println!("  interface={}  page_usage=0x{:04X}  usage=0x{:04X}  produit={:?}",
                             i.interface, i.page_usage, i.usage, i.produit);
                    println!("     chemin={}", i.chemin);
                }
            }
            Err(e) => println!("Liste des interfaces impossible : {e}"),
        }
        if a.liste {
            return ExitCode::SUCCESS;
        }
        let mut p = match materiel::ouvrir(opts, !a.sans_poignee, 5) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Erreur : {e}");
                return ExitCode::FAILURE;
            }
        };
        p.pause_rapport = Duration::from_millis(a.pause_rapport_ms);
        return match derouler(&mut p, &a, &t) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Erreur : {e}");
                ExitCode::FAILURE
            }
        };
    }
    #[allow(unreachable_code)]
    {
        eprintln!("Compilé sans accès au matériel : utilise --simulation.");
        ExitCode::FAILURE
    }
}
