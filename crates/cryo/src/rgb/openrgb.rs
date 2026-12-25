//! Client du « SDK » réseau d'OpenRGB (TCP, port 6742 par défaut).
//!
//! Écrit d'après la documentation publique du protocole
//! (Documentation/OpenRGBSDK.md du projet OpenRGB) ; aucun code d'OpenRGB
//! n'est repris. OpenRGB pilote le matériel (carte mère, RAM, GPU,
//! ventilateurs, claviers…) ; Cryo calcule les couleurs et les lui envoie.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Version du protocole parlée par Cryo (OpenRGB 0.9 et plus récents).
const VERSION_CRYO: u32 = 4;

const DEMANDER_NOMBRE: u32 = 0;
const DEMANDER_APPAREIL: u32 = 1;
const DEMANDER_VERSION: u32 = 40;
const NOM_CLIENT: u32 = 50;
const LISTE_MODIFIEE: u32 = 100;
const MAJ_LEDS: u32 = 1050;
const REDIMENSIONNER: u32 = 1000;
const MODE_PERSONNALISE: u32 = 1100;
const MAJ_MODE: u32 = 1101;
const ENREGISTRER_MODE: u32 = 1102;

pub const MODE_LUMINOSITE: u32 = 1 << 4;
pub const MODE_COULEUR_PAR_LED: u32 = 1 << 5;
pub const MODE_COULEUR_DU_MODE: u32 = 1 << 6;
pub const MODE_ENREGISTREMENT_MANUEL: u32 = 1 << 8;
pub const MODE_ENREGISTREMENT_AUTO: u32 = 1 << 9;

/// Un mode d'éclairage intégré à l'appareil (statique, respiration…).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mode {
    pub nom: String,
    pub valeur: i32,
    pub drapeaux: u32,
    pub vitesse_min: u32,
    pub vitesse_max: u32,
    pub luminosite_min: u32,
    pub luminosite_max: u32,
    pub couleurs_min: u32,
    pub couleurs_max: u32,
    pub vitesse: u32,
    pub luminosite: u32,
    pub direction: u32,
    pub mode_couleur: u32,
    pub couleurs: Vec<[u8; 3]>,
}

impl Mode {
    /// Description du mode telle que le serveur la relit (même ordre que
    /// dans le bloc de l'appareil).
    pub fn octets(&self, version: u32) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&((self.nom.len() + 1) as u16).to_le_bytes());
        d.extend_from_slice(self.nom.as_bytes());
        d.push(0);
        d.extend_from_slice(&self.valeur.to_le_bytes());
        let mut u = |v: u32| d.extend_from_slice(&v.to_le_bytes());
        u(self.drapeaux);
        u(self.vitesse_min);
        u(self.vitesse_max);
        if version >= 3 {
            u(self.luminosite_min);
            u(self.luminosite_max);
        }
        u(self.couleurs_min);
        u(self.couleurs_max);
        u(self.vitesse);
        if version >= 3 {
            u(self.luminosite);
        }
        u(self.direction);
        u(self.mode_couleur);
        d.extend_from_slice(&(self.couleurs.len() as u16).to_le_bytes());
        for c in &self.couleurs {
            d.extend_from_slice(&[c[0], c[1], c[2], 0]);
        }
        d
    }

    /// Le mode peut-il afficher une couleur fixe ?
    pub fn est_statique(&self) -> bool {
        let n = self.nom.to_lowercase();
        n == "static" || n == "statique" || n == "fixed" || n == "solid" || n == "steady"
    }
}

/// Le mode « couleur fixe » de l'appareil, réglé sur `c` : (index, mode,
/// couleurs par LED à envoyer après, si le mode en veut).
pub fn mode_fixe(a: &Appareil, c: [u8; 3]) -> Option<(usize, Mode, bool)> {
    let i = a.modes.iter().position(|m| m.est_statique() && m.drapeaux & (MODE_COULEUR_DU_MODE | MODE_COULEUR_PAR_LED) != 0)
        .or_else(|| a.modes.iter().position(|m| m.est_statique()))?;
    let mut m = a.modes[i].clone();
    let mut par_led = false;
    if m.drapeaux & MODE_COULEUR_DU_MODE != 0 {
        m.mode_couleur = 2;
        let n = (m.couleurs.len() as u32).max(m.couleurs_min).max(1).min(m.couleurs_max.max(1));
        m.couleurs = vec![c; n as usize];
    } else if m.drapeaux & MODE_COULEUR_PAR_LED != 0 {
        m.mode_couleur = 1;
        par_led = true;
    }
    if m.drapeaux & MODE_LUMINOSITE != 0 {
        m.luminosite = m.luminosite_max;
    }
    Some((i, m, par_led))
}

