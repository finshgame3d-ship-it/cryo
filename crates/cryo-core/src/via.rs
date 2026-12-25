//! Claviers QMK / VIA (Royal Kludge R75, Keychron, Epomaker…) : éclairage
//! et remappage des touches par le protocole VIA, sans logiciel du
//! fabricant. Le clavier se reconnaît à son interface HID « brute »
//! (page d'usage FF60, usage 61).
//!
//! Protocole VIA documenté par le projet VIA / QMK (GPL-3 / GPL-2+),
//! réécrit pour Cryo. À l'essai.

pub const PAGE_USAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;
/// Taille d'un message VIA (sans l'identifiant de rapport).
pub const TAILLE: usize = 32;

pub const VERSION_PROTOCOLE: u8 = 0x01;
pub const LIRE_TOUCHE: u8 = 0x04;
pub const ECRIRE_TOUCHE: u8 = 0x05;
pub const ECRIRE_VALEUR: u8 = 0x07;
pub const LIRE_VALEUR: u8 = 0x08;
pub const ENREGISTRER: u8 = 0x09;
pub const NOMBRE_COUCHES: u8 = 0x11;
/// Lecture d'un morceau de la table des touches (toutes couches à la suite).
pub const LIRE_BLOC: u8 = 0x12;
/// Octets de données par message LIRE_BLOC.
pub const BLOC: usize = 28;

/// Canaux de réglages (VIA protocole 12).
pub const CANAL_RGBLIGHT: u8 = 2;
pub const CANAL_RGB_MATRIX: u8 = 3;
pub const LUMINOSITE: u8 = 1;
pub const EFFET: u8 = 2;
pub const VITESSE: u8 = 3;
pub const COULEUR: u8 = 4;
/// « Couleur unie » dans QMK (RGB matrix et RGB light).
pub const EFFET_UNI: u8 = 1;

// ---- Couleur par touche (firmware « VIA + SignalRGB / OpenRGB », protocole
// srgbmods réécrit ; voir github.com/snakkarike/Royal-Kludge-R75, GPL-3)
pub const SRGB_VERSION: u8 = 0x22;
pub const SRGB_COULEURS: u8 = 0x24;
pub const SRGB_ACTIVER: u8 = 0x25;
pub const SRGB_MATERIEL: u8 = 0x26;
/// LED par message de couleurs.
pub const SRGB_PAR_MESSAGE: usize = 9;

/// Disposition des LED d'un clavier en mode « couleur par touche » :
/// pour chaque touche (dans l'ordre), son index de LED et sa case (colonne, ligne).
pub struct TableLed {
    pub colonnes: u8,
    pub lignes: u8,
    pub touches: Vec<(u8, u8, u8)>,
}

/// Royal Kludge R75 (ISO : 342D:E483, ANSI : 342D:E484).
pub fn table_led(vid: u16, pid: u16) -> Option<TableLed> {
    if vid != 0x342D || !(pid == 0xE483 || pid == 0xE484) {
        return None;
    }
    let iso = pid == 0xE483;
    let mut leds: Vec<u8> = vec![21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 9, 8];
    leds.extend([22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 7]);
    leds.extend([49, 48, 47, 46, 45, 44, 43, 42, 41, 40, 39, 38, 37, 36, 6]);
    leds.extend([50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 5]);
    if iso {
        leds.extend([76, 75, 74, 73, 72, 71, 70, 69, 68, 67, 66, 65, 64, 63]);
        leds.extend([77, 78, 79, 80, 0, 1, 2, 3, 4]);
    } else {
        leds.extend([75, 74, 73, 72, 71, 70, 69, 68, 67, 66, 65, 64, 63]);
        leds.extend([76, 77, 78, 79, 0, 1, 2, 3, 4]);
    }
    let mut cases: Vec<(u8, u8)> = Vec::new();
    cases.extend((0..14).map(|c| (c, 0)));
    cases.extend((0..15).map(|c| (c, 1)));
    cases.extend((0..15).map(|c| (c, 2)));
    cases.extend((0..13).map(|c| (c, 3)));
    cases.push((14, 3));
    if iso {
        cases.extend((0..14).map(|c| (c, 4)));
    } else {
        cases.extend((0..12).map(|c| (c, 4)));
        cases.push((13, 4));
    }
    cases.extend([(0, 5), (1, 5), (2, 5), (6, 5), (10, 5), (11, 5), (12, 5), (13, 5), (14, 5)]);
    debug_assert_eq!(leds.len(), cases.len());
    Some(TableLed { colonnes: 15, lignes: 6, touches: leds.into_iter().zip(cases).map(|(l, (c, r))| (l, c, r)).collect() })
}

