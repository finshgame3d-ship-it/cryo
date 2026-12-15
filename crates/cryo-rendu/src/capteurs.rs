//! Valeurs affichées par les widgets « capteur ».
//!
//! Le moteur ne lit pas les capteurs lui-même : il reçoit un [`Capteurs`].
//! - [`SourceSysteme`] : charge CPU et RAM, sans droits (sysinfo) ;
//! - [`lhm::SourceLhm`] : températures, ventilateurs, GPU… via l'auxiliaire
//!   LibreHardwareMonitor (`cryo-capteurs.exe`) ;
//! - [`SourceCapteurs`] : les deux réunies, avec repli automatique.

use std::collections::HashMap;

pub mod lhm;

/// Identifiants connus (les widgets acceptent aussi d'autres noms).
pub const CATALOGUE: &[(&str, &str, &str)] = &[
    ("cpu.charge", "Charge CPU", "%"),
    ("cpu.temperature", "Température CPU", "°C"),
    ("cpu.frequence", "Fréquence CPU", "MHz"),
    ("cpu.puissance", "Puissance CPU", "W"),
    ("gpu.charge", "Charge GPU", "%"),
    ("gpu.temperature", "Température GPU", "°C"),
    ("gpu.point_chaud", "Point chaud GPU", "°C"),
    ("gpu.memoire_temperature", "Température mémoire GPU", "°C"),
    ("gpu.frequence", "Fréquence GPU", "MHz"),
    ("gpu.ventilateur", "Ventilateur GPU", "tr/min"),
    ("gpu.puissance", "Puissance GPU", "W"),
    ("ram.pourcentage", "RAM utilisée", "%"),
    ("ram.utilisee_go", "RAM utilisée", "Go"),
    ("ram.totale_go", "RAM totale", "Go"),
    ("pompe", "Pompe", "tr/min"),
    ("ventilateur.1", "Ventilateur 1", "tr/min"),
    ("ventilateur.2", "Ventilateur 2", "tr/min"),
    ("ventilateur.3", "Ventilateur 3", "tr/min"),
    ("carte_mere.temperature", "Température carte mère", "°C"),
    ("carte_mere.vrm", "Température VRM", "°C"),
    ("carte_mere.chipset", "Température chipset", "°C"),
    ("musique.progression", "Avancement de la musique", "%"),
    ("video.progression", "Avancement de la vidéo", "%"),
];

pub trait Capteurs {
    fn valeur(&self, id: &str) -> Option<f32>;
}

#[derive(Clone, Debug, Default)]
pub struct ValeursCapteurs(pub HashMap<String, f32>);

impl ValeursCapteurs {
    pub fn avec(mut self, id: &str, v: f32) -> Self {
        self.0.insert(id.to_string(), v);
        self
    }

    /// Ajoute les valeurs de `autres` (elles remplacent les existantes).
    pub fn fusionner(mut self, autres: ValeursCapteurs) -> Self {
        self.0.extend(autres.0);
        self
    }
}

impl Capteurs for ValeursCapteurs {
    fn valeur(&self, id: &str) -> Option<f32> {
        self.0.get(id).copied().or_else(|| crate::externes::nombre(id))
    }
}

#[cfg(feature = "systeme")]
pub struct SourceSysteme {
    sys: sysinfo::System,
}

#[cfg(feature = "systeme")]
impl SourceSysteme {
    pub fn nouvelle() -> Self {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self { sys }
    }

    /// À appeler au plus une fois par seconde (la charge CPU se mesure
    /// entre deux appels).
    pub fn lire(&mut self) -> ValeursCapteurs {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let go = |o: u64| o as f32 / (1u64 << 30) as f32;
        let (tot, util) = (self.sys.total_memory(), self.sys.used_memory());
        let mut v = ValeursCapteurs::default()
            .avec("cpu.charge", self.sys.global_cpu_usage())
            .avec("ram.utilisee_go", go(util))
            .avec("ram.totale_go", go(tot));
        if tot > 0 {
            v = v.avec("ram.pourcentage", util as f32 * 100.0 / tot as f32);
        }
        if let Some(c) = self.sys.cpus().first() {
            v = v.avec("cpu.frequence", c.frequency() as f32);
        }
        // Charge de chaque cœur logique : cpu.coeur.1, cpu.coeur.2…
        for (i, c) in self.sys.cpus().iter().enumerate() {
            v = v.avec(&format!("cpu.coeur.{}", i + 1), c.cpu_usage());
        }
        v
    }
}

/// Réunit sysinfo (toujours là) et LibreHardwareMonitor (si l'auxiliaire est
/// présent). Si l'auxiliaire s'arrête, on continue avec sysinfo et on le
/// relance au plus toutes les 30 s.
#[cfg(feature = "systeme")]
pub struct SourceCapteurs {
    systeme: SourceSysteme,
    lhm: Option<lhm::SourceLhm>,
    auxiliaire: Option<std::path::PathBuf>,
    dernier_essai: std::time::Instant,
    pub periode_ms: u32,
}

#[cfg(feature = "systeme")]
impl SourceCapteurs {
    pub fn nouvelle() -> Self {
        let auxiliaire = lhm::trouver_auxiliaire();
        let mut s = Self { systeme: SourceSysteme::nouvelle(), lhm: None, auxiliaire,
                           dernier_essai: std::time::Instant::now(), periode_ms: 1000 };
        s.lancer_lhm();
        s
    }

    fn lancer_lhm(&mut self) {
        self.dernier_essai = std::time::Instant::now();
        if let Some(a) = &self.auxiliaire {
            match lhm::SourceLhm::demarrer(a, self.periode_ms) {
                Ok(l) => self.lhm = Some(l),
                Err(e) => log::warn!("auxiliaire capteurs non lancé ({}) : {e}", a.display()),
            }
        }
    }

    /// Change le rythme de lecture : l'auxiliaire est relancé avec la
    /// nouvelle période (il ne la lit qu'au démarrage).
    pub fn definir_periode(&mut self, ms: u32) {
        let ms = ms.clamp(100, 10_000);
        if ms != self.periode_ms {
            self.periode_ms = ms;
            if self.lhm.is_some() {
                self.lhm = None;
                self.lancer_lhm();
            }
        }
    }

    pub fn auxiliaire(&self) -> Option<&std::path::Path> {
        self.auxiliaire.as_deref()
    }

    pub fn lhm(&mut self) -> Option<&mut lhm::SourceLhm> {
        self.lhm.as_mut()
    }

    /// À appeler au plus une fois par seconde.
    pub fn lire(&mut self) -> ValeursCapteurs {
        let mut v = self.systeme.lire();
        let vivant = self.lhm.as_mut().map(|l| l.en_vie()).unwrap_or(false);
        if !vivant && self.auxiliaire.is_some() && self.dernier_essai.elapsed().as_secs() >= 30 {
            self.lhm = None;
            self.lancer_lhm();
        }
        if let Some(l) = self.lhm.as_mut() {
            v = v.fusionner(l.valeurs());
        }
        v
    }
}
