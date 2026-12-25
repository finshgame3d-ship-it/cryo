//! Interface de Cryo (Slint) : fenêtre, icône de la zone de notification,
//! éditeur de thèmes, bibliothèque, recherche de GIF et paramètres.
//!
//! Tout l'état vit dans [`Appli`], sur le fil de l'interface. Les tâches
//! longues (conversion vidéo, téléchargements) tournent dans d'autres fils et
//! reviennent par `invoke_from_event_loop` + [`avec`].

slint::include_modules!();

mod apparence;
mod css;
pub mod bibliotheque;
pub mod editeur;
mod klipy;
mod partage;
mod pages_materiel;
mod page_ventilos;

/// Geste en cours sur la toile RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Geste {
    Deplacer,
    Taille,
    Tourner,
}

/// Met un modèle à jour ligne par ligne, sans le recréer (les composants
/// affichés, et les clics en cours, restent en place).
fn maj_modele<T: Clone + PartialEq + 'static>(m: &VecModel<T>, v: Vec<T>) {
    if m.row_count() != v.len() {
        m.set_vec(v);
        return;
    }
    for (i, x) in v.into_iter().enumerate() {
        if m.row_data(i).as_ref() != Some(&x) {
            m.set_row_data(i, x);
        }
    }
}

/// Les tests qui changent CRYO_DOSSIER passent un par un.
#[cfg(test)]
pub(crate) static DOSSIER_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use slint::{Color, ComponentHandle, Image, Model, ModelRc, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};

use cryo::config::{self, Config};
use cryo::demarrage;
use cryo::service::{Etat as EtatService, Service, Statut};
use cryo_rendu::theme::{Contenu, Fond};
use cryo_rendu::{Moteur, ValeursCapteurs};

use crate::InfosCapteurs;
use editeur::{Editeur, Prop};

/// Définition des aperçus (accueil, éditeur) : 3 × 320×240.
pub const ECHELLE_APERCU: u32 = 3;

thread_local! {
    static APPLI: RefCell<Option<Appli>> = const { RefCell::new(None) };
}

/// Exécute `f` avec l'état de l'application. Si l'état est déjà utilisé
/// (appel imbriqué), `f` est repoussé au tour suivant de la boucle.
pub fn avec(f: impl FnOnce(&mut Appli) + 'static) {
    APPLI.with(|c| {
        let Ok(mut g) = c.try_borrow_mut() else {
            Timer::single_shot(Duration::from_millis(1), move || avec(f));
            return;
        };
        if let Some(a) = g.as_mut() {
            f(a);
        }
    });
}

/// Comme [`avec`], mais depuis un autre fil.
fn depuis_fil(f: impl FnOnce(&mut Appli) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || avec(f));
}

/// Plus tard (au tour suivant) : pour fermer la fenêtre depuis l'un de ses rappels.
fn plus_tard(f: impl FnOnce(&mut Appli) + 'static) {
    Timer::single_shot(Duration::ZERO, move || avec(f));
}

fn vers_image(img: &cryo_core::Image) -> Image {
    Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&img.rgb, img.largeur, img.hauteur))
}

fn tampon(img: &cryo_core::Image) -> SharedPixelBuffer<Rgb8Pixel> {
    SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&img.rgb, img.largeur, img.hauteur)
}

/// Icône provisoire (le vrai logo arrive à l'étape 7) : un anneau givré
/// dont la couleur suit l'état de l'écran.
fn icone(statut: Option<&Statut>, t: u32) -> Image {
    let (r, g, b) = match statut {
        Some(Statut::Connecte) | None => (0x7f, 0xd8, 0xff),
        Some(Statut::Pause) => (0x9a, 0xa4, 0xb2),
        _ => (0xff, 0xb0, 0x20),
    };
    let mut px = SharedPixelBuffer::<Rgba8Pixel>::new(t, t);
    let k = t as f32 / 32.0;
    let c = t as f32 / 2.0 - 0.5;
    for (i, p) in px.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % t) as f32, (i as u32 / t) as f32);
        let d = ((x - c).powi(2) + (y - c).powi(2)).sqrt() / k;
        *p = if d < 4.0 || (9.5..13.5).contains(&d) {
            Rgba8Pixel { r, g, b, a: 255 }
        } else if d < 15.5 {
            Rgba8Pixel { r: 0x0d, g: 0x10, b: 0x17, a: 235 }
        } else {
            Rgba8Pixel { r: 0, g: 0, b: 0, a: 0 }
        };
    }
    Image::from_rgba8(px)
}

fn texte_valeur(id: &str, v: f32) -> String {
    let u = editeur::unite_capteur(id);
    match u {
        "°C" => format!("{v:.1} °C"),
        "W" => format!("{v:.1} W"),
        "Go" => format!("{v:.1} {}", cryo::langue::t("Go")),
        "tr/min" | "MHz" => {
            let n = v.round() as i64;
            let s = n.to_string();
            let mut r = String::new();
            for (i, ch) in s.chars().enumerate() {
                if i > 0 && (s.len() - i) % 3 == 0 {
                    r.push('\u{202f}');
                }
                r.push(ch);
            }
            format!("{r} {}", cryo::langue::t(u))
        }
        "%" => format!("{v:.0} %"),
        _ => format!("{v:.1}"),
    }
}

/// Lignes « Capteurs » de l'accueil : les plus utiles d'abord.
fn lignes_capteurs(v: &ValeursCapteurs) -> Vec<LigneCapteur> {
    let ordre = ["cpu.temperature", "cpu.charge", "gpu.temperature", "gpu.charge", "ram.pourcentage", "pompe",
                 "cpu.puissance", "gpu.puissance", "carte_mere.temperature"];
    let mut ids: Vec<String> = ordre.iter().filter(|i| v.0.contains_key(**i)).map(|s| s.to_string()).collect();
    let mut ventilos: Vec<&String> = v.0.keys().filter(|k| k.starts_with("ventilateur.") && v.0[*k] > 0.0).collect();
    ventilos.sort();
    // Ventilateurs nommés (ventilateur.cpu_fan) plutôt que numérotés, deux au plus
    let nommes: Vec<&String> = ventilos.iter().copied().filter(|k| !k[12..].chars().all(|c| c.is_ascii_digit())).collect();
    let choisis = if nommes.is_empty() { ventilos } else { nommes };
    for k in choisis.into_iter().take(2) {
        ids.insert(ids.len().min(6), k.clone());
    }
    ids.truncate(9);
    ids.iter().map(|id| LigneCapteur {
        nom: cryo::langue::t(&editeur::nom_capteur(id)).into(),
        valeur: texte_valeur(id, v.0[id]).into(),
        barre: barre_ascii(id, v.0[id]).into(),
    }).collect()
}

/// Petite jauge en caractères, façon terminal : « ▮▮▮▮▯▯▯▯ ».
fn barre_ascii(id: &str, v: f32) -> String {
    let (min, max) = match editeur::unite_capteur(id) {
        "%" => (0.0, 100.0),
        "°C" => (20.0, 100.0),
        "tr/min" => (0.0, 3000.0),
        _ => return String::new(),
    };
    let n = (((v - min) / (max - min)).clamp(0.0, 1.0) * 8.0).round() as usize;
    // Pavés présents dans toutes les polices à chasse fixe de Windows
    // (Consolas, Cascadia) : pas de caractère de secours mal aligné.
    format!("{}{}", "█".repeat(n), "░".repeat(8 - n))
}

fn choix(titre: impl Into<SharedString>, valeur: impl Into<SharedString>, coche: bool) -> ChoixMenu {
    ChoixMenu { titre: titre.into(), valeur: valeur.into(), coche }
}

struct Vignette {
    date: Option<SystemTime>,
    image: SharedPixelBuffer<Rgb8Pixel>,
    anime: bool,
    categories: Vec<&'static str>,
}

struct Pipette {
    cible: String,
    /// Crochet souris posé (sinon : repli sur l'état du bouton)
    crochet: bool,
    relache: bool,
    debut: Instant,
    _minuterie: Timer,
}

impl Drop for Pipette {
    fn drop(&mut self) {
        apparence::pipette_desarmer();
    }
}

pub struct Appli {
    service: Service,
    infos: Arc<Mutex<InfosCapteurs>>,
    t0: Instant,
    minuterie: Timer,
    rythme: Duration,

    plateau: Option<Plateau>,
    plateau_themes: Rc<VecModel<ChoixMenu>>,
    plateau_orientations: Rc<VecModel<ChoixMenu>>,
    plateau_luminosites: Rc<VecModel<ChoixMenu>>,
    dernier_statut: Option<Statut>,
    dernier_resume: String,
    demarrage_auto: bool,
    admin_auto: bool,

    fenetre: Option<AppWindow>,
    effet_disponible: Option<bool>,
    clair_systeme: bool,
    accent_systeme: Option<Color>,
    dernier_sondage: Instant,

    m_capteurs: Rc<VecModel<LigneCapteur>>,
    m_calques: Rc<VecModel<CalqueVue>>,
    m_props: Rc<VecModel<Propriete>>,
    m_themes: Rc<VecModel<ThemeVue>>,
    m_gifs: Rc<VecModel<GifVue>>,
    derniers_capteurs: Instant,

    apercu: Option<(String, Option<SystemTime>, Moteur)>,
    dernier_apercu: Option<Instant>,

    editeur: Option<Editeur>,
    ed_a_rendre: bool,
    dernier_rendu_ed: Option<Instant>,
    props_pour: Option<Option<usize>>,

    vignettes: HashMap<String, Vignette>,
    signature_themes: String,
    dernier_scan: Option<Instant>,
    suppression: Option<(String, Instant)>,

    gifs: Vec<klipy::Gif>,
    gif_images: Vec<Option<SharedPixelBuffer<Rgba8Pixel>>>,
    gif_requete: String,
    mise_en_page: i32,
    gif_page: u32,
    gif_suivant: bool,
    gif_generation: u64,
    /// Images de l'aperçu animé au survol, par GIF (mémoire bornée)
    gif_animes: HashMap<usize, Rc<Vec<(SharedPixelBuffer<Rgba8Pixel>, u64)>>>,
    /// GIF survolé, image courante, date de la suivante
    gif_survol: Option<(usize, usize, Instant)>,
    /// RGB : réglages partagés avec le fil RGB, son état, l'appareil choisi
    rgb_config: Arc<Mutex<cryo::rgb::ConfigRgb>>,
    rgb_etat: Arc<Mutex<cryo::rgb::EtatRgb>>,
    rgb_selection: String,
    /// Glissement en cours : (clé, redimensionner, décalage x, décalage y)
    /// Glissement sur la toile : (clé, geste, décalage x, décalage y)
    rgb_glisse: Option<(String, Geste, f32, f32)>,
    minuterie_rgb: Timer,
    /// Modèles gardés d'une image à l'autre : les remplacer sans cesse
    /// casserait les clics en cours (interrupteurs des appareils).
    rgb_m_appareils: Rc<VecModel<AppareilRgb>>,
    rgb_m_blocs: Rc<VecModel<BlocRgb>>,
    /// Pages Ventilateurs et Clavier
    pages: pages_materiel::Pages,
    page_vue: i32,
    tics_pages: u32,
    minuterie_gif: Timer,

    conv_active: bool,
    message_fin: Option<Instant>,
    pipette: Option<Pipette>,
    conflit_signale: bool,
    rendu_transparent: bool,
    /// Flou maison : zone de l'écran à capturer et rayon, lus par un fil.
    /// Demande au fil du flou maison : zone, rayon, méthode.
    flou_maison: Arc<Mutex<Option<((i32, i32, i32, i32), usize, MethodeFlou)>>>,
    flou_exclu: bool,
    /// La Loupe ne donne pas d'image sur ce PC
    loupe_ko: bool,
    /// Acrylique de Windows 11 : None = pas encore essayé
    acrylique_systeme: Option<bool>,
    /// Acrylique de Windows 11 demandé (secours de la Loupe)
    veut_acrylique_systeme: bool,
    /// Un partage ou un enregistrement d'écran est en cours (OBS…) : fond
    /// opaque, blanc ou noir selon Windows, à la place de l'effet
    enregistrement: bool,
    dernier_sondage_enr: Instant,
    /// Filtre de la bibliothèque (indice dans bibliotheque::FILTRES)
    bib_filtre: usize,
    /// Vocal Discord : interrupteur du fil, et son état
    discord_actif: Arc<std::sync::atomic::AtomicBool>,
    discord_etat: Arc<Mutex<cryo::discord::Etat>>,
    style_css: css::Style,
    css_date: Option<SystemTime>,
}

/// Choisit le moteur de dessin de la fenêtre. Acrylique et Mica demandent une
/// fenêtre transparente, donc le rendu GPU (OpenGL) ; les apparences opaques se
/// contentent du rendu logiciel, bien plus léger en mémoire. Renvoie vrai si la
/// fenêtre pourra être transparente.
fn choisir_rendu(cfg: &Config) -> bool {
    if let Some(v) = std::env::var_os("SLINT_BACKEND") {
        return !v.to_string_lossy().contains("software");
    }
    let translucide = cfg.apparence == "acrylique" || cfg.apparence == "mica";
    if translucide {
        return true; // rendu par défaut : GPU, logiciel en secours
    }
    if let Err(e) = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select() {
        log::warn!("rendu logiciel indisponible ({e}) : rendu par défaut");
        return true;
    }
    false
}

pub fn lancer(service: Service, infos: Arc<Mutex<InfosCapteurs>>, ouvrir: bool) {
    let rendu_transparent = choisir_rendu(&service.config());
    let mut appli = Appli::nouvelle(service, infos);
    appli.rendu_transparent = rendu_transparent;
    appli.charger_css();
    // RGB : le fil tourne tout le temps (il ne fait rien tant que c'est désactivé)
    *appli.rgb_config.lock().unwrap() = appli.cfg().rgb.clone();
    let rgb_arret = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fil_rgb = cryo::rgb::demarrer(appli.rgb_config.clone(), appli.rgb_etat.clone(), rgb_arret.clone());
    appli.demarrer_ventilos();
    let discord = appli.cfg().discord_actif;
    appliquer_langue(&appli.cfg().langue);
    if appli.cfg().premier_lancement == 0 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        appli.service.modifier_interface(|c| c.premier_lancement = t);
    }
    APPLI.with(|c| *c.borrow_mut() = Some(appli));
    if discord {
        avec(|a| a.demarrer_discord());
    }
    avec(|a| {
        a.creer_plateau();
        a.minuterie.start(TimerMode::Repeated, a.rythme, || avec(|a| a.tic()));
    });
    // Une deuxième ouverture de Cryo réveille la fenêtre
    cryo::instance::ecouter(|| depuis_fil(|a| a.ouvrir_fenetre()));
    // État du démarrage automatique (schtasks est lent : dans un fil)
    std::thread::spawn(|| {
        let installe = demarrage::tache_installee();
        let admin = demarrage::tache_admin_installee();
        depuis_fil(move |a| { a.maj_demarrage(installe); a.maj_admin(admin); });
    });
    if ouvrir {
        avec(|a| a.ouvrir_fenetre());
    }
    if let Err(e) = slint::run_event_loop_until_quit() {
        log::error!("boucle de l'interface : {e}");
    }
    // Le RGB remet la couleur de démarrage (si demandé) avant de quitter
    rgb_arret.store(true, std::sync::atomic::Ordering::Relaxed);
    let fin = Instant::now() + Duration::from_secs(3);
    while !fil_rgb.is_finished() && Instant::now() < fin {
        std::thread::sleep(Duration::from_millis(50));
    }
    let appli = APPLI.with(|c| c.borrow_mut().take());
    if let Some(mut a) = appli {
        a.fenetre = None;
        a.plateau = None;
        a.service.arreter();
    }
}

