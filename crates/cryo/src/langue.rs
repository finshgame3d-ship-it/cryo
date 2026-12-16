//! Langue de l'interface : français (langue d'origine du code) ou anglais.
//!
//! Les textes sont écrits en français dans le code ; leur traduction anglaise
//! est dans `translations/en/LC_MESSAGES/cryo.po`, le même fichier que celui
//! de l'interface Slint. Ce module sert aux textes fabriqués côté Rust
//! (messages, propriétés de l'éditeur, noms des capteurs…).
//!
//! Dans le .po, `{}` marque une valeur insérée : « Thème : {} » traduit aussi
//! bien « Thème : Givre » que « Thème : Aurore ».

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ANGLAIS: AtomicBool = AtomicBool::new(false);

struct Dico {
    exact: HashMap<String, String>,
    inverse: HashMap<String, String>,
    /// (morceaux fixes autour des {}, traduction), du plus précis au moins précis
    modeles: Vec<(Vec<String>, String)>,
}

fn dico() -> &'static Dico {
    static D: OnceLock<Dico> = OnceLock::new();
    D.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut inverse = HashMap::new();
        let mut modeles = Vec::new();
        for (fr, en) in lire_po(include_str!("../translations/en/LC_MESSAGES/cryo.po")) {
            if fr.is_empty() || en.is_empty() {
                continue;
            }
            if fr.contains("{}") {
                let morceaux: Vec<String> = fr.split("{}").map(str::to_string).collect();
                modeles.push((morceaux, en.clone()));
            }
            inverse.insert(en.clone(), fr.clone());
            exact.insert(fr, en);
        }
        // Les modèles les plus riches en texte fixe d'abord
        modeles.sort_by_key(|(m, _)| std::cmp::Reverse(m.iter().map(|x| x.len()).sum::<usize>()));
        Dico { exact, inverse, modeles }
    })
}

/// Lit les paires (msgid, msgstr) d'un fichier .po simple.
fn lire_po(texte: &str) -> Vec<(String, String)> {
    fn chaine(l: &str) -> String {
        let l = l.trim();
        let dedans = l.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or("");
        let mut s = String::new();
        let mut it = dedans.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some(o) => s.push(o),
                    None => {}
                }
            } else {
                s.push(c);
            }
        }
        s
    }
    let mut v = Vec::new();
    let (mut id, mut st, mut dans) = (String::new(), String::new(), 0);
    for l in texte.lines().chain(std::iter::once("")) {
        let l = l.trim();
        if let Some(r) = l.strip_prefix("msgid ") {
            if dans == 2 { v.push((std::mem::take(&mut id), std::mem::take(&mut st))); }
            id = chaine(r);
            st.clear();
            dans = 1;
        } else if let Some(r) = l.strip_prefix("msgstr ") {
            st = chaine(r);
            dans = 2;
        } else if l.starts_with('"') {
            if dans == 1 { id += &chaine(l) } else if dans == 2 { st += &chaine(l) }
        } else if l.is_empty() && dans == 2 {
            v.push((std::mem::take(&mut id), std::mem::take(&mut st)));
            dans = 0;
        }
    }
    v
}

/// « fr » ou « en ».
pub fn choisir(code: &str) {
    ANGLAIS.store(code == "en", Ordering::Relaxed);
}

pub fn anglais() -> bool {
    ANGLAIS.load(Ordering::Relaxed)
}

/// Code de langue pour Slint : "en", ou "" pour le texte d'origine (français).
pub fn code_slint() -> &'static str {
    if anglais() { "en" } else { "" }
}

/// Traduit un texte français (déjà formaté) dans la langue choisie.
pub fn t(fr: &str) -> String {
    if !anglais() {
        return fr.to_string();
    }
    traduire(fr)
}

fn traduire(fr: &str) -> String {
    let d = dico();
    if let Some(en) = d.exact.get(fr) {
        return en.clone();
    }
    for (morceaux, en) in &d.modeles {
        if let Some(valeurs) = correspond(fr, morceaux) {
            let mut sortie = String::new();
            let mut it = valeurs.into_iter();
            let mut parts = en.split("{}").peekable();
            while let Some(p) = parts.next() {
                sortie += p;
                if parts.peek().is_some() {
                    let v = it.next().unwrap_or_default();
                    // une valeur peut elle-même être traduisible (« fond fixe »)
                    // (plus courte que le texte : la récursion s'arrête)
                    sortie += &if v.len() < fr.len() { traduire(&v) } else { v };
                }
            }
            return sortie;
        }
    }
    fr.to_string()
}

/// Valeurs à la place des {} si `texte` suit le modèle.
fn correspond(texte: &str, morceaux: &[String]) -> Option<Vec<String>> {
    let (premier, dernier) = (morceaux.first()?, morceaux.last()?);
    if !texte.starts_with(premier.as_str()) || !texte.ends_with(dernier.as_str())
        || texte.len() < premier.len() + dernier.len() {
        return None;
    }
    let fin = texte.len() - dernier.len();
    let mut pos = premier.len();
    let mut valeurs = Vec::new();
    for m in &morceaux[1..morceaux.len() - 1] {
        let i = texte[pos..fin].find(m.as_str())? + pos;
        valeurs.push(texte[pos..i].to_string());
        pos = i + m.len();
    }
    if pos > fin {
        return None;
    }
    valeurs.push(texte[pos..fin].to_string());
    Some(valeurs)
}

/// Retrouve le texte français d'un choix affiché en anglais (listes de
/// l'éditeur : « Left » -> « Gauche »). Inchangé s'il n'est pas connu.
pub fn vers_fr(affiche: &str) -> String {
    if !anglais() {
        return affiche.to_string();
    }
    dico().inverse.get(affiche).cloned().unwrap_or_else(|| affiche.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traductions_exactes_et_modeles() {
        assert!(dico().exact.len() > 300, "le .po est lu");
        assert_eq!(traduire("Paramètres"), "Settings");
        assert_eq!(traduire("Thème : Givre"), "Theme: Givre");
        assert_eq!(traduire("« Aurore » enregistré"), "\"Aurore\" saved");
        assert_eq!(traduire("Givre · fond fixe · 4 img/s"), "Givre · still background · 4 fps");
        assert_eq!(traduire("Connecté : Général (3 en vocal)"), "Connected: Général (3 in voice)");
        assert_eq!(traduire("texte inconnu"), "texte inconnu");
        assert_eq!(dico().inverse.get("Left").map(String::as_str), Some("Gauche"));
    }
}
