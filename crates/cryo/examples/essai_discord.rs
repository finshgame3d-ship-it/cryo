//! Essai du module Discord contre un faux serveur (outils/faux_discord.py).
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
fn main() {
    let actif = Arc::new(AtomicBool::new(true));
    let etat = Arc::new(Mutex::new(cryo::discord::Etat::Arrete));
    cryo::discord::demarrer(actif.clone(), etat.clone(), |e| println!("ÉTAT : {}", e.texte()));
    for _ in 0..8 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let n = cryo_rendu::externes::nombre("discord.nombre").unwrap_or(0.0) as usize;
        let membres: Vec<String> = (0..n).map(|i| format!("{}{}{}",
            cryo_rendu::externes::texte(&format!("discord.membre.{i}.nom")).unwrap_or_default(),
            if cryo_rendu::externes::nombre(&format!("discord.membre.{i}.parle")) == Some(1.0) { " (parle)" } else { "" },
            if cryo_rendu::externes::image(&format!("discord.membre.{i}.avatar")).is_some() { " [avatar]" } else { "" })).collect();
        println!("salon={:?} membres={membres:?}", cryo_rendu::externes::texte("discord.salon"));
    }
}
