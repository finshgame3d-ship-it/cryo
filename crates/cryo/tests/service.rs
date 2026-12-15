//! Tests du service Cryo avec le faux écran (aucun matériel).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cryo::config::{self, Config};
use cryo::demarrage::{utf16_bom, xml_tache, xml_tache_admin};
use cryo::service::{orientation_effective, theme_secours, Afficheur, Service, Statut};
use cryo_core::conflits::analyser;
use cryo_core::encodage::Orientation;
use cryo_core::faux::{EtatFaux, FauxEcran};
use cryo_core::PanneauHidType2;
use cryo_rendu::ValeursCapteurs;

// Les tests changent CRYO_DOSSIER : on les exécute un par un.
static SERIE: Mutex<()> = Mutex::new(());

fn themes_fournis() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/themes")
}

struct Banc {
    service: Service,
    faux: Arc<Mutex<EtatFaux>>,
    conflit: Arc<AtomicBool>,
    _dossier: tempfile::TempDir,
}

fn nb_fournis() -> usize {
    std::fs::read_dir(themes_fournis()).unwrap().filter(|e| e.as_ref().unwrap().path().join("theme.json").exists()).count()
}

fn banc(cfg: Config) -> Banc {
    let dossier = tempfile::tempdir().unwrap();
    std::env::set_var("CRYO_DOSSIER", dossier.path());
    assert_eq!(config::installer_themes_fournis(&themes_fournis()), nb_fournis());
    let faux: Arc<Mutex<EtatFaux>> = Arc::default();
    let conflit = Arc::new(AtomicBool::new(false));
    let f = faux.clone();
    let ouvreur = Box::new(move |opts| {
        let mut p = PanneauHidType2::nouveau(FauxEcran::avec_etat(f.clone()), opts);
        p.poignee_de_main().map_err(|e| e.to_string())?;
        Ok(Box::new(p) as Box<dyn Afficheur>)
    });
    let c = conflit.clone();
    let scanner = Box::new(move || if c.load(Ordering::SeqCst) {
        analyser([("TRCC.exe", 42)])
    } else {
        analyser(std::iter::empty())
    });
    let capteurs = Box::new(|_| ValeursCapteurs::default().avec("cpu.temperature", 50.0).avec("ram.pourcentage", 40.0));
    let service = Service::demarrer(cfg, ouvreur, scanner, capteurs);
    Banc { service, faux, conflit, _dossier: dossier }
}

fn rapide() -> Config {
    Config { ips_fixe: 20, ..Config::default() }
}

fn attendre(d: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let fin = Instant::now() + d;
    while Instant::now() < fin {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    cond()
}

fn nb_images(b: &Banc) -> usize {
    b.faux.lock().unwrap().images.len()
}

#[test]
fn affiche_le_theme_en_continu() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let b = banc(rapide());
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 10), "pas d'images");
    let e = b.service.etat();
    assert_eq!(e.statut, Statut::Connecte);
    assert_eq!(e.theme, "Givre");
    assert_eq!(e.modele.as_deref(), Some("Frozen Warframe (320x240) (PM=51)"));
    assert!(b.faux.lock().unwrap().erreurs.is_empty());
    assert_eq!(b.faux.lock().unwrap().poignees, 1, "une seule poignée de main");
    assert_eq!(e.capteurs.0.get("cpu.temperature"), Some(&50.0));
}

#[test]
fn pause_libere_l_ecran_puis_reprend() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let b = banc(rapide());
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 3));
    b.service.modifier(|c| c.pause = true);
    assert!(attendre(Duration::from_secs(2), || b.service.etat().statut == Statut::Pause));
    let n = nb_images(&b);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(nb_images(&b), n, "aucune image pendant la pause");
    assert!(config::charger().pause, "la pause est enregistrée");
    b.service.modifier(|c| c.pause = false);
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) > n + 3));
}

#[test]
fn attend_que_trcc_soit_ferme() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let b = banc(rapide());
    b.conflit.store(true, Ordering::SeqCst);
    // Le scan a lieu toutes les 5 s : au plus tard 6 s après, l'écran est libéré
    assert!(attendre(Duration::from_secs(7), || b.service.etat().statut == Statut::Conflit));
    assert!(b.service.etat().resume().contains("TRCC"));
    let n = nb_images(&b);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(nb_images(&b), n);
    b.conflit.store(false, Ordering::SeqCst);
    assert!(attendre(Duration::from_secs(5), || nb_images(&b) > n + 3), "pas de reprise après TRCC");
}

#[test]
fn reconnexion_apres_debranchement() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let b = banc(rapide());
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 3));
    b.faux.lock().unwrap().panne_dans = Some(40);
    assert!(attendre(Duration::from_secs(3), || b.service.etat().statut == Statut::Introuvable));
    let n = nb_images(&b);
    std::thread::sleep(Duration::from_millis(500));
    b.faux.lock().unwrap().branche = true;
    assert!(attendre(Duration::from_secs(6), || nb_images(&b) > n + 3), "pas de reconnexion");
    assert!(b.faux.lock().unwrap().poignees >= 2);
}

#[test]
fn theme_illisible_remplace_par_le_secours() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let b = banc(Config { theme: "inexistant".into(), ..rapide() });
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 3));
    let e = b.service.etat();
    assert_eq!(e.theme, "Secours");
    assert!(e.avertissements[0].contains("inexistant"));
    // Retour au vrai thème à chaud
    b.service.modifier(|c| c.theme = "givre".into());
    assert!(attendre(Duration::from_secs(2), || b.service.etat().theme == "Givre"));
}