/// Messages de couleurs du mode « couleur par touche » ; `cols` est dans
/// l'ordre des touches de la table.
pub fn messages_touches(table: &TableLed, cols: &[[u8; 3]]) -> Vec<Vec<u8>> {
    let n = table.touches.iter().map(|t| t.0 as usize + 1).max().unwrap_or(0);
    let mut par_led = vec![[0u8; 3]; n];
    for (i, t) in table.touches.iter().enumerate() {
        par_led[t.0 as usize] = cols.get(i).copied().unwrap_or([0, 0, 0]);
    }
    par_led.chunks(SRGB_PAR_MESSAGE).enumerate().map(|(k, morceau)| {
        let mut m = vec![0u8; TAILLE + 1];
        m[1] = SRGB_COULEURS;
        m[2] = (k * SRGB_PAR_MESSAGE) as u8;
        m[3] = morceau.len() as u8;
        for (j, c) in morceau.iter().enumerate() {
            m[4 + 3 * j..7 + 3 * j].copy_from_slice(c);
        }
        m
    }).collect()
}

/// Message VIA, précédé de l'identifiant de rapport 0 pour hidapi.
pub fn message(octets: &[u8]) -> Vec<u8> {
    let mut m = vec![0u8; TAILLE + 1];
    let n = octets.len().min(TAILLE);
    m[1..1 + n].copy_from_slice(&octets[..n]);
    m
}

/// RGB (0..255) vers teinte, saturation, valeur QMK (0..255 chacune).
pub fn hsv(c: [u8; 3]) -> (u8, u8, u8) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    if h < 0.0 {
        h += 1.0;
    }
    let s = if max == 0.0 { 0.0 } else { d / max };
    ((h * 255.0).round() as u8, (s * 255.0).round() as u8, (max * 255.0).round() as u8)
}

/// Messages pour mettre tout le clavier d'une couleur (effet uni).
pub fn messages_couleur(canal: u8, c: [u8; 3]) -> Vec<Vec<u8>> {
    let (h, s, v) = hsv(c);
    vec![
        message(&[ECRIRE_VALEUR, canal, COULEUR, h, s]),
        message(&[ECRIRE_VALEUR, canal, LUMINOSITE, v]),
    ]
}

// ------------------------------------------------------------ disposition

/// Une touche de la disposition (fichier VIA du clavier).
#[derive(Clone, Debug, PartialEq)]
pub struct Touche {
    pub ligne: u8,
    pub colonne: u8,
    /// Position et taille, en unités de touche.
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub h: f32,
}

/// Ce que dit le fichier VIA (.json) fourni par le fabricant.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Definition {
    pub nom: String,
    pub vid: u16,
    pub pid: u16,
    pub lignes: u8,
    pub colonnes: u8,
    pub touches: Vec<Touche>,
    /// Noms courts des codes « perso » du fabricant (USER00, USER01…).
    pub perso: Vec<String>,
}

fn nombre_hex(v: &serde_json::Value) -> Option<u16> {
    match v {
        serde_json::Value::String(s) => u16::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok(),
        serde_json::Value::Number(n) => n.as_u64().map(|x| x as u16),
        _ => None,
    }
}

