//! Capteurs matériels via l'auxiliaire `cryo-capteurs.exe` (LibreHardwareMonitor).
//!
//! L'auxiliaire écrit une ligne JSON par lecture sur sa sortie standard ; un
//! fil de Cryo les lit et garde la dernière. Ici on traduit les noms de
//! LibreHardwareMonitor en identifiants Cryo stables (`cpu.temperature`,
//! `gpu.charge`, `pompe`…), et chaque capteur reste aussi accessible tel quel
//! sous `lhm:<identifiant>`.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::ValeursCapteurs;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CapteurLhm {
    pub id: String,
    pub materiel: String,
    pub type_materiel: String,
    pub nom: String,
    #[serde(rename = "type")]
    pub genre: String,
    pub valeur: Option<f32>,
    /// Capteur « Control » réglable (vitesse d'un ventilateur, en %).
    #[serde(default)]
    pub controle: bool,
}

/// Commandes en attente pour l'auxiliaire (pilotage des ventilateurs).
static COMMANDES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Dernière lecture complète (pour la page Ventilateurs).
static DERNIERS: Mutex<Vec<CapteurLhm>> = Mutex::new(Vec::new());

/// Envoie une commande à l'auxiliaire (« fixer|id|pct », « auto|id »,
/// « vivant ») ; elle part à la prochaine lecture des capteurs.
pub fn commander(ligne: impl Into<String>) {
    let mut c = COMMANDES.lock().unwrap();
    if c.len() < 256 {
        c.push(ligne.into());
    }
}

