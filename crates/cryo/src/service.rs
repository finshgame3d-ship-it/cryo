//! Boucle d'affichage de Cryo, dans son propre fil.
//!
//! Elle ne connaît le matériel qu'à travers trois fonctions fournies au
//! démarrage (ouvrir l'écran, chercher les conflits, lire les capteurs), ce
//! qui permet de la tester entièrement avec le faux écran.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cryo_core::conflits::Analyse;
use cryo_core::encodage::Orientation;
use cryo_core::transport::Transport;
use cryo_core::{Image, OptionsEncodage, PanneauHidType2};
use cryo_rendu::theme::{Alignement, Calque, Contenu, Fond, StyleCapteur, StyleTexte};
use cryo_rendu::{Couleur, Moteur, Theme, ValeursCapteurs};

use crate::config::{self, Config};

/// Ce qui reçoit les images (le vrai écran, ou le faux dans les tests).
/// Créé et utilisé uniquement dans le fil d'affichage.
pub trait Afficheur {
    /// Envoie un canevas dessiné à la taille [`Afficheur::canevas`].
    fn afficher(&mut self, img: &Image, orientation: u32) -> Result<(), String>;
    fn modele(&self) -> Option<String>;
    /// Taille du canevas pour une orientation (320×240 par défaut).
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        if orientation % 180 == 0 { (320, 240) } else { (240, 320) }
    }
}

impl<T: Transport> Afficheur for PanneauHidType2<T> {
    fn afficher(&mut self, img: &Image, _orientation: u32) -> Result<(), String> {
        PanneauHidType2::afficher(self, img).map_err(|e| e.to_string())
    }
    fn modele(&self) -> Option<String> {
        self.infos.as_ref().map(|i| format!("{} (PM={})", i.nom_modele(), i.pm))
    }
}

/// Tous les écrans de cryo-core (Thermalright, NZXT, USB-C…).
impl Afficheur for Box<dyn cryo_core::ecrans::Ecran> {
    fn afficher(&mut self, img: &Image, orientation: u32) -> Result<(), String> {
        self.envoyer(img, orientation).map_err(|e| e.to_string())
    }
    fn modele(&self) -> Option<String> {
        Some(self.nom())
    }
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        cryo_core::ecrans::Ecran::canevas(self.as_ref(), orientation)
    }
}

pub type Ouvreur = Box<dyn FnMut(OptionsEncodage) -> Result<Box<dyn Afficheur>, String> + Send>;
pub type Scanner = Box<dyn FnMut() -> Analyse + Send>;
/// Lit les capteurs ; reçoit la période voulue (ms) pour régler la source.
pub type LecteurCapteurs = Box<dyn FnMut(u32) -> ValeursCapteurs + Send>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statut {
    Demarrage,
    Connexion,
    Connecte,
    Pause,
    /// Un autre programme écrit sur l'écran (détail : lequel).
    Conflit,
    Introuvable,
}

#[derive(Clone, Debug)]
pub struct Etat {
    pub statut: Statut,
    pub detail: String,
    pub modele: Option<String>,
    pub theme: String,
    pub images: u64,
    pub ips: f32,
    /// Problèmes non bloquants du thème (fichier manquant…).
    pub avertissements: Vec<String>,
    pub capteurs: ValeursCapteurs,
}

impl Etat {
    /// Une ligne pour l'infobulle et le menu.
    pub fn resume(&self) -> String {
        match self.statut {
            Statut::Demarrage => "Démarrage…".into(),
            Statut::Connexion => "Connexion à l'écran…".into(),
            Statut::Connecte => format!("{} — {:.0} img/s", self.theme, self.ips),
            Statut::Pause => "En pause".into(),
            Statut::Conflit => format!("En attente : {}", self.detail),
            Statut::Introuvable => "Écran introuvable".into(),
        }
    }
}

#[derive(Debug)]
pub enum Commande {
    /// La configuration a changé (thème, orientation, luminosité, pause…).
    Recharger,
    Quitter,
}

pub struct Service {
    tx: Sender<Commande>,
    pub etat: Arc<Mutex<Etat>>,
    pub config: Arc<Mutex<Config>>,
    fil: Option<JoinHandle<()>>,
}