/// Lit un fichier VIA (format v2 ou v3). La disposition est au format
/// « Keyboard Layout Editor » : des rangées de touches dont le texte
/// commence par « ligne,colonne ».
pub fn lire_definition(texte: &str) -> Result<Definition, String> {
    let j: serde_json::Value = serde_json::from_str(texte).map_err(|e| format!("fichier VIA illisible : {e}"))?;
    let mut d = Definition {
        nom: j["name"].as_str().unwrap_or("Clavier VIA").to_string(),
        vid: nombre_hex(&j["vendorId"]).unwrap_or(0),
        pid: nombre_hex(&j["productId"]).unwrap_or(0),
        lignes: j["matrix"]["rows"].as_u64().unwrap_or(0) as u8,
        colonnes: j["matrix"]["cols"].as_u64().unwrap_or(0) as u8,
        touches: Vec::new(),
        perso: j["customKeycodes"].as_array().map(|v| v.iter().map(|c| {
            c["shortName"].as_str().or(c["name"].as_str()).unwrap_or("?").replace('\n', " ")
        }).collect()).unwrap_or_default(),
    };
    let rangs = j["layouts"]["keymap"].as_array().ok_or("pas de disposition (layouts.keymap) dans le fichier")?;
    let mut y = 0.0f32;
    for rang in rangs {
        let Some(elements) = rang.as_array() else { continue };
        let mut x = 0.0f32;
        let (mut l, mut h) = (1.0f32, 1.0f32);
        for e in elements {
            match e {
                serde_json::Value::Object(o) => {
                    if let Some(v) = o.get("x").and_then(|v| v.as_f64()) { x += v as f32; }
                    if let Some(v) = o.get("y").and_then(|v| v.as_f64()) { y += v as f32; }
                    if let Some(v) = o.get("w").and_then(|v| v.as_f64()) { l = v as f32; }
                    if let Some(v) = o.get("h").and_then(|v| v.as_f64()) { h = v as f32; }
                }
                serde_json::Value::String(s) => {
                    // « 0,1 » au début du texte (avant un éventuel retour à la ligne)
                    let tete = s.split('\n').next().unwrap_or("");
                    let mut p = tete.split(',');
                    let lc = (p.next().and_then(|a| a.trim().parse::<u8>().ok()), p.next().and_then(|a| a.trim().parse::<u8>().ok()));
                    // Les variantes de disposition (« 0,1\n\n\n1,0 ») : on garde la première
                    let variante = s.split('\n').nth(3)
                        .and_then(|v| v.split(',').nth(1))
                        .map(|choix| choix.trim() != "0")
                        .unwrap_or(false);
                    if let (Some(r), Some(c)) = lc {
                        if !variante && !d.touches.iter().any(|t| t.ligne == r && t.colonne == c) {
                            d.touches.push(Touche { ligne: r, colonne: c, x, y, l, h });
                        }
                    }
                    x += l;
                    l = 1.0;
                    h = 1.0;
                }
                _ => {}
            }
        }
        y += 1.0;
    }
    if d.touches.is_empty() {
        return Err("aucune touche dans la disposition du fichier VIA".into());
    }
    if d.lignes == 0 {
        d.lignes = d.touches.iter().map(|t| t.ligne).max().unwrap_or(0) + 1;
    }
    if d.colonnes == 0 {
        d.colonnes = d.touches.iter().map(|t| t.colonne).max().unwrap_or(0) + 1;
    }
    Ok(d)
}

// ------------------------------------------------------------ codes de touches

/// Codes QMK proposés pour remapper une touche : (code, nom).
pub fn codes() -> Vec<(u16, String)> {
    let mut v: Vec<(u16, String)> = vec![(0x0000, "Aucune".into()), (0x0001, "Transparente".into())];
    for (i, c) in ('A'..='Z').enumerate() {
        v.push((0x04 + i as u16, c.to_string()));
    }
    for (i, c) in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"].iter().enumerate() {
        v.push((0x1E + i as u16, c.to_string()));
    }
    let divers: &[(u16, &str)] = &[
        (0x28, "Entrée"), (0x29, "Échap"), (0x2A, "Retour arrière"), (0x2B, "Tab"), (0x2C, "Espace"),
        (0x2D, "- _"), (0x2E, "= +"), (0x2F, "[ {"), (0x30, "] }"), (0x31, "\\ |"), (0x33, "; :"),
        (0x34, "' \""), (0x35, "` ~"), (0x64, "< >"), (0x32, "# ~ (ISO)"), (0x36, ", <"), (0x37, ". >"), (0x38, "/ ?"), (0x39, "Verr. maj"),
        (0x46, "Impr. écran"), (0x47, "Arrêt défil."), (0x48, "Pause"), (0x49, "Inser"), (0x4A, "Début"),
        (0x4B, "Page préc."), (0x4C, "Suppr"), (0x4D, "Fin"), (0x4E, "Page suiv."), (0x4F, "→"), (0x50, "←"),
        (0x51, "↓"), (0x52, "↑"), (0x65, "Menu"),
        (0xE0, "Ctrl gauche"), (0xE1, "Maj gauche"), (0xE2, "Alt gauche"), (0xE3, "Windows gauche"),
        (0xE4, "Ctrl droit"), (0xE5, "Maj droite"), (0xE6, "Alt Gr"), (0xE7, "Windows droit"),
        (0xA8, "Muet"), (0xA9, "Volume +"), (0xAA, "Volume -"), (0xAB, "Piste suivante"), (0xAC, "Piste précédente"),
        (0xAD, "Stop"), (0xAE, "Lecture / pause"),
    ];
    for i in 0..12u16 {
        v.push((0x3A + i, format!("F{}", i + 1)));
    }
    v.extend(divers.iter().map(|(c, n)| (*c, n.to_string())));
    // Couches : MO(n) (maintenue)
    for n in 1..4u16 {
        v.push((0x5220 | n, format!("Couche {n} (maintenue)")));
    }
    v
}

