//! Remappage des touches des claviers QMK / VIA (Royal Kludge R75…).
//!
//! La disposition des touches vient du fichier VIA (.json) donné par le
//! fabricant (pour RK : celui de son site, à charger une fois) ; Cryo en
//! garde une copie dans %APPDATA%\Cryo\claviers. Les changements sont
//! écrits tout de suite dans la mémoire du clavier : ils restent sur
//! n'importe quel PC, même sans Cryo.

use std::path::PathBuf;

use cryo_core::via::{self, Definition};

/// Un clavier VIA branché.
#[derive(Clone, Debug, PartialEq)]
pub struct ClavierBranche {
    pub chemin: String,
    pub nom: String,
    pub vid: u16,
    pub pid: u16,
}

pub fn lister() -> Vec<ClavierBranche> {
    #[cfg(feature = "materiel")]
    {
        let mut v: Vec<ClavierBranche> = via::lister().into_iter()
            .map(|(chemin, nom, vid, pid)| ClavierBranche { chemin, nom, vid, pid })
            .collect();
        v.dedup_by(|a, b| a.vid == b.vid && a.pid == b.pid);
        v
    }
    #[cfg(not(feature = "materiel"))]
    Vec::new()
}

fn dossier() -> PathBuf {
    crate::config::dossier().join("claviers")
}

fn fichier(vid: u16, pid: u16) -> PathBuf {
    dossier().join(format!("{vid:04x}_{pid:04x}.json"))
}

/// Dispositions fournies avec Cryo (voir claviers/LISEZMOI.md).
const INTEGREES: &[(u16, u16, &str)] = &[
    (0x342D, 0xE483, include_str!("../claviers/rk-r75-iso.json")),
    (0x342D, 0xE484, include_str!("../claviers/rk-r75-ansi.json")),
    (0x342D, 0xE485, include_str!("../claviers/rk-r75-pro.json")),
];

/// Disposition connue pour ce clavier : celle chargée par l'utilisateur,
/// sinon celle fournie avec Cryo.
pub fn definition(vid: u16, pid: u16) -> Option<Definition> {
    if let Some(d) = std::fs::read_to_string(fichier(vid, pid)).ok().and_then(|t| via::lire_definition(&t).ok()) {
        return Some(d);
    }
    INTEGREES.iter().find(|(v, p, _)| *v == vid && *p == pid).and_then(|(_, _, t)| via::lire_definition(t).ok())
}

/// Lit un fichier VIA et le garde pour ce clavier. Refuse le fichier d'un
/// autre fabricant ; celui d'un modèle voisin du même fabricant (autre
/// version du même clavier) est accepté avec un avertissement.
pub fn importer(chemin: &std::path::Path, vid: u16, pid: u16) -> Result<(Definition, Option<String>), String> {
    let t = std::fs::read_to_string(chemin).map_err(|e| e.to_string())?;
    let mut d = via::lire_definition(&t)?;
    let mut avertissement = None;
    if d.vid != 0 && d.vid != vid {
        return Err(format!(
            "ce fichier est pour le clavier {:04X}:{:04X}, d'un autre fabricant que celui-ci ({vid:04X}:{pid:04X})",
            d.vid, d.pid
        ));
    }
    if d.pid != 0 && d.pid != pid {
        avertissement = Some(format!(
            "fichier prévu pour le modèle {:04X}:{:04X} (le tien : {vid:04X}:{pid:04X}) : vérifie que les touches sont à leur place",
            d.vid, d.pid
        ));
        d.pid = pid;
    }
    std::fs::create_dir_all(dossier()).map_err(|e| e.to_string())?;
    std::fs::write(fichier(vid, pid), t).map_err(|e| e.to_string())?;
    Ok((d, avertissement))
}

/// Codes de chaque touche (ordre de la disposition), pour toutes les
/// couches d'un coup (bloquant, une fraction de seconde).
pub fn lire_tout(k: &ClavierBranche, d: &Definition) -> Result<Vec<Vec<u16>>, String> {
    #[cfg(feature = "materiel")]
    {
        let c = via::ouvrir(&k.chemin, &k.nom, k.vid, k.pid)?;
        let couches = c.couches().unwrap_or(1).clamp(1, 16);
        let tables = match c.lire_couches(couches, d.lignes, d.colonnes) {
            Ok(t) => t,
            // Firmware sans lecture par blocs : touche par touche
            Err(e) => {
                log::warn!("{} : lecture par blocs impossible ({e}), touche par touche", k.nom);
                let mut t = vec![vec![0u16; d.lignes as usize * d.colonnes as usize]; couches as usize];
                for (n, couche) in t.iter_mut().enumerate() {
                    for tc in &d.touches {
                        couche[tc.ligne as usize * d.colonnes as usize + tc.colonne as usize] = c.lire_touche(n as u8, tc.ligne, tc.colonne)?;
                    }
                }
                t
            }
        };
        Ok(tables.iter().map(|tab| {
            d.touches.iter().map(|t| tab.get(t.ligne as usize * d.colonnes as usize + t.colonne as usize).copied().unwrap_or(0)).collect()
        }).collect())
    }
    #[cfg(not(feature = "materiel"))]
    {
        let _ = (k, d);
        Err("compilé sans accès au matériel".into())
    }
}

pub fn ecrire(k: &ClavierBranche, couche: u8, ligne: u8, colonne: u8, code: u16) -> Result<(), String> {
    #[cfg(feature = "materiel")]
    {
        let c = via::ouvrir(&k.chemin, &k.nom, k.vid, k.pid)?;
        c.ecrire_touche(couche, ligne, colonne, code)?;
        // Relu pour être sûr
        let lu = c.lire_touche(couche, ligne, colonne)?;
        if lu != code {
            return Err(format!("le clavier a gardé {} au lieu de {}", via::nom_code(lu), via::nom_code(code)));
        }
        Ok(())
    }
    #[cfg(not(feature = "materiel"))]
    {
        let _ = (k, couche, ligne, colonne, code);
        Err("compilé sans accès au matériel".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dispositions_integrees() {
        for (v, p, _) in super::INTEGREES {
            let d = super::definition(*v, *p).expect("disposition lisible");
            assert!(d.touches.len() >= 80, "{:04X}:{:04X} : {} touches", v, p, d.touches.len());
            assert_eq!((d.lignes, d.colonnes), (6, 15));
        }
    }
}