impl Appli {
    fn nouvelle(service: Service, infos: Arc<Mutex<InfosCapteurs>>) -> Self {
        let mut cfg = service.config();
        if cfg.id_klipy.is_empty() {
            let id = klipy::nouvel_identifiant();
            service.modifier_interface(|c| c.id_klipy = id.clone());
            cfg.id_klipy = id;
        }
        Self {
            service, infos, t0: Instant::now(), minuterie: Timer::default(), rythme: Duration::from_millis(1000),
            plateau: None,
            plateau_themes: Rc::new(VecModel::default()),
            plateau_orientations: Rc::new(VecModel::default()),
            plateau_luminosites: Rc::new(VecModel::default()),
            dernier_statut: None, dernier_resume: String::new(), demarrage_auto: false, admin_auto: false,
            fenetre: None, effet_disponible: None, clair_systeme: apparence::systeme_clair(), accent_systeme: None,
            dernier_sondage: Instant::now(),
            m_capteurs: Rc::new(VecModel::default()), m_calques: Rc::new(VecModel::default()),
            m_props: Rc::new(VecModel::default()), m_themes: Rc::new(VecModel::default()),
            m_gifs: Rc::new(VecModel::default()), derniers_capteurs: Instant::now() - Duration::from_secs(10),
            apercu: None, dernier_apercu: None,
            editeur: None, ed_a_rendre: true, dernier_rendu_ed: None, props_pour: None,
            vignettes: HashMap::new(), signature_themes: String::new(), dernier_scan: None, suppression: None,
            gifs: vec![], gif_images: vec![], gif_requete: String::new(), mise_en_page: 0, gif_page: 1, gif_suivant: false, gif_generation: 0, gif_animes: HashMap::new(), gif_survol: None, minuterie_gif: Timer::default(),
            rgb_config: Arc::new(Mutex::new(Default::default())), rgb_etat: Arc::new(Mutex::new(Default::default())),
            rgb_selection: String::new(), rgb_glisse: None, minuterie_rgb: Timer::default(),
            rgb_m_appareils: Rc::new(VecModel::default()), rgb_m_blocs: Rc::new(VecModel::default()),
            pages: Default::default(), page_vue: -1, tics_pages: 0,
            conv_active: false, message_fin: None, pipette: None, conflit_signale: false,
            rendu_transparent: true, flou_maison: Arc::new(Mutex::new(None)), flou_exclu: false,
            loupe_ko: false, acrylique_systeme: None, veut_acrylique_systeme: false, enregistrement: false,
            dernier_sondage_enr: Instant::now() - Duration::from_secs(10),
            bib_filtre: 0,
            discord_actif: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            discord_etat: Arc::new(Mutex::new(cryo::discord::Etat::Arrete)),
            style_css: css::Style::default(), css_date: None,
        }
    }

    fn cfg(&self) -> Config {
        self.service.config()
    }

    // =====================================================================
    // Icône de la zone de notification
    // =====================================================================

    fn creer_plateau(&mut self) {
        let p = match Plateau::new() {
            Ok(p) => {
                let _ = slint::select_bundled_translation(cryo::langue::code_slint());
                p
            }
            Err(e) => {
                log::warn!("icône de la zone de notification indisponible : {e}");
                return;
            }
        };
        p.set_image(icone(None, 32));
        p.set_admin(demarrage::est_admin());
        p.set_themes(ModelRc::from(self.plateau_themes.clone()));
        p.set_orientations(ModelRc::from(self.plateau_orientations.clone()));
        p.set_luminosites(ModelRc::from(self.plateau_luminosites.clone()));
        p.on_ouvrir(|| avec(|a| a.ouvrir_fenetre()));
        p.on_basculer_pause(|| avec(|a| a.basculer_pause()));
        p.on_choisir_theme(|d| avec(move |a| a.appliquer_theme(d.to_string())));
        p.on_choisir_orientation(|o| avec(move |a| a.regler_orientation(o.parse().unwrap_or(0))));
        p.on_choisir_luminosite(|l| avec(move |a| a.regler_luminosite(l.parse().unwrap_or(100))));
        p.on_basculer_demarrage(|| avec(|a| a.basculer_demarrage()));
        p.on_relancer_admin(|| avec(|a| a.relancer_admin()));
        p.on_ouvrir_dossier_themes(|| crate::ouvrir(&config::dossier_themes().display().to_string()));
        p.on_quitter(|| plus_tard(|a| a.quitter()));
        self.plateau = Some(p);
        self.maj_menus_plateau();
    }

    fn maj_menus_plateau(&mut self) {
        let cfg = self.cfg();
        let themes: Vec<ChoixMenu> = config::lister_themes().into_iter()
            .map(|(d, n)| choix(n, d.clone(), d == cfg.theme)).collect();
        self.plateau_themes.set_vec(themes);
        self.plateau_orientations.set_vec([0, 90, 180, 270].iter()
            .map(|o| choix(format!("{o}°"), o.to_string(), *o == cfg.orientation)).collect::<Vec<_>>());
        self.plateau_luminosites.set_vec([100, 75, 50, 25].iter()
            .map(|l| choix(format!("{l} %"), l.to_string(), *l == cfg.luminosite as u32)).collect::<Vec<_>>());
        if let Some(p) = &self.plateau {
            p.set_pause(cfg.pause);
            p.set_demarrage_auto(self.demarrage_auto);
        }
    }

    fn maj_plateau(&mut self, etat: &EtatService) {
        let mut resume = etat.resume();
        if !demarrage::est_admin() && etat.statut == Statut::Connecte && !etat.capteurs.0.contains_key("cpu.temperature") {
            resume.push_str(" (sans température CPU)");
        }
        if let Some(p) = &self.plateau {
            if resume != self.dernier_resume {
                p.set_statut(resume.clone().into());
            }
            if self.dernier_statut.as_ref() != Some(&etat.statut) {
                p.set_image(icone(Some(&etat.statut), 32));
            }
        }
        if self.dernier_statut.as_ref() != Some(&etat.statut) {
            if let Some(w) = &self.fenetre {
                w.set_icone_fenetre(icone(Some(&etat.statut), 64));
            }
        }
        self.dernier_resume = resume;
        self.dernier_statut = Some(etat.statut.clone());
    }

    // =====================================================================
    // Fenêtre
    // =====================================================================

    fn ouvrir_fenetre(&mut self) {
        if let Some(w) = &self.fenetre {
            w.window().set_minimized(false);
            let _ = w.show();
            return;
        }
        let w = match AppWindow::new() {
            Ok(w) => {
                // la traduction choisie avant que Slint existe n'avait pas pu s'appliquer
                let _ = slint::select_bundled_translation(cryo::langue::code_slint());
                w
            }
            Err(e) => {
                log::error!("fenêtre impossible à créer : {e}");
                return;
            }
        };
        self.brancher(&w);
        w.window().on_close_requested(|| {
            plus_tard(|a| a.fermer_fenetre());
            slint::CloseRequestResponse::HideWindow
        });
        self.fenetre = Some(w);
        self.remplir();
        // Aperçu de la page RGB, rafraîchi seulement quand elle est affichée
        self.page_vue = -1;
        self.minuterie_rgb.start(TimerMode::Repeated, Duration::from_millis(66), || avec(|a| {
            let page = a.fenetre.as_ref().map(|w| w.global::<Etat>().get_page()).unwrap_or(-1);
            a.tics_pages = a.tics_pages.wrapping_add(1);
            match page {
                4 => a.maj_rgb(),
                5 => a.maj_ventilos(),
                6 if a.page_vue != 6 => a.entrer_clavier(),
                _ => {}
            }
            a.page_vue = page;
        }));
        self.choisir_mise_en_page(self.mise_en_page);
        if let Some(w) = &self.fenetre {
            if let Err(e) = w.show() {
                log::error!("fenêtre impossible à afficher : {e}");
            }
        }
        self.appliquer_apparence();
        // La fenêtre native n'existe qu'une fois la boucle repassée : on réapplique l'effet
        Timer::single_shot(Duration::from_millis(150), || avec(|a| a.appliquer_apparence()));
        self.regler_rythme(Duration::from_millis(100));
        self.tic();
    }

    /// Fermer la fenêtre libère sa mémoire : Cryo reste dans la zone de notification.
    fn fermer_fenetre(&mut self) {
        if let Some(e) = self.editeur.as_mut() {
            if e.modifie {
                match e.enregistrer() {
                    Ok(()) => log::info!("thème « {} » enregistré à la fermeture", e.theme.nom),
                    Err(err) => log::warn!("thème non enregistré : {err}"),
                }
            }
        }
        *self.flou_maison.lock().unwrap() = None;
        self.flou_exclu = false;
        self.fenetre = None;
        self.apercu = None;
        self.vignettes.clear();
        self.signature_themes.clear();
        self.pipette = None;
        self.regler_rythme(Duration::from_millis(1000));
    }

    fn regler_rythme(&mut self, d: Duration) {
        if self.rythme != d {
            self.rythme = d;
            self.minuterie.set_interval(d);
        }
    }

    fn quitter(&mut self) {
        log::info!("arrêt demandé");
        if let Some(e) = self.editeur.as_mut() {
            if e.modifie {
                let _ = e.enregistrer();
            }
        }
        if let Some(w) = &self.fenetre {
            let _ = w.hide();
        }
        self.service.arreter();
        let _ = slint::quit_event_loop();
    }

    /// Relance Cryo (la nouvelle instance attend que celle-ci ait quitté).
    fn redemarrer(&mut self) {
        let lance = std::env::current_exe().ok()
            .and_then(|exe| std::process::Command::new(exe).arg("--attendre").spawn().ok());
        if lance.is_some() {
            self.quitter();
        } else {
            self.message("Redémarrage impossible : relance Cryo à la main", true);
        }
    }

