//! RGB façon SignalRGB : chaque LED de chaque appareil a une place sur une
//! « toile » commune ; un effet donne une couleur à chaque point de la toile
//! à chaque instant, et Cryo envoie le résultat aux appareils (par OpenRGB).
//!
//! Rien n'est repris de SignalRGB (logiciel propriétaire) : seulement l'idée
//! d'une toile partagée par tous les appareils.

pub mod elements;
pub mod openrgb;
pub mod silhouettes;
#[cfg(windows)]
mod ecran;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use elements::Element;
pub use openrgb::Appareil;

/// Rapport largeur / hauteur de la toile (16:9, comme un écran).
pub const RAPPORT: f32 = 16.0 / 9.0;

/// Les effets proposés.
pub const EFFETS: &[(&str, &str, &str)] = &[
    // (identifiant, nom, description)
    ("unie", "Couleur unie", "Tout d'une seule couleur"),
    ("respiration", "Respiration", "La couleur s'allume et s'éteint doucement"),
    ("cycle", "Cycle arc-en-ciel", "Tous les appareils changent de couleur ensemble"),
    ("vague", "Vague arc-en-ciel", "L'arc-en-ciel traverse la toile"),
    ("degrade", "Dégradé animé", "Deux couleurs qui glissent l'une dans l'autre"),
    ("spirale", "Spirale", "Un arc-en-ciel qui tourne autour du centre"),
    ("etoiles", "Étoiles", "Des LED qui scintillent au hasard"),
    ("feu", "Feu", "Des flammes qui montent"),
    ("temperature", "Température CPU", "Bleu quand le processeur est froid, rouge quand il chauffe"),
    ("ecran", "Écran ambiant", "Les couleurs de ton écran, comme un Ambilight"),
    ("pochette", "Pochette de l'album", "La couleur de la musique en cours"),
    ("ondulation", "Ondulation", "Des cercles de couleur partent du centre"),
    ("balayage", "Balayage", "Une barre lumineuse fait des allers-retours"),
    ("aurore", "Aurore boréale", "Des voiles de lumière qui ondulent"),
    ("plasma", "Plasma", "Des couleurs liquides qui se mélangent"),
    ("pluie", "Pluie", "Des gouttes de lumière qui tombent"),
    ("neon", "Néon", "Les deux couleurs qui pulsent tour à tour"),
    ("eteint", "Éteint", "Toutes les LED éteintes"),
];

/// Effets qui utilisent aussi la couleur 2.
pub const DEUX_COULEURS: &[&str] = &["degrade", "etoiles", "ondulation", "balayage", "pluie", "neon"];

/// Où se trouve un appareil sur la toile (coordonnées 0..1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub cle: String,
    pub actif: bool,
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub h: f32,
    /// Silhouette dessinée (« auto » ou vide : devinée d'après l'appareil).
    #[serde(default)]
    pub forme: String,
    /// Nombre de ventilateurs chaînés sur un même connecteur.
    #[serde(default = "un")]
    pub nombre: u32,
    /// Rotation sur la toile, en degrés (sens des aiguilles d'une montre).
    #[serde(default)]
    pub angle: f32,
}

fn un() -> u32 {
    1
}

impl Placement {
    /// Rectangle occupé à l'écran une fois tourné (x, y, l, h en 0..1).
    pub fn boite(&self) -> (f32, f32, f32, f32) {
        let (s, c) = self.angle.to_radians().sin_cos();
        let (s, c) = (s.abs(), c.abs());
        let (dl, dh) = (self.l * RAPPORT / 2.0, self.h / 2.0);
        let (bl, bh) = ((dl * c + dh * s) * 2.0 / RAPPORT, (dl * s + dh * c) * 2.0);
        let (cx, cy) = (self.x + self.l / 2.0, self.y + self.h / 2.0);
        (cx - bl / 2.0, cy - bh / 2.0, bl, bh)
    }

    /// Redimensionne pour que la boîte tournée fasse `bl × bh`, coin haut-gauche fixe.
    pub fn redimensionner_boite(&mut self, bl: f32, bh: f32) {
        let (bx, by, _, _) = self.boite();
        // Rotation proche de 90° / 270° : largeur et hauteur échangées
        let couche = (self.angle.rem_euclid(180.0) - 90.0).abs() < 45.0;
        let (l, h) = if couche { (bh / RAPPORT, bl * RAPPORT) } else { (bl, bh) };
        let (l, h) = (l.max(0.02), h.max(0.03));
        let (cx, cy) = (bx + bl / 2.0, by + bh / 2.0);
        self.l = l;
        self.h = h;
        self.x = cx - l / 2.0;
        self.y = cy - h / 2.0;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigRgb {
    /// Cryo pilote le RGB (sinon OpenRGB garde ses propres réglages).
    pub actif: bool,
    pub effet: String,
    pub couleur1: String,
    pub couleur2: String,
    /// 0,1 (lent) à 5 (rapide)
    pub vitesse: f32,
    /// 0 à 100 %
    pub luminosite: f32,
    /// Direction des effets qui se déplacent, en degrés.
    pub angle: f32,
    pub hote: String,
    pub port: u16,
    /// Lancer le moteur RGB (OpenRGB, sans fenêtre) s'il ne répond pas.
    pub lancer_openrgb: bool,
    pub chemin_openrgb: String,
    pub placements: Vec<Placement>,
    /// Un seul élément allumé (clé), les autres éteints.
    pub solo: String,
    /// Nombre de LED choisi pour les connecteurs ARGB (clé « appareil#zone »).
    pub tailles: std::collections::BTreeMap<String, u32>,
    /// Couleur gardée par les appareils quand Cryo ne tourne pas (au
    /// démarrage du PC) ; vide : la couleur 1 de l'effet.
    pub couleur_demarrage: String,
    /// Enregistrer tout seul cette couleur dans les appareils quand elle
    /// change, et la remettre quand Cryo se ferme ou que le RGB est coupé.
    pub demarrage_auto: bool,
    /// Dernière couleur enregistrée dans les appareils.
    pub demarrage_enregistre: String,
}

impl ConfigRgb {
    /// Couleur de démarrage effective (#rrggbb).
    pub fn couleur_demarrage(&self) -> String {
        if self.couleur_demarrage.trim().is_empty() { self.couleur1.clone() } else { self.couleur_demarrage.clone() }
    }
}

/// Demande (par l'interface) d'enregistrer la couleur de démarrage.
static DEMANDE_DEMARRAGE: AtomicBool = AtomicBool::new(false);

pub fn demander_enregistrement() {
    DEMANDE_DEMARRAGE.store(true, Ordering::Relaxed);
}

impl Default for ConfigRgb {
    fn default() -> Self {
        Self {
            actif: false, effet: "vague".into(), couleur1: "#7fd8ff".into(), couleur2: "#ff4fd8".into(),
            vitesse: 1.0, luminosite: 100.0, angle: 0.0, hote: "127.0.0.1".into(), port: 6742,
            lancer_openrgb: true, chemin_openrgb: String::new(), placements: Vec::new(),
            solo: String::new(), tailles: Default::default(),
            couleur_demarrage: String::new(), demarrage_auto: false, demarrage_enregistre: String::new(),
        }
    }
}

pub fn couleur_hex(s: &str) -> [u8; 3] {
    let h = s.trim().trim_start_matches('#');
    let v = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0);
    if h.len() >= 6 { [v(0), v(2), v(4)] } else { [255, 255, 255] }
}

/// Ce que l'effet sait du monde à cet instant.
#[derive(Clone, Debug, Default)]
pub struct Contexte {
    /// Secondes depuis le début (déjà multipliées par la vitesse).
    pub t: f32,
    pub temperature_cpu: Option<f32>,
    /// Image de l'écran, très réduite (largeur, hauteur, pixels RGB).
    pub ecran: Option<(u32, u32, Vec<[u8; 3]>)>,
    pub pochette: Option<[u8; 3]>,
}

fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

fn melange(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8)
}

