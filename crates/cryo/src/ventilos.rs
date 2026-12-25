//! Ventilateurs, façon Fan Control (réécrit pour Cryo, rien n'est repris :
//! Fan Control n'est pas open source) : des **courbes** (graphique,
//! linéaire, fixe, mélange de courbes, synchro sur un autre ventilateur) et
//! des **contrôles** (chaque ventilateur réglable), chacun suivant une courbe
//! avec ses propres réglages (montée / descente progressives, vitesse
//! minimale, vitesse de démarrage, décalage).
//!
//! Le pilotage passe par LibreHardwareMonitor (auxiliaire `cryo-capteurs.exe`).
//! Sécurité : processeur ou GPU au-delà de 90 °C, tout ce que Cryo pilote
//! passe à 100 % ; une pompe ne descend jamais sous 60 % ; si Cryo se ferme
//! ou ne donne plus de nouvelles, la carte mère reprend la main.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cryo_rendu::capteurs::lhm::{self, CapteurLhm};
use cryo_rendu::capteurs::ValeursCapteurs;
use cryo_rendu::Capteurs;
use serde::{Deserialize, Serialize};

/// Au-delà : tout à fond.
pub const ALERTE: f32 = 90.0;
/// Vitesse minimale d'une pompe (watercooling) pilotée par Cryo.
pub const POMPE_MIN: f32 = 60.0;

/// Genres de courbes : (identifiant, nom).
pub const GENRES: &[(&str, &str)] = &[
    ("graphique", "Graphique"),
    ("lineaire", "Linéaire"),
    ("fixe", "Fixe"),
    ("melange", "Mélange"),
    ("synchro", "Synchro"),
];

/// Fonctions d'un mélange de courbes.
pub const FONCTIONS: &[(&str, &str)] = &[("max", "Maximum"), ("min", "Minimum"), ("moyenne", "Moyenne"), ("somme", "Somme")];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Courbe {
    pub id: String,
    pub nom: String,
    /// graphique, lineaire, fixe, melange, synchro
    pub genre: String,
    /// Température suivie (identifiant Cryo : cpu.temperature, lhm:…).
    pub source: String,
    /// Graphique : points (°C, %).
    pub points: Vec<(f32, f32)>,
    /// Linéaire : de (t_min, p_min) à (t_max, p_max).
    pub t_min: f32,
    pub t_max: f32,
    pub p_min: f32,
    pub p_max: f32,
    /// Fixe : vitesse.
    pub fixe: f32,
    /// Mélange : fonction et courbes mélangées.
    pub fonction: String,
    pub courbes: Vec<String>,
    /// Synchro : contrôle suivi et décalage.
    pub controle: String,
    pub decalage: f32,
    /// La température doit changer d'au moins ça (°C)…
    pub hysteresis: f32,
    /// …pendant au moins ça (secondes) pour que la courbe réagisse.
    pub reponse: f32,
}

impl Default for Courbe {
    fn default() -> Self {
        Self {
            id: String::new(), nom: String::new(), genre: "graphique".into(), source: "cpu.temperature".into(),
            points: courbe_defaut(), t_min: 40.0, t_max: 80.0, p_min: 30.0, p_max: 100.0, fixe: 50.0,
            fonction: "max".into(), courbes: Vec::new(), controle: String::new(), decalage: 0.0,
            hysteresis: 2.0, reponse: 2.0,
        }
    }
}

/// Nombre de points d'une courbe graphique (l'éditeur en montre 5).
pub const POINTS: usize = 5;

pub fn courbe_defaut() -> Vec<(f32, f32)> {
    vec![(30.0, 25.0), (50.0, 35.0), (65.0, 55.0), (75.0, 80.0), (85.0, 100.0)]
}

/// Courbes toutes prêtes : (identifiant, nom, points).
pub fn profils() -> Vec<(&'static str, &'static str, Vec<(f32, f32)>)> {
    vec![
        ("silence", "Silencieux", vec![(30.0, 20.0), (55.0, 25.0), (70.0, 45.0), (80.0, 70.0), (88.0, 100.0)]),
        ("equilibre", "Équilibré", courbe_defaut()),
        ("performance", "Performance", vec![(30.0, 40.0), (45.0, 50.0), (60.0, 70.0), (70.0, 90.0), (78.0, 100.0)]),
    ]
}