    fn message(&mut self, texte: impl Into<String>, erreur: bool) {
        let texte = cryo::langue::t(&texte.into());
        if erreur {
            log::warn!("{texte}");
        }
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_message(texte.into());
            e.set_message_erreur(erreur);
            self.message_fin = Some(Instant::now() + Duration::from_secs(if erreur { 7 } else { 4 }));
        }
    }

    /// Remplit une fenêtre neuve avec l'état actuel.
    fn remplir(&mut self) {
        let Some(w) = &self.fenetre else { return };
        let cfg = self.cfg();
        let e = w.global::<Etat>();
        e.set_version(env!("CARGO_PKG_VERSION").into());
        e.set_capteurs(ModelRc::from(self.m_capteurs.clone()));
        e.set_ed_calques(ModelRc::from(self.m_calques.clone()));
        e.set_ed_proprietes(ModelRc::from(self.m_props.clone()));
        e.set_themes(ModelRc::from(self.m_themes.clone()));
        e.set_gifs(ModelRc::from(self.m_gifs.clone()));
        e.set_palettes(ModelRc::new(VecModel::from(cryo_rendu::palette::PALETTES.iter().map(|(nom, c)| PaletteVue {
            nom: cryo::langue::t(nom).into(), hex: c.en_hex().into(), couleur: slint::Color::from_rgb_u8(c.r, c.g, c.b),
        }).collect::<Vec<_>>())));
        e.set_idees_gif(ModelRc::new(VecModel::from(idees_au_hasard(7))));
        e.set_ecrans_compatibles(ModelRc::new(VecModel::from(ecrans_compatibles())));
        e.set_mises_en_page(ModelRc::new(VecModel::from(bibliotheque::MISES_EN_PAGE.iter().map(|m| SharedString::from(cryo::langue::t(m.1))).collect::<Vec<_>>())));
        e.set_admin(demarrage::est_admin());
        e.set_luminosite(cfg.luminosite as i32);
        e.set_orientation(cfg.orientation as i32);
        e.set_pause(cfg.pause);
        e.set_langue(cfg.langue.clone().into());
        e.set_demarrage_auto(self.demarrage_auto);
        e.set_admin_auto(self.admin_auto);
        e.set_maj_auto(cfg.maj_auto);
        e.set_alerte_conflit(cfg.alerte_conflit);
        e.set_ips_anime(cfg.ips_anime as i32);
        e.set_ips_fixe(cfg.ips_fixe as i32);
        e.set_periode_capteurs(cfg.periode_capteurs_ms as i32);
        e.set_klipy_pret(klipy::cle().is_some());
        // Test de l'interface sans clé ni réseau (versions de développement seulement)
        if cfg!(debug_assertions) && std::env::var_os("CRYO_FAUX_GIFS").is_some() && self.gifs.is_empty() {
            e.set_klipy_pret(true);
            for k in 0..40u8 {
                let px = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&[k * 6, 90, 200 - k * 4, 255].repeat(64 * 48), 64, 48);
                self.gifs.push(klipy::Gif { titre: format!("GIF {k}"), vignette: None, fichier: None, anime: None });
                self.gif_images.push(Some(px.clone()));
                self.m_gifs.push(GifVue { titre: format!("GIF {k}").into(), vignette: Image::from_rgba8(px) });
            }
        }
        e.set_css_chemin(chemin_lisible(&fichier_css()).into());
        e.set_accent_mode(cfg.accent_mode.clone().into());
        e.set_accent_hex(cfg.accent.clone().into());
        e.set_accent_perso(apparence::depuis_hex(&cfg.accent).unwrap_or(apparence::accent_par_defaut()));
        w.set_icone_fenetre(icone(self.dernier_statut.as_ref(), 64));
        self.derniers_capteurs = Instant::now() - Duration::from_secs(10);
        self.dernier_apercu = None;
        self.props_pour = None;
        self.ed_a_rendre = true;
        self.maj_editeur();
        self.maj_info_capteurs();
        self.montrer_css();
    }

    // =====================================================================
    // CSS personnalisé
    // =====================================================================

    /// Relit interface.css (au démarrage, ou s'il a été modifié dans un éditeur).
    fn charger_css(&mut self) {
        let f = fichier_css();
        self.css_date = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
        let texte = std::fs::read_to_string(&f).unwrap_or_default();
        let (style, erreurs) = css::analyser(&texte);
        if !erreurs.is_empty() {
            log::warn!("interface.css : {}", erreurs.join(" ; "));
        }
        self.style_css = style;
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_css_texte(texte.into());
            e.set_css_version(e.get_css_version() + 1);
            e.set_css_erreurs(erreurs.join("\n").into());
        }
    }

    fn montrer_css(&mut self) {
        let texte = std::fs::read_to_string(fichier_css()).unwrap_or_default();
        let erreurs = css::analyser(&texte).1;
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_css_texte(texte.into());
            e.set_css_version(e.get_css_version() + 1);
            e.set_css_erreurs(erreurs.join("\n").into());
        }
    }

    fn enregistrer_css(&mut self, texte: String) {
        let f = fichier_css();
        let r = if texte.trim().is_empty() { std::fs::remove_file(&f).or(Ok(())) } else { std::fs::write(&f, &texte) };
        if let Err(e) = r {
            self.message(format!("interface.css non enregistré : {e}"), true);
            return;
        }
        self.charger_css();
        self.appliquer_apparence();
        let n = css::analyser(&texte).1.len();
        if texte.trim().is_empty() {
            self.message("CSS personnalisé effacé", false);
        } else if n == 0 {
            self.message("CSS appliqué", false);
        } else {
            self.message(format!("CSS appliqué, {n} ligne(s) ignorée(s)"), true);
        }
    }

    fn appliquer_apparence(&mut self) {
        let mut cfg = self.cfg();
        // Partage ou enregistrement d'écran : fond uni, blanc si Windows est
        // en clair, noir s'il est en sombre (l'effet ne passe pas bien en vidéo)
        if self.enregistrement && matches!(cfg.apparence.as_str(), "acrylique" | "mica") {
            cfg.apparence = if self.clair_systeme { "clair".into() } else { "noir".into() };
        }
        let translucide = cfg.apparence == "acrylique" || cfg.apparence == "mica";
        let clair = cfg.apparence == "clair" || (translucide && self.clair_systeme);
        let windows = apparence::accent_windows(clair);
        self.accent_systeme = windows;
        let base = if cfg.accent_mode == "windows" {
            windows.unwrap_or(apparence::accent_par_defaut())
        } else {
            apparence::depuis_hex(&cfg.accent).unwrap_or(apparence::accent_par_defaut())
        };
        let (mut accent, mut sur) = apparence::accent_lisible(base, clair);
        // Le CSS personnalisé a le dernier mot
        if let Some(a) = self.style_css.accent {
            accent = a;
            sur = apparence::accent_lisible(a, clair).1;
        }
        if let Some(t) = self.style_css.accent_texte {
            sur = t;
        }
        let Some(w) = &self.fenetre else { return };
        let fond_opaque = match cfg.apparence.as_str() {
            "noir" => Some(Color::from_rgb_u8(0, 0, 0)),
            "sombre" => Some(Color::from_rgb_u8(0x16, 0x1a, 0x21)),
            "clair" => Some(Color::from_rgb_u8(0xf4, 0xf6, 0xf9)),
            _ => None,
        };
        // Sans rendu GPU, la fenêtre ne peut pas être transparente : pas d'effet Windows
        let demande = if translucide && !self.rendu_transparent { "sombre" } else { cfg.apparence.as_str() };
        // Barre de titre (opaque chez Windows) de la couleur du voile pour Acrylique
        let legende = fond_opaque.or_else(|| (cfg.apparence == "acrylique").then(|| {
            if clair { Color::from_rgb_u8(0xf4, 0xf6, 0xf9) } else { Color::from_rgb_u8(0x0b, 0x0e, 0x14) }
        })).or(if translucide && !self.rendu_transparent { Some(Color::from_rgb_u8(0x16, 0x1a, 0x21)) } else { None });
        let (effet, acrylique_ok) = apparence::appliquer_effet(w.window(), demande, !clair, legende, self.veut_acrylique_systeme);
        if self.veut_acrylique_systeme {
            if self.acrylique_systeme.is_none() {
                log::info!("Acrylique de Windows 11 : {}", if acrylique_ok { "actif" } else { "indisponible" });
            }
            self.acrylique_systeme = Some(acrylique_ok);
        }
        if translucide && self.rendu_transparent {
            // On ne sait si l'effet existe qu'en le demandant
            if effet || self.effet_disponible.is_none() || cfg!(not(windows)) {
                self.effet_disponible = Some(effet);
            }
        }
        let c = w.global::<Cryo>();
        c.set_opacite(cfg.opacite_fond.min(95) as f32 / 100.0);
        c.set_apparence(cfg.apparence.clone().into());
        c.set_effet_actif(effet && translucide);
        c.set_systeme_clair(self.clair_systeme);
        c.set_accent(accent);
        c.set_accent_sur(sur);
        let st = &self.style_css;
        c.set_css_fond_ok(st.fond.is_some());
        if let Some(p) = st.fond {
            c.set_css_fond_degrade(p.degrade);
            c.set_css_fond_angle(p.angle);
            c.set_css_fond_1(p.debut);
            c.set_css_fond_2(p.fin);
        }
        c.set_css_barre_ok(st.barre_laterale.is_some());
        if let Some(p) = st.barre_laterale {
            c.set_css_barre_degrade(p.degrade);
            c.set_css_barre_angle(p.angle);
            c.set_css_barre_1(p.debut);
            c.set_css_barre_2(p.fin);
        }
        c.set_css_texte_ok(st.texte.is_some());
        c.set_css_texte(st.texte.unwrap_or_default());
        c.set_css_texte2_ok(st.texte2.is_some());
        c.set_css_texte2(st.texte2.unwrap_or_default());
        c.set_css_carte_ok(st.carte.is_some());
        c.set_css_carte(st.carte.unwrap_or_default());
        c.set_css_bord_ok(st.bordure.is_some());
        c.set_css_bord(st.bordure.unwrap_or_default());
        c.set_css_champ_ok(st.champ.is_some());
        c.set_css_champ(st.champ.unwrap_or_default());
        c.set_css_rayon(st.rayon.unwrap_or(0.0));
        c.set_css_rayon_petit(st.rayon_petit.unwrap_or(0.0));
        c.set_police(st.police.clone().unwrap_or_else(police_mono).into());
        let e = w.global::<Etat>();
        e.set_apparence(cfg.apparence.clone().into());
        e.set_effet_disponible(self.effet_disponible.unwrap_or(cfg!(windows)));
        e.set_redemarrer_pour_effet(translucide && !self.rendu_transparent && cfg!(windows));
        e.set_opacite_fond(cfg.opacite_fond as i32);
        e.set_niveau_flou(cfg.niveau_flou as i32);
        e.set_source_flou(if cfg.source_flou == "fond" { 1 } else { 0 });
        e.set_barre_reduite(cfg.barre_reduite);
        e.set_discord_actif(cfg.discord_actif);
        e.set_rgb_effets(ModelRc::new(VecModel::from(cryo::rgb::EFFETS.iter().map(|(id, nom, desc)| EffetRgb {
            id: (*id).into(), nom: cryo::langue::t(nom).into(), description: cryo::langue::t(desc).into(),
        }).collect::<Vec<_>>())));
        e.set_rgb_formes(ModelRc::new(VecModel::from(cryo::rgb::elements::FORMES.iter().map(|(id, nom)| EffetRgb {
            id: (*id).into(), nom: cryo::langue::t(nom).into(), description: SharedString::new(),
        }).collect::<Vec<_>>())));
        e.set_rgb_appareils(ModelRc::from(self.rgb_m_appareils.clone()));
        e.set_rgb_blocs(ModelRc::from(self.rgb_m_blocs.clone()));
        e.set_don_configure(cryo::dons::configures());
        e.set_don_kofi(cryo::dons::KOFI.trim().into());
        e.set_don_github(cryo::dons::GITHUB_SPONSORS.trim().into());
        e.set_don_paypal(cryo::dons::PAYPAL.trim().into());
        e.set_don_litecoin(cryo::dons::LITECOIN.trim().into());
        e.set_don_merci(cryo::dons::donateurs().join(", ").into());
        e.set_don_rappel(self.rappel_don_du(&cfg));
        e.set_bib_filtres(ModelRc::new(VecModel::from(bibliotheque::FILTRES.iter().map(|f| SharedString::from(cryo::langue::t(f.0))).collect::<Vec<_>>())));
        e.set_bib_filtre(self.bib_filtre as i32);
        let etat_discord = self.discord_etat.lock().unwrap().clone();
        e.set_discord_etat(cryo::langue::t(&etat_discord.texte()).into());
        e.set_discord_connecte(matches!(etat_discord, cryo::discord::Etat::Connecte { .. }));
        e.set_info_rendu(cryo::langue::t(&format!("Fenêtre : rendu {} · effet {} : {}",
            if self.rendu_transparent { "GPU (OpenGL)" } else { "logiciel (léger)" },
            cfg.apparence, if effet { "actif" } else { "inactif" })).into());
        e.set_accent_mode(cfg.accent_mode.clone().into());
        e.set_accent_windows(windows.map(|c| apparence::accent_lisible(c, clair).0).unwrap_or(apparence::accent_par_defaut()));
    }

    /// Brancher les rappels de l'interface.
    fn brancher(&mut self, w: &AppWindow) {
        self.brancher_pages(w);
        let e = w.global::<Etat>();
        let faible = w.as_weak();

        // --- Accueil ---
        e.on_basculer_pause(|| avec(|a| a.basculer_pause()));
        e.on_regler_luminosite(|v| avec(move |a| a.regler_luminosite(v.clamp(10, 100) as u32)));
        e.on_regler_orientation(|v| avec(move |a| a.regler_orientation(v as u32)));
        e.on_relancer_admin(|| avec(|a| a.relancer_admin()));
        e.on_editer_theme_actif(|| avec(|a| {
            let d = a.cfg().theme;
            a.editer(d);
        }));

        // --- Éditeur ---
        e.on_ed_choisir(|i, plus| avec(move |a| a.ed(|e| { e.choisir_ui(i, plus); true })));
        e.on_ed_grouper(|| avec(|a| a.ed(|e| e.grouper())));
        e.on_colorer_theme(|d, hex, nom| avec(move |a| {
            let Some(c) = cryo_rendu::Couleur::depuis_hex(hex.trim()) else {
                a.message("Code couleur invalide (ex. #3ddc84)", true);
                return;
            };
            let nom = if nom.starts_with('#') { nom.to_uppercase() } else { nom.to_string() };
            match bibliotheque::copie_coloree(&d, c, &nom) {
                Ok(_) => { a.message(format!("Thème créé en {nom}"), false); a.rafraichir_themes(true); }
                Err(e) => a.message(format!("Impossible : {e}"), true),
            }
        }));
        e.on_ed_calque_voisin(|sens| avec(move |a| a.ed(|e| e.calque_voisin(sens))));
        e.on_ed_choisir_plage(|a_ui, b_ui| avec(move |a| a.ed(|e| {
            let n = e.theme.calques.len() as i32;
            match (e.vers_theme(a_ui.clamp(0, n - 1)), e.vers_theme(b_ui.clamp(0, n - 1))) {
                (Some(x), Some(y)) => { e.choisir_plage(x, y); true }
                _ => false,
            }
        })));
        e.on_ed_degrouper(|| avec(|a| a.ed(|e| e.degrouper())));
        e.on_ed_basculer_aimant(|| avec(|a| {
            if let Some(e) = a.editeur.as_mut() { e.aimant = !e.aimant; }
            a.maj_editeur();
        }));
        e.on_ed_aligner(|m| avec(move |a| a.ed(|e| e.aligner(&m))));
        e.on_ed_redim_debut(|c| avec(move |a| a.ed(|e| { e.redim_debut(c); false })));
        e.on_ed_redim(|dx, dy, p| avec(move |a| a.ed(|e| e.redimensionner(dx, dy, p))));
        e.on_ed_redim_fin(|| avec(|a| a.ed(|e| { e.redim_fin(); false })));
        e.on_ed_basculer_visible(|i| avec(move |a| a.ed(|e| { e.basculer_visible_ui(i); true })));
        e.on_ed_monter(|| avec(|a| a.ed(|e| { e.monter(); true })));
        e.on_ed_descendre(|| avec(|a| a.ed(|e| { e.descendre(); true })));
        e.on_ed_supprimer(|| avec(|a| a.ed(|e| { e.supprimer(); true })));
        e.on_ed_dupliquer(|| avec(|a| a.ed(|e| { e.dupliquer(); true })));
        e.on_ed_appuyer(|x, y, plus| avec(move |a| a.ed(|e| { e.appuyer(x, y, plus); true })));
        e.on_ed_glisser(|dx, dy| avec(move |a| a.ed(|e| e.glisser(dx, dy))));
        e.on_ed_relacher(|| avec(|a| a.ed(|e| { e.relacher(); false })));
        e.on_ed_deplacer_clavier(|dx, dy| avec(move |a| a.ed(|e| e.deplacer(dx, dy))));
        e.on_ed_modifier(|c, v| avec(move |a| {
            // Un choix affiché en anglais revient en français (valeur du thème)
            let choix = a.m_props.iter().any(|p| p.cle == c && p.genre == "choix");
            let v = if choix { cryo::langue::vers_fr(&v) } else { v.to_string() };
            a.ed(|e| e.modifier(&c, &v))
        }));
        e.on_ed_modifier_couleur(|c, v| avec(move |a| a.ed(|e| e.modifier_couleur(&c, apparence::vers_couleur(v)))));
        e.on_ed_renommer(|n| avec(move |a| a.ed(|e| { e.renommer(&n); true })));
        e.on_ed_annuler(|| avec(|a| a.ed(|e| { let r = e.annuler(); r })));
        e.on_ed_retablir(|| avec(|a| a.ed(|e| { let r = e.retablir(); r })));
        e.on_ed_enregistrer(|| avec(|a| a.ed_enregistrer(false)));
        e.on_ed_appliquer(|| avec(|a| a.ed_enregistrer(true)));
        let f = faible.clone();
        e.on_ed_ajouter(move |genre| {
            if genre == "image" {
                if let Some(p) = choisir_fichier(&f, "Image", &["png", "webp", "jpg", "jpeg", "bmp"]) {
                    avec(move |a| {
                        let r = a.editeur.as_mut().map(|e| e.ajouter_image(&p));
                        match r {
                            Some(Err(err)) => a.message(format!("Image non ajoutée : {err}"), true),
                            _ => a.apres_edition(true),
                        }
                    });
                }
            } else {
                avec(move |a| a.ed(|e| e.ajouter(&genre)));
            }
        });
        let f = faible.clone();
        e.on_ed_choisir_fichier(move |cle| {
            let image_seule = cle == "fichier";
            let extensions: &[&str] = if image_seule {
                &["png", "webp", "jpg", "jpeg", "bmp"]
            } else {
                &["png", "webp", "jpg", "jpeg", "bmp", "gif", "mp4", "webm", "mkv", "mov", "avi"]
            };
            if let Some(p) = choisir_fichier(&f, "Image, GIF ou vidéo", extensions) {
                let cle = cle.to_string();
                avec(move |a| a.ed_fichier(cle, p));
            }
        });

        // --- Bibliothèque ---
        e.on_appliquer_theme(|d| avec(move |a| a.appliquer_theme(d.to_string())));
        e.on_editer_theme(|d| avec(move |a| a.editer(d.to_string())));
        e.on_dupliquer_theme(|d| avec(move |a| {
            match bibliotheque::dupliquer(&d) {
                Ok(n) => a.message(format!("Copie créée : {n}"), false),
                Err(err) => a.message(format!("Copie impossible : {err}"), true),
            }
            a.rafraichir_themes(true);
        }));
        e.on_supprimer_theme(|d| avec(move |a| a.supprimer_theme(d.to_string())));
        e.on_nouveau_theme(|| avec(|a| match bibliotheque::nouveau() {
            Ok(d) => { a.rafraichir_themes(true); a.editer(d); }
            Err(err) => a.message(format!("Création impossible : {err}"), true),
        }));
        e.on_ouvrir_dossier_themes(|| crate::ouvrir(&config::dossier_themes().display().to_string()));
        let f = faible.clone();
        e.on_importer_media(move || {
            if let Some(p) = choisir_fichier(&f, "Vidéo, GIF, image ou thème .cryo", &["gif", "mp4", "webm", "mkv", "mov", "avi", "png", "jpg", "jpeg", "webp", "bmp", partage::EXTENSION]) {
                avec(move |a| a.importer(p));
            }
        });
        let f = faible.clone();
        e.on_partager_theme(move |d| {
            let d = d.to_string();
            let nom = config::lister_themes().into_iter().find(|(x, _)| *x == d).map(|(_, n)| n).unwrap_or(d.clone());
            if let Some(cible) = choisir_enregistrement(&f, "Partager le thème", &format!("{nom}.cryo")) {
                avec(move |a| a.partager(vec![d], cible));
            }
        });
        let f = faible.clone();
        e.on_partager_bibliotheque(move || {
            if let Some(cible) = choisir_enregistrement(&f, "Partager toute la bibliothèque", "bibliotheque-cryo.cryo") {
                let tous: Vec<String> = config::lister_themes().into_iter().map(|(d, _)| d).collect();
                avec(move |a| a.partager(tous, cible));
            }
        });
        e.on_rechercher_gif(|q| avec(move |a| a.rechercher_gif(q.to_string(), false)));
        e.on_gifs_suivants(|| avec(|a| { let q = a.gif_requete.clone(); a.rechercher_gif(q, true) }));
        e.on_choisir_gif(|i| avec(move |a| a.choisir_gif(i)));
        e.on_utiliser_gif(|nouveau| avec(move |a| a.utiliser_gif(nouveau)));
        e.on_survol_gif(|i, dedans| avec(move |a| a.survol_gif(i, dedans)));
        e.on_choisir_mise_en_page(|i| avec(move |a| a.choisir_mise_en_page(i)));

        // --- Paramètres ---
        e.on_choisir_apparence(|v| avec(move |a| {
            a.service.modifier_interface(|c| c.apparence = v.to_string());
            a.appliquer_apparence();
        }));
        e.on_css_appliquer(|t| avec(move |a| a.enregistrer_css(t.to_string())));
        e.on_css_exemple(|| avec(|a| {
            let graine = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
            a.enregistrer_css(css::exemple_aleatoire(graine));
        }));
        e.on_css_effacer(|| avec(|a| a.enregistrer_css(String::new())));
        e.on_css_ouvrir(|| avec(|a| {
            let f = fichier_css();
            if !f.exists() {
                let _ = std::fs::write(&f, css::EXEMPLE);
                a.charger_css();
            }
            crate::ouvrir(&f.display().to_string());
        }));
        e.on_regler_opacite(|v| avec(move |a| {
            a.service.modifier_interface(|c| c.opacite_fond = v.clamp(0, 95) as u8);
            a.appliquer_apparence();
        }));
        e.on_regler_flou(|n| avec(move |a| {
            a.service.modifier_interface(|c| c.niveau_flou = n.clamp(0, 3) as u8);
            a.appliquer_apparence();
        }));
        e.on_basculer_discord(|| avec(|a| a.basculer_discord()));
        // RGB
        e.on_rgb_basculer(|| avec(|a| a.rgb_modifier(|c| c.actif = !c.actif)));
        e.on_rgb_choisir_effet(|id| avec(move |a| a.rgb_modifier(|c| c.effet = id.to_string())));
        e.on_rgb_couleur(|i, c| avec(move |a| {
            let hex = apparence::en_hex(c);
            a.rgb_modifier(|r| match i {
                0 => r.couleur1 = hex.clone(),
                1 => r.couleur2 = hex.clone(),
                _ => r.couleur_demarrage = hex.clone(),
            });
        }));
        e.on_rgb_basculer_demarrage_auto(|| avec(|a| a.rgb_modifier(|c| c.demarrage_auto = !c.demarrage_auto)));
        e.on_rgb_enregistrer_demarrage(|| avec(|a| {
            a.rgb_etat.lock().unwrap().demarrage_message = "Enregistrement en cours…".into();
            cryo::rgb::demander_enregistrement();
            a.maj_rgb();
        }));
        e.on_rgb_reglage(|cle, v| avec(move |a| a.rgb_modifier(|c| match cle.as_str() {
            "vitesse" => c.vitesse = v,
            "luminosite" => c.luminosite = v,
            "angle" => c.angle = v,
            _ => {}
        })));
        e.on_rgb_basculer_appareil(|cle| avec(move |a| a.rgb_modifier(|c| {
            if let Some(p) = c.placements.iter_mut().find(|p| p.cle == cle.as_str()) {
                p.actif = !p.actif;
            }
        })));
        e.on_rgb_choisir_appareil(|cle| avec(move |a| { a.rgb_selection = cle.to_string(); a.maj_rgb(); }));
        e.on_rgb_appui(|x, y, l, h| avec(move |a| a.rgb_appui(x, y, l, h)));
        e.on_rgb_glisser(|x, y| avec(move |a| a.rgb_glisser(x, y)));
        e.on_rgb_basculer_solo(|cle| avec(move |a| a.rgb_modifier(|c| {
            c.solo = if c.solo == cle.as_str() { String::new() } else { cle.to_string() };
        })));
        e.on_rgb_redetecter(|| avec(|a| {
            cryo::rgb::relancer_detection();
            a.message("Détection des appareils relancée (environ 30 s)", false);
        }));
        e.on_rgb_rotation(|angle| avec(move |a| {
            let cle = a.rgb_selection.clone();
            a.rgb_modifier(|c| if let Some(p) = c.placements.iter_mut().find(|p| p.cle == cle) {
                p.angle = angle.rem_euclid(360.0);
            });
        }));
        e.on_rgb_forme(|f| avec(move |a| {
            let cle = a.rgb_selection.clone();
            a.rgb_modifier(|c| if let Some(p) = c.placements.iter_mut().find(|p| p.cle == cle) {
                p.forme = f.to_string();
                // Taille adaptée à la nouvelle silhouette, au même endroit
                let (l, h) = cryo::rgb::elements::taille_defaut(if f.as_str() == "auto" { "ruban" } else { f.as_str() }, p.nombre);
                if f.as_str() != "auto" {
                    p.l = l.min(1.0 - p.x);
                    p.h = h.min(1.0 - p.y);
                }
            });
        }));
        e.on_rgb_nombre(|n| avec(move |a| {
            let cle = a.rgb_selection.clone();
            a.rgb_modifier(|c| if let Some(p) = c.placements.iter_mut().find(|p| p.cle == cle) {
                let ancien = p.nombre.max(1) as f32;
                p.nombre = n.clamp(1, 8) as u32;
                // Ventilateurs côte à côte : la longueur suit le nombre
                if p.l * cryo::rgb::RAPPORT >= p.h {
                    p.l = (p.l / ancien * p.nombre as f32).min(1.0 - p.x);
                } else {
                    p.h = (p.h / ancien * p.nombre as f32).min(1.0 - p.y);
                }
            });
        }));
        e.on_rgb_leds(|n| avec(move |a| {
            let cle = a.rgb_selection.clone();
            let reglable = a.rgb_etat.lock().unwrap().elements.iter().find(|e| e.cle == cle).and_then(|e| e.reglable.clone());
            if let Some((cle_taille, min, max)) = reglable {
                a.rgb_modifier(|c| { c.tailles.insert(cle_taille, (n.max(0) as u32).clamp(min, max)); });
            }
        }));
        e.on_rgb_relache(|| avec(|a| {
            if a.rgb_glisse.take().is_some() {
                a.rgb_enregistrer();
            }
        }));
        e.on_copier_litecoin(|| avec(|a| {
            if apparence::copier(cryo::dons::LITECOIN.trim()) {
                a.message("Adresse Litecoin copiée", false);
            } else {
                a.message("Copie impossible : sélectionne l'adresse à la main", true);
            }
        }));
        e.on_fermer_rappel_don(|| avec(|a| {
            a.service.modifier_interface(|c| c.rappel_don_vu = true);
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_don_rappel(false); }
        }));
        e.on_choisir_filtre(|i| avec(move |a| { a.bib_filtre = i.max(0) as usize; a.rafraichir_themes(true); }));
        e.on_oublier_discord(|| avec(|a| {
            cryo::discord::oublier();
            a.message("Autorisation Discord oubliée : elle sera redemandée", false);
        }));
        e.on_basculer_barre(|| avec(|a| {
            a.service.modifier_interface(|c| c.barre_reduite = !c.barre_reduite);
            let r = a.cfg().barre_reduite;
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_barre_reduite(r); }
        }));
        e.on_choisir_source_flou(|i| avec(move |a| {
            a.service.modifier_interface(|c| c.source_flou = if i == 1 { "fond".into() } else { "fenetres".into() });
            a.appliquer_apparence();
        }));
        e.on_choisir_accent_mode(|v| avec(move |a| {
            a.service.modifier_interface(|c| c.accent_mode = v.to_string());
            a.appliquer_apparence();
        }));
        e.on_choisir_accent(|c| avec(move |a| a.choisir_accent(c)));
        e.on_saisir_accent(|t| avec(move |a| {
            if let Some(c) = apparence::depuis_hex(&t) {
                a.choisir_accent(c);
            }
        }));
        e.on_pipette(|cible| avec(move |a| a.pipette(cible.to_string())));
        e.on_choisir_langue(|l| avec(move |a| {
            a.service.modifier_interface(|c| c.langue = l.to_string());
            appliquer_langue(&l);
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_langue(l); }
            // Tout ce qui vient du code Rust est reconstruit dans la nouvelle langue
            a.remplir();
            a.props_pour = None;
            a.maj_editeur();
            a.rafraichir_themes(true);
            a.maj_menus_plateau();
            let (cfg, etat) = (a.cfg(), a.service.etat());
            a.maj_statut(&etat, &cfg);
            a.maj_info_capteurs();
            a.appliquer_apparence();
        }));
        e.on_basculer_demarrage(|| avec(|a| a.basculer_demarrage()));
        e.on_basculer_admin(|| avec(|a| a.basculer_admin()));
        e.on_basculer_maj(|| avec(|a| {
            a.service.modifier_interface(|c| c.maj_auto = !c.maj_auto);
            let v = a.cfg().maj_auto;
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_maj_auto(v); }
        }));
        e.on_basculer_alerte(|| avec(|a| {
            a.service.modifier_interface(|c| c.alerte_conflit = !c.alerte_conflit);
            let v = a.cfg().alerte_conflit;
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_alerte_conflit(v); }
        }));
        e.on_regler_ips(|an, fi| avec(move |a| {
            a.service.modifier(|c| { c.ips_anime = an as u32; c.ips_fixe = fi as u32; });
            if let Some(w) = &a.fenetre { let e = w.global::<Etat>(); e.set_ips_anime(an); e.set_ips_fixe(fi); }
        }));
        e.on_regler_periode(|p| avec(move |a| {
            let p = p.clamp(100, 10_000);
            a.service.modifier_interface(|c| c.periode_capteurs_ms = p as u32);
            if let Some(w) = &a.fenetre { w.global::<Etat>().set_periode_capteurs(p); }
        }));
        e.on_saisir_periode(|t| avec(move |a| {
            match lire_secondes(&t) {
                Some(ms) => {
                    a.service.modifier_interface(|c| c.periode_capteurs_ms = ms);
                    if let Some(w) = &a.fenetre { w.global::<Etat>().set_periode_capteurs(ms as i32); }
                }
                None => a.message("Écris une durée en secondes, entre 0,1 et 10 (ex. 0,5)", true),
            }
        }));
        e.on_ouvrir_lien(|u| crate::ouvrir(&u));
        e.on_ouvrir_journal(|| crate::ouvrir(&config::fichier_journal().display().to_string()));
        e.on_ouvrir_dossier_cryo(|| crate::ouvrir(&config::dossier().display().to_string()));
        e.on_quitter(|| plus_tard(|a| a.quitter()));
        e.on_redemarrer(|| plus_tard(|a| a.redemarrer()));
    }

    // =====================================================================
    // Tic : état de l'écran, aperçus, messages
    // =====================================================================

    fn tic(&mut self) {
        let etat = self.service.etat();
        self.maj_plateau(&etat);
        let cfg = self.cfg();

        // Prévenir d'un conflit (TRCC, Vitral…)
        if etat.statut == Statut::Conflit {
            if cfg.alerte_conflit && !self.conflit_signale {
                self.conflit_signale = true;
                if self.fenetre.is_none() {
                    self.ouvrir_fenetre();
                }
                if let Some(w) = &self.fenetre {
                    w.global::<Etat>().set_page(0);
                }
            }
        } else {
            self.conflit_signale = false;
        }

        if self.fenetre.is_none() {
            return;
        }
        self.maj_flou_maison(&cfg);

        // Couleurs de Windows (l'utilisateur peut les changer à tout moment)
        if self.dernier_sondage.elapsed() >= Duration::from_secs(2) {
            self.dernier_sondage = Instant::now();
            let clair = apparence::systeme_clair();
            let translucide = cfg.apparence == "acrylique" || cfg.apparence == "mica";
            let accent = apparence::accent_windows(cfg.apparence == "clair" || (translucide && clair));
            if clair != self.clair_systeme || accent != self.accent_systeme {
                self.clair_systeme = clair;
                self.appliquer_apparence();
            }
            // interface.css modifié dans un autre éditeur : appliqué tout de suite
            let date = std::fs::metadata(fichier_css()).and_then(|m| m.modified()).ok();
            if date != self.css_date {
                self.charger_css();
                self.appliquer_apparence();
            }
        }

        self.maj_statut(&etat, &cfg);

        let page = self.fenetre.as_ref().map(|w| w.global::<Etat>().get_page()).unwrap_or(0);
        if self.derniers_capteurs.elapsed() >= Duration::from_secs(1) {
            self.derniers_capteurs = Instant::now();
            let lignes = lignes_capteurs(&etat.capteurs);
            if lignes.len() != self.m_capteurs.row_count() {
                self.m_capteurs.set_vec(lignes);
            } else {
                for (i, l) in lignes.into_iter().enumerate() {
                    if self.m_capteurs.row_data(i).as_ref() != Some(&l) {
                        self.m_capteurs.set_row_data(i, l);
                    }
                }
            }
            if page == 3 {
                self.maj_info_capteurs();
            }
        }

        match page {
            0 => self.maj_apercu(&cfg, &etat),
            1 => {
                if self.editeur.is_none() {
                    self.editer(cfg.theme.clone());
                }
                self.maj_capteurs_connus(&etat);
                let anime = self.editeur.as_mut().map(|e| e.est_anime()).unwrap_or(false);
                let du = self.dernier_rendu_ed.map(|t| t.elapsed() >= Duration::from_secs(1)).unwrap_or(true);
                if anime || du || self.ed_a_rendre {
                    self.rendre_editeur(&etat.capteurs);
                }
            }
            2 => {
                if self.dernier_scan.map(|t| t.elapsed() >= Duration::from_secs(3)).unwrap_or(true) {
                    self.rafraichir_themes(false);
                }
            }
            _ => {}
        }

        if let Some(fin) = self.message_fin {
            if Instant::now() >= fin {
                self.message_fin = None;
                if let Some(w) = &self.fenetre {
                    w.global::<Etat>().set_message("".into());
                }
            }
        }
    }

    fn maj_statut(&mut self, etat: &EtatService, cfg: &Config) {
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        let (texte, genre) = match etat.statut {
            Statut::Connecte => ("Écran connecté".to_string(), "ok"),
            Statut::Pause => ("En pause".to_string(), "pause"),
            Statut::Conflit => (format!("Écran pris par {}", etat.detail), "erreur"),
            Statut::Introuvable => ("Écran introuvable".to_string(), "erreur"),
            Statut::Connexion => ("Connexion…".to_string(), "attente"),
            Statut::Demarrage => ("Démarrage…".to_string(), "attente"),
        };
        e.set_statut(cryo::langue::t(&texte).into());
        e.set_statut_genre(genre.into());
        let modele = match etat.statut {
            Statut::Connecte => etat.modele.clone().unwrap_or_default(),
            Statut::Introuvable => "Branché ? Câble USB interne du ventirad".to_string(),
            _ => String::new(),
        };
        e.set_modele(cryo::langue::t(&modele).into());
        let admin = cryo::langue::t(if demarrage::est_admin() { "admin ✓" } else { "sans admin" });
        e.set_details_ecran(cryo::langue::t(&if etat.statut == Statut::Connecte {
            format!("{:.0} img/s · {admin}", etat.ips)
        } else {
            admin.to_string()
        }).into());
        e.set_pause(cfg.pause);
        let avertissement = if etat.statut == Statut::Conflit {
            format!("{} utilise l'écran : ferme-le pour que Cryo reprenne la main.", etat.detail)
        } else if !demarrage::est_admin() && !etat.capteurs.0.is_empty() && !etat.capteurs.0.contains_key("cpu.temperature") {
            "Températures CPU et ventilateurs indisponibles sans droits administrateur.".to_string()
        } else if let Some(a) = etat.avertissements.first() {
            format!("Thème : {a}")
        } else {
            String::new()
        };
        e.set_avertissement(cryo::langue::t(&avertissement).into());
    }

    fn maj_info_capteurs(&mut self) {
        let Some(w) = &self.fenetre else { return };
        let i = self.infos.lock().unwrap().clone();
        let texte = if !i.auxiliaire {
            "Auxiliaire des capteurs absent (outils\\lhm\\cryo-capteurs.exe) : seules la charge CPU et la RAM sont lues.".to_string()
        } else if let Some(l) = &i.lhm {
            format!("LibreHardwareMonitor {} · administrateur : {} · pilote PawnIO : {} · {} capteurs lus.",
                    l.lhm, if l.admin { "oui" } else { "non" }, l.pawnio, i.bruts)
        } else {
            "Auxiliaire des capteurs en cours de démarrage…".to_string()
        };
        w.global::<Etat>().set_info_capteurs(cryo::langue::t(&texte).into());
    }

    fn maj_apercu(&mut self, cfg: &Config, etat: &EtatService) {
        let date = bibliotheque::date_theme(&cfg.theme);
        let a_recharger = match &self.apercu {
            Some((d, dt, _)) => *d != cfg.theme || *dt != date,
            None => true,
        };
        if a_recharger {
            // Aperçu dessiné 3× plus grand : net dans la fenêtre, même agrandi
            self.apercu = Moteur::charger_hd(&config::chemin_theme(&cfg.theme), ECHELLE_APERCU).ok().map(|m| (cfg.theme.clone(), date, m));
            if self.apercu.is_none() {
                self.apercu = Moteur::nouveau_hd(cryo::service::theme_secours(), std::path::Path::new("."), ECHELLE_APERCU).ok()
                    .map(|m| (cfg.theme.clone(), date, m));
            }
            self.dernier_apercu = None;
        }
        let Some((_, _, m)) = self.apercu.as_mut() else { return };
        let anime = m.est_anime();
        if !anime && self.dernier_apercu.map(|t| t.elapsed() < Duration::from_secs(1)).unwrap_or(false) {
            return;
        }
        m.luminosite = cfg.luminosite.clamp(10, 100) as f32 / 100.0;
        let Ok(img) = m.rendre(self.t0.elapsed().as_millis() as u64, &etat.capteurs, cryo_rendu::horloge::maintenant()) else { return };
        self.dernier_apercu = Some(Instant::now());
        let nom = m.theme.nom.clone();
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_apercu(vers_image(&img));
            e.set_theme_actif_nom(nom.clone().into());
            let ips = if anime { cfg.ips_anime } else { cfg.ips_fixe };
            let ips = if ips == 0 { "max".to_string() } else { ips.to_string() };
            let fond = cryo::langue::t(if anime { "fond animé" } else { "fond fixe" });
            let img = cryo::langue::t("{} img/s").replace("{}", &ips);
            e.set_theme_actif_details(format!("{nom} · {fond} · {img}").into());
        }
    }

    // =====================================================================
    // Réglages de l'écran
    // =====================================================================

    fn basculer_pause(&mut self) {
        let p = !self.cfg().pause;
        self.service.modifier(|c| c.pause = p);
        if let Some(pl) = &self.plateau { pl.set_pause(p); }
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_pause(p); }
    }

    fn regler_luminosite(&mut self, v: u32) {
        self.service.modifier(|c| c.luminosite = v as u8);
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_luminosite(v as i32); }
        self.dernier_apercu = None;
        self.maj_menus_plateau();
    }

    fn regler_orientation(&mut self, v: u32) {
        self.service.modifier(|c| c.orientation = v);
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_orientation(v as i32); }
        self.maj_menus_plateau();
    }

    fn appliquer_theme(&mut self, dossier: String) {
        self.service.modifier(|c| c.theme = dossier.clone());
        // L'éditeur suit le thème affiché (sauf s'il a des modifications en cours)
        if self.editeur.as_ref().map(|e| e.dossier != dossier && !e.modifie).unwrap_or(false) {
            self.editeur = None;
        }
        self.maj_menus_plateau();
        self.rafraichir_themes(true);
        self.dernier_apercu = None;
        self.maj_editeur();
    }

    fn maj_demarrage(&mut self, installe: bool) {
        self.demarrage_auto = installe;
        if let Some(p) = &self.plateau { p.set_demarrage_auto(installe); }
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_demarrage_auto(installe); }
    }

    fn maj_admin(&mut self, installe: bool) {
        self.admin_auto = installe;
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_admin_auto(installe); }
    }

    fn basculer_admin(&mut self) {
        let voulu = !self.admin_auto;
        std::thread::spawn(move || {
            let r = if voulu { demarrage::installer_tache_admin() } else { demarrage::supprimer_tache_admin() };
            let installe = demarrage::tache_admin_installee();
            depuis_fil(move |a| {
                a.maj_admin(installe);
                match r {
                    Err(e) => a.message(format!("Lancement en administrateur : {e}"), true),
                    Ok(()) if installe => a.message("Cryo s'ouvrira en administrateur, sans demande, à chaque lancement", false),
                    Ok(()) => a.message("Cryo s'ouvrira de nouveau en mode normal", false),
                }
            });
        });
    }

    fn basculer_demarrage(&mut self) {
        let voulu = !self.demarrage_auto;
        // schtasks + autorisation Windows : dans un fil pour ne pas figer la fenêtre
        std::thread::spawn(move || {
            let r = if voulu { demarrage::installer_tache() } else { demarrage::supprimer_tache() };
            let installe = demarrage::tache_installee();
            depuis_fil(move |a| {
                a.maj_demarrage(installe);
                match r {
                    Err(e) => a.message(format!("Démarrage automatique : {e}"), true),
                    Ok(()) => a.message(if installe { "Cryo démarrera avec Windows" } else { "Démarrage automatique désactivé" }, false),
                }
            });
        });
    }

    fn relancer_admin(&mut self) {
        if demarrage::relancer_en_admin() {
            self.quitter();
        } else {
            self.message("Relance en administrateur annulée ou impossible", true);
        }
    }

    // =====================================================================
    // Paramètres : accent, pipette
    // =====================================================================

    fn choisir_accent(&mut self, c: Color) {
        let hex = apparence::en_hex(c);
        self.service.modifier_interface(|cfg| { cfg.accent = hex.clone(); cfg.accent_mode = "perso".into(); });
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_accent_hex(hex.into());
            e.set_accent_perso(Color::from_rgb_u8(c.red(), c.green(), c.blue()));
        }
        self.appliquer_apparence();
    }

    fn pipette(&mut self, cible: String) {
        if self.pipette.take().is_some() {
            if let Some(w) = &self.fenetre { w.global::<Etat>().set_pipette_active(false); }
            return;
        }
        if !apparence::PIPETTE_DISPONIBLE {
            self.message("La pipette n'est disponible que sous Windows", true);
            return;
        }
        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(30), || avec(|a| a.tic_pipette()));
        let crochet = apparence::pipette_armer();
        self.pipette = Some(Pipette { cible, crochet, relache: false, debut: Instant::now(), _minuterie: t });
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_pipette_active(true); }
        self.message("Pipette : clique sur la couleur voulue, n'importe où à l'écran (clic droit ou Échap pour annuler)", false);
    }

    /// Flou maison (niveaux Léger, Moyen et Fort d'Acrylique) : un fil capture
    /// l'écran derrière la fenêtre ~10 fois par seconde, en réduit la taille,
    /// le floute et le pose en fond. Windows ne permet pas de régler son propre
    /// flou, beaucoup trop fort.
    fn maj_flou_maison(&mut self, cfg: &Config) {
        if self.fenetre.is_none() {
            return;
        }
        // Partage d'écran détecté : plus d'effet (voir appliquer_apparence)
        if matches!(cfg.apparence.as_str(), "acrylique" | "mica") && self.dernier_sondage_enr.elapsed() >= Duration::from_secs(2) {
            self.dernier_sondage_enr = Instant::now();
            let e = apparence::enregistrement_en_cours();
            if e != self.enregistrement {
                self.enregistrement = e;
                log::info!("partage d'écran {}", if e { "détecté : fond opaque" } else { "terminé : effet rétabli" });
                self.appliquer_apparence();
            }
        }
        let Some(w) = &self.fenetre else { return };
        let voulu = cfg.apparence == "acrylique" && self.rendu_transparent && matches!(cfg.niveau_flou, 1..=3) && !self.enregistrement;
        let fenetres = cfg.source_flou != "fond";
        let hwnd = apparence::hwnd_brut(w.window());
        if hwnd.is_none() {
            self.loupe_ko = true;
        }
        // Ordre des méthodes pour flouter les fenêtres, Cryo restant visible
        // dans les enregistrements et partages d'écran :
        //  1. la Loupe de Windows (flou réglable, en direct) ;
        //  2. l'Acrylique de Windows 11 (dessiné par Windows, force fixe) ;
        //  3. Windows 10 : capture classique (Cryo caché des captures), et le
        //     fond d'écran pendant qu'un logiciel d'enregistrement tourne.
        let mut acrylique = false;
        let methode = if !voulu {
            None
        } else if !fenetres {
            Some(MethodeFlou::Fond)
        } else if !self.loupe_ko {
            hwnd.map(MethodeFlou::Loupe)
        } else if self.acrylique_systeme != Some(false) {
            acrylique = true;
            None
        } else {
            Some(MethodeFlou::Capture)
        };
        let zone = if methode.is_some() { apparence::zone_client(w.window()) } else { None };
        let exclure = methode == Some(MethodeFlou::Capture) && zone.is_some();
        if exclure != self.flou_exclu {
            let ok = apparence::exclure_de_capture(w.window(), exclure);
            self.flou_exclu = exclure && ok;
        }
        let info = match (voulu, methode, acrylique) {
            (false, _, _) => "",
            (_, Some(MethodeFlou::Fond), _) => "Fond d'écran flouté. Cryo reste visible dans les enregistrements.",
            (_, Some(MethodeFlou::Loupe(_)), _) => "Fenêtres floutées par la Loupe de Windows. Cryo reste visible dans les enregistrements.",
            (_, Some(MethodeFlou::Capture), _) => "Windows 10 : Cryo est caché des captures pendant ce flou ; il passe au fond d'écran quand OBS, Streamlabs… tournent.",
            (_, None, true) => "Acrylique de Windows 11 : force fixe (la Loupe ne marche pas sur ce PC). Cryo reste visible dans les enregistrements.",
            _ => "",
        };
        let rayon = match cfg.niveau_flou { 1 => 2, 2 => 6, _ => 12 };
        let demande = zone.zip(methode).map(|(z, m)| (z, rayon, m));
        let c = w.global::<Cryo>();
        if demande.is_none() && c.get_flou_maison() {
            c.set_flou_maison(false);
            c.set_fond_flou(Image::default());
        }
        w.global::<Etat>().set_info_flou(info.into());
        let mut partage = self.flou_maison.lock().unwrap();
        let demarrer = partage.is_none() && demande.is_some();
        *partage = demande;
        drop(partage);
        if demarrer {
            let partage = self.flou_maison.clone();
            std::thread::spawn(move || boucle_flou(partage));
        }
        if acrylique != self.veut_acrylique_systeme {
            self.veut_acrylique_systeme = acrylique;
            self.appliquer_apparence();
        }
    }

    /// Le fil du flou n'a rien obtenu de la Loupe : méthode suivante.
    fn loupe_indisponible(&mut self) {
        if !self.loupe_ko {
            log::warn!("Loupe de Windows indisponible pour le flou : Acrylique de Windows 11 à la place");
            self.loupe_ko = true;
            let cfg = self.cfg();
            self.maj_flou_maison(&cfg);
        }
    }

    fn tic_pipette(&mut self) {
        let Some(p) = self.pipette.as_mut() else { return };
        if apparence::echap() || apparence::pipette_annulee() || p.debut.elapsed() > Duration::from_secs(30) {
            self.pipette = None;
            if let Some(w) = &self.fenetre { w.global::<Etat>().set_pipette_active(false); }
            return;
        }
        let mut couleur = apparence::pixel_sous_souris();
        if let (Some(c), Some(w)) = (couleur, &self.fenetre) {
            w.global::<Etat>().set_pipette_couleur(c);
        }
        if p.crochet {
            // Le crochet a vu le clic (même un tap très court) : couleur à cet endroit
            let Some((x, y)) = apparence::pipette_clic() else { return };
            couleur = apparence::pixel_a(x, y).or(couleur);
        } else {
            let appuye = apparence::bouton_gauche();
            if !p.relache {
                // attendre que le clic sur le bouton « Pipette » soit relâché
                if !appuye { p.relache = true; }
                return;
            }
            if !appuye {
                return;
            }
        }
        log::info!("pipette : {:?}", couleur.map(apparence::en_hex));
        let cible = p.cible.clone();
        self.pipette = None;
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_pipette_active(false); }
        let Some(c) = couleur else { return };
        if cible == "accent" {
            self.choisir_accent(c);
            self.message(format!("Accent : {}", apparence::en_hex(c)), false);
        } else if let Some(cle) = cible.strip_prefix("prop:") {
            let cle = cle.to_string();
            self.ed(|e| e.modifier_couleur(&cle, apparence::vers_couleur(c)));
        }
    }

    // =====================================================================
    // Éditeur
    // =====================================================================

    fn editer(&mut self, dossier: String) {
        if let Some(e) = self.editeur.as_mut() {
            if e.dossier == dossier {
                if let Some(w) = &self.fenetre { w.global::<Etat>().set_page(1); }
                return;
            }
            if e.modifie {
                let nom = e.theme.nom.clone();
                match e.enregistrer() {
                    Ok(()) => self.message(format!("« {nom} » enregistré"), false),
                    Err(err) => { self.message(format!("« {nom} » non enregistré : {err}"), true); return; }
                }
            }
        }
        match Editeur::ouvrir(&config::dossier_themes(), &dossier) {
            Ok(mut e) => {
                // Thème fait depuis une image / un GIF : le média est déjà
                // sélectionné, prêt à être déplacé ou redimensionné.
                if matches!(e.theme.calques.first().map(|c| &c.contenu), Some(Contenu::Image { .. } | Contenu::Animation { .. })) {
                    e.selectionner(Some(0), false);
                }
                let etat = self.service.etat();
                let mut ids = e.capteurs_connus.clone();
                ids.extend(etat.capteurs.0.keys().filter(|k| !ids.contains(k)).cloned().collect::<Vec<_>>());
                e.capteurs_connus = ids;
                self.editeur = Some(e);
            }
            Err(err) => {
                self.message(format!("Thème illisible : {err}"), true);
                return;
            }
        }
        self.props_pour = None;
        self.ed_a_rendre = true;
        self.maj_editeur();
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_page(1); }
    }

    fn maj_capteurs_connus(&mut self, etat: &EtatService) {
        if let Some(e) = self.editeur.as_mut() {
            for k in etat.capteurs.0.keys() {
                if !e.capteurs_connus.contains(k) {
                    e.capteurs_connus.push(k.clone());
                }
            }
        }
    }

    /// Applique une action à l'éditeur ; si elle renvoie vrai, rafraîchit l'affichage.
    fn ed(&mut self, f: impl FnOnce(&mut Editeur) -> bool) {
        let Some(e) = self.editeur.as_mut() else { return };
        if f(e) {
            self.apres_edition(true);
        } else {
            self.apres_edition(false);
        }
    }

    fn apres_edition(&mut self, change: bool) {
        if change {
            self.ed_a_rendre = true;
            let etat = self.service.etat();
            self.rendre_editeur(&etat.capteurs);
        }
        self.maj_editeur();
    }

    fn rendre_editeur(&mut self, reelles: &ValeursCapteurs) {
        let t = self.t0.elapsed().as_millis() as u64;
        let Some(e) = self.editeur.as_mut() else { return };
        let valeurs = editeur::valeurs_demo().fusionner(reelles.clone());
        let img = e.rendre(t, &valeurs);
        self.ed_a_rendre = false;
        self.dernier_rendu_ed = Some(Instant::now());
        if let (Some(img), Some(w)) = (img, &self.fenetre) {
            w.global::<Etat>().set_ed_apercu(vers_image(&img));
        }
        // Le cadre de sélection dépend des polices du moteur, prêtes après le rendu
        self.maj_boite();
    }

    fn maj_boite(&mut self) {
        let (Some(e), Some(w)) = (self.editeur.as_ref(), &self.fenetre) else { return };
        let boite = e.boite_selection()
            .map(|(x, y, l, h)| Boite { x, y, l, h, visible: true })
            .unwrap_or(Boite { x: 0.0, y: 0.0, l: 0.0, h: 0.0, visible: false });
        let et = w.global::<Etat>();
        et.set_ed_boite(boite);
        et.set_ed_lasso(e.cadre_lasso.map(|(x, y, l, h)| Boite { x, y, l, h, visible: true })
            .unwrap_or(Boite { x: 0.0, y: 0.0, l: 0.0, h: 0.0, visible: false }));
        let titre = match e.selection.and_then(|i| e.theme.calques.get(i)).filter(|_| e.autres.is_empty()) {
            Some(c) => format!("{} · {}, {}", e.titre_selection(), c.x.round(), c.y.round()),
            None => e.titre_selection(),
        };
        et.set_ed_titre_selection(cryo::langue::t(&titre).into());
    }

    fn maj_editeur(&mut self) {
        let actif = self.cfg().theme;
        let (Some(e), Some(w)) = (self.editeur.as_ref(), &self.fenetre) else { return };
        let et = w.global::<Etat>();
        et.set_ed_nom(e.theme.nom.clone().into());
        et.set_ed_dossier(e.dossier.clone().into());
        et.set_ed_modifie(e.modifie);
        et.set_ed_peut_annuler(e.peut_annuler());
        et.set_ed_peut_retablir(e.peut_retablir());
        et.set_ed_est_actif(e.dossier == actif);
        et.set_ed_portrait(e.theme.hauteur > e.theme.largeur);
        et.set_ed_selection(e.vers_ui(e.selection));
        et.set_ed_aimant(e.aimant);
        et.set_ed_guides(ModelRc::new(VecModel::from(e.guides.iter().map(|(v, p)| Guide { vertical: *v, pos: *p }).collect::<Vec<_>>())));

        let n = e.theme.calques.len();
        let calques: Vec<CalqueVue> = e.theme.calques.iter().enumerate().rev().map(|(i, c)| CalqueVue {
            nom: cryo::langue::t(&editeur::nom_calque(c)).into(),
            icone: chemin_icone(editeur::icone_calque(c)).into(),
            visible: c.visible,
            choisi: e.est_selectionne(i),
            groupe: c.groupe as i32,
        }).collect();
        let _ = n;
        et.set_ed_multi(e.selectionnes().len() as i32);
        et.set_ed_groupee(e.selection_groupee());
        if calques.len() != self.m_calques.row_count() {
            self.m_calques.set_vec(calques);
        } else {
            for (i, c) in calques.into_iter().enumerate() {
                if self.m_calques.row_data(i).as_ref() != Some(&c) {
                    self.m_calques.set_row_data(i, c);
                }
            }
        }

        let props: Vec<Propriete> = e.proprietes().into_iter().map(vers_propriete).collect();
        let meme_forme = self.props_pour == Some(e.selection) && props.len() == self.m_props.row_count()
            && props.iter().enumerate().all(|(i, p)| self.m_props.row_data(i).map(|q| q.cle == p.cle && q.genre == p.genre && q.choix.row_count() == p.choix.row_count()).unwrap_or(false));
        if meme_forme {
            for (i, p) in props.into_iter().enumerate() {
                let ancien = self.m_props.row_data(i).unwrap();
                if ancien.valeur != p.valeur || ancien.indice != p.indice || ancien.couleur != p.couleur {
                    self.m_props.set_row_data(i, p);
                }
            }
        } else {
            self.m_props.set_vec(props);
            self.props_pour = Some(e.selection);
        }
        self.maj_boite();
    }

    fn ed_enregistrer(&mut self, afficher: bool) {
        let Some(e) = self.editeur.as_mut() else { return };
        let nom = e.theme.nom.clone();
        let dossier = e.dossier.clone();
        if let Err(err) = e.enregistrer() {
            self.message(format!("Enregistrement impossible : {err}"), true);
            return;
        }
        if afficher || self.cfg().theme == dossier {
            // Recharge le thème sur l'écran
            self.service.modifier(|c| c.theme = dossier.clone());
            self.maj_menus_plateau();
            self.message(format!("« {nom} » enregistré et affiché sur l'écran"), false);
        } else {
            self.message(format!("« {nom} » enregistré"), false);
        }
        self.signature_themes.clear();
        self.maj_editeur();
    }

    fn ed_fichier(&mut self, cle: String, chemin: PathBuf) {
        let Some(e) = self.editeur.as_mut() else { return };
        if bibliotheque::est_image(&chemin) {
            match e.copier_dans_theme(&chemin) {
                Ok(nom) => {
                    if cle == "fond_fichier" {
                        e.definir_fond(Fond::Image { fichier: nom });
                        self.apres_edition(true);
                    } else {
                        self.ed(|e| e.modifier(&cle, &nom));
                    }
                }
                Err(err) => self.message(format!("Copie impossible : {err}"), true),
            }
        } else {
            let dossier = e.dossier_theme();
            let (l, h) = (e.theme.largeur, e.theme.hauteur);
            let cible = e.dossier.clone();
            self.convertir_pour_editeur(chemin, dossier, l, h, cible, false);
        }
    }

    /// Convertit un GIF/une vidéo en fond animé du thème en cours d'édition.
    fn convertir_pour_editeur(&mut self, source: PathBuf, dossier: PathBuf, l: u32, h: u32, cible: String, temporaire: bool) {
        self.debut_conversion("Conversion pour l'écran…");
        std::thread::spawn(move || {
            let r = bibliotheque::convertir_dans(&source, &dossier, l, h, progression_fil());
            if temporaire {
                let _ = std::fs::remove_file(&source);
            }
            depuis_fil(move |a| {
                a.fin_conversion();
                match r {
                    Ok(nom) => {
                        let ok = match a.editeur.as_mut() {
                            Some(e) if e.dossier == cible => { e.definir_fond(Fond::Animation { fichier: nom }); true }
                            _ => false,
                        };
                        if ok {
                            a.apres_edition(true);
                            a.message("Fond animé prêt", false);
                            if let Some(w) = &a.fenetre { w.global::<Etat>().set_page(1); }
                        }
                    }
                    Err(e) => a.message(format!("Conversion impossible : {e}"), true),
                }
            });
        });
    }

    // =====================================================================
    // Bibliothèque
    // =====================================================================

    fn rafraichir_themes(&mut self, force: bool) {
        self.dernier_scan = Some(Instant::now());
        let actif = self.cfg().theme;
        let liste = config::lister_themes();
        let mut signature = format!("{actif}#{}", self.bib_filtre);
        let mut vues = Vec::with_capacity(liste.len());
        for (dossier, nom) in &liste {
            let date = bibliotheque::date_theme(dossier);
            signature += &format!("|{dossier}:{nom}:{date:?}");
            let a_jour = self.vignettes.get(dossier).map(|v| v.date == date).unwrap_or(false);
            if !a_jour {
                if let Some((img, anime, categories)) = bibliotheque::vignette(dossier) {
                    self.vignettes.insert(dossier.clone(), Vignette { date, image: tampon(&img), anime, categories });
                }
            }
            let v = self.vignettes.get(dossier);
            let filtre = bibliotheque::FILTRES.get(self.bib_filtre).map(|f| f.1).unwrap_or("");
            if !filtre.is_empty() && !v.map(|v| v.categories.contains(&filtre)).unwrap_or(false) {
                continue;
            }
            vues.push(ThemeVue {
                dossier: dossier.clone().into(),
                nom: nom.clone().into(),
                vignette: v.map(|v| Image::from_rgb8(v.image.clone())).unwrap_or_default(),
                actif: *dossier == actif,
                anime: v.map(|v| v.anime).unwrap_or(false),
            });
        }
        if force || signature != self.signature_themes {
            self.signature_themes = signature;
            self.m_themes.set_vec(vues);
            self.maj_menus_plateau();
        }
    }

    fn supprimer_theme(&mut self, dossier: String) {
        if dossier == self.cfg().theme {
            self.message("C'est le thème affiché : choisis-en un autre avant de le supprimer", true);
            return;
        }
        let confirme = matches!(&self.suppression, Some((d, t)) if *d == dossier && t.elapsed() < Duration::from_secs(5));
        if !confirme {
            self.suppression = Some((dossier, Instant::now()));
            self.message("Clique encore sur la corbeille pour supprimer définitivement ce thème", false);
            return;
        }
        self.suppression = None;
        if self.editeur.as_ref().map(|e| e.dossier == dossier).unwrap_or(false) {
            self.editeur = None;
        }
        match bibliotheque::supprimer(&dossier) {
            Ok(()) => self.message("Thème supprimé", false),
            Err(e) => self.message(format!("Suppression impossible : {e}"), true),
        }
        self.vignettes.remove(&dossier);
        self.rafraichir_themes(true);
    }

    fn debut_conversion(&mut self, texte: &str) {
        self.conv_active = true;
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_conv_active(true);
            e.set_conv_texte(texte.into());
            e.set_conv_progression(-1.0);
        }
    }

    fn fin_conversion(&mut self) {
        self.conv_active = false;
        if let Some(w) = &self.fenetre {
            w.global::<Etat>().set_conv_active(false);
        }
    }

    /// Change les réglages RGB (effet en direct) et les enregistre.
    fn rgb_modifier(&mut self, f: impl FnOnce(&mut cryo::rgb::ConfigRgb)) {
        f(&mut self.rgb_config.lock().unwrap());
        self.rgb_enregistrer();
        self.maj_rgb();
    }

    fn rgb_enregistrer(&mut self) {
        let r = self.rgb_config.lock().unwrap().clone();
        self.service.modifier_interface(|c| c.rgb = r);
    }

    /// Élément sous le pointeur (le dernier dessiné est au-dessus).
    fn rgb_appui(&mut self, x: f32, y: f32, l: f32, h: f32) {
        let cfg = self.rgb_config.lock().unwrap().clone();
        let presents: Vec<String> = self.rgb_etat.lock().unwrap().elements.iter().map(|e| e.cle.clone()).collect();
        let (px, py) = (1.0 / l.max(1.0), 1.0 / h.max(1.0)); // un pixel, en 0..1
        // Poignées de l'élément choisi d'abord (rotation au-dessus du coin haut-droit, taille en bas à droite)
        if let Some(p) = cfg.placements.iter().find(|p| p.cle == self.rgb_selection && presents.contains(&p.cle)) {
            let (bx, by, bl, bh) = p.boite();
            let ry = if by / py > 36.0 { by - 23.0 * py } else { by + bh + 23.0 * py };
            let rx = bx + bl;
            if ((x - rx) / px).powi(2) + ((y - ry) / py).powi(2) <= 15.0f32.powi(2) {
                self.rgb_glisse = Some((p.cle.clone(), Geste::Tourner, 0.0, 0.0));
                return self.maj_rgb();
            }
            if (x - (bx + bl)).abs() <= 10.0 * px && (y - (by + bh)).abs() <= 10.0 * py {
                self.rgb_glisse = Some((p.cle.clone(), Geste::Taille, 0.0, 0.0));
                return self.maj_rgb();
            }
        }
        // Sinon l'élément sous le pointeur, dans sa forme tournée (le dernier dessiné est au-dessus)
        let touche = cfg.placements.iter().rev()
            .filter(|p| presents.contains(&p.cle) && (p.actif || p.cle == self.rgb_selection))
            .find(|p| {
                let (bx, by, bl, bh) = p.boite();
                x >= bx - 4.0 * px && x <= bx + bl + 4.0 * px && y >= by - 4.0 * py && y <= by + bh + 4.0 * py
            });
        self.rgb_glisse = touche.map(|p| {
            let (bx, by, ..) = p.boite();
            (p.cle.clone(), Geste::Deplacer, x - bx, y - by)
        });
        if let Some((cle, ..)) = &self.rgb_glisse {
            self.rgb_selection = cle.clone();
        }
        self.maj_rgb();
    }

    fn rgb_glisser(&mut self, x: f32, y: f32) {
        let Some((cle, geste, dx, dy)) = self.rgb_glisse.clone() else { return };
        {
            let mut c = self.rgb_config.lock().unwrap();
            if let Some(p) = c.placements.iter_mut().find(|p| p.cle == cle) {
                let (bx, by, bl, bh) = p.boite();
                match geste {
                    Geste::Taille => {
                        p.redimensionner_boite((x - bx).clamp(0.02, 1.0 - bx), (y - by).clamp(0.03, 1.0 - by));
                    }
                    Geste::Deplacer => {
                        let nx = (x - dx).clamp(0.0, (1.0 - bl).max(0.0));
                        let ny = (y - dy).clamp(0.0, (1.0 - bh).max(0.0));
                        p.x += nx - bx;
                        p.y += ny - by;
                    }
                    Geste::Tourner => {
                        // Angle du pointeur autour du centre (dans le repère 16:9), 0° = vers le haut
                        let (cx, cy) = (p.x + p.l / 2.0, p.y + p.h / 2.0);
                        let a = ((x - cx) * cryo::rgb::RAPPORT).atan2(cy - y).to_degrees();
                        // Aimanté tous les 15°
                        p.angle = ((a / 15.0).round() * 15.0).rem_euclid(360.0);
                    }
                }
            }
        }
        self.maj_rgb();
    }

    /// Page RGB : état, listes, et aperçu de la toile (effet + silhouettes).
    fn maj_rgb(&mut self) {
        // Le fil RGB a enregistré une couleur de démarrage : on la retient
        let enregistree = self.rgb_config.lock().unwrap().demarrage_enregistre.clone();
        if enregistree != self.cfg().rgb.demarrage_enregistre {
            self.service.modifier_interface(|c| c.rgb.demarrage_enregistre = enregistree);
        }
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        let cfg = self.rgb_config.lock().unwrap().clone();
        let etat = self.rgb_etat.lock().unwrap().clone();
        // « Préfixe : noms » ligne par ligne (le préfixe est traduit)
        let msg: Vec<String> = etat.demarrage_message.lines().map(|l| match l.split_once(" : ") {
            Some((a, b)) => format!("{} : {b}", cryo::langue::t(a)),
            None => cryo::langue::t(l),
        }).collect();
        e.set_rgb_demarrage_message(msg.join("\n").into());
        e.set_rgb_actif(cfg.actif);
        e.set_rgb_connecte(etat.connecte);
        e.set_rgb_message(cryo::langue::t(&etat.message).into());
        e.set_rgb_avertissement(cryo::langue::t(&etat.avertissement).into());
        e.set_rgb_effet(cfg.effet.clone().into());
        let desc = cryo::rgb::EFFETS.iter().find(|(id, ..)| *id == cfg.effet).map(|(_, _, d)| cryo::langue::t(d)).unwrap_or_default();
        e.set_rgb_effet_description(desc.into());
        e.set_rgb_couleur1(apparence::depuis_hex(&cfg.couleur1).unwrap_or(slint::Color::from_rgb_u8(127, 216, 255)));
        e.set_rgb_couleur2(apparence::depuis_hex(&cfg.couleur2).unwrap_or(slint::Color::from_rgb_u8(255, 79, 216)));
        e.set_rgb_couleur_demarrage(apparence::depuis_hex(&cfg.couleur_demarrage()).unwrap_or(slint::Color::from_rgb_u8(255, 255, 255)));
        e.set_rgb_demarrage_auto(cfg.demarrage_auto);
        e.set_rgb_deux_couleurs(cryo::rgb::DEUX_COULEURS.contains(&cfg.effet.as_str()));
        e.set_rgb_vitesse(cfg.vitesse);
        e.set_rgb_luminosite(cfg.luminosite);
        e.set_rgb_angle(cfg.angle);
        e.set_rgb_solo(cfg.solo.clone().into());
        // L'élément choisi a disparu (débranché) : plus de sélection
        if !self.rgb_selection.is_empty() && !etat.elements.iter().any(|x| x.cle == self.rgb_selection) {
            self.rgb_selection.clear();
        }
        e.set_rgb_selection(self.rgb_selection.clone().into());
        let mut appareils = Vec::new();
        let mut blocs = Vec::new();
        for el in &etat.elements {
            let Some(p) = cfg.placements.iter().find(|p| p.cle == el.cle) else { continue };
            let genre = el.parties.first().and_then(|pa| etat.appareils.get(pa.appareil)).map(|a| a.genre_texte()).unwrap_or("Appareil");
            let mut detail = if el.zone.is_empty() {
                format!("{} · {} LED", cryo::langue::t(genre), el.leds())
            } else {
                format!("{} · {} LED", el.zone, el.leds())
            };
            if el.reglable.is_some() && el.leds() == 0 {
                detail = format!("{} · {}", el.zone, cryo::langue::t("0 LED : clique pour dire ce qui est branché"));
            }
            if el.parties.len() > 1 {
                detail = format!("{detail} · {}", cryo::langue::t("filaire + sans fil"));
            }
            let nom = if el.zone.is_empty() { el.nom.clone() } else { format!("{} · {}", el.nom, cryo::langue::t("connecteur")) };
            let c = etat.couleurs.get(&el.cle).and_then(|v| v.first().copied()).unwrap_or([60, 66, 78]);
            let allume = p.actif && (cfg.solo.is_empty() || cfg.solo == el.cle);
            appareils.push(AppareilRgb {
                cle: el.cle.clone().into(),
                nom: nom.clone().into(),
                detail: detail.into(),
                actif: p.actif,
                solo: cfg.solo == el.cle,
                couleur: if allume { slint::Color::from_rgb_u8(c[0], c[1], c[2]) } else { slint::Color::from_rgb_u8(40, 44, 52) },
            });
            let (bx, by, bl, bh) = p.boite();
            blocs.push(BlocRgb {
                x: bx, y: by, l: bl, h: bh, nom: nom.into(),
                choisi: p.cle == self.rgb_selection, actif: allume,
                visible: p.actif || p.cle == self.rgb_selection,
            });
            if p.cle == self.rgb_selection {
                e.set_rgb_sel_nom(el.nom.clone().into());
                e.set_rgb_sel_forme(if p.forme.is_empty() { "auto".into() } else { p.forme.clone().into() });
                e.set_rgb_sel_nombre(p.nombre.max(1) as i32);
                e.set_rgb_sel_angle(p.angle.rem_euclid(360.0));
                e.set_rgb_sel_leds(el.leds() as i32);
                e.set_rgb_sel_reglable(el.reglable.is_some());
                e.set_rgb_sel_max(el.reglable.as_ref().map(|r| r.2.min(300) as i32).unwrap_or(0));
            }
        }
        maj_modele(&self.rgb_m_appareils, appareils);
        maj_modele(&self.rgb_m_blocs, blocs);
        let (l, h) = (960u32, 540u32);
        let px = cryo::rgb::silhouettes::dessiner(&cfg, &etat, &self.rgb_selection, l, h);
        e.set_rgb_apercu(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&px, l, h)));
    }

    /// Le rappel « Soutenir Cryo » : une seule fois, après 7 jours, si des liens existent.
    fn rappel_don_du(&self, cfg: &Config) -> bool {
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        cryo::dons::configures() && !cfg.rappel_don_vu && cfg.premier_lancement > 0
            && maintenant.saturating_sub(cfg.premier_lancement) >= 7 * 24 * 3600
    }

    fn demarrer_discord(&mut self) {
        use std::sync::atomic::Ordering;
        if self.discord_actif.swap(true, Ordering::Relaxed) {
            return; // déjà en route
        }
        cryo::discord::demarrer(self.discord_actif.clone(), self.discord_etat.clone(),
                                |e| depuis_fil(move |a| a.maj_discord(&e)));
    }

    fn maj_discord(&mut self, e: &cryo::discord::Etat) {
        if let Some(w) = &self.fenetre {
            let et = w.global::<Etat>();
            et.set_discord_etat(cryo::langue::t(&e.texte()).into());
            et.set_discord_connecte(matches!(e, cryo::discord::Etat::Connecte { .. }));
        }
    }

    fn basculer_discord(&mut self) {
        let voulu = !self.cfg().discord_actif;
        self.service.modifier_interface(|c| c.discord_actif = voulu);
        if voulu {
            self.demarrer_discord();
        } else {
            self.discord_actif.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(w) = &self.fenetre {
            w.global::<Etat>().set_discord_actif(voulu);
        }
    }

    /// Écrit un fichier .cryo et le montre dans l'Explorateur.
    fn partager(&mut self, dossiers: Vec<String>, cible: PathBuf) {
        match partage::exporter(&dossiers, &cible) {
            Ok(n) => {
                self.message(format!("{n} thème(s) partagé(s) dans {}", cible.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()), false);
                #[cfg(windows)]
                let _ = std::process::Command::new("explorer").arg(format!("/select,{}", cible.display())).spawn();
            }
            Err(e) => self.message(format!("Partage impossible : {e}"), true),
        }
    }

    fn importer(&mut self, chemin: PathBuf) {
        if self.conv_active {
            return;
        }
        // Thème(s) partagé(s) en .cryo : installés tels quels
        if chemin.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(partage::EXTENSION)).unwrap_or(false) {
            match partage::importer(&chemin) {
                Ok(d) => {
                    self.message(format!("{} thème(s) ajouté(s) à la bibliothèque", d.len()), false);
                    self.rafraichir_themes(true);
                }
                Err(e) => self.message(format!("Import impossible : {e}"), true),
            }
            return;
        }
        let nom = bibliotheque::nom_depuis_fichier(&chemin);
        let mise_en_page = bibliotheque::cle_mise_en_page(self.mise_en_page);
        self.debut_conversion(&format!("Import de « {nom} »…"));
        std::thread::spawn(move || {
            let r = bibliotheque::creer_depuis_media(&chemin, &nom, mise_en_page, progression_fil());
            depuis_fil(move |a| {
                a.fin_conversion();
                match r {
                    Ok(d) => {
                        a.message(format!("Thème « {nom} » créé"), false);
                        a.rafraichir_themes(true);
                        if let Some(w) = &a.fenetre {
                            let e = w.global::<Etat>();
                            e.set_page(2);
                            e.set_bib_onglet(0);
                        }
                        log::info!("thème importé : {d}");
                    }
                    Err(e) => a.message(format!("Import impossible : {e}"), true),
                }
            });
        });
    }

    // ---- GIF (KLIPY) ----

    fn rechercher_gif(&mut self, requete: String, suite: bool) {
        let requete = requete.trim().to_string();
        if requete.is_empty() {
            return;
        }
        let cfg = self.cfg();
        let Some(cle) = klipy::cle() else { return };
        if !suite {
            self.gif_page = 1;
            self.gif_animes.clear();
            self.gif_survol = None;
            self.minuterie_gif.stop();
            self.gifs.clear();
            self.gif_images.clear();
            self.m_gifs.set_vec(vec![]);
            if let Some(w) = &self.fenetre {
                let e = w.global::<Etat>();
                e.set_gif_selection(-1);
                e.set_gif_apercu(Image::default());
                e.set_gif_titre("".into());
            }
        } else if !self.gif_suivant {
            self.message("Pas d'autres résultats", false);
            return;
        } else {
            self.gif_page += 1;
        }
        self.gif_requete = requete.clone();
        self.gif_generation += 1;
        let generation = self.gif_generation;
        let page = self.gif_page;
        if let Some(w) = &self.fenetre { w.global::<Etat>().set_gif_etat("Recherche…".into()); }
        std::thread::spawn(move || {
            let r = klipy::rechercher(cle, &cfg.id_klipy, &requete, page);
            let vignettes: Vec<Option<String>> = r.as_ref().map(|(g, _)| g.iter().map(|g| g.vignette.clone()).collect()).unwrap_or_default();
            let depart = depuis_fil_compte(generation, r);
            // Vignettes une par une, au fur et à mesure
            for (i, url) in vignettes.into_iter().enumerate() {
                let Some(url) = url else { continue };
                let Ok(octets) = klipy::telecharger(&url, 4) else { continue };
                let Ok(img) = image::load_from_memory(&octets) else { continue };
                let img = img.thumbnail(320, 240).to_rgba8();
                let px = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
                depuis_fil(move |a| a.vignette_gif(generation, depart + i, px));
            }
        });
    }

    fn resultats_gif(&mut self, generation: u64, r: Result<(Vec<klipy::Gif>, bool), String>) {
        if generation != self.gif_generation {
            return;
        }
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        match r {
            Ok((gifs, suivant)) => {
                self.gif_suivant = suivant;
                e.set_gif_etat(if gifs.is_empty() && self.gifs.is_empty() { "Aucun résultat".into() } else { "".into() });
                for g in gifs {
                    self.m_gifs.push(GifVue { titre: g.titre.clone().into(), vignette: Image::default() });
                    self.gif_images.push(None);
                    self.gifs.push(g);
                }
            }
            Err(err) => e.set_gif_etat(err.into()),
        }
    }

    /// Survol d'un GIF : on télécharge son petit GIF animé (une fois) et on
    /// le joue dans la case ; en sortant, la vignette fixe revient.
    fn survol_gif(&mut self, i: i32, dedans: bool) {
        let i = i.max(0) as usize;
        if !dedans {
            if self.gif_survol.map(|s| s.0) == Some(i) {
                self.gif_survol = None;
                self.minuterie_gif.stop();
                self.poser_vignette(i, self.gif_images.get(i).cloned().flatten());
            }
            return;
        }
        let Some(url) = self.gifs.get(i).and_then(|g| g.anime.clone()) else { return };
        self.gif_survol = Some((i, 0, Instant::now()));
        if self.gif_animes.contains_key(&i) {
            self.jouer_gif();
            return;
        }
        let generation = self.gif_generation;
        std::thread::spawn(move || {
            let Some(images) = decoder_gif(&url) else { return };
            depuis_fil(move |a| {
                if generation != a.gif_generation {
                    return;
                }
                if a.gif_animes.len() > 24 {
                    a.gif_animes.clear(); // borne la mémoire (~quelques Mo)
                }
                a.gif_animes.insert(i, Rc::new(images));
                if a.gif_survol.map(|s| s.0) == Some(i) {
                    a.jouer_gif();
                }
            });
        });
    }

    fn jouer_gif(&mut self) {
        let Some((i, n, prochaine)) = self.gif_survol else { self.minuterie_gif.stop(); return };
        let Some(images) = self.gif_animes.get(&i).cloned() else { return };
        if Instant::now() >= prochaine && !images.is_empty() {
            let (px, delai) = &images[n % images.len()];
            self.poser_vignette(i, Some(px.clone()));
            self.gif_survol = Some((i, (n + 1) % images.len(), Instant::now() + Duration::from_millis(*delai)));
        }
        if !self.minuterie_gif.running() {
            self.minuterie_gif.start(TimerMode::Repeated, Duration::from_millis(20), || avec(|a| a.jouer_gif()));
        }
    }

    fn poser_vignette(&self, i: usize, px: Option<SharedPixelBuffer<Rgba8Pixel>>) {
        if let Some(mut v) = self.m_gifs.row_data(i) {
            v.vignette = px.map(Image::from_rgba8).unwrap_or_default();
            self.m_gifs.set_row_data(i, v);
        }
    }

    fn vignette_gif(&mut self, generation: u64, i: usize, px: SharedPixelBuffer<Rgba8Pixel>) {
        if generation != self.gif_generation || i >= self.gifs.len() {
            return;
        }
        let image = Image::from_rgba8(px.clone());
        self.gif_images[i] = Some(px);
        if let Some(mut v) = self.m_gifs.row_data(i) {
            v.vignette = image.clone();
            self.m_gifs.set_row_data(i, v);
        }
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            if e.get_gif_selection() == i as i32 {
                e.set_gif_apercu(image);
            }
        }
    }

    fn choisir_gif(&mut self, i: i32) {
        let Some(g) = self.gifs.get(i as usize) else { return };
        if let Some(w) = &self.fenetre {
            let e = w.global::<Etat>();
            e.set_gif_selection(i);
            e.set_gif_titre(g.titre.clone().into());
            e.set_gif_apercu(self.gif_images[i as usize].clone().map(Image::from_rgba8).unwrap_or_default());
        }
    }

    fn choisir_mise_en_page(&mut self, i: i32) {
        self.mise_en_page = i.clamp(0, bibliotheque::MISES_EN_PAGE.len() as i32 - 1);
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        e.set_mise_en_page(self.mise_en_page);
        let image = bibliotheque::apercu_mise_en_page(bibliotheque::cle_mise_en_page(self.mise_en_page))
            .map(|(l, h, px)| Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&px, l, h)))
            .unwrap_or_default();
        e.set_mise_en_page_apercu(image);
    }

    fn utiliser_gif(&mut self, nouveau: bool) {
        let i = self.fenetre.as_ref().map(|w| w.global::<Etat>().get_gif_selection()).unwrap_or(-1);
        let Some(g) = self.gifs.get(i.max(0) as usize).filter(|_| i >= 0).cloned() else { return };
        let Some(url) = g.fichier.clone() else { return };
        if self.conv_active {
            return;
        }
        let nom = if g.titre.trim().is_empty() { self.gif_requete.clone() } else { g.titre.clone() };
        let mise_en_page = bibliotheque::cle_mise_en_page(self.mise_en_page);
        let pour_editeur = if nouveau { None } else {
            self.editeur.as_ref().map(|e| (e.dossier_theme(), e.theme.largeur, e.theme.hauteur, e.dossier.clone()))
        };
        if !nouveau && pour_editeur.is_none() {
            self.message("Ouvre d'abord un thème dans l'éditeur", true);
            return;
        }
        self.debut_conversion("Téléchargement du GIF…");
        std::thread::spawn(move || {
            let tmp = bibliotheque::temporaire("klipy.gif");
            let telecharge = klipy::telecharger(&url, 40).and_then(|o| std::fs::write(&tmp, o).map_err(|e| e.to_string()));
            if let Err(e) = telecharge {
                depuis_fil(move |a| { a.fin_conversion(); a.message(format!("Téléchargement impossible : {e}"), true); });
                return;
            }
            match pour_editeur {
                None => {
                    depuis_fil(|a| a.debut_conversion("Conversion pour l'écran…"));
                    let r = bibliotheque::creer_depuis_media(&tmp, &nom, mise_en_page, |_| {});
                    let _ = std::fs::remove_file(&tmp);
                    depuis_fil(move |a| {
                        a.fin_conversion();
                        match r {
                            Ok(d) => {
                                a.rafraichir_themes(true);
                                a.message(format!("Thème « {nom} » créé : à toi de le personnaliser"), false);
                                a.editer(d);
                            }
                            Err(e) => a.message(format!("Conversion impossible : {e}"), true),
                        }
                    });
                }
                Some((dossier, l, h, cible)) => {
                    depuis_fil(move |a| a.convertir_pour_editeur(tmp, dossier, l, h, cible, true));
                }
            }
        });
    }
}

