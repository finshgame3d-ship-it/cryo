//! Vocal Discord : qui est dans mon salon vocal, et qui parle.
//!
//! Discord ouvre un serveur RPC local (WebSocket sur 127.0.0.1:6463 à 6472).
//! Cryo s'y présente comme l'overlay officiel de Discord, StreamKit (celui des
//! overlays vocaux d'OBS) : c'est la seule application que Discord laisse lire
//! le vocal sans validation préalable. La première fois, Discord demande
//! d'autoriser « StreamKit » ; le jeton obtenu est gardé dans `discord.json`
//! (dossier de Cryo) pour ne plus redemander.
//!
//! Valeurs publiées pour les thèmes (calque « Vocal Discord ») :
//!   discord.salon, discord.nombre, discord.membre.N.{nom, parle, muet, avatar}

use std::collections::HashMap;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cryo_rendu::externes;
use serde_json::{json, Value};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

const ID_STREAMKIT: &str = "207646673902501888";
const ORIGINE: &str = "https://streamkit.discord.com";
const URL_JETON: &str = "https://streamkit.discord.com/overlay/token";

/// État montré dans les paramètres.
#[derive(Clone, Debug, PartialEq)]
pub enum Etat {
    Arrete,
    /// Discord n'est pas lancé (ou introuvable)
    PasDeDiscord,
    /// Fenêtre d'autorisation ouverte dans Discord
    Autorisation,
    Connecte { salon: Option<String>, membres: usize },
    Erreur(String),
}

impl Etat {
    pub fn texte(&self) -> String {
        match self {
            Etat::Arrete => "Non connecté".into(),
            Etat::PasDeDiscord => "Discord n'est pas ouvert : Cryo réessaie toutes les 10 secondes".into(),
            Etat::Autorisation => "Accepte la demande « StreamKit » dans Discord".into(),
            Etat::Connecte { salon: None, .. } => "Connecté : pas en vocal".into(),
            Etat::Connecte { salon: Some(s), membres } => format!("Connecté : {s} ({membres} en vocal)"),
            Etat::Erreur(e) => format!("Erreur : {e}"),
        }
    }
}

/// Un membre du salon.
#[derive(Clone, Debug, PartialEq)]
pub struct Membre {
    pub id: String,
    pub nom: String,
    pub avatar: Option<String>,
    pub muet: bool,
}

/// Lit un membre dans un « voice state » de Discord.
pub fn lire_membre(v: &Value) -> Option<Membre> {
    let u = v.get("user")?;
    let id = u.get("id")?.as_str()?.to_string();
    let nom = v.get("nick").and_then(Value::as_str)
        .or_else(|| u.get("global_name").and_then(Value::as_str))
        .or_else(|| u.get("username").and_then(Value::as_str))
        .unwrap_or("?").to_string();
    let vs = v.get("voice_state");
    let drapeau = |k: &str| vs.and_then(|s| s.get(k)).and_then(Value::as_bool).unwrap_or(false);
    Some(Membre {
        id,
        nom,
        avatar: u.get("avatar").and_then(Value::as_str).map(str::to_string),
        muet: drapeau("mute") || drapeau("self_mute") || drapeau("deaf") || drapeau("self_deaf"),
    })
}

/// Adresse de l'avatar (ou de l'avatar par défaut de Discord).
pub fn url_avatar(m: &Membre) -> String {
    match &m.avatar {
        Some(h) => format!("https://cdn.discordapp.com/avatars/{}/{h}.png?size=64", m.id),
        None => {
            let n = m.id.parse::<u64>().map(|i| (i >> 22) % 6).unwrap_or(0);
            format!("https://cdn.discordapp.com/embed/avatars/{n}.png")
        }
    }
}

/// Publie le salon pour les thèmes. `avatars` : id -> image RGBA déjà chargée.
pub fn publier(salon: Option<&str>, membres: &[Membre], parlent: &HashMap<String, bool>,
               avatars: &HashMap<String, (u32, u32, Vec<u8>)>) {
    externes::effacer("discord.");
    externes::definir_texte("discord.salon", salon.unwrap_or(""));
    externes::definir_nombre("discord.nombre", Some(membres.len() as f32));
    for (i, m) in membres.iter().enumerate() {
        let p = format!("discord.membre.{i}");
        externes::definir_texte(&format!("{p}.nom"), m.nom.clone());
        externes::definir_nombre(&format!("{p}.parle"), Some(if parlent.get(&m.id).copied().unwrap_or(false) { 1.0 } else { 0.0 }));
        externes::definir_nombre(&format!("{p}.muet"), Some(if m.muet { 1.0 } else { 0.0 }));
        externes::definir_image(&format!("{p}.avatar"), avatars.get(&m.id).cloned());
    }
}