impl Courbe {
    pub fn normaliser(&mut self) {
        if self.points.len() != POINTS {
            self.points = courbe_defaut();
        }
        self.points.sort_by(|a, b| a.0.total_cmp(&b.0));
        if self.t_max <= self.t_min {
            self.t_max = self.t_min + 1.0;
        }
    }
}

/// Un ventilateur réglable et ce qu'il suit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controle {
    /// Identifiant LibreHardwareMonitor du capteur « Control ».
    pub id: String,
    /// Nom choisi (vide : celui de LibreHardwareMonitor).
    pub nom: String,
    /// Courbe suivie (vide : la carte mère décide, comme sans Cryo).
    pub courbe: String,
    /// Montée / descente au plus de tant de % par seconde (0 : immédiat).
    pub montee: f32,
    pub descente: f32,
    /// En dessous, la vitesse est relevée à ce minimum…
    pub minimum: f32,
    /// …ou mise à 0 si l'arrêt est permis.
    pub arret: bool,
    /// Vitesse donnée 2 s au démarrage quand le ventilateur était arrêté.
    pub demarrage: f32,
    /// Ajouté à la courbe (%).
    pub decalage: f32,
}

impl Default for Controle {
    fn default() -> Self {
        Self { id: String::new(), nom: String::new(), courbe: String::new(), montee: 0.0, descente: 8.0, minimum: 0.0, arret: false, demarrage: 50.0, decalage: 0.0 }
    }
}

/// Ancien réglage (Cryo 0.2) : repris en courbe + contrôle.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AncienReglage {
    pub id: String,
    pub nom: String,
    pub mode: String,
    pub fixe: f32,
    pub source: String,
    pub points: Vec<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigVentilos {
    /// Cryo pilote les ventilateurs (sinon tout reste en automatique).
    pub actif: bool,
    pub controles: Vec<Controle>,
    pub courbes: Vec<Courbe>,
    /// Réglages de Cryo 0.2, convertis au chargement.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reglages: Vec<AncienReglage>,
}

impl ConfigVentilos {
    /// Convertit les réglages de Cryo 0.2 (une fois).
    pub fn migrer(&mut self) {
        for r in std::mem::take(&mut self.reglages) {
            let courbe = match r.mode.as_str() {
                "fixe" => {
                    let id = self.nouvel_id();
                    self.courbes.push(Courbe { id: id.clone(), nom: format!("Fixe {:.0} %", r.fixe), genre: "fixe".into(), fixe: r.fixe, ..Default::default() });
                    id
                }
                "courbe" => {
                    let id = self.nouvel_id();
                    let points = if r.points.len() == POINTS { r.points.clone() } else { courbe_defaut() };
                    let source = if r.source.is_empty() { "cpu.temperature".to_string() } else { r.source.clone() };
                    self.courbes.push(Courbe { id: id.clone(), nom: "Courbe".into(), genre: "graphique".into(), source, points, ..Default::default() });
                    id
                }
                _ => String::new(),
            };
            self.controle_mut(&r.id).courbe = courbe;
        }
    }

    pub fn nouvel_id(&self) -> String {
        (1..).map(|n| format!("c{n}")).find(|id| !self.courbes.iter().any(|c| &c.id == id)).unwrap()
    }

    pub fn controle(&self, id: &str) -> Controle {
        self.controles.iter().find(|c| c.id == id).cloned().unwrap_or_else(|| Controle { id: id.into(), ..Default::default() })
    }

    pub fn controle_mut(&mut self, id: &str) -> &mut Controle {
        if !self.controles.iter().any(|c| c.id == id) {
            self.controles.push(Controle { id: id.into(), ..Default::default() });
        }
        self.controles.iter_mut().find(|c| c.id == id).unwrap()
    }

    pub fn courbe(&self, id: &str) -> Option<&Courbe> {
        self.courbes.iter().find(|c| c.id == id)
    }