/// Envoie les résultats de recherche à l'interface ; renvoie l'indice du
/// premier nouveau résultat (pour placer les vignettes).
fn depuis_fil_compte(generation: u64, r: Result<(Vec<klipy::Gif>, bool), String>) -> usize {
    let (tx, rx) = std::sync::mpsc::channel();
    depuis_fil(move |a| {
        let avant = a.gifs.len();
        a.resultats_gif(generation, r);
        let _ = tx.send(avant);
    });
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or(0)
}

/// Progression d'une conversion vidéo, renvoyée à l'interface toutes les 12 images.
fn progression_fil() -> impl FnMut(usize) {
    move |n: usize| {
        if n % 12 == 0 {
            depuis_fil(move |a| {
                if let Some(w) = &a.fenetre {
                    w.global::<Etat>().set_conv_texte(format!("Conversion pour l'écran… {n} images ({:.0} s)", n as f32 / 12.0).into());
                }
            });
        }
    }
}

/// Police à chasse fixe de l'interface : JetBrains Mono si elle est
/// installée, sinon Cascadia Mono (fournie avec Windows 11), sinon Consolas.
fn police_mono() -> String {
    use std::sync::OnceLock;
    static POLICE: OnceLock<String> = OnceLock::new();
    POLICE.get_or_init(|| {
        if !cfg!(windows) {
            return "DejaVu Sans Mono".into();
        }
        let mut dossiers = vec![PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts")];
        if let Ok(l) = std::env::var("LOCALAPPDATA") {
            dossiers.push(PathBuf::from(l).join(r"Microsoft\Windows\Fonts"));
        }
        let fichiers: Vec<String> = dossiers.iter().filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_lowercase()))
            .collect();
        let a = |motif: &str| fichiers.iter().any(|f| f.starts_with(motif));
        if a("jetbrainsmononerdfont") || a("jetbrainsmononlnerdfont") {
            "JetBrainsMono Nerd Font".into()
        } else if a("jetbrainsmono") {
            "JetBrains Mono".into()
        } else if a("cascadiamono") {
            "Cascadia Mono".into()
        } else if a("cascadiacode") {
            "Cascadia Code".into()
        } else {
            "Consolas".into()
        }
    }).clone()
}

