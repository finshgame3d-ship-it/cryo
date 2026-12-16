//! cryo.exe : garde l'écran Thermalright allumé avec ton thème, et ouvre
//! l'interface pour le créer.
//!
//!   cryo                 ouvre la fenêtre (et l'icône près de l'horloge)
//!   cryo --demarrage     lancé par la tâche planifiée : icône seule, sans fenêtre
//!   cryo --console       affiche aussi le journal dans la console
//!   cryo --sans-fenetre  sans interface du tout (tests, serveur)

// Pas de fenêtre de console en version finale
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cryo::config;
use cryo::service::{Afficheur, Service};
use cryo_rendu::capteurs::lhm::InfoLhm;

#[cfg(feature = "interface")]
mod ui;

pub struct Args {
    pub console: bool,
    pub sans_fenetre: bool,
    pub attendre: bool,
    pub demarrage: bool,
}

fn lire_args() -> Args {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a_ = |x: &str| a.iter().any(|v| v == x);
    Args {
        console: a_("--console"),
        sans_fenetre: a_("--sans-fenetre") || a_("--sans-icone"),
        attendre: a_("--attendre"),
        demarrage: a_("--demarrage"),
    }
}

/// Ce que l'interface sait des capteurs, au-delà des valeurs.
#[derive(Clone, Default)]
pub struct InfosCapteurs {
    pub auxiliaire: bool,
    pub lhm: Option<InfoLhm>,
    pub bruts: usize,
}

pub fn demarrer_service(infos: Arc<Mutex<InfosCapteurs>>) -> Service {
    let cfg = config::charger();
    let mut capteurs = cryo_rendu::capteurs::SourceCapteurs::nouvelle();
    capteurs.periode_ms = cfg.periode_capteurs_ms;
    match capteurs.auxiliaire() {
        Some(a) => log::info!("auxiliaire capteurs : {}", a.display()),
        None => log::warn!("auxiliaire capteurs absent : températures indisponibles"),
    }
    infos.lock().unwrap().auxiliaire = capteurs.auxiliaire().is_some();

    #[cfg(feature = "materiel")]
    let ouvreur: cryo::service::Ouvreur = Box::new(|opts| {
        // Tous les écrans connus : Thermalright (HID, bulk, LY, SCSI)…
        cryo_core::materiel::ouvrir_premier(opts.zero_fin_ligne, 2)
            .map(|e| Box::new(e) as Box<dyn Afficheur>)
            .map_err(|e| e.to_string())
    });
    #[cfg(not(feature = "materiel"))]
    let ouvreur: cryo::service::Ouvreur = Box::new(|_| Err::<Box<dyn Afficheur>, _>("compilé sans accès au matériel".into()));

    #[cfg(feature = "materiel")]
    let scanner: cryo::service::Scanner = Box::new(cryo_core::conflits::scanner);
    #[cfg(not(feature = "materiel"))]
    let scanner: cryo::service::Scanner = Box::new(Default::default);

    let lecteur = Box::new(move |periode: u32| {
        capteurs.definir_periode(periode);
        let v = capteurs.lire();
        if let Some(l) = capteurs.lhm() {
            let mut i = infos.lock().unwrap();
            i.lhm = l.info.clone();
            i.bruts = l.derniere.as_ref().map(|d| d.len()).unwrap_or(0);
        }
        v
    });
    Service::demarrer(cfg, ouvreur, scanner, lecteur)
}

/// Ouvre un dossier, un fichier ou une adresse web avec le programme par défaut.
pub fn ouvrir(cible: &str) {
    let programme = if cfg!(windows) { "explorer" } else { "xdg-open" };
    let _ = std::process::Command::new(programme).arg(cible).spawn();
}

fn main() {
    let args = lire_args();
    cryo::journal::initialiser(config::fichier_journal(), args.console);

    if !cryo::instance::verrouiller(args.attendre) {
        if !args.demarrage && cryo::instance::reveiller_premiere() {
            log::info!("Cryo tourne déjà : fenêtre de l'instance en cours ouverte.");
        } else {
            log::warn!("Cryo tourne déjà : cette instance s'arrête.");
        }
        return;
    }
    // Option « toujours en administrateur » : on passe la main à la tâche
    // planifiée (pas de fenêtre UAC). Le nouveau Cryo attend qu'on libère le verrou.
    if !cryo::demarrage::est_admin() && !args.attendre && !args.sans_fenetre
        && cryo::demarrage::tache_admin_installee() && cryo::demarrage::lancer_tache_admin() {
        log::info!("Relance en administrateur via la tâche « {} ».", cryo::demarrage::NOM_TACHE_ADMIN);
        return;
    }
    log::info!("Cryo {} — administrateur : {}", env!("CARGO_PKG_VERSION"),
               if cryo::demarrage::est_admin() { "oui" } else { "non" });

    if let Some(src) = config::trouver_themes_fournis() {
        let n = config::installer_themes_fournis(&src);
        if n > 0 {
            log::info!("{n} thème(s) installé(s) dans {}", config::dossier_themes().display());
        }
    }

    let infos = Arc::new(Mutex::new(InfosCapteurs::default()));
    cryo::musique::demarrer();
    let service = demarrer_service(infos.clone());

    #[cfg(feature = "interface")]
    if !args.sans_fenetre {
        ui::lancer(service, infos, !args.demarrage);
        return;
    }
    sans_fenetre(service);
}

/// Mode sans interface : affiche l'état toutes les 5 s jusqu'à Ctrl+C.
fn sans_fenetre(service: Service) {
    loop {
        std::thread::sleep(Duration::from_secs(5));
        log::info!("{}", service.etat().resume());
    }
}