    pub fn courbe_mut(&mut self, id: &str) -> Option<&mut Courbe> {
        self.courbes.iter_mut().find(|c| c.id == id)
    }

    /// Nouvelle courbe d'un genre ; renvoie son identifiant.
    pub fn ajouter_courbe(&mut self, genre: &str) -> String {
        let id = self.nouvel_id();
        let nom = GENRES.iter().find(|g| g.0 == genre).map(|g| g.1).unwrap_or("Courbe");
        let n = self.courbes.iter().filter(|c| c.genre == genre).count() + 1;
        self.courbes.push(Courbe { id: id.clone(), nom: format!("{nom} {n}"), genre: genre.into(), ..Default::default() });
        id
    }

    /// Supprime une courbe ; les contrôles qui la suivaient repassent en automatique.
    pub fn supprimer_courbe(&mut self, id: &str) {
        self.courbes.retain(|c| c.id != id);
        for c in &mut self.courbes {
            c.courbes.retain(|x| x != id);
        }
        for c in &mut self.controles {
            if c.courbe == id {
                c.courbe.clear();
            }
        }
    }
}

/// Vitesse donnée par un graphique à une température (interpolation linéaire).
pub fn sur_courbe(points: &[(f32, f32)], t: f32) -> f32 {
    let mut p: Vec<(f32, f32)> = points.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    match p.as_slice() {
        [] => 100.0,
        [seul] => seul.1,
        _ => {
            if t <= p[0].0 {
                return p[0].1;
            }
            for w in p.windows(2) {
                let (a, b) = (w[0], w[1]);
                if t <= b.0 {
                    let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
                    return a.1 + (b.1 - a.1) * k;
                }
            }
            p[p.len() - 1].1
        }
    }
    .clamp(0.0, 100.0)
}

/// Température « retenue » par une courbe (hystérésis + temps de réponse).
#[derive(Clone, Debug, Default)]
pub struct Retenue {
    pub t: Option<f32>,
    /// Depuis quand la température s'écarte assez de `t`.
    ecart_depuis: Option<Instant>,
}

impl Retenue {
    pub fn suivre(&mut self, t: f32, hysteresis: f32, reponse: f32) -> f32 {
        match self.t {
            None => {
                self.t = Some(t);
                t
            }
            Some(r) => {
                if (t - r).abs() >= hysteresis.max(0.0) {
                    let depuis = *self.ecart_depuis.get_or_insert_with(Instant::now);
                    if depuis.elapsed().as_secs_f32() >= reponse.max(0.0) {
                        self.t = Some(t);
                        self.ecart_depuis = None;
                    }
                } else {
                    self.ecart_depuis = None;
                }
                self.t.unwrap()
            }
        }
    }
}

/// Évalue une courbe (récursif pour les mélanges, sans boucle infinie).
pub fn evaluer(cfg: &ConfigVentilos, id: &str, v: &ValeursCapteurs, retenues: &mut HashMap<String, Retenue>, commandes: &HashMap<String, f32>, profondeur: u8) -> Option<f32> {
    if profondeur > 8 {
        return None;
    }
    let c = cfg.courbe(id)?;
    let temp = |ret: &mut HashMap<String, Retenue>| -> Option<f32> {
        let t = v.valeur(&c.source)?;
        Some(ret.entry(c.id.clone()).or_default().suivre(t, c.hysteresis, c.reponse))
    };
    let r = match c.genre.as_str() {
        "fixe" => c.fixe,
        "graphique" => match temp(retenues) {
            Some(t) => sur_courbe(&c.points, t),
            None => 70.0, // température perdue : prudence
        },
        "lineaire" => match temp(retenues) {
            Some(t) => {
                let k = ((t - c.t_min) / (c.t_max - c.t_min).max(0.1)).clamp(0.0, 1.0);
                c.p_min + (c.p_max - c.p_min) * k
            }
            None => 70.0,
        },
        "melange" => {
            let vals: Vec<f32> = c.courbes.iter().filter_map(|x| evaluer(cfg, x, v, retenues, commandes, profondeur + 1)).collect();
            if vals.is_empty() {
                return None;
            }
            match c.fonction.as_str() {
                "min" => vals.iter().copied().fold(f32::MAX, f32::min),
                "moyenne" => vals.iter().sum::<f32>() / vals.len() as f32,
                "somme" => vals.iter().sum::<f32>(),
                _ => vals.iter().copied().fold(0.0, f32::max),
            }
        }
        "synchro" => commandes.get(&c.controle).copied()? + c.decalage,
        _ => return None,
    };
    Some(r.clamp(0.0, 100.0))
}

