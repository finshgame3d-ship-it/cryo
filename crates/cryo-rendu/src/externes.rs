//! Valeurs venues d'autres sources que les capteurs (musique en cours,
//! plus tard Discord, Twitch…), lisibles par tous les thèmes :
//! textes `{musique.titre}` et nombres (`musique.progression` pour une barre).
//! Un fil les met à jour, le rendu les lit.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

fn textes() -> &'static RwLock<HashMap<String, String>> {
    static T: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(Default::default)
}

fn nombres() -> &'static RwLock<HashMap<String, f32>> {
    static N: OnceLock<RwLock<HashMap<String, f32>>> = OnceLock::new();
    N.get_or_init(Default::default)
}

/// Image venue d'ailleurs (pochette d'album, avatar…), en RGBA non
/// prémultiplié. `version` change à chaque nouvelle image.
#[derive(Debug)]
pub struct ImageExterne {
    pub largeur: u32,
    pub hauteur: u32,
    pub rgba: Vec<u8>,
    pub version: u64,
}

fn images() -> &'static RwLock<HashMap<String, std::sync::Arc<ImageExterne>>> {
    static I: OnceLock<RwLock<HashMap<String, std::sync::Arc<ImageExterne>>>> = OnceLock::new();
    I.get_or_init(Default::default)
}

/// Pose (ou retire, avec None) une image.
pub fn definir_image(id: &str, image: Option<(u32, u32, Vec<u8>)>) {
    static COMPTEUR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    if let Ok(mut m) = images().write() {
        match image {
            Some((largeur, hauteur, rgba)) if rgba.len() == (largeur * hauteur * 4) as usize => {
                let version = COMPTEUR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                m.insert(id.to_string(), std::sync::Arc::new(ImageExterne { largeur, hauteur, rgba, version }));
            }
            _ => { m.remove(id); }
        }
    }
}

pub fn image(id: &str) -> Option<std::sync::Arc<ImageExterne>> {
    images().read().ok()?.get(id).cloned()
}

pub fn definir_texte(id: &str, valeur: impl Into<String>) {
    if let Ok(mut t) = textes().write() {
        t.insert(id.to_string(), valeur.into());
    }
}

pub fn definir_nombre(id: &str, valeur: Option<f32>) {
    if let Ok(mut n) = nombres().write() {
        match valeur {
            Some(v) => { n.insert(id.to_string(), v); }
            None => { n.remove(id); }
        }
    }
}

pub fn texte(id: &str) -> Option<String> {
    textes().read().ok()?.get(id).cloned()
}

pub fn nombre(id: &str) -> Option<f32> {
    nombres().read().ok()?.get(id).copied()
}

/// Efface toutes les valeurs dont l'identifiant commence par `prefixe`.
pub fn effacer(prefixe: &str) {
    if let Ok(mut t) = textes().write() {
        t.retain(|k, _| !k.starts_with(prefixe));
    }
    if let Ok(mut n) = nombres().write() {
        n.retain(|k, _| !k.starts_with(prefixe));
    }
    if let Ok(mut i) = images().write() {
        i.retain(|k, _| !k.starts_with(prefixe));
    }
}