fn hasard(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Couleur d'un point (x, y ∈ 0..1) de la toile pour l'effet choisi.
/// `graine` distingue les LED (étoiles).
pub fn couleur(cfg: &ConfigRgb, x: f32, y: f32, ctx: &Contexte, graine: u32) -> [u8; 3] {
    let (c1, c2) = (couleur_hex(&cfg.couleur1), couleur_hex(&cfg.couleur2));
    let t = ctx.t;
    let (sa, ca) = cfg.angle.to_radians().sin_cos();
    // Position le long de la direction choisie (toile à 16:9)
    let le_long = x * ca + y * sa;
    let c = match cfg.effet.as_str() {
        "unie" => c1,
        "respiration" => {
            let k = 0.5 - 0.5 * (t * std::f32::consts::TAU * 0.25).cos();
            melange([0, 0, 0], c1, 0.05 + 0.95 * k)
        }
        "cycle" => hsv(t * 0.1, 1.0, 1.0),
        "vague" => hsv(le_long - t * 0.25, 1.0, 1.0),
        "degrade" => {
            let k = 0.5 + 0.5 * ((le_long - t * 0.2) * std::f32::consts::TAU).sin();
            melange(c1, c2, k)
        }
        "spirale" => {
            let (dx, dy) = ((x - 0.5) * RAPPORT, y - 0.5);
            let a = dy.atan2(dx) / std::f32::consts::TAU;
            hsv(a + (dx * dx + dy * dy).sqrt() * 0.6 - t * 0.2, 1.0, 1.0)
        }
        "etoiles" => {
            // Chaque LED a sa période et son décalage
            let p = 1.5 + hasard(graine) * 3.0;
            let phase = ((t + hasard(graine ^ 77) * p) % p) / p;
            let k = (1.0 - (phase * 2.0 - 1.0).abs()).powf(3.0);
            melange(melange([0, 0, 0], c2, 0.15), c1, k)
        }
        "feu" => {
            let n = hasard(graine.wrapping_add((t * 12.0) as u32));
            let h = (1.0 - y) * 0.8 + n * 0.3;
            melange([255, 30, 0], [255, 200, 40], h.clamp(0.0, 1.0)).map(|v| (v as f32 * (0.6 + 0.4 * n)) as u8)
        }
        "temperature" => {
            let temp = ctx.temperature_cpu.unwrap_or(40.0);
            let k = ((temp - 35.0) / 50.0).clamp(0.0, 1.0);
            if k < 0.5 { melange([0, 120, 255], [0, 255, 80], k * 2.0) } else { melange([0, 255, 80], [255, 20, 0], k * 2.0 - 1.0) }
        }
        "ecran" => match &ctx.ecran {
            Some((l, h, px)) if !px.is_empty() => {
                let (i, j) = ((x * *l as f32) as u32, (y * *h as f32) as u32);
                px[(j.min(h - 1) * l + i.min(l - 1)) as usize]
            }
            _ => [0, 0, 0],
        },
        "pochette" => ctx.pochette.unwrap_or(c1),
        "ondulation" => {
            let (dx, dy) = ((x - 0.5) * RAPPORT, y - 0.5);
            let d = (dx * dx + dy * dy).sqrt();
            let k = 0.5 + 0.5 * ((d * 4.0 - t * 0.8) * std::f32::consts::TAU).sin();
            melange(c2, c1, k.powf(2.0))
        }
        "balayage" => {
            let pos = 0.5 - 0.5 * (t * 0.9).cos(); // 0..1..0
            let d = (le_long.rem_euclid(1.0001) - pos).abs();
            let k = (1.0 - d * 6.0).clamp(0.0, 1.0).powf(1.5);
            melange(melange([0, 0, 0], c2, 0.12), c1, k)
        }
        "aurore" => {
            let o = (x * 3.0 + t * 0.35).sin() * 0.12 + (x * 7.0 - t * 0.6).sin() * 0.05;
            let bande = (1.0 - ((y - 0.45 - o).abs() * 3.2)).clamp(0.0, 1.0);
            let teinte = 0.33 + 0.18 * (x * 2.0 + t * 0.15).sin();
            melange([2, 4, 18], hsv(teinte, 0.85, 1.0), bande.powf(1.4))
        }
        "plasma" => {
            let (px, py) = (x * RAPPORT * 4.0, y * 4.0);
            let v = (px + t).sin() + (py * 1.3 - t * 0.8).sin() + ((px + py + t * 0.6) * 0.7).sin()
                + ((px * px + py * py).sqrt() * 0.9 - t).sin();
            hsv(v * 0.125 + t * 0.03, 0.9, 1.0)
        }
        "pluie" => {
            // Colonnes de gouttes, chacune à sa vitesse
            let col = (x * 40.0) as u32;
            let v = 0.25 + hasard(col) * 0.5;
            let tete = (t * v + hasard(col ^ 99)).rem_euclid(1.3);
            let d = tete - y;
            let k = if (0.0..0.3).contains(&d) { (1.0 - d / 0.3).powf(2.0) } else { 0.0 };
            melange(melange([0, 0, 0], c2, 0.1), c1, k)
        }
        "neon" => {
            let k = 0.5 + 0.5 * (t * std::f32::consts::TAU * 0.3).sin();
            let c = if (t * 0.3).rem_euclid(2.0) < 1.0 { c1 } else { c2 };
            melange([0, 0, 0], c, 0.25 + 0.75 * k)
        }
        "eteint" => [0, 0, 0],
        _ => c1,
    };
    let k = (cfg.luminosite / 100.0).clamp(0.0, 1.0);
    c.map(|v| (v as f32 * k) as u8)
}

/// Ce que l'interface affiche (état de la connexion, couleurs envoyées).
#[derive(Clone, Debug, Default)]
pub struct EtatRgb {
    pub connecte: bool,
    pub message: String,
    /// Conseil (droits administrateur, pilote) quand des appareils peuvent manquer.
    pub avertissement: String,
    pub appareils: Vec<Appareil>,
    pub elements: Vec<Element>,
    /// Dernières couleurs envoyées, par clé d'élément.
    pub couleurs: HashMap<String, Vec<[u8; 3]>>,
    /// L'effet sur toute la toile, en petit (TOILE_L × TOILE_H), pour l'aperçu.
    pub toile: Vec<[u8; 3]>,
    /// Résultat du dernier enregistrement de la couleur de démarrage.
    pub demarrage_message: String,
}

/// Taille de la toile calculée à chaque image (aperçu, thèmes d'écran « RGB »).
pub const TOILE_L: usize = 64;
pub const TOILE_H: usize = 36;

/// L'effet calculé sur toute la toile.
pub fn calculer_toile(cfg: &ConfigRgb, ctx: &Contexte) -> Vec<[u8; 3]> {
    let mut v = Vec::with_capacity(TOILE_L * TOILE_H);
    for j in 0..TOILE_H {
        for i in 0..TOILE_L {
            let (x, y) = ((i as f32 + 0.5) / TOILE_L as f32, (j as f32 + 0.5) / TOILE_H as f32);
            v.push(couleur(cfg, x, y, ctx, (j * TOILE_L + i) as u32));
        }
    }
    v
}

/// Nom de l'effet en cours pour les thèmes d'écran ({rgb.effet}).
fn publier_effet(cfg: &ConfigRgb, dernier: &mut String) {
    let id = if cfg.actif { cfg.effet.as_str() } else { "" };
    if id != dernier {
        *dernier = id.to_string();
        let nom = EFFETS.iter().find(|(e, ..)| *e == id).map(|(_, n, _)| crate::langue::t(n)).unwrap_or_default();
        cryo_rendu::externes::definir_texte("rgb.effet", nom);
    }
}

/// Publie la toile pour les thèmes d'écran (fond « rgb »).
fn publier_toile(toile: Option<&[[u8; 3]]>) {
    match toile {
        Some(t) => {
            let rgba = t.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
            cryo_rendu::externes::definir_image("rgb.pochette", Some((TOILE_L as u32, TOILE_H as u32, rgba)));
        }
        None => cryo_rendu::externes::definir_image("rgb.pochette", None),
    }
}

/// Pourquoi des appareils peuvent manquer (RAM, carte mère).
fn avertissement() -> String {
    #[cfg(windows)]
    {
        let admin = unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0;
        if !admin {
            return "Cryo n'est pas lancé en administrateur : la RAM et certaines cartes mères restent invisibles".into();
        }
        let pawnio = ["ProgramFiles", "ProgramW6432"].iter()
            .filter_map(std::env::var_os)
            .any(|d| std::path::Path::new(&d).join("PawnIO").is_dir());
        if !pawnio {
            return "Pilote PawnIO absent : la RAM et certaines cartes mères restent invisibles (réinstalle Cryo en cochant PawnIO)".into();
        }
    }
    #[cfg(feature = "materiel")]
    {
        let autres = cryo_core::conflits::scanner_rgb();
        if !autres.is_empty() {
            return format!("{} tourne aussi : il bloque la RAM et des périphériques. Ferme-le (et retire-le du démarrage de Windows), puis clique Redétecter", autres.join(", "));
        }
    }
    String::new()
}

/// OpenRGB livré avec Cryo (dossier `openrgb` à côté de cryo.exe), sinon
/// celui installé à part.
fn trouver_openrgb(chemin: &str) -> Option<std::path::PathBuf> {
    let mut candidats: Vec<std::path::PathBuf> = Vec::new();
    if !chemin.trim().is_empty() {
        candidats.push(chemin.into());
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        candidats.push(d.join("openrgb").join("OpenRGB.exe"));
        // Cryo compilé depuis le dépôt (target\release) : la copie téléchargée par construire.ps1
        if let Some(depot) = d.parent().and_then(|p| p.parent()) {
            candidats.push(depot.join("installateur").join("telechargements").join("openrgb").join("OpenRGB.exe"));
        }
    }
    // Copie installée par l'installateur de Cryo, même si ce cryo.exe-ci vient d'ailleurs
    for var in ["LOCALAPPDATA", "ProgramFiles"] {
        if let Some(b) = std::env::var_os(var) {
            let b = std::path::PathBuf::from(b);
            candidats.push(b.join("Programs").join("Cryo").join("openrgb").join("OpenRGB.exe"));
            candidats.push(b.join("Cryo").join("openrgb").join("OpenRGB.exe"));
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(b) = std::env::var_os(var) {
            let b = std::path::PathBuf::from(b);
            candidats.push(b.join("OpenRGB").join("OpenRGB.exe"));
            candidats.push(b.join("Programs").join("OpenRGB").join("OpenRGB.exe"));
        }
    }
    candidats.into_iter().find(|c| c.is_file())
}

/// Lance le moteur RGB (OpenRGB) sans fenêtre ni icône : `--server` sans
/// `--gui` le fait tourner en arrière-plan. Ses réglages vivent dans
/// %APPDATA%\Cryo\openrgb, et il s'arrête avec Cryo (objet de tâche Windows).
/// Le moteur RGB lancé par Cryo (pour pouvoir relancer sa détection).
static MOTEUR: Mutex<Option<std::process::Child>> = Mutex::new(None);
/// Demande (par l'interface) de relancer la détection des appareils.
static RELANCER: AtomicBool = AtomicBool::new(false);

pub fn relancer_detection() {
    RELANCER.store(true, Ordering::Relaxed);
}

/// Arrête le moteur RGB lancé par Cryo. Faux s'il n'a pas été lancé par Cryo.
fn arreter_moteur() -> bool {
    match MOTEUR.lock().unwrap().take() {
        Some(mut e) => {
            let _ = e.kill();
            let _ = e.wait();
            true
        }
        None => false,
    }
}

/// OpenRGB détecte les appareils pendant ~25 s après son lancement (la
/// souris SteelSeries arrive vers 12 s puis 22 s). Lui envoyer des ordres
/// pendant ce temps (taille des connecteurs…) peut bloquer sa détection :
/// on attend qu'elle soit finie, la liste stable.
fn attendre_detection(client: &mut openrgb::Client, lance_a: Option<Instant>, etat: &Arc<Mutex<EtatRgb>>, arret: &AtomicBool) -> Result<(), String> {
    let mut nombre = usize::MAX;
    let mut stable_depuis = Instant::now();
    loop {
        if arret.load(Ordering::Relaxed) || RELANCER.load(Ordering::Relaxed) {
            return Ok(());
        }
        client.relever()?;
        let n = client.appareils()?.len();
        if n != nombre {
            nombre = n;
            stable_depuis = Instant::now();
        }
        let depuis_lancement = lance_a.map(|t| t.elapsed()).unwrap_or(Duration::from_secs(3600));
        let stable = stable_depuis.elapsed();
        let fini = (depuis_lancement >= Duration::from_secs(26) && stable >= Duration::from_secs(4))
            || (depuis_lancement >= Duration::from_secs(60))
            || (lance_a.is_none() && stable >= Duration::from_secs(2));
        if fini {
            return Ok(());
        }
        {
            let mut et = etat.lock().unwrap();
            et.connecte = false;
            et.message = format!("Détection des appareils… ({n} trouvé(s))");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn lancer_openrgb(chemin: &str, port: u16) -> bool {
    let Some(exe) = trouver_openrgb(chemin) else { return false };
    let reglages = crate::config::dossier().join("openrgb");
    let _ = std::fs::create_dir_all(&reglages);
    log::info!("lancement du moteur RGB : {}", exe.display());
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("--server").arg("--server-port").arg(port.to_string()).arg("--config").arg(&reglages);
    if let Some(d) = exe.parent() {
        cmd.current_dir(d);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.spawn() {
        Ok(enfant) => {
            #[cfg(windows)]
            lier_a_cryo(&enfant);
            *MOTEUR.lock().unwrap() = Some(enfant);
            true
        }
        Err(e) => {
            log::warn!("moteur RGB non lancé : {e}");
            false
        }
    }
}

/// Met le processus dans un objet de tâche « tuer à la fermeture » : quand
/// Cryo se ferme (même brutalement), Windows ferme OpenRGB avec lui.
#[cfg(windows)]
fn lier_a_cryo(enfant: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    static TACHE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let tache = *TACHE.get_or_init(|| unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        h as usize
    });
    if tache != 0 {
        unsafe { AssignProcessToJobObject(tache as _, enfant.as_raw_handle() as _) };
    }
}

/// Ce qui nourrit les effets (écran, pochette), relevé une fois par image.
struct Sources {
    debut: Instant,
    #[cfg_attr(not(windows), allow(dead_code))]
    derniere_capture: Instant,
    ecran: Option<(u32, u32, Vec<[u8; 3]>)>,
    pochette: (u64, Option<[u8; 3]>),
}

impl Sources {
    fn new() -> Self {
        Self { debut: Instant::now(), derniere_capture: Instant::now() - Duration::from_secs(1), ecran: None, pochette: (u64::MAX, None) }
    }

    fn contexte(&mut self, cfg: &ConfigRgb) -> Contexte {
        #[cfg(windows)]
        if cfg.effet == "ecran" && self.derniere_capture.elapsed() >= Duration::from_millis(50) {
            self.ecran = ecran::capturer(48, 27);
            self.derniere_capture = Instant::now();
        }
        if cfg.effet == "pochette" {
            let img = cryo_rendu::externes::image("musique.pochette");
            let v = img.as_ref().map(|i| i.version).unwrap_or(0);
            if v != self.pochette.0 {
                let c = img.map(|i| cryo_rendu::moteur::couleur_dominante(&i.rgba));
                self.pochette = (v, c.map(|c| [c.r, c.g, c.b]));
            }
        }
        Contexte {
            t: self.debut.elapsed().as_secs_f32() * cfg.vitesse.clamp(0.05, 10.0),
            temperature_cpu: cryo_rendu::externes::nombre("rgb.cpu"),
            ecran: self.ecran.clone(),
            pochette: self.pochette.1,
        }
    }
}

/// Applique les nombres de LED choisis aux connecteurs ARGB. Renvoie le
/// nombre de connecteurs changés (la liste des appareils est alors à relire).
fn appliquer_tailles(
    client: &mut openrgb::Client,
    appareils: &[Appareil],
    tailles: &std::collections::BTreeMap<String, u32>,
    demandees: &mut HashMap<String, u32>,
) -> usize {
    let mut n = 0;
    for a in appareils {
        for (iz, z) in a.zones.iter().enumerate() {
            if z.min >= z.max {
                continue;
            }
            let cle = elements::cle_taille(a, iz);
            let Some(&voulu) = tailles.get(&cle) else { continue };
            let voulu = voulu.clamp(z.min, z.max);
            if voulu != z.leds && demandees.get(&cle) != Some(&voulu) {
                log::info!("RGB : {cle} → {voulu} LED");
                if client.redimensionner(a.index, iz as u32, voulu).is_ok() {
                    n += 1;
                }
                demandees.insert(cle, voulu);
            }
        }
    }
    n
}

/// Indices des appareils pilotés par Cryo lui-même (claviers que le moteur
/// RGB ne connaît pas) : à partir de NATIF.
pub const NATIF: u32 = 1_000_000;

/// Un appareil piloté directement par Cryo.
#[cfg(feature = "materiel")]
pub enum Natif {
    Corsair(cryo_core::corsair_rgb::ClavierCorsair),
    /// Clavier QMK / VIA (Royal Kludge R75…) : une couleur pour tout le clavier.
    Via(cryo_core::via::ClavierVia),
}
#[cfg(feature = "materiel")]
pub type Natifs = Vec<Natif>;
#[cfg(not(feature = "materiel"))]
pub type Natifs = Vec<()>;

fn detecter_natifs() -> Natifs {
    #[cfg(feature = "materiel")]
    {
        let mut v: Natifs = cryo_core::corsair_rgb::detecter().into_iter().map(Natif::Corsair).collect();
        v.extend(cryo_core::via::detecter().into_iter().map(Natif::Via));
        v
    }
    #[cfg(not(feature = "materiel"))]
    Vec::new()
}

/// Clavier VIA avec le firmware « couleur par touche » : une matrice.
#[cfg(feature = "materiel")]
fn appareil_via_touches(i: usize, nom: &str, chemin: &str, t: &cryo_core::via::TableLed) -> Appareil {
    let (h, l) = (t.lignes as u32, t.colonnes as u32);
    let mut cases = vec![u32::MAX; (h * l) as usize];
    for (k, &(_, c, r)) in t.touches.iter().enumerate() {
        cases[(r as u32 * l + c as u32) as usize] = k as u32;
    }
    let n = t.touches.len() as u32;
    Appareil {
        index: NATIF + i as u32,
        genre: 5,
        nom: nom.into(),
        vendeur: "QMK / VIA".into(),
        emplacement: format!("cryo:{chemin}"),
        zones: vec![openrgb::Zone { nom: "Touches".into(), genre: 2, leds: n, min: n, max: n, matrice: Some((h, l, cases)) }],
        leds: n,
        modes: vec![],
    }
}

/// Clavier VIA d'une seule couleur, dessiné avec ses vraies touches
/// (disposition VIA) : une « LED » par touche, toutes de la même couleur.
#[cfg_attr(not(feature = "materiel"), allow(dead_code))]
fn appareil_via_dessin(i: usize, nom: &str, chemin: &str, d: &cryo_core::via::Definition) -> Appareil {
    // Grille au demi-pas de touche, pour garder les décalages des rangées
    let largeur = d.touches.iter().map(|t| t.x + t.l).fold(1.0f32, f32::max);
    let hauteur = d.touches.iter().map(|t| t.y + t.h).fold(1.0f32, f32::max);
    let (l, h) = ((largeur * 2.0).ceil() as u32, hauteur.ceil() as u32);
    let mut cases = vec![u32::MAX; (l * h) as usize];
    for (k, t) in d.touches.iter().enumerate() {
        let r = ((t.y + t.h / 2.0) as u32).min(h - 1);
        let mut c = (((t.x + t.l / 2.0) * 2.0) as u32).min(l - 1);
        while cases[(r * l + c) as usize] != u32::MAX && c + 1 < l {
            c += 1;
        }
        cases[(r * l + c) as usize] = k as u32;
    }
    let n = d.touches.len() as u32;
    Appareil {
        index: NATIF + i as u32,
        genre: 5,
        nom: nom.into(),
        vendeur: "QMK / VIA".into(),
        emplacement: format!("cryo:{chemin}"),
        zones: vec![openrgb::Zone { nom: "Touches".into(), genre: 2, leds: n, min: n, max: n, matrice: Some((h, l, cases)) }],
        leds: n,
        modes: vec![],
    }
}

/// Un clavier VIA vu comme un appareil à une seule LED (tout le clavier).
#[cfg_attr(not(feature = "materiel"), allow(dead_code))]
fn appareil_via(i: usize, nom: &str, chemin: &str) -> Appareil {
    Appareil {
        index: NATIF + i as u32,
        genre: 5,
        nom: nom.into(),
        vendeur: "QMK / VIA".into(),
        emplacement: format!("cryo:{chemin}"),
        zones: vec![openrgb::Zone { nom: "Clavier".into(), genre: 0, leds: 1, min: 1, max: 1, matrice: None }],
        leds: 1,
        modes: vec![],
    }
}

/// Un clavier piloté par Cryo, décrit comme un appareil OpenRGB (grille
/// des touches comme matrice).
#[cfg_attr(not(feature = "materiel"), allow(dead_code))]
fn appareil_natif(i: usize, nom: &str, chemin: &str) -> Appareil {
    use cryo_core::corsair_rgb::TOUCHES;
    const COLONNES: u32 = 16;
    let rangs = TOUCHES.iter().map(|t| t.2 as u32).max().unwrap_or(0) + 1;
    let mut cases = vec![u32::MAX; (rangs * COLONNES) as usize];
    for (k, (_, x, r, _)) in TOUCHES.iter().enumerate() {
        let mut c = ((x * COLONNES as f32) as u32).min(COLONNES - 1);
        // Case déjà prise : la suivante libre
        while cases[(*r as u32 * COLONNES + c) as usize] != u32::MAX && c + 1 < COLONNES {
            c += 1;
        }
        cases[(*r as u32 * COLONNES + c) as usize] = k as u32;
    }
    let n = TOUCHES.len() as u32;
    Appareil {
        index: NATIF + i as u32,
        genre: 5,
        nom: nom.into(),
        vendeur: "Corsair".into(),
        emplacement: format!("cryo:{chemin}"),
        zones: vec![openrgb::Zone { nom: "Touches".into(), genre: 2, leds: n, min: n, max: n, matrice: Some((rangs, COLONNES, cases)) }],
        leds: n,
        modes: vec![],
    }
}

fn ajouter_natifs(appareils: &mut Vec<Appareil>, natifs: &Natifs) {
    #[cfg(feature = "materiel")]
    for (i, n) in natifs.iter().enumerate() {
        appareils.push(match n {
            Natif::Corsair(k) => appareil_natif(i, &k.nom, &k.chemin),
            Natif::Via(k) => match &k.par_touche {
                Some(t) => appareil_via_touches(i, &k.nom, &k.chemin, t),
                None => match crate::clavier::definition(k.vid, k.pid) {
                    // Disposition connue : dessiné touche par touche (une seule couleur)
                    Some(d) => appareil_via_dessin(i, &k.nom, &k.chemin, &d),
                    None => appareil_via(i, &k.nom, &k.chemin),
                },
            },
        });
    }
    #[cfg(not(feature = "materiel"))]
    let _ = (appareils, natifs);
}

/// Envoie les couleurs d'un appareil, au moteur RGB ou à Cryo lui-même.
fn envoyer(client: &mut openrgb::Client, natifs: &mut Natifs, a: &Appareil, cols: &[[u8; 3]]) -> Result<(), String> {
    if a.index >= NATIF {
        #[cfg(feature = "materiel")]
        // Une erreur du clavier ne coupe pas le reste du RGB
        match natifs.get_mut((a.index - NATIF) as usize) {
            Some(Natif::Corsair(k)) => {
                if let Err(e) = k.envoyer(cols) {
                    log::debug!("{} : {e}", k.nom);
                }
            }
            Some(Natif::Via(k)) => {
                let r = if k.par_touche.is_some() {
                    k.envoyer_touches(cols)
                } else {
                    // Une seule couleur : la moyenne des touches
                    let n = cols.len().max(1) as u32;
                    let s = cols.iter().fold([0u32; 3], |s, c| [s[0] + c[0] as u32, s[1] + c[1] as u32, s[2] + c[2] as u32]);
                    k.envoyer([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8])
                };
                if let Err(e) = r {
                    log::debug!("{} : {e}", k.nom);
                }
            }
            None => {}
        }
        #[cfg(not(feature = "materiel"))]
        let _ = natifs;
        return Ok(());
    }
    client.couleurs(a.index, cols)
}

/// Lit les appareils, passe-les en mode direct, place les nouveaux éléments.
fn charger(
    client: &mut openrgb::Client,
    natifs: &Natifs,
    config: &Arc<Mutex<ConfigRgb>>,
    etat: &Arc<Mutex<EtatRgb>>,
    demandees: &mut HashMap<String, u32>,
) -> Result<(Vec<Appareil>, Vec<Element>), String> {
    let mut appareils = client.appareils()?;
    let tailles = config.lock().unwrap().tailles.clone();
    if appliquer_tailles(client, &appareils, &tailles, demandees) > 0 {
        std::thread::sleep(Duration::from_millis(300));
        appareils = client.appareils()?;
    }
    for a in &appareils {
        let _ = client.mode_personnalise(a.index);
    }
    ajouter_natifs(&mut appareils, natifs);
    let els = elements::elements(&appareils);
    elements::placer_nouveaux(&els, &mut config.lock().unwrap().placements);
    let mut et = etat.lock().unwrap();
    et.connecte = true;
    et.message = format!("RGB actif : {} appareil(s)", els.len());
    et.appareils = appareils.clone();
    et.elements = els.clone();
    let noms: Vec<&str> = appareils.iter().map(|a| a.nom.as_str()).collect();
    log::info!("RGB : {} appareil(s), {} élément(s) : {}", appareils.len(), els.len(), noms.join(", "));
    Ok((appareils, els))
}

/// Met chaque appareil sur une couleur fixe avec son mode intégré, que
/// l'appareil garde sans Cryo. `enregistrer` : l'écrit aussi dans sa
/// mémoire (gardé au démarrage du PC). Renvoie un résumé lisible.
fn couleur_fixe(client: &mut openrgb::Client, natifs: &mut Natifs, appareils: &[Appareil], c: [u8; 3], enregistrer: bool) -> String {
    let (mut gardes, mut sans_memoire, mut impossibles) = (Vec::new(), Vec::new(), Vec::new());
    for a in appareils.iter().filter(|a| a.index < NATIF) {
        match openrgb::mode_fixe(a, c) {
            Some((i, m, par_led)) => {
                let manuel = m.drapeaux & openrgb::MODE_ENREGISTREMENT_MANUEL != 0;
                let mut ok = client.changer_mode(a.index, i, &m, enregistrer && manuel).is_ok();
                if ok && par_led {
                    ok = client.couleurs(a.index, &vec![c; a.leds as usize]).is_ok();
                }
                if !ok {
                    impossibles.push(a.nom.clone());
                } else if manuel || m.drapeaux & openrgb::MODE_ENREGISTREMENT_AUTO != 0 {
                    gardes.push(a.nom.clone());
                } else {
                    sans_memoire.push(a.nom.clone());
                }
            }
            None => impossibles.push(a.nom.clone()),
        }
    }
    #[cfg(feature = "materiel")]
    for n in natifs.iter_mut() {
        match n {
            Natif::Via(k) => match k.enregistrer_couleur(c) {
                Ok(()) => gardes.push(k.nom.clone()),
                Err(e) => {
                    log::warn!("{} : couleur de démarrage : {e}", k.nom);
                    impossibles.push(k.nom.clone())
                }
            },
            Natif::Corsair(k) => impossibles.push(k.nom.clone()),
        }
    }
    #[cfg(not(feature = "materiel"))]
    let _ = natifs;
    for v in [&mut gardes, &mut sans_memoire, &mut impossibles] {
        let mut vus = std::collections::HashSet::new();
        v.retain(|n| vus.insert(n.clone()));
    }
    let mut r = Vec::new();
    if !gardes.is_empty() {
        r.push(format!("Gardée au démarrage : {}", gardes.join(", ")));
    }
    if !sans_memoire.is_empty() {
        r.push(format!("Appliquée (sans mémoire, perdue si le courant est coupé) : {}", sans_memoire.join(", ")));
    }
    if !impossibles.is_empty() {
        r.push(format!("Pas de couleur fixe possible : {}", impossibles.join(", ")));
    }
    if r.is_empty() {
        r.push("Aucun appareil trouvé".into());
    }
    log::info!("couleur de démarrage {c:?} : {}", r.join(" ; "));
    r.join("\n")
}

/// Même chose quand le RGB n'est pas piloté (connexion le temps de le faire).
fn couleur_fixe_hors_ligne(cfg: &ConfigRgb, natifs: &mut Natifs, enregistrer: bool) -> Result<String, String> {
    let mut client = openrgb::Client::connecter(&cfg.hote, cfg.port)?;
    let mut appareils = client.appareils()?;
    ajouter_natifs(&mut appareils, natifs);
    Ok(couleur_fixe(&mut client, natifs, &appareils, couleur_hex(&cfg.couleur_demarrage()), enregistrer))
}

/// Couleurs de chaque appareil OpenRGB pour cette image, et celles de
/// chaque élément (pour l'aperçu).
pub fn couleurs_image(
    cfg: &ConfigRgb,
    ctx: &Contexte,
    appareils: &[Appareil],
    els: &[Element],
) -> (Vec<Vec<[u8; 3]>>, HashMap<String, Vec<[u8; 3]>>) {
    let mut par_appareil: Vec<Vec<[u8; 3]>> = appareils.iter().map(|a| vec![[0, 0, 0]; a.leds as usize]).collect();
    let mut par_element = HashMap::new();
    for e in els {
        let Some(p) = cfg.placements.iter().find(|p| p.cle == e.cle) else { continue };
        let allume = p.actif && (cfg.solo.is_empty() || cfg.solo == e.cle);
        let f = elements::forme(e, p);
        for (k, partie) in e.parties.iter().enumerate() {
            let Some(a) = appareils.get(partie.appareil) else { continue };
            let cols: Vec<[u8; 3]> = if allume {
                elements::positions(a, partie, f, p).iter().enumerate()
                    .map(|(i, &(x, y))| couleur(cfg, x, y, ctx, (partie.appareil as u32).wrapping_mul(1000).wrapping_add((partie.debut + i) as u32)))
                    .collect()
            } else {
                vec![[0, 0, 0]; partie.leds]
            };
            if let Some(dest) = par_appareil.get_mut(partie.appareil) {
                for (i, c) in cols.iter().enumerate() {
                    if let Some(d) = dest.get_mut(partie.debut + i) {
                        *d = *c;
                    }
                }
            }
            if k == 0 && allume {
                par_element.insert(e.cle.clone(), cols);
            }
        }
    }
    (par_appareil, par_element)
}

/// Fil du RGB : se connecte à OpenRGB, calcule et envoie les couleurs.
/// `config` est relue à chaque image (les réglages s'appliquent en direct).
pub fn demarrer(config: Arc<Mutex<ConfigRgb>>, etat: Arc<Mutex<EtatRgb>>, arret: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new().name("rgb".into()).spawn(move || {
        let mut sources = Sources::new();
        let mut natifs = detecter_natifs();
        let mut lance = false;
        let mut lance_a: Option<Instant> = None;
        let mut detection_faite = false;
        let mut derniere_verif = Instant::now();
        // Couleur de démarrage : écrite seulement quand elle ne bouge plus
        // depuis 3 s (pas à chaque mouvement du sélecteur : la mémoire s'use)
        let mut voulue_vue = String::new();
        let mut voulue_depuis = Instant::now();
        let mut publie = false;
        let mut effet_publie = String::from("?");
        etat.lock().unwrap().avertissement = avertissement();
        while !arret.load(Ordering::Relaxed) {
            let cfg = config.lock().unwrap().clone();
            publier_effet(&cfg, &mut effet_publie);
            if derniere_verif.elapsed() > Duration::from_secs(10) {
                derniere_verif = Instant::now();
                etat.lock().unwrap().avertissement = avertissement();
            }
            if RELANCER.swap(false, Ordering::Relaxed) {
                if arreter_moteur() {
                    log::info!("détection RGB relancée (moteur RGB redémarré)");
                    lance = false;
                    lance_a = None;
                    detection_faite = false;
                    std::thread::sleep(Duration::from_millis(800));
                } else {
                    etat.lock().unwrap().message = "OpenRGB n'a pas été lancé par Cryo : ferme-le, Cryo le relancera".into();
                }
            }
            if !cfg.actif {
                {
                    let mut e = etat.lock().unwrap();
                    e.connecte = false;
                    e.message = "RGB piloté par Cryo : désactivé".into();
                    e.toile.clear();
                    e.couleurs.clear();
                }
                if DEMANDE_DEMARRAGE.swap(false, Ordering::Relaxed) {
                    if cfg.lancer_openrgb && !lance && openrgb::Client::connecter(&cfg.hote, cfg.port).is_err() {
                        lance = lancer_openrgb(&cfg.chemin_openrgb, cfg.port);
                        lance_a = lance.then(Instant::now);
                        std::thread::sleep(Duration::from_secs(4));
                    }
                    let m = couleur_fixe_hors_ligne(&cfg, &mut natifs, true).unwrap_or_else(|e| format!("Moteur RGB injoignable : {e}"));
                    config.lock().unwrap().demarrage_enregistre = cfg.couleur_demarrage();
                    etat.lock().unwrap().demarrage_message = m;
                }
                if publie {
                    publier_toile(None);
                    publie = false;
                }
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            let mut client = match openrgb::Client::connecter(&cfg.hote, cfg.port) {
                Ok(c) => c,
                Err(e) => {
                    if cfg.lancer_openrgb && !lance {
                        lance = lancer_openrgb(&cfg.chemin_openrgb, cfg.port);
                        lance_a = lance.then(Instant::now);
                    }
                    {
                        let mut et = etat.lock().unwrap();
                        et.connecte = false;
                        et.message = if lance {
                            "Le moteur RGB démarre… (la première détection prend quelques secondes)".into()
                        } else {
                            format!("{e} : moteur RGB introuvable, réinstalle Cryo")
                        };
                    }
                    // L'effet continue sur la toile (aperçu, écran) en attendant
                    let fin = Instant::now() + Duration::from_secs(3);
                    while Instant::now() < fin && !arret.load(Ordering::Relaxed) {
                        let cfg = config.lock().unwrap().clone();
                        if !cfg.actif {
                            break;
                        }
                        publier_effet(&cfg, &mut effet_publie);
                        let toile = calculer_toile(&cfg, &sources.contexte(&cfg));
                        publier_toile(Some(&toile));
                        publie = true;
                        etat.lock().unwrap().toile = toile;
                        std::thread::sleep(Duration::from_millis(33));
                    }
                    continue;
                }
            };
            // Première connexion : laisser OpenRGB finir sa détection
            if !detection_faite {
                if let Err(e) = attendre_detection(&mut client, lance_a, &etat, &arret) {
                    etat.lock().unwrap().message = e;
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
                if RELANCER.load(Ordering::Relaxed) || arret.load(Ordering::Relaxed) {
                    continue;
                }
                detection_faite = true;
            }
            let mut demandees = HashMap::new();
            let (mut appareils, mut els) = match charger(&mut client, &natifs, &config, &etat, &mut demandees) {
                Ok(v) => v,
                Err(e) => {
                    etat.lock().unwrap().message = e;
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
            };
            // Boucle d'images (30 par seconde)
            loop {
                let cfg = config.lock().unwrap().clone();
                if RELANCER.load(Ordering::Relaxed) {
                    break;
                }
                if arret.load(Ordering::Relaxed) {
                    // Cryo se ferme : les appareils reprennent la couleur choisie
                    if cfg.demarrage_auto {
                        couleur_fixe(&mut client, &mut natifs, &appareils, couleur_hex(&cfg.couleur_demarrage()), false);
                    }
                    return;
                }
                let image_debut = Instant::now();
                if !cfg.actif {
                    if cfg.demarrage_auto {
                        couleur_fixe(&mut client, &mut natifs, &appareils, couleur_hex(&cfg.couleur_demarrage()), false);
                    } else {
                        // Rend la main : LED éteintes plutôt que figées
                        for a in &appareils {
                            let _ = envoyer(&mut client, &mut natifs, a, &vec![[0, 0, 0]; a.leds as usize]);
                        }
                    }
                    break;
                }
                let voulue = cfg.couleur_demarrage();
                if voulue != voulue_vue {
                    voulue_vue = voulue.clone();
                    voulue_depuis = Instant::now();
                }
                let demandee = DEMANDE_DEMARRAGE.swap(false, Ordering::Relaxed);
                let auto = cfg.demarrage_auto && cfg.demarrage_enregistre != voulue && voulue_depuis.elapsed() >= Duration::from_secs(3);
                if demandee || auto {
                    let m = couleur_fixe(&mut client, &mut natifs, &appareils, couleur_hex(&voulue), true);
                    config.lock().unwrap().demarrage_enregistre = voulue;
                    etat.lock().unwrap().demarrage_message = m;
                    // Retour au mode direct pour les effets en direct
                    for a in appareils.iter().filter(|a| a.index < NATIF) {
                        let _ = client.mode_personnalise(a.index);
                    }
                    continue;
                }
                if let Err(e) = client.relever() {
                    etat.lock().unwrap().message = e;
                    break;
                }
                let changees = appliquer_tailles(&mut client, &appareils, &cfg.tailles, &mut demandees);
                if changees > 0 {
                    std::thread::sleep(Duration::from_millis(200));
                }
                if client.liste_changee || changees > 0 {
                    match charger(&mut client, &natifs, &config, &etat, &mut demandees) {
                        Ok((a, e)) => {
                            appareils = a;
                            els = e;
                        }
                        Err(_) => break,
                    }
                    continue;
                }
                publier_effet(&cfg, &mut effet_publie);
                let ctx = sources.contexte(&cfg);
                let toile = calculer_toile(&cfg, &ctx);
                publier_toile(Some(&toile));
                publie = true;
                let (par_appareil, par_element) = couleurs_image(&cfg, &ctx, &appareils, &els);
                let mut erreur = None;
                for (a, cols) in appareils.iter().zip(&par_appareil) {
                    if cols.is_empty() {
                        continue;
                    }
                    if let Err(e) = envoyer(&mut client, &mut natifs, a, cols) {
                        erreur = Some(e);
                        break;
                    }
                }
                {
                    let mut et = etat.lock().unwrap();
                    et.couleurs = par_element;
                    et.toile = toile;
                    if let Some(e) = erreur {
                        et.message = e;
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(33).saturating_sub(image_debut.elapsed()));
            }
            etat.lock().unwrap().connecte = false;
            std::thread::sleep(Duration::from_secs(1));
        }
    }).expect("fil rgb")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effets() {
        let mut cfg = ConfigRgb { effet: "unie".into(), couleur1: "#ff8000".into(), ..Default::default() };
        let ctx = Contexte::default();
        assert_eq!(couleur(&cfg, 0.5, 0.5, &ctx, 0), [255, 128, 0]);
        cfg.luminosite = 50.0;
        assert_eq!(couleur(&cfg, 0.5, 0.5, &ctx, 0), [127, 64, 0]);
        cfg.luminosite = 100.0;
        cfg.effet = "temperature".into();
        let chaud = Contexte { temperature_cpu: Some(90.0), ..Default::default() };
        assert_eq!(couleur(&cfg, 0.0, 0.0, &chaud, 0), [255, 20, 0]);
        cfg.effet = "vague".into();
        let a = couleur(&cfg, 0.0, 0.5, &ctx, 0);
        let b = couleur(&cfg, 0.5, 0.5, &ctx, 0);
        assert_ne!(a, b, "la vague varie le long de la toile");
        for (id, _, _) in EFFETS {
            cfg.effet = id.to_string();
            for t in [0.0, 1.3, 7.7] {
                let ctx = Contexte { t, ..Default::default() };
                let _ = couleur(&cfg, 0.3, 0.7, &ctx, 42);
            }
            assert_eq!(calculer_toile(&cfg, &ctx).len(), TOILE_L * TOILE_H);
        }
    }

    #[test]
    fn boite_tournee() {
        let mut p = Placement { cle: "a".into(), actif: true, x: 0.1, y: 0.1, l: 0.3, h: 0.1, forme: String::new(), nombre: 1, angle: 90.0 };
        let (bx, by, bl, bh) = p.boite();
        assert!((bl - 0.1 / RAPPORT).abs() < 1e-4 && (bh - 0.3 * RAPPORT).abs() < 1e-4, "{bl} {bh}");
        // même centre
        assert!((bx + bl / 2.0 - 0.25).abs() < 1e-4 && (by + bh / 2.0 - 0.15).abs() < 1e-4);
        p.redimensionner_boite(bl * 2.0, bh);
        assert!((p.h - 0.2).abs() < 1e-4 && (p.l - 0.3).abs() < 1e-4, "{} {}", p.l, p.h);
        assert!((p.boite().0 - bx).abs() < 1e-4, "coin haut-gauche fixe");
    }

    #[test]
    fn clavier_via_dessine() {
        let d = crate::clavier::definition(0x342D, 0xE483).unwrap();
        let a = appareil_via_dessin(0, "R75 QMK", "x", &d);
        let (h, l, cases) = a.zones[0].matrice.clone().unwrap();
        assert!(h >= 6);
        assert_eq!(cases.iter().filter(|&&c| c != u32::MAX).count(), d.touches.len(), "{l} colonnes");
        let els = elements::elements(std::slice::from_ref(&a));
        let mut cfg = ConfigRgb::default();
        elements::placer_nouveaux(&els, &mut cfg.placements);
        assert_eq!(elements::forme(&els[0], &cfg.placements[0]), "clavier");
    }

    #[test]
    fn clavier_natif() {
        let a = appareil_natif(0, "Corsair K65 RGB MINI", "x");
        assert_eq!(a.leds, 61);
        let (h, l, cases) = a.zones[0].matrice.clone().unwrap();
        assert_eq!(cases.iter().filter(|&&c| c != u32::MAX).count(), 61, "chaque touche a sa case ({h}×{l})");
        let els = elements::elements(std::slice::from_ref(&a));
        let mut cfg = ConfigRgb::default();
        elements::placer_nouveaux(&els, &mut cfg.placements);
        assert_eq!(elements::forme(&els[0], &cfg.placements[0]), "clavier");
        assert_eq!(elements::positions(&a, &els[0].parties[0], "clavier", &cfg.placements[0]).len(), 61);
    }

    #[test]
    fn solo_et_desactive() {
        use openrgb::Zone;
        let z = |n: &str, leds| Zone { nom: n.into(), genre: 1, leds, min: leds, max: leds, matrice: None };
        let appareils = vec![
            Appareil { index: 0, genre: 2, nom: "GPU".into(), vendeur: String::new(), emplacement: "a".into(), zones: vec![z("Logo", 4)], leds: 4, modes: vec![] },
            Appareil { index: 1, genre: 1, nom: "RAM".into(), vendeur: String::new(), emplacement: "b".into(), zones: vec![z("Barre", 5)], leds: 5, modes: vec![] },
        ];
        let els = elements::elements(&appareils);
        let mut cfg = ConfigRgb { effet: "unie".into(), couleur1: "#ffffff".into(), ..Default::default() };
        elements::placer_nouveaux(&els, &mut cfg.placements);
        let ctx = Contexte::default();
        let (a, e) = couleurs_image(&cfg, &ctx, &appareils, &els);
        assert_eq!(a[0], vec![[255; 3]; 4]);
        assert_eq!(e.len(), 2);
        cfg.solo = els[1].cle.clone();
        let (a, _) = couleurs_image(&cfg, &ctx, &appareils, &els);
        assert_eq!(a[0], vec![[0; 3]; 4], "seul la RAM reste allumée");
        assert_eq!(a[1], vec![[255; 3]; 5]);
        cfg.solo.clear();
        cfg.placements[1].actif = false;
        let (a, _) = couleurs_image(&cfg, &ctx, &appareils, &els);
        assert_eq!(a[1], vec![[0; 3]; 5], "désactivé : éteint");
    }
}