/// Applique les réglages d'un contrôle à la valeur voulue (sans le
/// rythme de montée/descente, appliqué dans la boucle).
pub fn borner(ctl: &Controle, voulu: f32) -> f32 {
    let v = (voulu + ctl.decalage).clamp(0.0, 100.0);
    if v < ctl.minimum {
        if ctl.arret && v <= 0.5 { 0.0 } else { ctl.minimum }
    } else {
        v
    }
}

/// Un ventilateur vu par Cryo.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ventilo {
    pub id: String,
    pub nom: String,
    pub materiel: String,
    /// Vitesse demandée actuelle (%), lue par LibreHardwareMonitor.
    pub pourcent: Option<f32>,
    pub tours: Option<f32>,
    /// Ce que Cryo demande (None : automatique).
    pub cible: Option<f32>,
    /// Le matériel n'applique pas ce que Cryo demande.
    pub refuse: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EtatVentilos {
    pub ventilos: Vec<Ventilo>,
    /// Températures qu'on peut suivre : (identifiant, nom, valeur).
    pub sources: Vec<(String, String, f32)>,
    /// Valeur actuelle de chaque courbe.
    pub courbes: HashMap<String, f32>,
    pub message: String,
    pub alerte: bool,
    /// Température la plus haute (processeur, GPU).
    pub chaud: f32,
}

/// Le capteur de vitesse (tr/min) qui va avec un capteur « Control ».
fn tours(capteurs: &[CapteurLhm], id: &str) -> Option<f32> {
    let fan = id.replace("/control/", "/fan/");
    capteurs.iter().find(|c| c.id == fan).and_then(|c| c.valeur)
}

/// Températures proposées comme source d'une courbe.
pub fn sources(capteurs: &[CapteurLhm], v: &ValeursCapteurs) -> Vec<(String, String, f32)> {
    let mut s = Vec::new();
    for (cle, nom) in [
        ("cpu.temperature", "Processeur"),
        ("gpu.temperature", "Carte graphique"),
        ("gpu.point_chaud", "Point chaud GPU"),
        ("carte_mere.temperature", "Carte mère"),
        ("carte_mere.chipset", "Chipset"),
    ] {
        if let Some(x) = v.valeur(cle) {
            s.push((cle.to_string(), nom.to_string(), x));
        }
    }
    for c in capteurs.iter().filter(|c| c.genre == "Temperature") {
        if let Some(x) = c.valeur.filter(|x| *x > 0.0) {
            s.push((format!("lhm:{}", c.id), format!("{} · {}", c.materiel, c.nom), x));
        }
    }
    s
}

fn est_pompe(nom: &str) -> bool {
    let n = nom.to_lowercase();
    n.contains("pump") || n.contains("pompe") || n.contains("aio")
}

