//! Programmes qui écrivent aussi sur l'écran.
//!
//! Deux programmes qui envoient des images en même temps mélangent leurs
//! paquets USB : l'écran repart à chaque en-tête, d'où une image décalée et
//! des bandes brouillées (constaté avec SignalRGB sur le Frozen Warframe).

/// Pilotent forcément l'écran : on refuse de démarrer tant qu'ils tournent.
pub const BLOQUANTS: &[(&str, &str)] = &[
    ("trcc.exe", "TRCC"),
    ("usblcdnew.exe", "USBLCDNEW (service écran de TRCC)"),
    ("usblcd.exe", "USBLCD (service écran de TRCC)"),
    ("vitral.exe", "Vitral"),
    ("vitrail.exe", "Vitrail (prototype)"),
];

/// Peuvent piloter l'écran selon leur réglage : simple avertissement.
/// SignalRGB prend le 0416:5302 pour un « Trofeo Vision » ; son module LCD
/// reste lancé même quand cet appareil est désactivé.
pub const A_SURVEILLER: &[(&str, &str)] = &[(
    "signalrgblcdwebhost.exe",
    "SignalRGB : vérifie que « Thermalright Trofeo Vision » est désactivé dans ses appareils",
)];

/// Logiciels RGB qui prennent aussi la RAM (bus SMBus) et les périphériques
/// USB : deux logiciels à la fois, l'un des deux ne voit plus les appareils.
pub const RGB_CONCURRENTS: &[(&str, &str)] = &[
    ("signalrgb.exe", "SignalRGB"),
    ("signalrgbservice.exe", "SignalRGB"),
    ("icue.exe", "Corsair iCUE"),
    ("lightingservice.exe", "service d'éclairage (MSI Center / Armoury Crate)"),
    ("mysticlight_service.exe", "MSI Mystic Light"),
    ("steelseriesgg.exe", "SteelSeries GG"),
    ("razer synapse 3.exe", "Razer Synapse"),
    ("lghub.exe", "Logitech G HUB"),
    ("viper rgb.exe", "Patriot Viper RGB"),
];

/// Noms des logiciels RGB concurrents parmi une liste de processus.
pub fn rgb_concurrents<'a>(processus: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for nom in processus {
        let bas = nom.to_lowercase();
        if let Some((_, d)) = RGB_CONCURRENTS.iter().find(|(n, _)| *n == bas) {
            if !v.contains(d) {
                v.push(d);
            }
        }
    }
    v
}

/// Logiciels RGB concurrents en cours sur la machine.
#[cfg(feature = "systeme")]
pub fn scanner_rgb() -> Vec<&'static str> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let noms: Vec<String> = sys.processes().values().map(|p| p.name().to_string_lossy().into_owned()).collect();
    rgb_concurrents(noms.iter().map(|s| s.as_str()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouve {
    pub processus: String,
    pub pid: u32,
    pub description: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analyse {
    pub bloquants: Vec<Trouve>,
    pub a_surveiller: Vec<Trouve>,
}

/// Classe une liste `(nom de processus, pid)` ; testable sans système réel.
pub fn analyser<'a>(processus: impl IntoIterator<Item = (&'a str, u32)>) -> Analyse {
    let mut a = Analyse::default();
    for (nom, pid) in processus {
        let bas = nom.to_lowercase();
        if let Some((_, d)) = BLOQUANTS.iter().find(|(n, _)| *n == bas) {
            a.bloquants.push(Trouve { processus: nom.to_string(), pid, description: d });
        } else if let Some((_, d)) = A_SURVEILLER.iter().find(|(n, _)| *n == bas) {
            a.a_surveiller.push(Trouve { processus: nom.to_string(), pid, description: d });
        }
    }
    a
}

/// Analyse les processus en cours sur la machine.
#[cfg(feature = "systeme")]
pub fn scanner() -> Analyse {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let liste: Vec<(String, u32)> = sys
        .processes()
        .iter()
        .map(|(pid, p)| (p.name().to_string_lossy().into_owned(), pid.as_u32()))
        .collect();
    analyser(liste.iter().map(|(n, p)| (n.as_str(), *p)))
}

#[cfg(test)]
mod tests_rgb {
    use super::*;

    #[test]
    fn rgb_concurrents_trouves() {
        assert_eq!(rgb_concurrents(["SignalRgb.exe", "SignalRgbService.exe", "explorer.exe"]), vec!["SignalRGB"]);
        assert!(rgb_concurrents(["OpenRGB.exe"]).is_empty());
    }
}