/// Nom lisible d'un code (« 0x1234 » s'il n'est pas dans la liste).
pub fn nom_code(code: u16) -> String {
    codes().into_iter().find(|(c, _)| *c == code).map(|(_, n)| n).unwrap_or_else(|| format!("0x{code:04X}"))
}

/// Ce qui est gravé sur la touche d'un clavier AZERTY (France) pour un code
/// HID (le code reste le même : seule l'étiquette change).
pub fn azerty(code: u16) -> Option<&'static str> {
    Some(match code {
        0x04 => "Q", 0x14 => "A", 0x1A => "Z", 0x1D => "W", 0x33 => "M", 0x10 => ", ?",
        0x1E => "& 1", 0x1F => "é 2", 0x20 => "\" 3", 0x21 => "' 4", 0x22 => "( 5",
        0x23 => "- 6", 0x24 => "è 7", 0x25 => "_ 8", 0x26 => "ç 9", 0x27 => "à 0",
        0x2D => ") °", 0x2E => "= +", 0x2F => "^ ¨", 0x30 => "$ £", 0x31 => "* µ", 0x32 => "* µ",
        0x34 => "ù %", 0x35 => "²", 0x36 => "; .", 0x37 => ": /", 0x38 => "! §", 0x64 => "< >",
        _ => return None,
    })
}

/// Nom d'un code selon la disposition du clavier.
pub fn nom_disposition(code: u16, azerty_fr: bool) -> String {
    if azerty_fr {
        if let Some(n) = azerty(code) {
            return n.to_string();
        }
    }
    nom_code(code)
}

/// Premier code « perso » du fabricant (QK_KB_0, protocole VIA 12).
pub const PERSO_0: u16 = 0x7E00;

/// Étiquette courte pour dessiner la touche : modificateurs combinés,
/// couches, codes du fabricant.
pub fn nom_court(code: u16, perso: &[String]) -> String {
    nom_court_disposition(code, perso, false)
}