/// Fil des ventilateurs : une décision par seconde.
pub fn demarrer(config: Arc<Mutex<ConfigVentilos>>, etat: Arc<Mutex<EtatVentilos>>) {
    std::thread::Builder::new().name("ventilos".into()).spawn(move || {
        // Ce qui a été envoyé : id -> (%, quand)
        let mut envoye: HashMap<String, (f32, Instant)> = HashMap::new();
        // Valeur avant rythme de montée/descente, et démarrage en cours
        let mut actuel: HashMap<String, f32> = HashMap::new();
        let mut demarre: HashMap<String, Instant> = HashMap::new();
        // Écart persistant entre demandé et lu : id -> depuis quand
        let mut ecart: HashMap<String, Instant> = HashMap::new();
        let mut retenues: HashMap<String, Retenue> = HashMap::new();
        let mut dernier_vivant = Instant::now();
        let mut derniere = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let dt = derniere.elapsed().as_secs_f32().min(5.0);
            derniere = Instant::now();
            let cfg = config.lock().unwrap().clone();
            let mut capteurs = lhm::derniers();
            let demo_actif = capteurs.is_empty() && std::env::var_os("CRYO_DEMO").is_some();
            if demo_actif {
                capteurs = demo();
            }
            let v = lhm::associer(&capteurs);
            let chaud = ["cpu.temperature", "gpu.temperature"].iter().filter_map(|k| v.valeur(k)).fold(0.0f32, f32::max);
            let alerte = chaud >= ALERTE;
            let controles: Vec<&CapteurLhm> = capteurs.iter().filter(|c| c.controle).collect();
            // Valeurs des courbes (les synchros utilisent les commandes de l'image d'avant)
            let commandes: HashMap<String, f32> = actuel.clone();
            let mut valeurs_courbes = HashMap::new();
            for c in &cfg.courbes {
                if let Some(x) = evaluer(&cfg, &c.id, &v, &mut retenues, &commandes, 0) {
                    valeurs_courbes.insert(c.id.clone(), x);
                }
            }
            let mut ventilos = Vec::new();
            for c in &controles {
                let ctl = cfg.controle(&c.id);
                let voulu = if cfg.actif && !ctl.courbe.is_empty() { valeurs_courbes.get(&ctl.courbe).copied() } else { None };
                match voulu {
                    Some(x) => {
                        let mut p = borner(&ctl, x);
                        if est_pompe(&c.nom) {
                            p = p.max(POMPE_MIN);
                        }
                        // Rythme de montée / descente
                        let avant = actuel.get(&c.id).copied().unwrap_or(c.valeur.unwrap_or(p));
                        if p > avant && ctl.montee > 0.0 {
                            p = p.min(avant + ctl.montee * dt);
                        } else if p < avant && ctl.descente > 0.0 {
                            p = p.max(avant - ctl.descente * dt);
                        }
                        if alerte {
                            p = 100.0;
                        }
                        actuel.insert(c.id.clone(), p);
                        // Démarrage : vitesse de lancement 2 s quand il était arrêté
                        let mut envoi = p;
                        if avant <= 0.5 && p > 0.5 && ctl.demarrage > p {
                            demarre.insert(c.id.clone(), Instant::now());
                        }
                        if demarre.get(&c.id).map(|t| t.elapsed() < Duration::from_secs(2)).unwrap_or(false) {
                            envoi = envoi.max(ctl.demarrage);
                        }
                        let envoi = envoi.round();
                        let renvoyer = match envoye.get(&c.id) {
                            Some((a, t)) => (*a - envoi).abs() >= 1.0 || t.elapsed() > Duration::from_secs(10),
                            None => true,
                        };
                        if renvoyer {
                            if envoye.get(&c.id).map(|e| (e.0 - envoi).abs() >= 1.0).unwrap_or(true) {
                                log::info!("ventilateur {} → {envoi:.0} %", c.nom);
                            }
                            lhm::commander(format!("fixer|{}|{}", c.id, envoi));
                            envoye.insert(c.id.clone(), (envoi, Instant::now()));
                        }
                    }
                    None => {
                        actuel.remove(&c.id);
                        if envoye.remove(&c.id).is_some() {
                            log::info!("ventilateur {} → automatique", c.nom);
                            lhm::commander(format!("auto|{}", c.id));
                        }
                    }
                }
                // Le matériel applique-t-il la commande ? (valeur lue loin de la demande pendant 8 s)
                let cible = envoye.get(&c.id).map(|e| e.0);
                let loin = match (cible, c.valeur) {
                    (Some(d), Some(lu)) => !demo_actif && (d - lu).abs() > 12.0 && envoye.get(&c.id).map(|e| e.1.elapsed() > Duration::from_secs(3)).unwrap_or(false),
                    _ => false,
                };
                if loin {
                    let depuis = *ecart.entry(c.id.clone()).or_insert_with(Instant::now);
                    if depuis.elapsed() > Duration::from_secs(8) && depuis.elapsed() < Duration::from_secs(10) {
                        log::warn!("ventilateur {} : demandé {:.0} %, lu {:.0} % — le matériel ne suit pas", c.nom, cible.unwrap_or(0.0), c.valeur.unwrap_or(0.0));
                    }
                } else {
                    ecart.remove(&c.id);
                }
                ventilos.push(Ventilo {
                    id: c.id.clone(),
                    nom: if ctl.nom.is_empty() { c.nom.clone() } else { ctl.nom.clone() },
                    materiel: c.materiel.clone(),
                    pourcent: c.valeur,
                    tours: tours(&capteurs, &c.id),
                    cible,
                    refuse: ecart.get(&c.id).map(|t| t.elapsed() > Duration::from_secs(8)).unwrap_or(false),
                });
            }
            if !envoye.is_empty() && dernier_vivant.elapsed() > Duration::from_secs(5) {
                lhm::commander("vivant");
                dernier_vivant = Instant::now();
            }
            let mut e = etat.lock().unwrap();
            e.message = if capteurs.is_empty() {
                "Pas de capteurs : l'auxiliaire LibreHardwareMonitor n'a encore rien envoyé".into()
            } else if ventilos.is_empty() {
                "Aucun ventilateur réglable trouvé : lance Cryo en administrateur avec le pilote PawnIO installé".into()
            } else if alerte && cfg.actif {
                "Température élevée : ventilateurs à 100 %".into()
            } else if cfg.actif {
                "ventilateur(s) réglable(s)".into()
            } else {
                "Pilotage désactivé : la carte mère garde la main".into()
            };
            e.alerte = alerte && cfg.actif;
            e.chaud = chaud;
            e.sources = sources(&capteurs, &v);
            e.courbes = valeurs_courbes;
            e.ventilos = ventilos;
        }
    }).expect("fil ventilos");
}