/// Une zone d'un appareil (ventilateur, barrette, clavier…).
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub nom: String,
    /// 0 = unique, 1 = linéaire, 2 = matrice
    pub genre: i32,
    pub leds: u32,
    /// Nombre de LED possible (différent : connecteur ARGB dont on choisit la taille)
    pub min: u32,
    pub max: u32,
    /// (hauteur, largeur, index de LED par case ; 0xFFFFFFFF = vide)
    pub matrice: Option<(u32, u32, Vec<u32>)>,
}

/// Un appareil vu par OpenRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct Appareil {
    /// Index dans la liste d'OpenRGB (pkt_dev_id).
    pub index: u32,
    pub genre: i32,
    pub nom: String,
    pub vendeur: String,
    pub emplacement: String,
    pub zones: Vec<Zone>,
    pub leds: u32,
    /// Modes intégrés (pour la couleur gardée au démarrage).
    pub modes: Vec<Mode>,
}

impl Appareil {
    /// Clé stable pour retrouver la disposition d'un lancement à l'autre.
    pub fn cle(&self) -> String {
        format!("{}|{}", self.nom, self.emplacement)
    }

    /// Nom du genre d'appareil (types d'OpenRGB).
    pub fn genre_texte(&self) -> &'static str {
        match self.genre {
            0 => "Carte mère",
            1 => "Mémoire",
            2 => "Carte graphique",
            3 => "Watercooling",
            4 => "Ruban LED",
            5 => "Clavier",
            6 => "Souris",
            7 => "Tapis de souris",
            8 => "Casque",
            9 => "Support de casque",
            10 => "Manette",
            11 => "Ampoule",
            12 => "Haut-parleur",
            13 => "Virtuel",
            14 => "Stockage",
            15 => "Boîtier",
            16 => "Micro",
            17 => "Accessoire",
            18 => "Clavier numérique",
            19 => "Ordinateur portable",
            20 => "Moniteur",
            _ => "Appareil",
        }
    }
}

/// Lecteur des blocs de données (petit boutiste, chaînes avec longueur).
pub struct Curseur<'a> {
    d: &'a [u8],
    pub pos: usize,
}

impl<'a> Curseur<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Self { d, pos: 0 }
    }
    fn octets(&mut self, n: usize) -> Result<&'a [u8], String> {
        let r = self.d.get(self.pos..self.pos + n).ok_or("données OpenRGB tronquées")?;
        self.pos += n;
        Ok(r)
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.octets(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.octets(4)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }
    pub fn chaine(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        let b = self.octets(n)?;
        let fin = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Ok(String::from_utf8_lossy(&b[..fin]).into_owned())
    }
    pub fn sauter(&mut self, n: usize) -> Result<(), String> {
        self.octets(n).map(|_| ())
    }
}