/// Comme [`nom_court`], pour un clavier AZERTY si `azerty_fr`.
pub fn nom_court_disposition(code: u16, perso: &[String], azerty_fr: bool) -> String {
    let court = |c: u16| -> String {
        let n = nom_disposition(c, azerty_fr);
        match n.as_str() {
            "Retour arrière" => "⌫".into(),
            "Entrée" => "↵".into(),
            "Échap" => "Échap".into(),
            "Verr. maj" => "Verr".into(),
            "Impr. écran" => "Impr".into(),
            "Arrêt défil." => "Défil".into(),
            "Page préc." => "PgPréc".into(),
            "Page suiv." => "PgSuiv".into(),
            "Ctrl gauche" | "Ctrl droit" => "Ctrl".into(),
            "Maj gauche" | "Maj droite" => "Maj".into(),
            "Alt gauche" => "Alt".into(),
            "Windows gauche" | "Windows droit" => "Win".into(),
            "Transparente" => "▽".into(),
            "Aucune" => "".into(),
            "Lecture / pause" => "⏯".into(),
            "Piste suivante" => "⏭".into(),
            "Piste précédente" => "⏮".into(),
            "Muet" => "🔇".into(),
            "Volume +" => "Vol+".into(),
            "Volume -" => "Vol-".into(),
            _ => n,
        }
    };
    match code {
        // Modificateurs + touche (Ctrl+C…)
        0x0100..=0x1FFF => {
            let m = (code >> 8) as u8;
            let mut s = String::new();
            for (bit, nom) in [(0x01, "Ctrl"), (0x02, "Maj"), (0x04, "Alt"), (0x08, "Win")] {
                if m & bit != 0 {
                    s += nom;
                    s += "+";
                }
            }
            s + &court(code & 0xFF)
        }
        // Couches : MO, TG, TO, DF, OSL, TT
        0x5200..=0x521F => format!("→C{}", code & 0x1F),
        0x5220..=0x523F => format!("Fn{}", code & 0x1F),
        0x5240..=0x525F => format!("Déf{}", code & 0x1F),
        0x5260..=0x527F => format!("Bas{}", code & 0x1F),
        0x5280..=0x529F => format!("1×C{}", code & 0x1F),
        0x52C0..=0x52DF => format!("TT{}", code & 0x1F),
        // Codes du fabricant (Bluetooth, 2,4 GHz…)
        PERSO_0..=0x7E1F => perso.get((code - PERSO_0) as usize).cloned().unwrap_or_else(|| format!("P{}", code - PERSO_0)),
        _ => court(code),
    }
}

// ------------------------------------------------------------ matériel

#[cfg(feature = "materiel")]
pub use materiel::*;

#[cfg(feature = "materiel")]
mod materiel {
    use super::*;

    pub struct ClavierVia {
        dev: hidapi::HidDevice,
        _api: hidapi::HidApi,
        pub nom: String,
        pub chemin: String,
        pub vid: u16,
        pub pid: u16,
        pub protocole: u16,
        /// Canal d'éclairage qui répond (RGB matrix, sinon RGB light).
        canal: u8,
        derniere: Option<[u8; 3]>,
        dernier_envoi: std::time::Instant,
        /// Firmware « couleur par touche » détecté : sa table de LED.
        pub par_touche: Option<TableLed>,
    }

    impl Drop for ClavierVia {
        fn drop(&mut self) {
            // Rend l'éclairage au clavier (effet enregistré dans sa mémoire)
            if self.par_touche.is_some() {
                let _ = self.dev.write(&message(&[SRGB_MATERIEL]));
            }
        }
    }

    impl ClavierVia {
        /// Envoie un message et attend SA réponse (le clavier renvoie la
        /// commande en tête ; une autre ouverture du clavier peut avoir
        /// envoyé des messages entre-temps).
        fn echange(&self, octets: &[u8]) -> Result<Vec<u8>, String> {
            self.dev.write(&message(octets)).map_err(|e| e.to_string())?;
            for _ in 0..6 {
                let mut r = vec![0u8; TAILLE];
                let n = self.dev.read_timeout(&mut r, 300).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                r.truncate(n);
                if r.first() == octets.first() || r.first() == Some(&0xFF) {
                    return Ok(r);
                }
            }
            Err("pas de réponse".into())
        }

        /// Une seule couleur pour tout le clavier (au plus 15 fois par seconde).
        pub fn envoyer(&mut self, c: [u8; 3]) -> Result<(), String> {
            if self.derniere == Some(c) || self.dernier_envoi.elapsed() < std::time::Duration::from_millis(66) {
                return Ok(());
            }
            for m in messages_couleur(self.canal, c) {
                self.dev.write(&m).map_err(|e| e.to_string())?;
                let mut r = [0u8; TAILLE];
                let _ = self.dev.read_timeout(&mut r, 50);
            }
            self.derniere = Some(c);
            self.dernier_envoi = std::time::Instant::now();
            Ok(())
        }

        /// Une couleur par touche (dans l'ordre de `par_touche`).
        pub fn envoyer_touches(&mut self, cols: &[[u8; 3]]) -> Result<(), String> {
            let Some(t) = &self.par_touche else { return Ok(()) };
            for m in messages_touches(t, cols) {
                self.dev.write(&m).map_err(|e| e.to_string())?;
            }
            Ok(())
        }