fn fichier_jeton() -> std::path::PathBuf {
    crate::config::dossier().join("discord.json")
}

fn lire_jeton() -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(fichier_jeton()).ok()?).ok()?;
    v.get("access_token")?.as_str().map(str::to_string)
}

fn ecrire_jeton(jeton: Option<&str>) {
    match jeton {
        Some(j) => { let _ = std::fs::write(fichier_jeton(), json!({ "access_token": j }).to_string()); }
        None => { let _ = std::fs::remove_file(fichier_jeton()); }
    }
}

/// Oublie l'autorisation (bouton « Déconnecter »).
pub fn oublier() {
    ecrire_jeton(None);
}

/// Le fil Discord : tourne tant que `actif` est vrai, se reconnecte tout seul.
pub fn demarrer(actif: Arc<AtomicBool>, etat: Arc<Mutex<Etat>>, signaler: impl Fn(Etat) + Send + 'static) {
    std::thread::Builder::new().name("discord".into()).spawn(move || {
        let changer = |e: Etat| {
            let mut g = etat.lock().unwrap();
            if *g != e {
                *g = e.clone();
                drop(g);
                signaler(e);
            }
        };
        while actif.load(Ordering::Relaxed) {
            match session(&actif, &changer) {
                Ok(()) => {}
                Err(Erreur::PasDeDiscord) => changer(Etat::PasDeDiscord),
                Err(Erreur::Autre(e)) => {
                    log::warn!("Discord : {e}");
                    changer(Etat::Erreur(e));
                }
            }
            publier(None, &[], &HashMap::new(), &HashMap::new());
            externes::definir_nombre("discord.nombre", Some(0.0));
            // Attente avant de réessayer, interrompue si on coupe
            for _ in 0..20 {
                if !actif.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        externes::effacer("discord.");
        changer(Etat::Arrete);
    }).ok();
}

enum Erreur {
    PasDeDiscord,
    Autre(String),
}

impl<E: std::fmt::Display> From<E> for Erreur {
    fn from(e: E) -> Self {
        Erreur::Autre(e.to_string())
    }
}

type Ws = WebSocket<TcpStream>;

fn connecter() -> Result<Ws, Erreur> {
    let premier: u16 = std::env::var("CRYO_DISCORD_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(6463);
    for port in premier..=premier + 9 {
        let Ok(flux) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)) else { continue };
        let url = format!("ws://127.0.0.1:{port}/?v=1&client_id={ID_STREAMKIT}&encoding=json");
        let mut requete = url.into_client_request()?;
        requete.headers_mut().insert("Origin", ORIGINE.parse().map_err(|_| Erreur::Autre("origine".into()))?);
        match tungstenite::client(requete, flux) {
            Ok((ws, _)) => {
                ws.get_ref().set_read_timeout(Some(Duration::from_millis(250)))?;
                return Ok(ws);
            }
            Err(e) => log::debug!("Discord RPC port {port} : {e}"),
        }
    }
    Err(Erreur::PasDeDiscord)
}

fn envoyer(ws: &mut Ws, v: Value) -> Result<(), Erreur> {
    ws.send(Message::text(v.to_string()))?;
    Ok(())
}

/// Lit le prochain message JSON (None si rien pendant le délai de lecture).
fn lire(ws: &mut Ws) -> Result<Option<Value>, Erreur> {
    match ws.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
        Ok(Message::Close(_)) => Err(Erreur::Autre("Discord a fermé la connexion".into())),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Attend la réponse à la commande `nonce` (en gardant les événements reçus entre-temps).
fn attendre(ws: &mut Ws, nonce: &str, delai: Duration, en_attente: &mut Vec<Value>) -> Result<Value, Erreur> {
    let fin = Instant::now() + delai;
    while Instant::now() < fin {
        if let Some(v) = lire(ws)? {
            if v.get("nonce").and_then(Value::as_str) == Some(nonce) {
                return Ok(v);
            }
            en_attente.push(v);
        }
    }
    Err(Erreur::Autre("Discord ne répond pas".into()))
}

fn commande(ws: &mut Ws, cmd: &str, args: Value, evt: Option<&str>, delai: Duration, en_attente: &mut Vec<Value>) -> Result<Value, Erreur> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let nonce = format!("cryo-{}", N.fetch_add(1, Ordering::Relaxed));
    let mut m = json!({ "cmd": cmd, "args": args, "nonce": nonce });
    if let Some(e) = evt {
        m["evt"] = json!(e);
    }
    envoyer(ws, m)?;
    let r = attendre(ws, &nonce, delai, en_attente)?;
    if r.get("evt").and_then(Value::as_str) == Some("ERROR") {
        let msg = r.pointer("/data/message").and_then(Value::as_str).unwrap_or("erreur");
        return Err(Erreur::Autre(format!("{cmd} : {msg}")));
    }
    Ok(r)
}

/// Autorisation StreamKit : code dans Discord, puis jeton via streamkit.discord.com.
fn autoriser(ws: &mut Ws, en_attente: &mut Vec<Value>, changer: &dyn Fn(Etat)) -> Result<String, Erreur> {
    changer(Etat::Autorisation);
    let r = commande(ws, "AUTHORIZE", json!({ "client_id": ID_STREAMKIT, "scopes": ["rpc", "messages.read", "rpc.notifications.read"],
                                               "prompt": "none" }), None, Duration::from_secs(120), en_attente)?;
    let code = r.pointer("/data/code").and_then(Value::as_str).ok_or("autorisation refusée")?.to_string();
    // CRYO_DISCORD_JETON : adresse de remplacement pour les tests
    let url = std::env::var("CRYO_DISCORD_JETON").unwrap_or_else(|_| URL_JETON.to_string());
    let texte = ureq::post(&url).header("Content-Type", "application/json")
        .send(json!({ "code": code }).to_string())?.body_mut().read_to_string()?;
    let rep: Value = serde_json::from_str(&texte)?;
    let jeton = rep.get("access_token").and_then(Value::as_str).ok_or("pas de jeton reçu")?.to_string();
    ecrire_jeton(Some(&jeton));
    Ok(jeton)
}

fn authentifier(ws: &mut Ws, en_attente: &mut Vec<Value>, changer: &dyn Fn(Etat)) -> Result<(), Erreur> {
    if let Some(j) = lire_jeton() {
        match commande(ws, "AUTHENTICATE", json!({ "access_token": j }), None, Duration::from_secs(10), en_attente) {
            Ok(_) => return Ok(()),
            Err(_) => ecrire_jeton(None), // jeton périmé : on redemande
        }
    }
    let j = autoriser(ws, en_attente, changer)?;
    commande(ws, "AUTHENTICATE", json!({ "access_token": j }), None, Duration::from_secs(10), en_attente)?;
    Ok(())
}

fn telecharger_avatar(m: &Membre) -> Option<(u32, u32, Vec<u8>)> {
    let mut rep = ureq::get(&url_avatar(m)).call().ok()?;
    let octets = rep.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec().ok()?;
    let img = image::load_from_memory(&octets).ok()?.thumbnail(128, 128).to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

const EVTS_SALON: [&str; 5] = ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE", "SPEAKING_START", "SPEAKING_STOP"];

fn session(actif: &AtomicBool, changer: &dyn Fn(Etat)) -> Result<(), Erreur> {
    let mut ws = connecter()?;
    let mut en_attente = Vec::new();
    // READY
    let fin = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(v) = lire(&mut ws)? {
            if v.get("evt").and_then(Value::as_str) == Some("READY") {
                break;
            }
        }
        if Instant::now() > fin {
            return Err(Erreur::Autre("Discord n'a pas répondu".into()));
        }
    }
    authentifier(&mut ws, &mut en_attente, changer)?;
    commande(&mut ws, "SUBSCRIBE", json!({}), Some("VOICE_CHANNEL_SELECT"), Duration::from_secs(5), &mut en_attente)?;

    let mut salon: Option<(String, String)> = None; // (id, nom)
    let mut membres: Vec<Membre> = Vec::new();
    let mut parlent: HashMap<String, bool> = HashMap::new();
    let mut avatars: HashMap<String, (u32, u32, Vec<u8>)> = HashMap::new();
    let mut a_relire = true;
    let mut a_publier = true;
    while actif.load(Ordering::Relaxed) {
        if a_relire {
            a_relire = false;
            let r = commande(&mut ws, "GET_SELECTED_VOICE_CHANNEL", json!({}), None, Duration::from_secs(5), &mut en_attente)?;
            let data = r.get("data").filter(|d| !d.is_null());
            let nouveau = data.and_then(|d| Some((d.get("id")?.as_str()?.to_string(),
                                                  d.get("name").and_then(Value::as_str).unwrap_or("Vocal").to_string())));
            if nouveau.as_ref().map(|s| &s.0) != salon.as_ref().map(|s| &s.0) {
                // Changement de salon : on se désabonne de l'ancien, on s'abonne au nouveau
                if let Some((id, _)) = &salon {
                    for e in EVTS_SALON {
                        let _ = commande(&mut ws, "UNSUBSCRIBE", json!({ "channel_id": id }), Some(e), Duration::from_secs(5), &mut en_attente);
                    }
                }
                if let Some((id, _)) = &nouveau {
                    for e in EVTS_SALON {
                        commande(&mut ws, "SUBSCRIBE", json!({ "channel_id": id }), Some(e), Duration::from_secs(5), &mut en_attente)?;
                    }
                }
                parlent.clear();
            }
            salon = nouveau;
            membres = data.and_then(|d| d.get("voice_states")).and_then(Value::as_array)
                .map(|l| l.iter().filter_map(lire_membre).collect()).unwrap_or_default();
            for m in &membres {
                if !avatars.contains_key(&m.id) {
                    if let Some(a) = telecharger_avatar(m) {
                        avatars.insert(m.id.clone(), a);
                    }
                }
            }
            a_publier = true;
        }
        if a_publier {
            a_publier = false;
            publier(salon.as_ref().map(|s| s.1.as_str()), &membres, &parlent, &avatars);
            changer(Etat::Connecte { salon: salon.as_ref().map(|s| s.1.clone()), membres: membres.len() });
        }
        let message = match en_attente.pop() {
            Some(m) => Some(m),
            None => lire(&mut ws)?,
        };
        let Some(v) = message else { continue };
        match v.get("evt").and_then(Value::as_str) {
            Some("VOICE_CHANNEL_SELECT" | "VOICE_STATE_CREATE" | "VOICE_STATE_DELETE") => a_relire = true,
            Some("VOICE_STATE_UPDATE") => {
                if let Some(m) = v.get("data").and_then(lire_membre) {
                    if let Some(x) = membres.iter_mut().find(|x| x.id == m.id) {
                        *x = m;
                    }
                    a_publier = true;
                }
            }
            Some(e @ ("SPEAKING_START" | "SPEAKING_STOP")) => {
                if let Some(id) = v.pointer("/data/user_id").and_then(Value::as_str) {
                    parlent.insert(id.to_string(), e == "SPEAKING_START");
                    a_publier = true;
                }
            }
            _ => {}
        }
    }
    let _ = ws.close(None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_d_un_membre_et_publication() {
        let v = json!({ "nick": "Jo", "user": { "id": "80351110224678912", "username": "johan", "global_name": "Johan", "avatar": "abc" },
                        "voice_state": { "self_mute": true } });
        let m = lire_membre(&v).unwrap();
        assert_eq!((m.nom.as_str(), m.muet), ("Jo", true));
        assert_eq!(url_avatar(&m), "https://cdn.discordapp.com/avatars/80351110224678912/abc.png?size=64");
        let sans = lire_membre(&json!({ "user": { "id": "80351110224678913", "username": "johan", "avatar": null } })).unwrap();
        assert_eq!(sans.nom, "johan");
        assert!(url_avatar(&sans).starts_with("https://cdn.discordapp.com/embed/avatars/"));
        let mut parlent = HashMap::new();
        parlent.insert(m.id.clone(), true);
        publier(Some("Général"), &[m.clone(), sans], &parlent, &HashMap::new());
        assert_eq!(externes::nombre("discord.nombre"), Some(2.0));
        assert_eq!(externes::texte("discord.membre.0.nom").as_deref(), Some("Jo"));
        assert_eq!(externes::nombre("discord.membre.0.parle"), Some(1.0));
        assert_eq!(externes::nombre("discord.membre.1.parle"), Some(0.0));
        assert_eq!(Etat::Connecte { salon: Some("Général".into()), membres: 2 }.texte(), "Connecté : Général (2 en vocal)");
    }
}