/// Décode un bloc « Device Data » pour la version de protocole donnée.
pub fn lire_appareil(index: u32, bloc: &[u8], version: u32) -> Result<Appareil, String> {
    let mut c = Curseur::new(bloc);
    let _taille = c.u32()?;
    let genre = c.i32()?;
    let nom = c.chaine()?;
    let vendeur = if version >= 1 { c.chaine()? } else { String::new() };
    let _description = c.chaine()?;
    let _version = c.chaine()?;
    let _serie = c.chaine()?;
    let emplacement = c.chaine()?;
    let nb_modes = c.u16()?;
    let _actif = c.i32()?;
    let mut modes = Vec::new();
    for _ in 0..nb_modes {
        let mut m = Mode { nom: c.chaine()?, valeur: c.i32()?, ..Default::default() };
        m.drapeaux = c.u32()?;
        m.vitesse_min = c.u32()?;
        m.vitesse_max = c.u32()?;
        if version >= 3 {
            m.luminosite_min = c.u32()?;
            m.luminosite_max = c.u32()?;
        }
        m.couleurs_min = c.u32()?;
        m.couleurs_max = c.u32()?;
        m.vitesse = c.u32()?;
        if version >= 3 {
            m.luminosite = c.u32()?;
        }
        m.direction = c.u32()?;
        m.mode_couleur = c.u32()?;
        let n = c.u16()? as usize;
        for _ in 0..n {
            let o = c.octets(4)?;
            m.couleurs.push([o[0], o[1], o[2]]);
        }
        modes.push(m);
    }
    let nb_zones = c.u16()?;
    let mut zones = Vec::new();
    for _ in 0..nb_zones {
        let nom = c.chaine()?;
        let genre = c.i32()?;
        let min = c.u32()?;
        let max = c.u32()?;
        let leds = c.u32()?;
        let lm = c.u16()? as usize;
        let matrice = if lm >= 8 {
            let h = c.u32()?;
            let l = c.u32()?;
            let mut cases = Vec::with_capacity((h * l) as usize);
            for _ in 0..(lm - 8) / 4 {
                cases.push(c.u32()?);
            }
            Some((h, l, cases))
        } else {
            c.sauter(lm)?;
            None
        };
        if version >= 4 {
            let nb = c.u16()?;
            for _ in 0..nb {
                c.chaine()?;
                c.sauter(4 * 3)?;
            }
        }
        if version >= 5 {
            c.sauter(4)?;
        }
        zones.push(Zone { nom, genre, leds, min, max, matrice });
    }
    let leds = c.u16()? as u32;
    Ok(Appareil { index, genre, nom, vendeur, emplacement, zones, leds, modes })
}

/// Paquet complet : en-tête « ORGB » + données.
pub fn paquet(appareil: u32, id: u32, donnees: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(16 + donnees.len());
    p.extend_from_slice(b"ORGB");
    p.extend_from_slice(&appareil.to_le_bytes());
    p.extend_from_slice(&id.to_le_bytes());
    p.extend_from_slice(&(donnees.len() as u32).to_le_bytes());
    p.extend_from_slice(donnees);
    p
}

/// Données d'un paquet UpdateLEDs.
pub fn donnees_leds(couleurs: &[[u8; 3]]) -> Vec<u8> {
    let taille = 4 + 2 + 4 * couleurs.len();
    let mut d = Vec::with_capacity(taille);
    d.extend_from_slice(&(taille as u32).to_le_bytes());
    d.extend_from_slice(&(couleurs.len() as u16).to_le_bytes());
    for c in couleurs {
        d.extend_from_slice(&[c[0], c[1], c[2], 0]);
    }
    d
}

pub struct Client {
    flux: TcpStream,
    pub version: u32,
    /// La liste des appareils a changé côté OpenRGB (à recharger).
    pub liste_changee: bool,
}

