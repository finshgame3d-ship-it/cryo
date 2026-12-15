//! Recherche de GIF avec l'API KLIPY. Tenor a fermé son API aux applications
//! le 30 juin 2026 ; KLIPY en reprend le principe. Une seule clé, intégrée à
//! Cryo à la compilation, sert à tous les utilisateurs.

use serde_json::Value;

const BASE: &str = "https://api.klipy.com/api/v1";

/// Clé intégrée à la compilation (voir build.rs), partagée par tous les utilisateurs.
pub fn cle() -> Option<&'static str> {
    Some(env!("CRYO_CLE_KLIPY")).filter(|c| !c.is_empty())
}

#[derive(Clone, Debug)]
pub struct Gif {
    pub titre: String,
    /// Petite image d'aperçu (JPEG ou GIF léger)
    pub vignette: Option<String>,
    /// GIF à convertir pour l'écran (taille moyenne)
    pub fichier: Option<String>,
    /// Petit GIF animé, pour l'aperçu au survol
    pub anime: Option<String>,
}

fn encoder(s: &str) -> String {
    let mut r = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => r.push(*b as char),
            b' ' => r.push('+'),
            _ => r += &format!("%{b:02X}"),
        }
    }
    r
}

fn url_dans(v: &Value, taille: &str, format: &str) -> Option<String> {
    v.get(taille)?.get(format)?.get("url")?.as_str().map(str::to_string)
}

/// Lit la réponse de recherche : `{ data: { data: [...], has_next } }`.
pub fn lire_resultats(json: &Value) -> (Vec<Gif>, bool) {
    let donnees = json.get("data");
    let liste = donnees.and_then(|d| d.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
    let suivant = donnees.and_then(|d| d.get("has_next")).and_then(Value::as_bool).unwrap_or(false);
    let gifs = liste.iter()
        .filter(|g| g.get("type").and_then(Value::as_str).map(|t| t != "ad").unwrap_or(true))
        .filter_map(|g| {
            let f = g.get("file")?;
            let vignette = url_dans(f, "sm", "jpg").or_else(|| url_dans(f, "xs", "jpg"))
                .or_else(|| url_dans(f, "xs", "gif")).or_else(|| url_dans(f, "sm", "gif"));
            let fichier = url_dans(f, "md", "gif").or_else(|| url_dans(f, "hd", "gif")).or_else(|| url_dans(f, "sm", "gif"));
            fichier.as_ref()?;
            let anime = url_dans(f, "sm", "gif").or_else(|| url_dans(f, "xs", "gif")).or_else(|| fichier.clone());
            Some(Gif { titre: g.get("title").and_then(Value::as_str).unwrap_or("").to_string(), vignette, fichier, anime })
        })
        .collect();
    (gifs, suivant)
}

pub fn rechercher(cle: &str, client: &str, requete: &str, page: u32) -> Result<(Vec<Gif>, bool), String> {
    let url = format!("{BASE}/{}/gifs/search?q={}&per_page=24&page={page}&customer_id={}&locale=fr_FR",
                      encoder(cle.trim()), encoder(requete), encoder(client));
    let mut r = ureq::get(&url).call().map_err(|e| match e {
        ureq::Error::StatusCode(401 | 403) => "KLIPY refuse la clé intégrée à Cryo".to_string(),
        ureq::Error::StatusCode(429) => "trop de recherches pour le moment : réessaie dans une minute".to_string(),
        ureq::Error::StatusCode(c) => format!("KLIPY a répondu {c}"),
        e => format!("pas de connexion à KLIPY ({e})"),
    })?;
    let texte = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&texte).map_err(|e| format!("réponse illisible : {e}"))?;
    if json.get("result").and_then(Value::as_bool) == Some(false) {
        return Err(json.get("message").and_then(Value::as_str).unwrap_or("recherche refusée").to_string());
    }
    Ok(lire_resultats(&json))
}

pub fn telecharger(url: &str, limite_mo: u64) -> Result<Vec<u8>, String> {
    let mut r = ureq::get(url).call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(limite_mo * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())
}

/// Identifiant anonyme et stable pour ce PC (demandé par l'API).
pub fn nouvel_identifiant() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    let a = h.finish();
    h.write_u64(a);
    format!("cryo-{a:016x}{:016x}", h.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_reponse() {
        let json: Value = serde_json::from_str(r#"{"result":true,"data":{"data":[
            {"id":1,"slug":"a","title":"Homer","type":"gif","file":{
                "md":{"gif":{"url":"https://x/md.gif","width":480,"height":270,"size":1}},
                "sm":{"jpg":{"url":"https://x/sm.jpg","width":220,"height":124,"size":1}}}},
            {"id":2,"type":"ad","file":{}},
            {"id":3,"title":"sans fichier","type":"gif","file":{"sm":{"jpg":{"url":"https://x/y.jpg"}}}}
        ],"current_page":1,"per_page":24,"has_next":true}}"#).unwrap();
        let (g, suivant) = lire_resultats(&json);
        assert!(suivant);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].titre, "Homer");
        assert_eq!(g[0].vignette.as_deref(), Some("https://x/sm.jpg"));
        assert_eq!(g[0].fichier.as_deref(), Some("https://x/md.gif"));
    }

    #[test]
    fn encodage() {
        assert_eq!(encoder("homer simpson é"), "homer+simpson+%C3%A9");
    }
}