        /// Écrit la couleur dans la mémoire du clavier : il la garde au
        /// démarrage du PC, même sans Cryo.
        pub fn enregistrer_couleur(&mut self, c: [u8; 3]) -> Result<(), String> {
            self.echange(&[ECRIRE_VALEUR, self.canal, EFFET, EFFET_UNI])?;
            for m in messages_couleur(self.canal, c) {
                self.echange(&m[1..])?;
            }
            self.echange(&[ENREGISTRER, self.canal])?;
            self.derniere = None;
            Ok(())
        }

        /// Toute la table des touches, couche par couche (index ligne × colonnes + colonne),
        /// lue par morceaux de 28 octets : bien plus rapide que touche par touche.
        pub fn lire_couches(&self, couches: u8, lignes: u8, colonnes: u8) -> Result<Vec<Vec<u16>>, String> {
            let par_couche = lignes as usize * colonnes as usize;
            let total = par_couche * couches as usize * 2;
            let mut octets = Vec::with_capacity(total);
            while octets.len() < total {
                let debut = octets.len() as u16;
                let n = BLOC.min(total - octets.len());
                let [a, b] = debut.to_be_bytes();
                let r = self.echange(&[LIRE_BLOC, a, b, n as u8])?;
                if r.first() != Some(&LIRE_BLOC) || r.len() < 4 + n {
                    return Err("réponse inattendue du clavier".into());
                }
                octets.extend_from_slice(&r[4..4 + n]);
            }
            Ok(octets.chunks(par_couche * 2)
                .map(|c| c.chunks(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect())
                .collect())
        }

        pub fn couches(&self) -> Result<u8, String> {
            Ok(self.echange(&[NOMBRE_COUCHES])?.get(1).copied().unwrap_or(1))
        }

        pub fn lire_touche(&self, couche: u8, ligne: u8, colonne: u8) -> Result<u16, String> {
            let r = self.echange(&[LIRE_TOUCHE, couche, ligne, colonne])?;
            Ok(u16::from_be_bytes([*r.get(4).unwrap_or(&0), *r.get(5).unwrap_or(&0)]))
        }

        /// Remappe une touche (enregistré tout de suite dans le clavier).
        pub fn ecrire_touche(&self, couche: u8, ligne: u8, colonne: u8, code: u16) -> Result<(), String> {
            let [a, b] = code.to_be_bytes();
            self.echange(&[ECRIRE_TOUCHE, couche, ligne, colonne, a, b])?;
            Ok(())
        }
    }

    /// Claviers VIA branchés : (chemin HID, nom, vid, pid).
    pub fn lister() -> Vec<(String, String, u16, u16)> {
        let Ok(api) = hidapi::HidApi::new() else { return Vec::new() };
        api.device_list()
            .filter(|d| d.usage_page() == PAGE_USAGE && d.usage() == USAGE)
            .map(|d| (d.path().to_string_lossy().into_owned(), d.product_string().unwrap_or("Clavier VIA").trim().to_string(), d.vendor_id(), d.product_id()))
            .collect()
    }

    /// Ouvre un clavier VIA (vérifie qu'il répond au protocole).
    pub fn ouvrir(chemin: &str, nom: &str, vid: u16, pid: u16) -> Result<ClavierVia, String> {
        let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
        let c = std::ffi::CString::new(chemin).map_err(|e| e.to_string())?;
        let dev = api.open_path(&c).map_err(|e| e.to_string())?;
        let mut k = ClavierVia {
            dev, _api: api, nom: nom.into(), chemin: chemin.into(), vid, pid, protocole: 0, canal: CANAL_RGB_MATRIX,
            derniere: None, dernier_envoi: std::time::Instant::now() - std::time::Duration::from_secs(1),
            par_touche: None,
        };
        let r = k.echange(&[VERSION_PROTOCOLE])?;
        k.protocole = u16::from_be_bytes([*r.get(1).unwrap_or(&0), *r.get(2).unwrap_or(&0)]);
        // RGB matrix d'abord ; sans réponse valable, RGB light
        let essai = k.echange(&[LIRE_VALEUR, CANAL_RGB_MATRIX, LUMINOSITE]);
        if essai.map(|r| r.first() == Some(&0xFF)).unwrap_or(true) {
            k.canal = CANAL_RGBLIGHT;
        }
        Ok(k)
    }