impl Client {
    pub fn connecter(hote: &str, port: u16) -> Result<Self, String> {
        let adr = (hote, port).to_socket_addrs().map_err(|e| e.to_string())?
            .next().ok_or("adresse introuvable")?;
        let flux = TcpStream::connect_timeout(&adr, Duration::from_millis(800))
            .map_err(|_| format!("OpenRGB ne répond pas sur {hote}:{port}"))?;
        flux.set_nodelay(true).ok();
        flux.set_read_timeout(Some(Duration::from_secs(3))).ok();
        let mut c = Self { flux, version: 0, liste_changee: false };
        c.envoyer(0, NOM_CLIENT, b"Cryo\0")?;
        c.envoyer(0, DEMANDER_VERSION, &VERSION_CRYO.to_le_bytes())?;
        // Un serveur de protocole 0 ne répond pas à cette demande
        c.flux.set_read_timeout(Some(Duration::from_millis(600))).ok();
        let v = c.attendre(DEMANDER_VERSION).ok()
            .and_then(|d| d.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap())))
            .unwrap_or(0);
        c.flux.set_read_timeout(Some(Duration::from_secs(3))).ok();
        c.version = v.min(VERSION_CRYO);
        log::info!("OpenRGB : protocole {v} (utilisé : {})", c.version);
        Ok(c)
    }

    fn envoyer(&mut self, appareil: u32, id: u32, donnees: &[u8]) -> Result<(), String> {
        self.flux.write_all(&paquet(appareil, id, donnees)).map_err(|e| format!("OpenRGB : {e}"))
    }

    /// Lit un paquet entier : (identifiant, données).
    fn lire_paquet(&mut self) -> Result<(u32, Vec<u8>), String> {
        let mut entete = [0u8; 16];
        self.flux.read_exact(&mut entete).map_err(|e| format!("OpenRGB : {e}"))?;
        if &entete[..4] != b"ORGB" {
            return Err("OpenRGB : réponse inattendue".into());
        }
        let pid = u32::from_le_bytes(entete[8..12].try_into().unwrap());
        let taille = u32::from_le_bytes(entete[12..16].try_into().unwrap()) as usize;
        let mut d = vec![0u8; taille];
        self.flux.read_exact(&mut d).map_err(|e| format!("OpenRGB : {e}"))?;
        if pid == LISTE_MODIFIEE {
            self.liste_changee = true;
        }
        Ok((pid, d))
    }

    /// Lit les paquets jusqu'à celui qui porte `id` (les autres sont notés).
    fn attendre(&mut self, id: u32) -> Result<Vec<u8>, String> {
        loop {
            let (pid, d) = self.lire_paquet()?;
            if pid == id {
                return Ok(d);
            }
        }
    }

    /// Tous les appareils (et leurs zones).
    pub fn appareils(&mut self) -> Result<Vec<Appareil>, String> {
        self.envoyer(0, DEMANDER_NOMBRE, &[])?;
        let d = self.attendre(DEMANDER_NOMBRE)?;
        let n = u32::from_le_bytes(d.get(..4).ok_or("réponse vide")?.try_into().unwrap());
        let mut v = Vec::new();
        for i in 0..n {
            let donnees = if self.version > 0 { self.version.to_le_bytes().to_vec() } else { Vec::new() };
            self.envoyer(i, DEMANDER_APPAREIL, &donnees)?;
            let bloc = self.attendre(DEMANDER_APPAREIL)?;
            match lire_appareil(i, &bloc, self.version) {
                Ok(a) => v.push(a),
                Err(e) => log::warn!("OpenRGB : appareil {i} illisible ({e})"),
            }
        }
        self.liste_changee = false;
        Ok(v)
    }

    /// Passe l'appareil en mode « direct » (couleurs envoyées par Cryo).
    pub fn mode_personnalise(&mut self, appareil: u32) -> Result<(), String> {
        self.envoyer(appareil, MODE_PERSONNALISE, &[])
    }

    /// Change le nombre de LED d'un connecteur ARGB (zone réglable).
    pub fn redimensionner(&mut self, appareil: u32, zone: u32, leds: u32) -> Result<(), String> {
        let mut d = (zone as i32).to_le_bytes().to_vec();
        d.extend_from_slice(&(leds as i32).to_le_bytes());
        self.envoyer(appareil, REDIMENSIONNER, &d)
    }

    /// Met l'appareil dans un de ses modes intégrés ; avec `enregistrer`,
    /// demande en plus à l'appareil de le garder en mémoire (démarrage).
    pub fn changer_mode(&mut self, appareil: u32, index: usize, mode: &Mode, enregistrer: bool) -> Result<(), String> {
        let desc = mode.octets(self.version);
        let mut d = ((4 + 4 + desc.len()) as u32).to_le_bytes().to_vec();
        d.extend_from_slice(&(index as i32).to_le_bytes());
        d.extend_from_slice(&desc);
        self.envoyer(appareil, MAJ_MODE, &d)?;
        if enregistrer {
            self.envoyer(appareil, ENREGISTRER_MODE, &d)?;
        }
        Ok(())
    }

    pub fn couleurs(&mut self, appareil: u32, couleurs: &[[u8; 3]]) -> Result<(), String> {
        self.envoyer(appareil, MAJ_LEDS, &donnees_leds(couleurs))
    }

    /// Lit sans attendre les messages du serveur (liste modifiée…).
    pub fn relever(&mut self) -> Result<(), String> {
        loop {
            self.flux.set_nonblocking(true).ok();
            let mut entete = [0u8; 16];
            let pret = matches!(self.flux.peek(&mut entete), Ok(16));
            let ferme = matches!(self.flux.peek(&mut entete), Ok(0));
            self.flux.set_nonblocking(false).ok();
            if ferme {
                return Err("OpenRGB a fermé la connexion".into());
            }
            if !pret {
                return Ok(());
            }
            self.lire_paquet()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chaine(v: &mut Vec<u8>, s: &str) {
        v.extend_from_slice(&((s.len() + 1) as u16).to_le_bytes());
        v.extend_from_slice(s.as_bytes());
        v.push(0);
    }

    /// Bloc « Device Data » de protocole 4 construit à la main.
    pub fn bloc_exemple() -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&2i32.to_le_bytes()); // carte graphique
        chaine(&mut d, "RX 6600 XT");
        chaine(&mut d, "AMD");
        chaine(&mut d, "desc");
        chaine(&mut d, "1.0");
        chaine(&mut d, "");
        chaine(&mut d, "I2C: 1");
        d.extend_from_slice(&1u16.to_le_bytes()); // 1 mode
        d.extend_from_slice(&0i32.to_le_bytes());
        chaine(&mut d, "Direct");
        d.extend_from_slice(&[0u8; 4 * 12]); // value…color_mode (v3+)
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes()); // 2 zones
        chaine(&mut d, "Logo");
        d.extend_from_slice(&1i32.to_le_bytes());
        d.extend_from_slice(&[3, 0, 0, 0, 3, 0, 0, 0, 3, 0, 0, 0]);
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&0u16.to_le_bytes()); // segments
        chaine(&mut d, "Clavier");
        d.extend_from_slice(&2i32.to_le_bytes());
        d.extend_from_slice(&[4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0]);
        d.extend_from_slice(&(8u16 + 16).to_le_bytes());
        d.extend_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&2u32.to_le_bytes());
        for i in 0..4u32 {
            d.extend_from_slice(&i.to_le_bytes());
        }
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&7u16.to_le_bytes()); // LEDs
        let mut tout = ((d.len() + 4) as u32).to_le_bytes().to_vec();
        tout.extend(d);
        tout
    }

    #[test]
    fn lecture_d_un_appareil() {
        let a = lire_appareil(3, &bloc_exemple(), 4).unwrap();
        assert_eq!((a.index, a.nom.as_str(), a.vendeur.as_str(), a.leds), (3, "RX 6600 XT", "AMD", 7));
        assert_eq!(a.zones.len(), 2);
        assert_eq!(a.zones[1].matrice, Some((2, 2, vec![0, 1, 2, 3])));
        assert_eq!(a.genre_texte(), "Carte graphique");
    }

    #[test]
    fn couleur_fixe_et_mode() {
        let statique = Mode {
            nom: "Static".into(), valeur: 1, drapeaux: MODE_COULEUR_DU_MODE | MODE_LUMINOSITE | MODE_ENREGISTREMENT_MANUEL,
            luminosite_max: 100, couleurs_min: 1, couleurs_max: 1, couleurs: vec![[0, 0, 0]], ..Default::default()
        };
        let a = Appareil {
            index: 0, genre: 0, nom: "MSI".into(), vendeur: String::new(), emplacement: String::new(), zones: vec![], leds: 0,
            modes: vec![Mode { nom: "Direct".into(), drapeaux: MODE_COULEUR_PAR_LED, ..Default::default() }, statique],
        };
        let (i, m, par_led) = mode_fixe(&a, [255, 255, 255]).unwrap();
        assert_eq!((i, m.mode_couleur, m.luminosite, par_led), (1, 2, 100, false));
        assert_eq!(m.couleurs, vec![[255, 255, 255]]);
        // Même ordre d'octets que dans le bloc de l'appareil
        let o = m.octets(4);
        assert_eq!(&o[..9], &[7, 0, b'S', b't', b'a', b't', b'i', b'c', 0]);
        assert_eq!(o.len(), 9 + 4 * 12 + 2 + 4);
        assert_eq!(&o[o.len() - 4..], &[255, 255, 255, 0]);
    }

    #[test]
    fn paquets() {
        let p = paquet(2, MAJ_LEDS, &donnees_leds(&[[255, 0, 10], [1, 2, 3]]));
        assert_eq!(&p[..4], b"ORGB");
        assert_eq!(u32::from_le_bytes(p[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(p[8..12].try_into().unwrap()), 1050);
        assert_eq!(u32::from_le_bytes(p[12..16].try_into().unwrap()), 14);
        assert_eq!(&p[16..30], &[14, 0, 0, 0, 2, 0, 255, 0, 10, 0, 1, 2, 3, 0]);
    }
}
