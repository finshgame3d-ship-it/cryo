//! Réglages de Cryo et emplacement de ses fichiers.
//!
//! Tout vit dans `%APPDATA%\Cryo` (ou le dossier de `CRYO_DOSSIER`, utile
//! pour les tests) : `config.json`, `cryo.log` et `themes\<nom>\theme.json`.

use std::path::{Path, PathBuf};

use cryo_core::encodage::Orientation;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Dossier du thème actif, dans `themes\`.
    pub theme: String,
    /// 0, 90, 180 ou 270.
    pub orientation: u32,
    /// 10 à 100 %.
    pub luminosite: u8,
    pub pause: bool,
    /// Images par seconde avec un fond animé (l'écran plafonne vers 12-13).
    pub ips_anime: u32,
    /// Images par seconde avec un fond fixe (suffisant pour l'heure et les capteurs).
    pub ips_fixe: u32,
    /// Lecture des capteurs, en millisecondes.
    pub periode_capteurs_ms: u32,

    // --- Interface ---
    /// Apparence de la fenêtre : acrylique, mica, sombre, noir, clair.
    pub apparence: String,
    /// Acrylique : opacité du voile (0 = invisible, 100 = opaque).
    pub opacite_fond: u8,
    /// Acrylique : flou derrière la fenêtre (0 aucun, 1 léger, 2 moyen, 3 fort).
    pub niveau_flou: u8,
    /// Ce que le flou d'Acrylique montre : « fenetres » (les fenêtres derrière
    /// Cryo) ou « fond » (le fond d'écran de Windows).
    pub source_flou: String,
    /// Barre latérale réduite aux icônes.
    pub barre_reduite: bool,
    /// Vocal Discord (connexion au Discord local, façon StreamKit).
    pub discord_actif: bool,
    /// Date du premier lancement (secondes Unix, 0 = pas encore noté)
    pub premier_lancement: u64,
    /// Le petit rappel « Soutenir Cryo » a déjà été montré (une seule fois)
    pub rappel_don_vu: bool,
    /// RGB (OpenRGB) : effet, couleurs, disposition des appareils.
    pub rgb: crate::rgb::ConfigRgb,
    /// Ventilateurs : courbes de vitesse (LibreHardwareMonitor).
    pub ventilos: crate::ventilos::ConfigVentilos,
    /// « windows » (suit la couleur d'accent de Windows) ou « perso ».
    pub accent_mode: String,
    /// Couleur d'accent personnalisée, en #rrggbb.
    pub accent: String,
    /// Langue de l'interface (fr, en).
    pub langue: String,
    /// Page Clavier : touches affichées en AZERTY (sinon QWERTY).
    pub clavier_azerty: bool,
    /// Chercher et installer les mises à jour automatiquement.
    pub maj_auto: bool,
    /// Prévenir quand un autre programme (TRCC, Vitral…) prend l'écran.
    pub alerte_conflit: bool,
    /// Identifiant anonyme envoyé à KLIPY (demandé par son API).
    pub id_klipy: String,
}

impl Default for Config {
    fn default() -> Self {
        Self { theme: "givre".into(), orientation: 0, luminosite: 100, pause: false,
               ips_anime: 12, ips_fixe: 4, periode_capteurs_ms: 1000,
               apparence: "acrylique".into(), opacite_fond: 45, niveau_flou: 1, source_flou: "fenetres".into(), barre_reduite: false, discord_actif: false, premier_lancement: 0, rappel_don_vu: false, rgb: Default::default(), ventilos: Default::default(), accent_mode: "windows".into(), accent: "#7fd8ff".into(),
               langue: langue_systeme().into(), clavier_azerty: langue_systeme() == "fr", maj_auto: true, alerte_conflit: true,
               id_klipy: String::new() }
    }
}

impl Config {
    pub fn orientation(&self) -> Orientation {
        Orientation::depuis_degres(self.orientation).unwrap_or_default()
    }
}

/// Dossier de Cryo.
/// Langue par défaut : celle de Windows (français si Windows est en
/// français, anglais sinon). Choisie ensuite dans les Paramètres.
pub fn langue_systeme() -> &'static str {
    #[cfg(windows)]
    {
        // LANGID : les 10 bits du bas donnent la langue, 0x0c = français
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x0c { "fr" } else { "en" }
    }
    #[cfg(not(windows))]
    {
        match std::env::var("LANG") {
            Ok(l) if !l.starts_with("fr") && !l.is_empty() && l != "C" && l != "C.UTF-8" => "en",
            _ => "fr",
        }
    }
}

pub fn dossier() -> PathBuf {
    if let Some(d) = std::env::var_os("CRYO_DOSSIER") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Cryo")
}

pub fn dossier_themes() -> PathBuf {
    dossier().join("themes")
}

pub fn fichier_config() -> PathBuf {
    dossier().join("config.json")
}

pub fn fichier_journal() -> PathBuf {
    dossier().join("cryo.log")
}

pub fn charger() -> Config {
    match std::fs::read_to_string(fichier_config()) {
        Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
            log::warn!("config.json illisible ({e}) : réglages par défaut");
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

pub fn enregistrer(c: &Config) {
    let _ = std::fs::create_dir_all(dossier());
    if let Err(e) = std::fs::write(fichier_config(), serde_json::to_string_pretty(c).expect("config sérialisable")) {
        log::warn!("config.json non enregistré : {e}");
    }
}

/// Chemin du `theme.json` d'un thème installé.
pub fn chemin_theme(nom: &str) -> PathBuf {
    dossier_themes().join(nom).join("theme.json")
}

/// Thèmes installés : (dossier, nom affiché), triés par nom affiché.
pub fn lister_themes() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(dossier_themes())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("theme.json").exists())
        .map(|e| {
            let d = e.file_name().to_string_lossy().into_owned();
            let nom = cryo_rendu::Theme::charger(&e.path().join("theme.json"))
                .map(|t| t.nom)
                .unwrap_or_else(|_| d.clone());
            (d, nom)
        })
        .collect();
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    v
}

fn copier_dossier(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let cible = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copier_dossier(&e.path(), &cible)?;
        } else {
            std::fs::copy(e.path(), cible)?;
        }
    }
    Ok(())
}

/// Nom de dossier libre dans `themes\`, dérivé de `base` (minuscules, sans accents ni espaces).
pub fn dossier_libre(base: &str) -> String {
    let mut slug = String::new();
    for c in base.chars() {
        let c = match c {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').chars().take(40).collect::<String>();
    let slug = if slug.is_empty() { "theme".to_string() } else { slug };
    let mut nom = slug.clone();
    let mut n = 2;
    while dossier_themes().join(&nom).exists() {
        nom = format!("{slug}-{n}");
        n += 1;
    }
    nom
}

/// Copie un dossier de thème entier (pour « Dupliquer »).
pub fn copier_theme(source: &str, cible: &str) -> std::io::Result<()> {
    copier_dossier(&dossier_themes().join(source), &dossier_themes().join(cible))
}

/// Copie les thèmes fournis avec Cryo qui ne sont pas encore installés
/// (un thème déjà présent n'est jamais écrasé : il a peut-être été modifié).
pub fn installer_themes_fournis(source: &Path) -> usize {
    // Empreinte du theme.json fourni, gardée à côté de la copie : si la copie
    // n'a pas été modifiée et que le thème fourni a changé (nouvelle version
    // de Cryo), elle est remplacée. Une copie modifiée n'est jamais écrasée.
    // FNV-1a 64 bits : stable d'une version de Cryo à l'autre
    fn empreinte(octets: &[u8]) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &o in octets {
            h ^= o as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{h:016x}")
    }
    // Anciennes versions fournies, installées avant la marque « .fourni »
    const ANCIENNES: [&str; 9] = ["f90a93f7e819701e", "8a67eec929724c53", "b8db443146ff112d",
                                  "71ac186b8f81f6e0", "51db6bd97009a930", "8968511cf272223d",
                                  "2c3fad78f6b43510", "40d9d1d6ee60d915", "5bbb5d2a70af23b0"];
    let mut n = 0;
    for e in std::fs::read_dir(source).into_iter().flatten().flatten() {
        let fourni = e.path().join("theme.json");
        let Ok(octets_fournis) = std::fs::read(&fourni) else { continue };
        let cible = dossier_themes().join(e.file_name());
        let marque = cible.join(".fourni");
        let a_jour = if !cible.exists() {
            false
        } else {
            let installe = std::fs::read(cible.join("theme.json")).unwrap_or_default();
            let ancienne = std::fs::read_to_string(&marque).unwrap_or_default();
            // Pas de marque (ancienne installation) : on ne touche qu'à une copie identique
            let intacte = if ancienne.is_empty() {
                installe == octets_fournis || ANCIENNES.contains(&empreinte(&installe).as_str())
            } else {
                empreinte(&installe) == ancienne.trim()
            };
            !intacte || installe == octets_fournis
        };
        if a_jour {
            if !marque.exists() && std::fs::read(cible.join("theme.json")).ok().as_deref() == Some(&octets_fournis[..]) {
                let _ = std::fs::write(&marque, empreinte(&octets_fournis));
            }
            continue;
        }
        match copier_dossier(&e.path(), &cible) {
            Ok(()) => {
                let _ = std::fs::write(&marque, empreinte(&octets_fournis));
                n += 1;
            }
            Err(err) => log::warn!("thème {:?} non copié : {err}", e.file_name()),
        }
    }
    n
}

/// Dossier des thèmes fournis : `themes` à côté de cryo.exe (installation),
/// ou `assets/themes` du projet (développement).
pub fn trouver_themes_fournis() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut d = exe.parent().map(Path::to_path_buf);
    for _ in 0..5 {
        let x = d?;
        for c in [x.join("themes"), x.join("assets").join("themes")] {
            if c.is_dir() {
                return Some(c);
            }
        }
        d = x.parent().map(Path::to_path_buf);
    }
    None
}