/// Chemin montré à l'utilisateur, valable sur tous les PC : le début propre
/// au compte devient %APPDATA% ou %USERPROFILE%.
fn chemin_lisible(p: &std::path::Path) -> String {
    let texte = p.display().to_string();
    for var in ["APPDATA", "LOCALAPPDATA", "USERPROFILE"] {
        if let Some(base) = std::env::var_os(var) {
            let base = base.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
            if !base.is_empty() && texte.to_lowercase().starts_with(&base.to_lowercase()) {
                return format!("%{var}%{}", &texte[base.len()..]);
            }
        }
    }
    texte
}

fn fichier_css() -> PathBuf {
    config::dossier().join("interface.css")
}

/// Langue de l'interface : textes Rust, textes Slint et dates des thèmes.
fn appliquer_langue(code: &str) {
    cryo::langue::choisir(code);
    cryo_rendu::horloge::definir_anglais(code == "en");
    if let Err(e) = slint::select_bundled_translation(cryo::langue::code_slint()) {
        log::warn!("traduction {code} : {e:?}");
    }
}

fn vers_propriete(p: Prop) -> Propriete {
    Propriete {
        cle: p.cle.into(),
        libelle: cryo::langue::t(&p.libelle).into(),
        genre: p.genre.into(),
        // Les choix sont affichés traduits ; on retraduit en français au retour
        valeur: if p.genre == "choix" { cryo::langue::t(&p.valeur) } else { p.valeur }.into(),
        choix: ModelRc::new(VecModel::from(p.choix.iter().map(|c| SharedString::from(cryo::langue::t(c))).collect::<Vec<_>>())),
        indice: p.indice,
        couleur: apparence::depuis_couleur(p.couleur),
    }
}