/// Capteurs inventés pour les captures d'écran (CRYO_DEMO).
fn demo() -> Vec<CapteurLhm> {
    let c = |id: &str, mat: &str, tm: &str, nom: &str, genre: &str, v: f32, controle: bool| CapteurLhm {
        id: id.into(), materiel: mat.into(), type_materiel: tm.into(), nom: nom.into(), genre: genre.into(), valeur: Some(v), controle,
    };
    let carte = "Nuvoton NCT6687D";
    vec![
        c("/amdcpu/0/temperature/2", "AMD Ryzen 5 8400F", "Cpu", "Core (Tctl/Tdie)", "Temperature", 47.0, false),
        c("/gpu-amd/0/temperature/0", "AMD Radeon RX 6600 XT", "GpuAmd", "GPU Core", "Temperature", 39.0, false),
        c("/gpu-amd/0/fan/0", "AMD Radeon RX 6600 XT", "GpuAmd", "GPU Fan", "Fan", 0.0, false),
        c("/gpu-amd/0/control/0", "AMD Radeon RX 6600 XT", "GpuAmd", "GPU Fan", "Control", 0.0, true),
        c("/lpc/nct6687d/0/fan/0", carte, "SuperIO", "CPU Fan", "Fan", 1180.0, false),
        c("/lpc/nct6687d/0/control/0", carte, "SuperIO", "CPU Fan", "Control", 42.0, true),
        c("/lpc/nct6687d/0/fan/1", carte, "SuperIO", "Pump Fan", "Fan", 2650.0, false),
        c("/lpc/nct6687d/0/control/1", carte, "SuperIO", "Pump Fan", "Control", 100.0, true),
        c("/lpc/nct6687d/0/fan/2", carte, "SuperIO", "System Fan #1", "Fan", 920.0, false),
        c("/lpc/nct6687d/0/control/2", carte, "SuperIO", "System Fan #1", "Control", 35.0, true),
        c("/lpc/nct6687d/0/fan/3", carte, "SuperIO", "System Fan #2", "Fan", 905.0, false),
        c("/lpc/nct6687d/0/control/3", carte, "SuperIO", "System Fan #2", "Control", 35.0, true),
        c("/lpc/nct6687d/0/temperature/1", carte, "SuperIO", "System", "Temperature", 33.0, false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courbe() {
        let p = vec![(30.0, 20.0), (70.0, 60.0), (90.0, 100.0)];
        assert_eq!(sur_courbe(&p, 10.0), 20.0);
        assert_eq!(sur_courbe(&p, 50.0), 40.0);
        assert_eq!(sur_courbe(&p, 80.0), 80.0);
        assert_eq!(sur_courbe(&p, 120.0), 100.0);
        assert_eq!(sur_courbe(&[], 50.0), 100.0);
    }

    #[test]
    fn genres_de_courbes() {
        let mut cfg = ConfigVentilos::default();
        let mut v = ValeursCapteurs::default();
        v.0.insert("cpu.temperature".into(), 60.0);
        v.0.insert("gpu.temperature".into(), 50.0);
        let mut r = HashMap::new();
        let cmd: HashMap<String, f32> = [("ctl".to_string(), 42.0)].into();
        let lin = cfg.ajouter_courbe("lineaire"); // 40→80 °C : 30→100 %
        let fixe = cfg.ajouter_courbe("fixe");
        cfg.courbe_mut(&fixe).unwrap().fixe = 80.0;
        let gpu = cfg.ajouter_courbe("lineaire");
        cfg.courbe_mut(&gpu).unwrap().source = "gpu.temperature".into();
        assert_eq!(evaluer(&cfg, &lin, &v, &mut r, &cmd, 0), Some(65.0));
        let mel = cfg.ajouter_courbe("melange");
        cfg.courbe_mut(&mel).unwrap().courbes = vec![lin.clone(), gpu.clone()];
        assert_eq!(evaluer(&cfg, &mel, &v, &mut r, &cmd, 0), Some(65.0), "max(65, 47.5)");
        cfg.courbe_mut(&mel).unwrap().fonction = "min".into();
        assert_eq!(evaluer(&cfg, &mel, &v, &mut r, &cmd, 0), Some(47.5));
        let syn = cfg.ajouter_courbe("synchro");
        { let s = cfg.courbe_mut(&syn).unwrap(); s.controle = "ctl".into(); s.decalage = 10.0; }
        assert_eq!(evaluer(&cfg, &syn, &v, &mut r, &cmd, 0), Some(52.0));
        // Un mélange qui se contient lui-même ne boucle pas
        cfg.courbe_mut(&mel).unwrap().courbes.push(mel.clone());
        assert!(evaluer(&cfg, &mel, &v, &mut r, &cmd, 0).is_some());
        cfg.supprimer_courbe(&lin);
        assert!(cfg.courbe(&lin).is_none());
    }

    #[test]
    fn reglages_du_controle() {
        let mut c = Controle { minimum: 25.0, ..Default::default() };
        assert_eq!(borner(&c, 10.0), 25.0);
        c.arret = true;
        assert_eq!(borner(&c, 0.0), 0.0);
        assert_eq!(borner(&c, 10.0), 25.0);
        c.decalage = -10.0;
        assert_eq!(borner(&c, 60.0), 50.0);
    }

    #[test]
    fn hysteresis() {
        let mut r = Retenue::default();
        assert_eq!(r.suivre(50.0, 3.0, 0.0), 50.0);
        assert_eq!(r.suivre(52.0, 3.0, 0.0), 50.0, "écart trop petit");
        assert_eq!(r.suivre(54.0, 3.0, 0.0), 54.0);
    }

    #[test]
    fn migration() {
        let mut cfg = ConfigVentilos { actif: true, reglages: vec![
            AncienReglage { id: "a".into(), mode: "fixe".into(), fixe: 100.0, ..Default::default() },
            AncienReglage { id: "b".into(), mode: "courbe".into(), source: "gpu.temperature".into(), ..Default::default() },
            AncienReglage { id: "c".into(), mode: "auto".into(), ..Default::default() },
        ], ..Default::default() };
        cfg.migrer();
        assert!(cfg.reglages.is_empty());
        assert_eq!(cfg.courbes.len(), 2);
        assert_eq!(cfg.courbe(&cfg.controle("a").courbe).unwrap().fixe, 100.0);
        assert_eq!(cfg.courbe(&cfg.controle("b").courbe).unwrap().source, "gpu.temperature");
        assert!(cfg.controle("c").courbe.is_empty());
    }
}