impl Service {
    pub fn demarrer(config: Config, ouvreur: Ouvreur, scanner: Scanner, capteurs: LecteurCapteurs) -> Self {
        let etat = Arc::new(Mutex::new(Etat {
            statut: Statut::Demarrage, detail: String::new(), modele: None, theme: String::new(),
            images: 0, ips: 0.0, avertissements: vec![], capteurs: ValeursCapteurs::default(),
        }));
        let config = Arc::new(Mutex::new(config));
        let (tx, rx) = mpsc::channel();
        let (e, c) = (etat.clone(), config.clone());
        let fil = std::thread::Builder::new()
            .name("affichage".into())
            .spawn(move || Boucle::nouvelle(rx, e, c, ouvreur, scanner, capteurs).tourner())
            .expect("fil d'affichage");
        Self { tx, etat, config, fil: Some(fil) }
    }

    /// Modifie la configuration, l'enregistre et prévient la boucle.
    pub fn modifier(&self, f: impl FnOnce(&mut Config)) {
        let copie = {
            let mut c = self.config.lock().unwrap();
            f(&mut c);
            c.clone()
        };
        config::enregistrer(&copie);
        let _ = self.tx.send(Commande::Recharger);
    }

    /// Modifie un réglage qui ne concerne que l'interface (apparence…) :
    /// enregistré, sans recharger l'écran.
    pub fn modifier_interface(&self, f: impl FnOnce(&mut Config)) {
        let copie = {
            let mut c = self.config.lock().unwrap();
            f(&mut c);
            c.clone()
        };
        config::enregistrer(&copie);
    }

    /// Copie de la configuration actuelle.
    pub fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    pub fn etat(&self) -> Etat {
        self.etat.lock().unwrap().clone()
    }

    pub fn arreter(&mut self) {
        let _ = self.tx.send(Commande::Quitter);
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.arreter();
    }
}

/// Thème intégré, utilisé si aucun thème n'est lisible : l'écran reste utile.
pub fn theme_secours() -> Theme {
    let texte = |taille: f32, couleur: Couleur| StyleTexte { taille, couleur, ..StyleTexte::default() };
    let calque = |x: f32, y: f32, contenu: Contenu| Calque { nom: String::new(), visible: true, x, y, opacite: 1.0, groupe: 0, contenu };
    let capteur = |id: &str, suffixe: &str, libelle: &str| Contenu::Capteur {
        capteur: id.into(), rendu: StyleCapteur::Texte, min: 0.0, max: 100.0, decimales: 0,
        suffixe: suffixe.into(), libelle: libelle.into(), couleur: Couleur::rgb(0x7f, 0xd8, 0xff),
        couleur_piste: Couleur::rgba(255, 255, 255, 40), seuils: vec![],
        texte: StyleTexte { taille: 26.0, alignement: Alignement::Centre, ..StyleTexte::default() },
    };
    Theme {
        nom: "Secours".into(), version: 1, largeur: 320, hauteur: 240,
        fond: Fond::Degrade { haut: Couleur::rgb(0x16, 0x32, 0x4f), bas: Couleur::rgb(5, 7, 12) },
        calques: vec![
            calque(160.0, 40.0, Contenu::Horloge { format: "HH:mm".into(),
                style: StyleTexte { alignement: Alignement::Centre, ..texte(56.0, Couleur::BLANC) } }),
            calque(160.0, 112.0, Contenu::Horloge { format: "dddd d MMMM".into(),
                style: StyleTexte { alignement: Alignement::Centre, ..texte(16.0, Couleur::rgb(0xc8, 0xd2, 0xe0)) } }),
            calque(90.0, 165.0, capteur("cpu.temperature", "°", "CPU")),
            calque(230.0, 165.0, capteur("gpu.temperature", "°", "GPU")),
            calque(90.0, 200.0, Contenu::Texte { texte: "CPU".into(),
                style: StyleTexte { alignement: Alignement::Centre, ..texte(12.0, Couleur::rgb(0xc8, 0xd2, 0xe0)) } }),
            calque(230.0, 200.0, Contenu::Texte { texte: "GPU".into(),
                style: StyleTexte { alignement: Alignement::Centre, ..texte(12.0, Couleur::rgb(0xc8, 0xd2, 0xe0)) } }),
        ],
    }
}