/// Tracé d'icône (identique à ceux du global Icones en Slint).
fn chemin_icone(nom: &str) -> &'static str {
    match nom {
        "image" => "M3 5 H21 V19 H3 Z M3 16 L9 11 L13 15 L16 12 L21 17",
        "panneau" => "M4 6 A2 2 0 0 1 6 4 H18 A2 2 0 0 1 20 6 V18 A2 2 0 0 1 18 20 H6 A2 2 0 0 1 4 18 Z",
        "texte" => "M5 6 H19 M12 6 V19",
        "horloge" => "M12 3 A9 9 0 1 0 12 21 A9 9 0 1 0 12 3 Z M12 7 V12 L15 14",
        "anneau" => "M6.5 17.5 A8 8 0 1 1 17.5 17.5",
        "barre" => "M3 10 H21 V14 H3 Z",
        _ => "M13 3 L5 14 H12 L11 21 L19 10 H12 Z",
    }
}

/// Boîte de dialogue « Ouvrir » (bloquante, hors de [`avec`]).
fn choisir_fichier(fenetre: &slint::Weak<AppWindow>, titre: &str, extensions: &[&str]) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(titre).add_filter(titre, extensions);
    if let Some(w) = fenetre.upgrade() {
        d = d.set_parent(&w.window().window_handle());
    }
    d.pick_file()
}