/// Derniers capteurs lus par l'auxiliaire.
pub fn derniers() -> Vec<CapteurLhm> {
    DERNIERS.lock().unwrap().clone()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct InfoLhm {
    pub admin: bool,
    /// "oui", "non" ou "inconnu".
    pub pawnio: String,
    pub lhm: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Ligne {
    Info { info: InfoLhm },
    Capteurs { capteurs: Vec<CapteurLhm> },
    Erreur { erreur: String },
}

#[derive(Debug)]
pub enum Message {
    Info(InfoLhm),
    Lecture(Vec<CapteurLhm>),
    Erreur(String),
}

/// Interprète une ligne de l'auxiliaire.
pub fn lire_ligne(ligne: &str) -> Option<Message> {
    match serde_json::from_str::<Ligne>(ligne.trim()).ok()? {
        Ligne::Info { info } => Some(Message::Info(info)),
        Ligne::Capteurs { capteurs } => Some(Message::Lecture(capteurs)),
        Ligne::Erreur { erreur } => Some(Message::Erreur(erreur)),
    }
}

/// Transforme un nom en morceau d'identifiant : "System Fan #1" -> "system_fan_1".
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// Les iGPU intégrés au processeur (« AMD Radeon(TM) Graphics »…) passent
/// après la carte graphique dédiée.
fn est_gpu_integre(nom: &str) -> bool {
    let n = nom.to_lowercase();
    n.contains("(tm) graphics") || n.contains("uhd graphics") || n.contains("iris") || n == "amd radeon graphics"
}

/// Valeur exploitable d'un capteur. Sans droits administrateur,
/// LibreHardwareMonitor renvoie 0 au lieu de « pas de valeur » pour le
/// processeur : une température, une fréquence ou (pour le CPU) une puissance
/// nulle est impossible sur un PC allumé, on l'écarte. Un ventilateur à
/// 0 tr/min, lui, est possible (arrêté).
fn valeur_utile(c: &CapteurLhm) -> Option<f32> {
    let x = c.valeur.filter(|x| x.is_finite())?;
    let nul_impossible = match c.genre.as_str() {
        "Temperature" | "Clock" => true,
        "Power" => c.type_materiel == "Cpu",
        "Voltage" => true,
        _ => false,
    };
    if nul_impossible && x <= 0.0 { None } else { Some(x) }
}

/// Traduit une lecture LibreHardwareMonitor en identifiants Cryo.
pub fn associer(capteurs: &[CapteurLhm]) -> ValeursCapteurs {
    let mut v = ValeursCapteurs::default();
    let val = valeur_utile;

    // Accès brut à tout capteur
    for c in capteurs {
        if let Some(x) = val(c) {
            v.0.insert(format!("lhm:{}", c.id), x);
        }
    }

    // --- Processeur ---------------------------------------------------------
    let cpu: Vec<&CapteurLhm> = capteurs.iter().filter(|c| c.type_materiel == "Cpu").collect();
    let priorite_temp = ["Core (Tctl/Tdie)", "CPU Package", "Core (Tctl)", "Core (Tdie)", "Package", "Tdie", "Tctl"];
    let temp_cpu = priorite_temp.iter()
        .find_map(|n| cpu.iter().find(|c| c.genre == "Temperature" && c.nom == *n).and_then(|c| val(c)))
        .or_else(|| cpu.iter().filter(|c| c.genre == "Temperature").filter_map(|c| val(c)).reduce(f32::max));
    if let Some(t) = temp_cpu {
        v.0.insert("cpu.temperature".into(), t);
    }
    if let Some(x) = cpu.iter().find(|c| c.genre == "Load" && c.nom == "CPU Total").and_then(|c| val(c)) {
        v.0.insert("cpu.charge".into(), x);
    }
    // Fréquence : moyenne des « Core #N » (pas les « (Effective) »), sinon « Cores (Average) »
    let freq: Vec<f32> = cpu.iter()
        .filter(|c| c.genre == "Clock" && c.nom.starts_with("Core #") && !c.nom.contains('('))
        .filter_map(|c| val(c)).collect();
    if !freq.is_empty() {
        v.0.insert("cpu.frequence".into(), freq.iter().sum::<f32>() / freq.len() as f32);
    } else if let Some(x) = cpu.iter().find(|c| c.genre == "Clock" && c.nom == "Cores (Average)").and_then(|c| val(c)) {
        v.0.insert("cpu.frequence".into(), x);
    }
    if let Some(x) = cpu.iter().find(|c| c.genre == "Power" && (c.nom == "Package" || c.nom == "CPU Package")).and_then(|c| val(c)) {
        v.0.insert("cpu.puissance".into(), x);
    }

    // --- Carte graphique (la dédiée d'abord) ---------------------------------
    let mut gpus: Vec<&str> = Vec::new();
    for c in capteurs.iter().filter(|c| c.type_materiel.starts_with("Gpu")) {
        if !gpus.contains(&c.materiel.as_str()) {
            gpus.push(&c.materiel);
        }
    }
    gpus.sort_by_key(|n| est_gpu_integre(n));
    for (rang, nom_gpu) in gpus.iter().enumerate() {
        let prefixe = if rang == 0 { "gpu".to_string() } else { format!("gpu{}", rang + 1) };
        let du_gpu = |genre: &str, nom: &str| capteurs.iter()
            .find(|c| c.materiel == *nom_gpu && c.genre == genre && c.nom == nom)
            .and_then(|c| val(c));
        for (cle, genre, nom) in [
            ("temperature", "Temperature", "GPU Core"),
            ("point_chaud", "Temperature", "GPU Hot Spot"),
            ("memoire_temperature", "Temperature", "GPU Memory"),
            ("charge", "Load", "GPU Core"),
            ("frequence", "Clock", "GPU Core"),
            ("ventilateur", "Fan", "GPU Fan"),
            ("puissance", "Power", "GPU Package"),
        ] {
            if let Some(x) = du_gpu(genre, nom) {
                v.0.insert(format!("{prefixe}.{cle}"), x);
            }
        }
    }

    // --- Carte mère : ventilateurs, pompe, températures ----------------------
    let carte: Vec<&CapteurLhm> = capteurs.iter()
        .filter(|c| c.type_materiel == "SuperIO" || c.type_materiel == "EmbeddedController")
        .collect();
    let mut n = 0;
    for c in carte.iter().filter(|c| c.genre == "Fan") {
        let Some(x) = val(c) else { continue };
        n += 1;
        v.0.insert(format!("ventilateur.{n}"), x);
        let s = slug(&c.nom);
        if s.contains("pump") || s.contains("pompe") {
            v.0.entry("pompe".into()).or_insert(x);
        } else {
            v.0.insert(format!("ventilateur.{s}"), x);
        }
    }
    for (cle, noms) in [
        ("carte_mere.temperature", &["System", "Motherboard"][..]),
        ("carte_mere.vrm", &["VRM MOS", "VRM"][..]),
        ("carte_mere.chipset", &["Chipset", "PCH"][..]),
    ] {
        if let Some(x) = noms.iter().find_map(|nom| carte.iter().find(|c| c.genre == "Temperature" && c.nom == *nom).and_then(|c| val(c))) {
            v.0.insert(cle.into(), x);
        }
    }
    // Pompe d'un AIO connectée en USB (contrôleur), si la carte mère n'en voit pas
    if !v.0.contains_key("pompe") {
        if let Some(x) = capteurs.iter()
            .find(|c| c.type_materiel == "Cooler" && c.genre == "Fan" && slug(&c.nom).contains("pump"))
            .and_then(|c| val(c)) {
            v.0.insert("pompe".into(), x);
        }
    }
    v
}

/// Cherche l'auxiliaire : à côté de Cryo (outils/lhm), puis dans le dossier courant.
pub fn trouver_auxiliaire() -> Option<PathBuf> {
    let nom = "cryo-capteurs.exe";
    let mut dossiers = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().map(Path::to_path_buf);
        // target\release\cryo-test.exe -> remonter jusqu'au projet
        for _ in 0..4 {
            if let Some(x) = d {
                dossiers.push(x.join("outils").join("lhm"));
                dossiers.push(x.clone());
                d = x.parent().map(Path::to_path_buf);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dossiers.push(cwd.join("outils").join("lhm"));
    }
    dossiers.into_iter().map(|d| d.join(nom)).find(|p| p.exists())
}

/// Auxiliaire lancé en arrière-plan.
pub struct SourceLhm {
    enfant: Child,
    entree: Option<ChildStdin>,
    rx: Receiver<Message>,
    pub info: Option<InfoLhm>,
    pub derniere: Option<Vec<CapteurLhm>>,
    pub erreur: Option<String>,
}

impl SourceLhm {
    pub fn demarrer(auxiliaire: &Path, periode_ms: u32) -> std::io::Result<Self> {
        let mut cmd = Command::new(auxiliaire);
        cmd.args(["--periode", &periode_ms.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut enfant = cmd.spawn()?;
        let sortie = enfant.stdout.take().expect("sortie redirigée");
        let entree = enfant.stdin.take();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("capteurs-lhm".into()).spawn(move || {
            for ligne in BufReader::new(sortie).lines() {
                let Ok(ligne) = ligne else { break };
                if let Some(m) = lire_ligne(&ligne) {
                    if tx.send(m).is_err() {
                        break;
                    }
                }
            }
        })?;
        Ok(Self { enfant, entree, rx, info: None, derniere: None, erreur: None })
    }

    /// Récupère les messages arrivés depuis le dernier appel (non bloquant).
    pub fn actualiser(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Message::Info(i) => self.info = Some(i),
                Message::Lecture(l) => {
                    *DERNIERS.lock().unwrap() = l.clone();
                    self.derniere = Some(l);
                }
                Message::Erreur(e) => {
                    log::warn!("auxiliaire capteurs : {e}");
                    self.erreur = Some(e)
                }
            }
        }
        let commandes = std::mem::take(&mut *COMMANDES.lock().unwrap());
        if let Some(e) = self.entree.as_mut() {
            for c in commandes {
                if writeln!(e, "{c}").is_err() {
                    break;
                }
            }
            let _ = e.flush();
        }
    }

    /// Attend la première lecture (au plus `delai`).
    pub fn attendre_premiere(&mut self, delai: Duration) -> bool {
        let fin = Instant::now() + delai;
        while self.derniere.is_none() && self.erreur.is_none() && Instant::now() < fin {
            if let Ok(m) = self.rx.recv_timeout(Duration::from_millis(100)) {
                match m {
                    Message::Info(i) => self.info = Some(i),
                    Message::Lecture(l) => self.derniere = Some(l),
                    Message::Erreur(e) => self.erreur = Some(e),
                }
            }
        }
        self.derniere.is_some()
    }

    pub fn en_vie(&mut self) -> bool {
        matches!(self.enfant.try_wait(), Ok(None))
    }

    pub fn valeurs(&mut self) -> ValeursCapteurs {
        self.actualiser();
        self.derniere.as_deref().map(associer).unwrap_or_default()
    }
}

impl Drop for SourceLhm {
    fn drop(&mut self) {
        // Laisse l'auxiliaire rendre les ventilateurs à la carte mère
        if let Some(mut e) = self.entree.take() {
            let _ = writeln!(e, "quitter");
            let _ = e.flush();
            drop(e);
            let fin = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < fin {
                if !matches!(self.enfant.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}