/// L'orientation choisie. Un thème portrait passe tout seul en 90/270 quand
/// on laisse 0/180 ; un thème paysage en 90/270 est affiché tourné, avec
/// des bandes noires (avant, il restait à plat : la rotation ne marchait pas).
pub fn orientation_effective(theme: &Theme, voulue: Orientation) -> Orientation {
    let portrait = theme.hauteur > theme.largeur;
    match (portrait, voulue) {
        (true, Orientation::Paysage) => Orientation::Portrait,
        (true, Orientation::PaysageInverse) => Orientation::PortraitInverse,
        (_, o) => o,
    }
}

struct Boucle {
    rx: Receiver<Commande>,
    etat: Arc<Mutex<Etat>>,
    config: Arc<Mutex<Config>>,
    ouvreur: Ouvreur,
    scanner: Scanner,
    capteurs: LecteurCapteurs,
    ecran: Option<Box<dyn Afficheur>>,
    moteur: Option<Moteur>,
    options: OptionsEncodage,
    quitter: bool,
}

impl Boucle {
    fn nouvelle(rx: Receiver<Commande>, etat: Arc<Mutex<Etat>>, config: Arc<Mutex<Config>>,
                ouvreur: Ouvreur, scanner: Scanner, capteurs: LecteurCapteurs) -> Self {
        Self { rx, etat, config, ouvreur, scanner, capteurs, ecran: None, moteur: None,
               options: OptionsEncodage::default(), quitter: false }
    }

    fn statut(&self, s: Statut, detail: &str) {
        let mut e = self.etat.lock().unwrap();
        if e.statut != s || e.detail != detail {
            log::info!("état : {s:?} {detail}");
        }
        e.statut = s;
        e.detail = detail.to_string();
        if e.statut != Statut::Connecte {
            e.ips = 0.0;
        }
    }

    /// Attend au plus `d`, en traitant les commandes reçues entre-temps.
    fn attendre(&mut self, d: Duration) {
        let fin = Instant::now() + d;
        loop {
            let reste = fin.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(reste) {
                Ok(Commande::Quitter) | Err(RecvTimeoutError::Disconnected) => {
                    self.quitter = true;
                    return;
                }
                Ok(Commande::Recharger) => {
                    // Thème et options relus au prochain tour ; on rouvre l'écran
                    // seulement si l'orientation change (évite une poignée de main).
                    self.moteur = None;
                    return;
                }
                Err(RecvTimeoutError::Timeout) => return,
            }
        }
    }

    fn charger_theme(&mut self, cfg: &Config) -> &mut Moteur {
        if self.moteur.is_none() {
            let chemin = config::chemin_theme(&cfg.theme);
            let mut m = match Moteur::charger(&chemin) {
                Ok(m) => m,
                Err(e) => {
                    log::warn!("thème « {} » illisible ({e}) : thème de secours", cfg.theme);
                    let mut m = Moteur::nouveau(theme_secours(), std::path::Path::new(".")).expect("thème de secours valide");
                    m.avertissements.push(format!("thème « {} » illisible : {e}", cfg.theme));
                    m
                }
            };
            m.luminosite = cfg.luminosite.clamp(10, 100) as f32 / 100.0;
            let mut e = self.etat.lock().unwrap();
            e.theme = m.theme.nom.clone();
            e.avertissements = m.avertissements.clone();
            drop(e);
            let orientation = orientation_effective(&m.theme, cfg.orientation());
            if orientation != self.options.orientation {
                self.options.orientation = orientation;
                self.ecran = None; // rouvert avec la nouvelle orientation
            }
            self.moteur = Some(m);
        }
        self.moteur.as_mut().unwrap()
    }