/// Comment le fil du flou maison obtient l'image de derrière la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MethodeFlou {
    /// Loupe de Windows, qui ignore la fenêtre de Cryo (poignée)
    Loupe(isize),
    /// Capture de l'écran (Cryo doit alors être caché des captures)
    Capture,
    /// Fond d'écran de Windows
    Fond,
}

/// Fil du flou maison : s'arrête dès que la demande est retirée.
fn boucle_flou(partage: Arc<Mutex<Option<((i32, i32, i32, i32), usize, MethodeFlou)>>>) {
    const REDUCTION: i32 = 4;
    let mut precedent: u64 = 0;
    // Fond d'écran réduit, et son chemin (rechargé s'il change)
    let mut fond: Option<(std::path::PathBuf, image::RgbaImage)> = None;
    let mut loupe: Option<apparence::Loupe> = None;
    let mut echecs_loupe = 0;
    let mut tour = 0u32;
    loop {
        let Some((zone, rayon, methode)) = *partage.lock().unwrap() else { return };
        let debut = Instant::now();
        let image = match methode {
            MethodeFlou::Loupe(fenetre) => {
                if loupe.is_none() && echecs_loupe < 3 {
                    loupe = apparence::Loupe::nouvelle(fenetre);
                    if loupe.is_none() {
                        echecs_loupe = 3;
                    }
                }
                let image = loupe.as_mut().and_then(|l| l.capturer(zone, REDUCTION as u32));
                if image.is_some() {
                    echecs_loupe = 0;
                } else {
                    echecs_loupe += 1;
                    if echecs_loupe >= 3 {
                        loupe = None;
                        depuis_fil(|a| a.loupe_indisponible());
                        echecs_loupe = 0;
                        std::thread::sleep(Duration::from_millis(300));
                        continue;
                    }
                }
                image
            }
            MethodeFlou::Capture => {
                loupe = None;
                apparence::capturer_zone(zone, REDUCTION)
            }
            MethodeFlou::Fond => {
                loupe = None;
                if tour % 30 == 0 {
                    if let Some((chemin, el, eh)) = apparence::fond_ecran() {
                        if fond.as_ref().map(|f| &f.0) != Some(&chemin) {
                            // Le fichier peut ne pas avoir d'extension (TranscodedWallpaper)
                            fond = image::ImageReader::open(&chemin).ok().and_then(|r| r.with_guessed_format().ok())
                                .and_then(|r| r.decode().ok())
                                .map(|i| (chemin, apparence::preparer_fond(&i.to_rgba8(), el, eh, REDUCTION as u32)));
                        }
                    }
                }
                fond.as_ref().map(|(_, f)| apparence::decouper_fond(f, zone, REDUCTION))
            }
        };
        tour = tour.wrapping_add(1);
        if let Some((l, h, mut px)) = image {
            // Rien n'a bougé derrière : on ne refait pas l'image
            let empreinte = {
                use std::hash::{Hash, Hasher};
                let mut e = std::collections::hash_map::DefaultHasher::new();
                (zone, rayon).hash(&mut e);
                px.iter().step_by(7).for_each(|b| b.hash(&mut e));
                e.finish()
            };
            if empreinte != precedent {
                precedent = empreinte;
                apparence::flouter(&mut px, l as usize, h as usize, rayon);
                let tampon = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&px, l, h);
                depuis_fil(move |a| {
                    if let Some(w) = &a.fenetre {
                        let c = w.global::<Cryo>();
                        if a.flou_maison.lock().unwrap().is_some() {
                            c.set_fond_flou(Image::from_rgba8(tampon));
                            c.set_flou_maison(true);
                        }
                    }
                });
            }
        }
        std::thread::sleep(Duration::from_millis(100).saturating_sub(debut.elapsed()).max(Duration::from_millis(40)));
    }
}

