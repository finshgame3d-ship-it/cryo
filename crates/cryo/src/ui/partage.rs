//! Partage des thèmes : un fichier `.cryo` (archive zip) qui contient un ou
//! plusieurs dossiers de thèmes, avec leurs images et animations.
//!
//!   mon-theme.cryo
//!   ├── cryo.json            { "format": "cryo", "version": 1, "themes": ["givre"] }
//!   └── givre/theme.json, givre/fond.cryoanim…

use std::io::{Read, Write};
use std::path::{Component, Path};

use cryo::config;

pub const EXTENSION: &str = "cryo";

/// Écrit les thèmes `dossiers` (noms de dossiers de la bibliothèque) dans `cible`.
pub fn exporter(dossiers: &[String], cible: &Path) -> Result<usize, String> {
    let f = std::fs::File::create(cible).map_err(|e| format!("{} : {e}", cible.display()))?;
    let mut zip = zip::ZipWriter::new(f);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let manifeste = serde_json::json!({ "format": "cryo", "version": 1, "themes": dossiers });
    zip.start_file("cryo.json", options).map_err(|e| e.to_string())?;
    zip.write_all(serde_json::to_string_pretty(&manifeste).unwrap_or_default().as_bytes()).map_err(|e| e.to_string())?;
    let mut n = 0;
    for d in dossiers {
        let racine = config::dossier_themes().join(d);
        if !racine.join("theme.json").exists() {
            continue;
        }
        ajouter_dossier(&mut zip, &racine, d, options)?;
        n += 1;
    }
    zip.finish().map_err(|e| e.to_string())?;
    if n == 0 {
        let _ = std::fs::remove_file(cible);
        return Err("aucun thème à partager".into());
    }
    Ok(n)
}

fn ajouter_dossier(zip: &mut zip::ZipWriter<std::fs::File>, dossier: &Path, prefixe: &str,
                   options: zip::write::SimpleFileOptions) -> Result<(), String> {
    for entree in std::fs::read_dir(dossier).map_err(|e| e.to_string())?.flatten() {
        let chemin = entree.path();
        let nom = format!("{prefixe}/{}", entree.file_name().to_string_lossy());
        if chemin.is_dir() {
            ajouter_dossier(zip, &chemin, &nom, options)?;
        } else {
            zip.start_file(&nom, options).map_err(|e| e.to_string())?;
            let octets = std::fs::read(&chemin).map_err(|e| e.to_string())?;
            zip.write_all(&octets).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Installe les thèmes d'un fichier `.cryo` dans la bibliothèque (sous un
/// nom libre si le dossier existe déjà). Renvoie les dossiers créés.
pub fn importer(source: &Path) -> Result<Vec<String>, String> {
    let f = std::fs::File::open(source).map_err(|e| format!("{} : {e}", source.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| "ce n'est pas un fichier .cryo valide".to_string())?;
    // Dossier d'origine -> dossier créé
    let mut noms: Vec<(String, String)> = Vec::new();
    for i in 0..zip.len() {
        let mut entree = zip.by_index(i).map_err(|e| e.to_string())?;
        // Chemin sûr seulement (pas de « .. », pas de chemin absolu)
        let Some(chemin) = entree.enclosed_name() else { continue };
        let parties: Vec<String> = chemin.components().filter_map(|c| match c {
            Component::Normal(p) => Some(p.to_string_lossy().into_owned()),
            _ => None,
        }).collect();
        if parties.len() < 2 || entree.is_dir() {
            continue; // cryo.json à la racine, dossiers vides
        }
        let origine = parties[0].clone();
        let cible = match noms.iter().find(|(o, _)| *o == origine) {
            Some((_, c)) => c.clone(),
            None => {
                let c = config::dossier_libre(&origine);
                noms.push((origine, c.clone()));
                c
            }
        };
        let mut chemin_final = config::dossier_themes().join(&cible);
        for p in &parties[1..] {
            chemin_final.push(p);
        }
        if let Some(parent) = chemin_final.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut octets = Vec::new();
        entree.read_to_end(&mut octets).map_err(|e| e.to_string())?;
        std::fs::write(&chemin_final, octets).map_err(|e| e.to_string())?;
    }
    // Garde seulement les vrais thèmes
    let mut crees = Vec::new();
    for (_, c) in noms {
        let d = config::dossier_themes().join(&c);
        if cryo_rendu::Theme::charger(&d.join("theme.json")).is_ok() {
            crees.push(c);
        } else {
            let _ = std::fs::remove_dir_all(&d);
        }
    }
    if crees.is_empty() {
        return Err("aucun thème valide dans ce fichier".into());
    }
    Ok(crees)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::bibliotheque;

    #[test]
    fn exporter_puis_importer() {
        let _v = crate::ui::DOSSIER_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("CRYO_DOSSIER", d.path());
        let t = bibliotheque::nouveau().unwrap();
        std::fs::write(config::dossier_themes().join(&t).join("image.png"), b"png").unwrap();
        let fichier = d.path().join("partage.cryo");
        assert_eq!(exporter(&[t.clone()], &fichier).unwrap(), 1);
        let crees = importer(&fichier).unwrap();
        assert_eq!(crees.len(), 1);
        assert_ne!(crees[0], t, "copie sous un autre nom");
        assert!(config::dossier_themes().join(&crees[0]).join("image.png").exists());
        // Fichier quelconque refusé
        let faux = d.path().join("faux.cryo");
        std::fs::write(&faux, b"pas un zip").unwrap();
        assert!(importer(&faux).is_err());
    }
}