    fn tourner(mut self) {
        let t0 = Instant::now();
        let mut prochain_scan = Instant::now();
        let mut derniere_lecture: Option<Instant> = None;
        let mut valeurs = ValeursCapteurs::default();
        let (mut fenetre_debut, mut fenetre_n) = (Instant::now(), 0u32);

        while !self.quitter {
            let cfg = self.config.lock().unwrap().clone();

            if cfg.pause {
                self.ecran = None; // libère l'écran (il revient à son logo)
                self.statut(Statut::Pause, "");
                self.attendre(Duration::from_millis(500));
                continue;
            }

            if Instant::now() >= prochain_scan {
                prochain_scan = Instant::now() + Duration::from_secs(5);
                let a = (self.scanner)();
                if !a.bloquants.is_empty() {
                    self.ecran = None;
                    let noms: Vec<&str> = a.bloquants.iter().map(|t| t.description).collect();
                    self.statut(Statut::Conflit, &noms.join(", "));
                    prochain_scan = Instant::now();
                    self.attendre(Duration::from_secs(3));
                    continue;
                }
            }

            let ips = {
                let m = self.charger_theme(&cfg);
                if m.est_anime() { cfg.ips_anime } else { cfg.ips_fixe }
            }.min(60); // 0 = au maximum que l'écran accepte

            // Capteurs lus même sans écran : l'interface les affiche quand même.
            if derniere_lecture.map(|t| t.elapsed().as_millis() as u32 >= cfg.periode_capteurs_ms).unwrap_or(true) {
                valeurs = (self.capteurs)(cfg.periode_capteurs_ms);
                // Valeurs de démonstration (captures d'écran du README)
                if std::env::var_os("CRYO_DEMO").is_some() {
                    for (k, v) in [("cpu.temperature", 46.0), ("gpu.temperature", 38.0), ("cpu.charge", 18.0), ("gpu.charge", 9.0),
                                   ("pompe", 2600.0), ("ram.pourcentage", 41.0), ("ventilateur", 1150.0)] {
                        valeurs.0.entry(k.into()).or_insert(v);
                    }
                }
                derniere_lecture = Some(Instant::now());
                self.etat.lock().unwrap().capteurs = valeurs.clone();
                // Pour l'effet RGB « Température CPU »
                cryo_rendu::externes::definir_nombre("rgb.cpu", cryo_rendu::Capteurs::valeur(&valeurs, "cpu.temperature"));
            }

            if self.ecran.is_none() {
                self.statut(Statut::Connexion, "");
                match (self.ouvreur)(self.options) {
                    Ok(e) => {
                        let modele = e.modele();
                        log::info!("écran ouvert : {}", modele.as_deref().unwrap_or("?"));
                        self.etat.lock().unwrap().modele = modele;
                        self.ecran = Some(e);
                    }
                    Err(err) => {
                        log::warn!("écran indisponible : {err}");
                        self.statut(Statut::Introuvable, &err);
                        self.attendre(Duration::from_secs(3));
                        continue;
                    }
                }
            }

            let debut = Instant::now();
            let image = match self.moteur.as_mut().unwrap()
                .rendre(t0.elapsed().as_millis() as u64, &valeurs, cryo_rendu::horloge::maintenant()) {
                Ok(i) => i,
                Err(e) => {
                    log::warn!("rendu impossible : {e} — thème de secours");
                    self.moteur = Some(Moteur::nouveau(theme_secours(), std::path::Path::new(".")).expect("secours"));
                    continue;
                }
            };
            // Thème d'une autre forme que l'écran tourné : mis à l'échelle, centré
            let o = self.options.orientation.degres();
            let (cl, ch) = self.ecran.as_ref().unwrap().canevas(o);
            let image = cryo_core::encodage::ajuster_dans(&image, cl, ch);
            if let Err(err) = self.ecran.as_mut().unwrap().afficher(&image, o) {
                log::warn!("écran perdu : {err}");
                self.ecran = None;
                self.statut(Statut::Introuvable, &err);
                self.attendre(Duration::from_secs(3));
                continue;
            }
            fenetre_n += 1;
            {
                let mut e = self.etat.lock().unwrap();
                e.images += 1;
                if fenetre_debut.elapsed() >= Duration::from_secs(2) {
                    e.ips = fenetre_n as f32 / fenetre_debut.elapsed().as_secs_f32();
                    fenetre_debut = Instant::now();
                    fenetre_n = 0;
                }
            }
            self.statut(Statut::Connecte, "");
            let periode = if ips == 0 { Duration::ZERO } else { Duration::from_secs_f32(1.0 / ips as f32) };
            self.attendre(periode.saturating_sub(debut.elapsed()));
        }
        self.ecran = None;
        log::info!("affichage arrêté");
    }
}