    /// Claviers VIA branchés, prêts pour l'éclairage (effet « couleur unie »).
    pub fn detecter() -> Vec<ClavierVia> {
        lister().into_iter().filter_map(|(chemin, nom, vid, pid)| {
            let mut k = ouvrir(&chemin, &nom, vid, pid).ok()?;
            // Firmware « couleur par touche » ? (le firmware d'origine répond « inconnu »)
            let srgb = k.echange(&[SRGB_VERSION]).map(|r| r.first() == Some(&SRGB_VERSION)).unwrap_or(false);
            if srgb {
                if let Some(t) = table_led(vid, pid) {
                    k.dev.write(&message(&[SRGB_ACTIVER])).ok()?;
                    k.par_touche = Some(t);
                }
            }
            if k.par_touche.is_none() {
                let _ = k.echange(&[ECRIRE_VALEUR, k.canal, EFFET, EFFET_UNI]);
            }
            log::info!("clavier VIA {} ({:04X}:{:04X}, protocole {}{}) piloté par Cryo", k.nom, k.vid, k.pid, k.protocole,
                       if k.par_touche.is_some() { ", couleur par touche" } else { "" });
            Some(k)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs() {
        assert_eq!(hsv([255, 0, 0]), (0, 255, 255));
        assert_eq!(hsv([255, 255, 255]), (0, 0, 255));
        assert_eq!(hsv([0, 0, 255]).0, 170);
        let m = messages_couleur(3, [0, 255, 0]);
        assert_eq!(&m[0][..6], &[0, 0x07, 3, 4, 85, 255]);
        assert_eq!(m[0].len(), 33);
    }

    #[test]
    fn couleur_par_touche_r75() {
        let iso = table_led(0x342D, 0xE483).unwrap();
        let ansi = table_led(0x342D, 0xE484).unwrap();
        assert_eq!((iso.touches.len(), ansi.touches.len()), (81, 80));
        assert!(table_led(0x342D, 0xE485).is_none());
        // Échap = LED 21 en (0,0) ; toutes les LED différentes
        assert_eq!(iso.touches[0], (21, 0, 0));
        let mut l: Vec<u8> = iso.touches.iter().map(|t| t.0).collect();
        l.sort();
        l.dedup();
        assert_eq!(l.len(), 81);
        let mut cols = vec![[0, 0, 0]; 81];
        cols[0] = [255, 1, 2];
        let m = messages_touches(&iso, &cols);
        assert_eq!(m.len(), 9);
        // LED 21 : message 2 (LED 18..26), place 3
        assert_eq!(&m[2][..4], &[0, SRGB_COULEURS, 18, 9]);
        assert_eq!(&m[2][4 + 9..4 + 12], &[255, 1, 2]);
    }

    #[test]
    fn fichier_via() {
        let j = r#"{"name":"RK R75","vendorId":"0x342D","productId":"0xE3A0","matrix":{"rows":6,"cols":16},
          "layouts":{"keymap":[["0,0",{"x":0.25},"0,1","0,2"],[{"w":1.5},"1,0","1,1\n\n\n0,0","1,1\n\n\n0,1"]]}}"#;
        let d = lire_definition(j).unwrap();
        assert_eq!((d.vid, d.pid, d.lignes, d.colonnes), (0x342D, 0xE3A0, 6, 16));
        assert_eq!(d.touches.len(), 5);
        assert_eq!(d.touches[1].x, 1.25);
        assert_eq!(d.touches[3].l, 1.5);
        assert_eq!(d.touches[4].x, 1.5);
        assert_eq!(nom_code(0x04), "A");
        assert_eq!(nom_code(0x5221), "Couche 1 (maintenue)");
        assert_eq!(nom_court(0x5221, &[]), "Fn1");
        assert_eq!(nom_court(0x0106, &[]), "Ctrl+C");
        assert_eq!(nom_court(0x7E01, &["BT1".into(), "BT2".into()]), "BT2");
        assert_eq!(nom_court_disposition(0x04, &[], true), "Q");
        assert_eq!(nom_court_disposition(0x0114, &[], true), "Ctrl+A");
        assert_eq!(nom_court_disposition(0x04, &[], false), "A");
    }
}