#[test]
fn luminosite_appliquee() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let moyenne = |b: &Banc| {
        let f = b.faux.lock().unwrap();
        let img = f.images.last().unwrap();
        img.rgb.iter().map(|&x| x as u64).sum::<u64>() as f64 / img.rgb.len() as f64
    };
    let b = banc(rapide());
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 3));
    let pleine = moyenne(&b);
    b.service.modifier(|c| c.luminosite = 25);
    std::thread::sleep(Duration::from_millis(600));
    let sombre = moyenne(&b);
    assert!(sombre < pleine * 0.4, "{sombre} vs {pleine}");
}

#[test]
fn arret_rapide() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = banc(rapide());
    assert!(attendre(Duration::from_secs(3), || nb_images(&b) >= 3));
    let t = Instant::now();
    b.service.arreter();
    assert!(t.elapsed() < Duration::from_secs(1), "arrêt en {:?}", t.elapsed());
}

#[test]
fn orientation_suit_la_forme_du_theme() {
    let mut portrait = theme_secours();
    portrait.largeur = 240;
    portrait.hauteur = 320;
    let paysage = theme_secours();
    assert_eq!(orientation_effective(&portrait, Orientation::Paysage), Orientation::Portrait);
    assert_eq!(orientation_effective(&portrait, Orientation::PaysageInverse), Orientation::PortraitInverse);
    assert_eq!(orientation_effective(&paysage, Orientation::Portrait), Orientation::Portrait);
    assert_eq!(orientation_effective(&paysage, Orientation::PortraitInverse), Orientation::PortraitInverse);
    // Le thème paysage tient dans l'écran tourné (240×320), centré, sans déformation
    let img = cryo_core::Image::depuis_fn(320, 240, |_, _| [255, 255, 255]);
    let a = cryo_core::encodage::ajuster_dans(&img, 240, 320);
    assert_eq!((a.largeur, a.hauteur), (240, 320));
    assert_eq!(a.pixel(120, 5), [0, 0, 0]);
    assert_eq!(a.pixel(120, 160), [255, 255, 255]);
    assert_eq!(orientation_effective(&paysage, Orientation::PaysageInverse), Orientation::PaysageInverse);
}

#[test]
fn themes_installes_sans_ecraser() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let dossier = tempfile::tempdir().unwrap();
    std::env::set_var("CRYO_DOSSIER", dossier.path());
    assert_eq!(config::installer_themes_fournis(&themes_fournis()), nb_fournis());
    assert!(nb_fournis() >= 7, "givre + les nouveaux thèmes");
    assert!(config::lister_themes().contains(&("givre".to_string(), "Givre".to_string())));
    // Un thème modifié par l'utilisateur n'est jamais écrasé
    let f = config::chemin_theme("givre");
    let modifie = std::fs::read_to_string(&f).unwrap().replace("\"Givre\"", "\"Givre perso\"");
    std::fs::write(&f, &modifie).unwrap();
    assert_eq!(config::installer_themes_fournis(&themes_fournis()), 0);
    // Un thème fourni modifié par l'utilisateur n'est jamais écrasé…
    let givre = config::dossier_themes().join("givre").join("theme.json");
    let mien = std::fs::read_to_string(&givre).unwrap().replace("\"Givre\"", "\"Mon givre\"");
    std::fs::write(&givre, &mien).unwrap();
    assert_eq!(config::installer_themes_fournis(&themes_fournis()), 0);
    assert_eq!(std::fs::read_to_string(&givre).unwrap(), mien);
    // …mais une copie intacte d'une version plus ancienne est mise à jour
    let minimal = config::dossier_themes().join("minimal").join("theme.json");
    std::fs::write(&minimal, b"{}").unwrap();
    std::fs::write(config::dossier_themes().join("minimal").join(".fourni"), "cbf29ce484222325".replace("cbf29ce484222325", &{
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &o in b"{}" { h ^= o as u64; h = h.wrapping_mul(0x0000_0100_0000_01b3); }
        format!("{h:016x}")
    })).unwrap();
    assert_eq!(config::installer_themes_fournis(&themes_fournis()), 1);
    assert_ne!(std::fs::read(&minimal).unwrap(), b"{}");
    assert!(config::lister_themes().iter().any(|(d, n)| d == "givre" && n == "Givre perso"));
    // Tous les thèmes fournis se chargent
    for (d, _) in config::lister_themes() {
        cryo_rendu::Moteur::charger(&config::chemin_theme(&d)).unwrap_or_else(|e| panic!("{d} : {e}"));
    }
}

#[test]
fn tache_planifiee_admin_sans_limite() {
    let x = xml_tache(Path::new(r"C:\Program Files\Cryo\cryo.exe"), r"PC\Johan & Co");
    assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    assert!(x.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(x.contains(r"<Command>C:\Program Files\Cryo\cryo.exe</Command>"));
    assert!(x.contains(r"<UserId>PC\Johan &amp; Co</UserId>"));
    assert!(x.contains("<LogonTrigger>") && x.contains("<Arguments>--demarrage</Arguments>"));
    let a = xml_tache_admin(Path::new(r"C:\Cryo\cryo.exe"), "PC\\Johan");
    assert!(!a.contains("Trigger"), "la tâche admin ne se lance qu'à la demande");
    assert!(a.contains("<RunLevel>HighestAvailable</RunLevel>") && a.contains("<Arguments>--attendre</Arguments>"));
    let b = utf16_bom(&x);
    assert_eq!(&b[..4], &[0xFF, 0xFE, b'<', 0]);
}