/// Télécharge un petit GIF et le décode en images (≤ 80, réduites), avec le
/// délai de chacune en ms.
fn decoder_gif(url: &str) -> Option<Vec<(SharedPixelBuffer<Rgba8Pixel>, u64)>> {
    use image::AnimationDecoder;
    let octets = klipy::telecharger(url, 8).ok()?;
    let decodeur = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(octets)).ok()?;
    let mut images = Vec::new();
    for image in decodeur.into_frames().take(80) {
        let Ok(image) = image else { break };
        let (num, den) = image.delay().numer_denom_ms();
        let delai = (num as u64 / den.max(1) as u64).clamp(20, 500);
        let img = image::DynamicImage::ImageRgba8(image.into_buffer()).thumbnail(320, 240).to_rgba8();
        images.push((SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height()), delai));
    }
    (!images.is_empty()).then_some(images)
}

/// Écrans Thermalright connus et ce que Cryo en fait (Paramètres).
fn ecrans_compatibles() -> Vec<EcranCompatible> {
    use cryo_core::registre::{Statut as S, MODELES};
    let mut modeles: Vec<_> = MODELES.iter().collect();
    // Par famille (AIO, ventilateurs à écran, écrans), les pris en charge d'abord
    modeles.sort_by_key(|m| (m.categorie(), m.statut == S::Prevu, m.statut != S::Teste));
    let mut derniere = None;
    modeles.into_iter().map(|m| {
        let cat = m.categorie();
        let entete = if derniere != Some(cat) { cryo::langue::t(cat.nom()) } else { String::new() };
        derniere = Some(cat);
        EcranCompatible {
            entete: entete.into(),
            nom: format!("{} · {} ({})", m.marque, m.nom, m.definition).into(),
            ids: format!("{:04X}:{:04X}", m.vid, m.pid).into(),
            etat: cryo::langue::t(match m.statut { S::Teste => "Compatible", S::Experimental => "À l'essai", S::Prevu => "Pas encore" }).into(),
            pris_en_charge: m.statut != S::Prevu,
        }
    }).collect()
}

/// « 0,5 », « 0.5 s », « 2 » -> millisecondes (100 à 10 000).
fn lire_secondes(t: &str) -> Option<u32> {
    let t = t.trim().trim_end_matches('s').trim().replace(',', ".");
    let v: f32 = t.parse().ok()?;
    (v.is_finite() && v > 0.0).then(|| ((v * 1000.0).round() as u32).clamp(100, 10_000))
}

/// 100 idées de recherche de GIF ; l'interface en montre 7 au hasard.
const IDEES_GIF: [&str; 100] = ["nature", "pluie", "espace", "océan", "néon", "forêt", "aurore", "montagne", "cascade", "coucher de soleil", "étoiles", "galaxie", "nuages", "orage", "neige", "plage", "vagues", "désert", "volcan", "lune", "chat", "chien", "renard", "panda", "loutre", "hibou", "poisson", "méduse", "papillon", "dauphin", "synthwave", "pixel art", "cyberpunk", "rétro", "vaporwave", "glitch", "hologramme", "matrix", "code", "terminal", "feu", "fumée", "eau", "bulles", "particules", "fractale", "kaléidoscope", "géométrie", "vortex", "liquide", "ville la nuit", "tokyo", "métro", "route", "train", "avion", "fusée", "satellite", "planète", "trou noir", "jeu vidéo", "arcade", "manette", "8 bit", "rpg", "course", "football", "basket", "skate", "surf", "musique", "vinyle", "guitare", "piano", "danse", "concert", "lofi", "café", "livre", "bureau", "anime", "dessin", "peinture", "aquarelle", "origami", "fleurs", "cerisier", "automne", "printemps", "hiver", "arc-en-ciel", "dégradé", "minimal", "abstrait", "lumière", "bokeh", "feux d'artifice", "pluie de néons", "horloge", "cosmos"];

fn idees_au_hasard(n: usize) -> Vec<SharedString> {
    let mut x = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1;
    let mut v: Vec<&str> = IDEES_GIF.to_vec();
    // Mélange de Fisher-Yates (xorshift)
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v.into_iter().take(n).map(|x| SharedString::from(cryo::langue::t(x))).collect()
}

fn choisir_enregistrement(fenetre: &slint::Weak<AppWindow>, titre: &str, nom: &str) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(titre).add_filter("Thème Cryo", &[partage::EXTENSION]).set_file_name(nom);
    if let Some(w) = fenetre.upgrade() {
        d = d.set_parent(&w.window().window_handle());
    }
    d.save_file().map(|p| if p.extension().is_none() { p.with_extension(partage::EXTENSION) } else { p })
}
