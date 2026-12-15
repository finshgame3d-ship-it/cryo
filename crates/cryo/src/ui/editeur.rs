//! Logique de l'éditeur de thèmes, indépendante de Slint (testable).
//!
//! L'interface affiche les calques du haut vers le bas (le premier de la
//! liste est dessiné par-dessus) : l'indice « interface » i correspond au
//! calque n-1-i du thème.

use std::path::{Path, PathBuf};
use std::time::Instant;

use cryo_rendu::capteurs::CATALOGUE;
use cryo_rendu::theme::{Alignement, Calque, Contenu, Fond, Police, Seuil, StyleCapteur, StyleTexte};
use cryo_rendu::{Couleur, Moteur, Theme, ValeursCapteurs};

/// Une ligne du panneau Propriétés.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub cle: String,
    pub libelle: String,
    pub genre: &'static str,
    pub valeur: String,
    pub choix: Vec<String>,
    pub indice: i32,
    pub couleur: Couleur,
}

impl Prop {
    fn titre(t: &str) -> Self {
        Prop { cle: String::new(), libelle: t.into(), genre: "titre", valeur: String::new(), choix: vec![], indice: 0, couleur: Couleur::NOIR }
    }
    fn nombre(cle: &str, libelle: &str, v: f32) -> Self {
        Prop { cle: cle.into(), libelle: libelle.into(), genre: "nombre", valeur: nombre(v), choix: vec![], indice: 0, couleur: Couleur::NOIR }
    }
    fn texte(cle: &str, libelle: &str, v: &str) -> Self {
        Prop { cle: cle.into(), libelle: libelle.into(), genre: "texte", valeur: v.into(), choix: vec![], indice: 0, couleur: Couleur::NOIR }
    }
    fn couleur(cle: &str, libelle: &str, c: Couleur) -> Self {
        Prop { cle: cle.into(), libelle: libelle.into(), genre: "couleur", valeur: c.en_hex(), choix: vec![], indice: 0, couleur: c }
    }
    fn choix(cle: &str, libelle: &str, choix: &[&str], courant: usize) -> Self {
        Prop { cle: cle.into(), libelle: libelle.into(), genre: "choix", valeur: choix.get(courant).unwrap_or(&"").to_string(),
               choix: choix.iter().map(|s| s.to_string()).collect(), indice: courant as i32, couleur: Couleur::NOIR }
    }
    fn fichier(cle: &str, libelle: &str, v: &str) -> Self {
        Prop { cle: cle.into(), libelle: libelle.into(), genre: "fichier", valeur: v.into(), choix: vec![], indice: 0, couleur: Couleur::NOIR }
    }
}

fn nombre(v: f32) -> String {
    if (v - v.round()).abs() < 0.005 { format!("{}", v.round() as i64) } else { format!("{v:.1}") }
}

fn lire_nombre(s: &str) -> Option<f32> {
    s.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}

const ALIGNEMENTS: &[&str] = &["Gauche", "Centre", "Droite"];
const POLICES: &[&str] = &["Normale", "Grasse", "Mono", "Pixel"];
const STYLES: &[&str] = &["Texte", "Anneau", "Barre", "Colonne"];
const FONDS: &[&str] = &["Couleur", "Dégradé", "Image", "Animation (GIF ou vidéo)", "Couleurs de la pochette"];
const STYLES_POCHETTE: &[&str] = &["Dégradé de sa couleur", "Pochette floutée"];
const SOURCES_POCHETTE: &[&str] = &["Musique", "Vidéo"];
const FORMES: &[&str] = &["Paysage 320 × 240", "Portrait 240 × 320"];
pub const FORMATS_HEURE: &[(&str, &str)] = &[
    ("HH:mm", "14:30"), ("HH:mm:ss", "14:30:05"), ("H:mm", "9:05"), ("dddd d MMMM", "samedi 12 décembre"),
    ("ddd d MMMM", "sam. 12 décembre"), ("d MMMM yyyy", "12 décembre 2026"), ("dd/MM/yyyy", "12/12/2026"),
    ("dddd", "samedi"),
];

fn alignement_indice(a: Alignement) -> usize {
    match a { Alignement::Gauche => 0, Alignement::Centre => 1, Alignement::Droite => 2 }
}

/// Valeurs de démonstration pour les capteurs absents (l'éditeur montre
/// ainsi à quoi ressemble une jauge même sans l'auxiliaire).
pub fn valeurs_demo() -> ValeursCapteurs {
    let mut v = ValeursCapteurs::default();
    for (id, val) in [("cpu.charge", 18.0), ("cpu.temperature", 46.0), ("cpu.frequence", 4200.0), ("cpu.puissance", 32.0),
                      ("gpu.charge", 9.0), ("gpu.temperature", 38.0), ("gpu.point_chaud", 45.0), ("gpu.frequence", 1800.0),
                      ("gpu.ventilateur", 0.0), ("gpu.puissance", 12.0), ("ram.pourcentage", 41.0), ("ram.utilisee_go", 12.9),
                      ("ram.totale_go", 31.3), ("pompe", 2600.0), ("ventilateur.1", 1100.0), ("ventilateur.2", 900.0),
                      ("ventilateur.3", 950.0), ("carte_mere.temperature", 31.0), ("carte_mere.vrm", 40.0), ("carte_mere.chipset", 44.0)] {
        v = v.avec(id, val);
    }
    // Cœurs : une forme de spectre pour voir les colonnes
    for k in 1..=32 {
        let x = k as f32;
        v = v.avec(&format!("cpu.coeur.{k}"), (35.0 + 30.0 * (x * 0.9).sin() + 15.0 * (x * 2.3).cos()).clamp(4.0, 98.0));
    }
    v
}

/// Nom lisible d'un capteur à partir de son identifiant.
pub fn nom_capteur(id: &str) -> String {
    if let Some((_, nom, _)) = CATALOGUE.iter().find(|(i, _, _)| *i == id) {
        return nom.to_string();
    }
    if let Some(n) = id.strip_prefix("cpu.coeur.") {
        return format!("Charge cœur {n}");
    }
    if let Some(reste) = id.strip_prefix("ventilateur.") {
        let mut s = reste.replace('_', " ");
        if let Some(c) = s.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        return format!("Ventilateur {s}");
    }
    id.to_string()
}

pub fn unite_capteur(id: &str) -> &'static str {
    if let Some((_, _, u)) = CATALOGUE.iter().find(|(i, _, _)| *i == id) {
        return u;
    }
    if id.starts_with("cpu.coeur.") {
        return "%";
    }
    if id.starts_with("ventilateur.") || id.contains("pompe") { "tr/min" } else { "" }
}

pub fn nom_calque(c: &Calque) -> String {
    if !c.nom.is_empty() {
        return c.nom.clone();
    }
    match &c.contenu {
        Contenu::Image { fichier, .. } => format!("Image · {fichier}"),
        Contenu::Animation { .. } => "GIF / vidéo".into(),
        Contenu::Pochette { source, .. } if source.starts_with("video") => "Miniature de la vidéo".into(),
        Contenu::Pochette { .. } => "Pochette de l'album".into(),
        Contenu::Vocal { .. } => "Vocal Discord".into(),
        Contenu::Rectangle { .. } => "Panneau".into(),
        Contenu::Texte { texte, .. } => format!("Texte · {}", texte.lines().next().unwrap_or("")),
        Contenu::Horloge { format, .. } => if format.contains('H') { "Heure".into() } else { "Date".into() },
        Contenu::Capteur { capteur, rendu, .. } => {
            let style = match rendu { StyleCapteur::Texte => "Valeur", StyleCapteur::Anneau { .. } => "Anneau", StyleCapteur::Barre { .. } => "Barre", StyleCapteur::Colonne { .. } => "Colonne" };
            format!("{style} · {}", nom_capteur(capteur))
        }
    }
}

pub fn icone_calque(c: &Calque) -> &'static str {
    match &c.contenu {
        Contenu::Image { .. } | Contenu::Animation { .. } | Contenu::Pochette { .. } => "image",
        Contenu::Vocal { .. } => "capteur",
        Contenu::Rectangle { .. } => "panneau",
        Contenu::Texte { .. } => "texte",
        Contenu::Horloge { .. } => "horloge",
        Contenu::Capteur { rendu: StyleCapteur::Anneau { .. }, .. } => "anneau",
        Contenu::Capteur { rendu: StyleCapteur::Barre { .. } | StyleCapteur::Colonne { .. }, .. } => "barre",
        Contenu::Capteur { .. } => "capteur",
    }
}

/// Signature des ressources du thème : si elle change, le moteur doit
/// recharger les fichiers (fond, images redimensionnées).
fn signature(t: &Theme) -> String {
    let mut s = format!("{}x{}|{:?}|", t.largeur, t.hauteur, t.fond);
    for c in &t.calques {
        match &c.contenu {
            Contenu::Image { fichier, largeur, hauteur } => s += &format!("I{fichier}:{largeur:?}:{hauteur:?}|"),
            Contenu::Animation { fichier, .. } => s += &format!("A{fichier}|"),
            _ => s += "-|",
        }
    }
    s
}

fn libelle_vide(c: &Calque) -> bool {
    matches!(&c.contenu, Contenu::Capteur { libelle, .. } if libelle.is_empty())
}

/// Marge laissée par l'alignement sur les bords de l'écran (pixels).
pub const MARGE: f32 = 8.0;
/// Distance d'attraction de l'aimantation (pixels de l'écran).
pub const SEUIL_AIMANT: f32 = 4.0;

/// Cherche la cible la plus proche d'un des points (bord gauche, centre, bord
/// droit) ; renvoie le décalage à appliquer et la position du repère.
/// Le calque agrandi de `k` autour du point (ax, ay) : position et toutes
/// ses tailles. `taille_image` : taille affichée d'une image sans taille fixée.
fn mettre_a_l_echelle(c: &Calque, k: f32, ax: f32, ay: f32, taille_image: Option<(f32, f32)>) -> Calque {
    let arrondi = |v: f32| (v * 2.0).round() / 2.0;
    let mut c = c.clone();
    c.x = arrondi(ax + (c.x - ax) * k);
    c.y = arrondi(ay + (c.y - ay) * k);
    let taille = |t: &mut f32| *t = arrondi((*t * k).clamp(4.0, 300.0));
    match &mut c.contenu {
        Contenu::Texte { style, .. } | Contenu::Horloge { style, .. } => taille(&mut style.taille),
        Contenu::Rectangle { largeur, hauteur, rayon, .. } => {
            *largeur = arrondi((*largeur * k).max(1.0));
            *hauteur = arrondi((*hauteur * k).max(1.0));
            *rayon = arrondi(*rayon * k);
        }
        Contenu::Image { largeur, hauteur, .. } => {
            if let Some((l, h)) = taille_image {
                *largeur = Some((l * k).round().max(2.0));
                *hauteur = Some((h * k).round().max(2.0));
            }
        }
        Contenu::Animation { largeur, hauteur, .. } => {
            *largeur = (*largeur * k).round().max(4.0);
            *hauteur = (*hauteur * k).round().max(4.0);
        }
        Contenu::Pochette { largeur, hauteur, rayon, .. } => {
            *largeur = (*largeur * k).round().max(4.0);
            *hauteur = (*hauteur * k).round().max(4.0);
            *rayon = arrondi(*rayon * k);
        }
        Contenu::Vocal { taille: t, espacement, texte, largeur_ligne, .. } => {
            *t = arrondi((*t * k).max(8.0));
            *espacement = arrondi(*espacement * k);
            *largeur_ligne = arrondi(*largeur_ligne * k);
            taille(&mut texte.taille);
        }
        Contenu::Capteur { rendu, texte, .. } => {
            taille(&mut texte.taille);
            match rendu {
                StyleCapteur::Anneau { rayon, epaisseur } => {
                    *rayon = arrondi((*rayon * k).max(3.0));
                    *epaisseur = arrondi((*epaisseur * k).max(1.0));
                }
                StyleCapteur::Barre { largeur, hauteur } | StyleCapteur::Colonne { largeur, hauteur } => {
                    *largeur = arrondi((*largeur * k).max(1.0));
                    *hauteur = arrondi((*hauteur * k).max(1.0));
                }
                StyleCapteur::Texte => {}
            }
        }
    }
    c
}

fn aimanter(points: &[f32], cibles: &[f32]) -> Option<(f32, f32)> {
    let mut meilleur: Option<(f32, f32)> = None;
    for p in points {
        for c in cibles {
            let d = c - p;
            if d.abs() <= SEUIL_AIMANT && meilleur.map(|(m, _)| d.abs() < m.abs()).unwrap_or(true) {
                meilleur = Some((d, *c));
            }
        }
    }
    meilleur
}

/// Position x d'un texte pour que son cadre commence en `gauche` avec la largeur `l`.
fn ancrer(a: Alignement, gauche: f32, l: f32) -> f32 {
    match a {
        Alignement::Gauche => gauche,
        Alignement::Centre => gauche + l / 2.0,
        Alignement::Droite => gauche + l,
    }
}

pub struct Editeur {
    pub dossier: String,
    pub chemin: PathBuf,
    pub theme: Theme,
    /// Indice dans `theme.calques` ; None = le fond. C'est le calque
    /// « principal » de la sélection (celui dont on voit les propriétés).
    pub selection: Option<usize>,
    /// Autres calques sélectionnés (Ctrl + clic, ou membres du même groupe).
    pub autres: Vec<usize>,
    /// Positions au moment de l'appui, pour déplacer toute la sélection.
    origines: Vec<(usize, f32, f32)>,
    pub modifie: bool,
    historique: Vec<Theme>,
    futur: Vec<Theme>,
    derniere_cle: String,
    dernier_instant: Instant,
    moteur: Option<Moteur>,
    signature: String,
    /// Position du calque au moment de l'appui (glisser)
    appui: Option<(f32, f32)>,
    glisse: bool,
    /// Aimantation au centre / aux bords de l'écran et aux autres calques
    pub aimant: bool,
    /// Repères affichés pendant un déplacement : (vertical, position)
    pub guides: Vec<(bool, f32)>,
    /// Redimensionnement en cours : coin saisi, calque et cadre d'origine
    redim: Option<(i32, Calque, (f32, f32, f32, f32))>,
    /// Redimensionnement d'une sélection multiple : coin, calques d'origine, cadre
    redim_groupe: Option<(i32, Vec<(usize, Calque)>, (f32, f32, f32, f32))>,
    /// Cadre de sélection à la souris : point de départ, et sélection de départ (Ctrl)
    lasso: Option<((f32, f32), Vec<usize>)>,
    /// Cadre de sélection affiché (x, y, l, h)
    pub cadre_lasso: Option<(f32, f32, f32, f32)>,
    /// Capteurs proposés dans la liste (catalogue + ceux trouvés sur ce PC)
    pub capteurs_connus: Vec<String>,
    pub avertissements: Vec<String>,
}

impl Editeur {
    pub fn ouvrir(dossier_themes: &Path, dossier: &str) -> Result<Self, String> {
        let chemin = dossier_themes.join(dossier).join("theme.json");
        let theme = Theme::charger(&chemin).map_err(|e| e.to_string())?;
        Ok(Self {
            dossier: dossier.to_string(), chemin, theme, selection: None, autres: vec![], origines: vec![], modifie: false,
            historique: vec![], futur: vec![], derniere_cle: String::new(), dernier_instant: Instant::now(),
            moteur: None, signature: String::new(), appui: None, glisse: false,
            aimant: true, guides: vec![], redim: None, redim_groupe: None, lasso: None, cadre_lasso: None,
            capteurs_connus: CATALOGUE.iter().map(|(i, _, _)| i.to_string()).collect(),
            avertissements: vec![],
        })
    }

    pub fn dossier_theme(&self) -> PathBuf {
        self.chemin.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    pub fn peut_annuler(&self) -> bool {
        !self.historique.is_empty()
    }

    pub fn peut_retablir(&self) -> bool {
        !self.futur.is_empty()
    }

    /// Mémorise l'état avant une modification (les modifications rapprochées
    /// d'une même propriété, ex. une saisie au clavier, n'en font qu'une).
    fn instantane(&mut self, cle: &str) {
        if self.derniere_cle != cle || self.dernier_instant.elapsed().as_millis() > 1200 {
            self.historique.push(self.theme.clone());
            if self.historique.len() > 100 {
                self.historique.remove(0);
            }
            self.futur.clear();
        }
        self.derniere_cle = cle.to_string();
        self.dernier_instant = Instant::now();
        self.modifie = true;
    }

    pub fn annuler(&mut self) -> bool {
        let Some(t) = self.historique.pop() else { return false };
        self.futur.push(std::mem::replace(&mut self.theme, t));
        self.apres_structure();
        true
    }

    pub fn retablir(&mut self) -> bool {
        let Some(t) = self.futur.pop() else { return false };
        self.historique.push(std::mem::replace(&mut self.theme, t));
        self.apres_structure();
        true
    }

    fn apres_structure(&mut self) {
        self.modifie = true;
        self.derniere_cle.clear();
        self.autres.clear();
        if let Some(i) = self.selection {
            if i >= self.theme.calques.len() {
                self.selection = self.theme.calques.len().checked_sub(1);
            }
        }
    }

    pub fn enregistrer(&mut self) -> Result<(), String> {
        self.theme.verifier().map_err(|e| e.to_string())?;
        self.theme.enregistrer(&self.chemin).map_err(|e| e.to_string())?;
        self.modifie = false;
        Ok(())
    }

    pub fn renommer(&mut self, nom: &str) {
        if self.theme.nom != nom {
            self.instantane("nom-theme");
            self.theme.nom = nom.to_string();
        }
    }

    // ---- Indices interface <-> thème ----
    pub fn vers_theme(&self, i_ui: i32) -> Option<usize> {
        let n = self.theme.calques.len();
        (i_ui >= 0 && (i_ui as usize) < n).then(|| n - 1 - i_ui as usize)
    }

    pub fn vers_ui(&self, i: Option<usize>) -> i32 {
        match i {
            Some(i) if i < self.theme.calques.len() => (self.theme.calques.len() - 1 - i) as i32,
            _ => -1,
        }
    }

    /// Tous les calques sélectionnés (principal compris), triés.
    pub fn selectionnes(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.selection.into_iter().chain(self.autres.iter().copied())
            .filter(|i| *i < self.theme.calques.len()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Sélectionne le calque `i` (None = le fond). Avec `ajouter` (Ctrl), il
    /// s'ajoute à la sélection ou en sort. Sinon tout son groupe est pris.
    pub fn selectionner(&mut self, i: Option<usize>, ajouter: bool) {
        match (ajouter, i, self.selection) {
            (true, Some(i), Some(p)) => {
                let groupe = self.membres_groupe(i);
                if i == p || self.autres.contains(&i) {
                    // Retirer (avec son groupe)
                    self.autres.retain(|j| !groupe.contains(j));
                    if groupe.contains(&p) {
                        self.selection = self.autres.pop();
                    }
                } else {
                    for j in groupe {
                        if j != p && !self.autres.contains(&j) {
                            self.autres.push(j);
                        }
                    }
                }
            }
            _ => {
                self.selection = i;
                self.autres = i.map(|i| self.membres_groupe(i).into_iter().filter(|j| *j != i).collect()).unwrap_or_default();
            }
        }
    }

    /// Le calque `i` et les autres membres de son groupe.
    fn membres_groupe(&self, i: usize) -> Vec<usize> {
        let g = self.theme.calques.get(i).map(|c| c.groupe).unwrap_or(0);
        if g == 0 {
            return vec![i];
        }
        (0..self.theme.calques.len()).filter(|j| self.theme.calques[*j].groupe == g).collect()
    }

    pub fn choisir_ui(&mut self, i_ui: i32, ajouter: bool) {
        let i = self.vers_theme(i_ui);
        self.selectionner(i, ajouter && i.is_some());
    }

    /// Sélectionne le calque au-dessus (sens > 0) ou en dessous dans la liste.
    /// Depuis le fond, on part du calque du haut ou du bas.
    pub fn calque_voisin(&mut self, sens: i32) -> bool {
        let n = self.theme.calques.len() as i32;
        if n == 0 {
            return false;
        }
        let i = match self.selection {
            Some(i) => (i as i32 + sens.signum()).clamp(0, n - 1),
            None => if sens > 0 { 0 } else { n - 1 },
        };
        self.selection = Some(i as usize);
        self.autres.clear();
        true
    }

    pub fn est_selectionne(&self, i: usize) -> bool {
        self.selection == Some(i) || self.autres.contains(&i)
    }

    /// Regroupe les calques sélectionnés : ils se sélectionneront et se
    /// déplaceront ensemble.
    pub fn grouper(&mut self) -> bool {
        let sel = self.selectionnes();
        if sel.len() < 2 {
            return false;
        }
        self.instantane("grouper");
        self.derniere_cle.clear();
        let g = self.theme.calques.iter().map(|c| c.groupe).max().unwrap_or(0) + 1;
        for i in sel {
            self.theme.calques[i].groupe = g;
        }
        true
    }

    pub fn degrouper(&mut self) -> bool {
        let sel = self.selectionnes();
        if !sel.iter().any(|i| self.theme.calques[*i].groupe != 0) {
            return false;
        }
        self.instantane("degrouper");
        self.derniere_cle.clear();
        for i in sel {
            self.theme.calques[i].groupe = 0;
        }
        true
    }

    /// Vrai si tous les calques sélectionnés forment un seul groupe.
    pub fn selection_groupee(&self) -> bool {
        let sel = self.selectionnes();
        sel.len() > 1 && self.theme.calques[sel[0]].groupe != 0
            && sel.iter().all(|i| self.theme.calques[*i].groupe == self.theme.calques[sel[0]].groupe)
    }

    pub fn basculer_visible_ui(&mut self, i_ui: i32) {
        if let Some(i) = self.vers_theme(i_ui) {
            self.instantane("visible");
            self.derniere_cle.clear();
            self.theme.calques[i].visible = !self.theme.calques[i].visible;
        }
    }

    /// Monter = vers le haut de la liste = dessiné plus tard.
    pub fn monter(&mut self) {
        if let Some(i) = self.selection {
            if i + 1 < self.theme.calques.len() {
                self.instantane("ordre");
                self.derniere_cle.clear();
                self.theme.calques.swap(i, i + 1);
                self.selection = Some(i + 1);
            }
        }
    }

    pub fn descendre(&mut self) {
        if let Some(i) = self.selection {
            if i > 0 {
                self.instantane("ordre");
                self.derniere_cle.clear();
                self.theme.calques.swap(i, i - 1);
                self.selection = Some(i - 1);
            }
        }
    }

    pub fn supprimer(&mut self) {
        let sel = self.selectionnes();
        if sel.is_empty() {
            return;
        }
        self.instantane("supprimer");
        self.derniere_cle.clear();
        for i in sel.iter().rev() {
            self.theme.calques.remove(*i);
        }
        self.autres.clear();
        let premier = sel[0];
        self.selection = if self.theme.calques.is_empty() { None } else { Some(premier.saturating_sub(1).min(self.theme.calques.len() - 1)) };
    }

    pub fn dupliquer(&mut self) {
        let sel = self.selectionnes();
        if sel.is_empty() {
            return;
        }
        self.instantane("dupliquer");
        self.derniere_cle.clear();
        // Les copies d'un groupe forment un nouveau groupe
        let groupe_neuf = self.theme.calques.iter().map(|c| c.groupe).max().unwrap_or(0) + 1;
        let groupee = sel.len() > 1;
        let mut nouveaux = Vec::new();
        for i in &sel {
            let mut c = self.theme.calques[*i].clone();
            c.x += 8.0;
            c.y += 8.0;
            c.groupe = if groupee && c.groupe != 0 { groupe_neuf } else { 0 };
            self.theme.calques.push(c);
            nouveaux.push(self.theme.calques.len() - 1);
        }
        self.selection = nouveaux.first().copied();
        self.autres = nouveaux.into_iter().skip(1).collect();
    }

    fn centre(&self) -> (f32, f32) {
        (self.theme.largeur as f32 / 2.0, self.theme.hauteur as f32 / 2.0)
    }

    /// Ajoute un widget prédéfini, au centre, et le sélectionne.
    pub fn ajouter(&mut self, genre: &str) -> bool {
        let (cx, cy) = self.centre();
        let blanc = Couleur::BLANC;
        let gris = Couleur::rgb(0xc8, 0xd2, 0xe0);
        let accent = Couleur::rgb(0x7f, 0xd8, 0xff);
        let style = |taille: f32, couleur: Couleur, alignement: Alignement| StyleTexte { taille, couleur, police: Police::Grasse, alignement };
        let capteur = |id: &str, rendu: StyleCapteur, suffixe: &str, libelle: &str, taille: f32, min: f32, max: f32| Contenu::Capteur {
            capteur: id.into(), rendu, min, max, decimales: 0, suffixe: suffixe.into(), libelle: libelle.into(),
            couleur: accent, couleur_piste: Couleur::rgba(255, 255, 255, 40),
            seuils: if id.contains("temperature") {
                vec![Seuil { a_partir_de: 70.0, couleur: Couleur::rgb(0xff, 0xb4, 0x54) },
                     Seuil { a_partir_de: 85.0, couleur: Couleur::rgb(0xff, 0x6b, 0x6b) }]
            } else { vec![] },
            texte: style(taille, blanc, Alignement::Centre),
        };
        let (x, y, contenu) = match genre {
            "heure" => (cx, cy - 24.0, Contenu::Horloge { format: "HH:mm".into(), style: style(48.0, blanc, Alignement::Centre) }),
            "date" => (cx, cy + 30.0, Contenu::Horloge { format: "ddd d MMMM".into(), style: style(16.0, gris, Alignement::Centre) }),
            "anneau" => (cx, cy, capteur("cpu.temperature", StyleCapteur::Anneau { rayon: 50.0, epaisseur: 10.0 }, "°", "CPU", 34.0, 20.0, 100.0)),
            "barre" => (cx - 75.0, cy + 10.0, {
                let mut c = capteur("ram.pourcentage", StyleCapteur::Barre { largeur: 150.0, hauteur: 10.0 }, " %", "RAM", 14.0, 0.0, 100.0);
                if let Contenu::Capteur { texte, .. } = &mut c { texte.alignement = Alignement::Gauche; texte.couleur = gris; }
                c
            }),
            "valeur" => (cx, cy - 14.0, capteur("gpu.temperature", StyleCapteur::Texte, "°", "", 28.0, 0.0, 100.0)),
            "texte" => (cx, cy - 12.0, Contenu::Texte { texte: "Texte".into(), style: style(22.0, blanc, Alignement::Centre) }),
            // Couleur pleine : l'opacité du calque fait tout (100 % = noir plein, 0 % = invisible)
            "panneau" => (cx - 70.0, cy - 45.0, Contenu::Rectangle { largeur: 140.0, hauteur: 90.0, couleur: Couleur::NOIR, rayon: 8.0,
                contour: 1.0, couleur_contour: Couleur::rgba(0xdc, 0xe6, 0xf8, 0x60) }),
            "colonne" => (cx - 6.0, cy - 40.0, capteur("cpu.charge", StyleCapteur::Colonne { largeur: 12.0, hauteur: 80.0 }, " %", "", 12.0, 0.0, 100.0)),
            "pixel" => (cx, cy - 30.0, Contenu::Horloge { format: "HH:mm".into(),
                style: StyleTexte { taille: 60.0, couleur: Couleur::rgb(0xdc, 0xe6, 0xf8), police: Police::Pixel, alignement: Alignement::Centre } }),
            "terminal" => (16.0, 16.0, Contenu::Texte {
                texte: "cpu  → {cpu.charge}% · {cpu.temperature}°\ngpu  → {gpu.charge}% · {gpu.temperature}°\nram  → {ram.utilisee_go:1} / {ram.totale_go:0} Go\nheure → {heure:HH:mm}".into(),
                style: StyleTexte { taille: 14.0, couleur: Couleur::rgb(0xdc, 0xe6, 0xf8), police: Police::Mono, alignement: Alignement::Gauche } }),
            "coeurs" => return self.ajouter_coeurs(),
            "musique" => return self.ajouter_media("musique"),
            "vocal" => (cx - 130.0, cy - 50.0, Contenu::Vocal {
                taille: 48.0, colonnes: 4, max: 8, espacement: 20.0, couleur_parole: Couleur::rgb(0x23, 0xa5, 0x5a), noms: true, liste: false, largeur_ligne: 140.0,
                texte: StyleTexte { taille: 11.0, couleur: Couleur::rgb(0xdb, 0xde, 0xe1), police: Police::Normale, alignement: Alignement::Centre } }),
            "video" => return self.ajouter_media("video"),
            _ => return false,
        };
        let opacite = if genre == "panneau" { 0.6 } else { 1.0 };
        self.inserer(Calque { nom: String::new(), visible: true, x, y, opacite, groupe: 0, contenu });
        true
    }

    /// Ajoute une colonne par cœur du processeur, côte à côte (façon spectre audio).
    fn ajouter_coeurs(&mut self) -> bool {
        let mut ids: Vec<String> = self.capteurs_connus.iter().filter(|i| i.starts_with("cpu.coeur.")).cloned().collect();
        ids.sort_by_key(|i| i[10..].parse::<u32>().unwrap_or(0));
        if ids.is_empty() {
            ids = (1..=12).map(|n| format!("cpu.coeur.{n}")).collect();
        }
        let n = ids.len() as f32;
        let (l, h) = (self.theme.largeur as f32, self.theme.hauteur as f32);
        let pas = ((l - 2.0 * MARGE) / n).floor();
        let largeur = (pas * 0.7).max(2.0).round();
        let x0 = ((l - pas * n) / 2.0 + (pas - largeur) / 2.0).round();
        self.instantane("ajouter");
        self.derniere_cle.clear();
        let groupe = self.theme.calques.iter().map(|c| c.groupe).max().unwrap_or(0) + 1;
        let debut = self.theme.calques.len();
        for (k, id) in ids.iter().enumerate() {
            // Dégradé cyan → lavande d'une colonne à l'autre
            let t = k as f32 / (n - 1.0).max(1.0);
            let melange = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
            let couleur = Couleur::rgb(melange(0x8f, 0xb4), melange(0xe0, 0xb2), melange(0xe6, 0xf6));
            self.theme.calques.push(Calque {
                nom: format!("Cœur {}", k + 1), visible: true, x: x0 + k as f32 * pas, y: h * 0.35, opacite: 1.0, groupe,
                contenu: Contenu::Capteur {
                    capteur: id.clone(), rendu: StyleCapteur::Colonne { largeur, hauteur: (h * 0.6).round() }, min: 0.0, max: 100.0,
                    decimales: 0, suffixe: String::new(), libelle: String::new(), couleur, couleur_piste: Couleur::rgba(255, 255, 255, 18),
                    seuils: vec![], texte: StyleTexte { taille: 10.0, couleur: Couleur::BLANC, police: Police::Mono, alignement: Alignement::Centre },
                },
            });
        }
        // Les colonnes forment un groupe : on les déplace d'un bloc
        self.selection = Some(debut);
        self.autres = (debut + 1..self.theme.calques.len()).collect();
        true
    }

    /// Musique ou vidéo en cours : titre, artiste (ou chaîne) et barre
    /// d'avancement, groupés. `p` : « musique » ou « video ».
    fn ajouter_media(&mut self, p: &str) -> bool {
        let (vert, nom) = if p == "video" { (Couleur::rgb(0xff, 0x33, 0x33), "Vidéo") } else { (Couleur::rgb(0x1e, 0xd7, 0x60), "Musique") };
        let second = if p == "video" { "chaine" } else { "artiste" };
        let (cx, cy) = self.centre();
        // Pochette (ou miniature 16:9) à gauche, textes à droite
        let (pl, ph) = if p == "video" { (96.0, 54.0) } else { (64.0, 64.0) };
        let x0 = (cx - 150.0).round();
        let y = (cy - 32.0).round();
        let x = x0 + pl + 12.0;
        let groupe = self.theme.calques.iter().map(|c| c.groupe).max().unwrap_or(0) + 1;
        let style = |taille: f32, couleur: Couleur, police: Police| StyleTexte { taille, couleur, police, alignement: Alignement::Gauche };
        let calque = |nom: &str, x: f32, y: f32, contenu: Contenu| Calque { nom: nom.into(), visible: true, x, y, opacite: 1.0, groupe, contenu };
        self.instantane("ajouter");
        self.derniere_cle.clear();
        let debut = self.theme.calques.len();
        self.theme.calques.push(calque(&format!("{nom} · pochette"), x0, y, Contenu::Pochette {
            source: format!("{p}.pochette"), largeur: pl, hauteur: ph, rayon: 6.0 }));
        self.theme.calques.push(calque(&format!("{nom} · titre"), x, y, Contenu::Texte {
            texte: format!("{{{p}.titre:18}}"), style: style(18.0, Couleur::BLANC, Police::Grasse) }));
        self.theme.calques.push(calque(&format!("{nom} · {second}"), x, y + 24.0, Contenu::Texte {
            texte: format!("{{{p}.{second}:22}}"), style: style(14.0, Couleur::rgb(0xb4, 0xc2, 0xd8), Police::Normale) }));
        self.theme.calques.push(calque(&format!("{nom} · avancement"), x, y + 54.0, Contenu::Capteur {
            capteur: format!("{p}.progression"), rendu: StyleCapteur::Barre { largeur: 300.0 - pl - 12.0, hauteur: 6.0 },
            min: 0.0, max: 100.0, decimales: 0, suffixe: String::new(), libelle: String::new(),
            couleur: vert, couleur_piste: Couleur::rgba(255, 255, 255, 40), seuils: vec![],
            texte: style(1.0, Couleur::rgba(0, 0, 0, 0), Police::Normale) }));
        self.selection = Some(debut);
        self.autres = (debut + 1..self.theme.calques.len()).collect();
        true
    }

    /// Copie une image dans le dossier du thème et l'ajoute en calque.
    pub fn ajouter_image(&mut self, source: &Path) -> Result<(), String> {
        let nom = self.copier_dans_theme(source)?;
        let (l, h) = image::image_dimensions(self.dossier_theme().join(&nom)).map_err(|e| e.to_string())?;
        // Réduite si elle dépasse l'écran
        let echelle = (self.theme.largeur as f32 / l as f32).min(self.theme.hauteur as f32 / h as f32).min(1.0);
        let (lc, hc) = ((l as f32 * echelle).round(), (h as f32 * echelle).round());
        let (cx, cy) = self.centre();
        self.inserer(Calque {
            nom: String::new(), visible: true, x: (cx - lc / 2.0).round(), y: (cy - hc / 2.0).round(), opacite: 1.0, groupe: 0,
            contenu: Contenu::Image { fichier: nom, largeur: (echelle < 1.0).then_some(lc), hauteur: (echelle < 1.0).then_some(hc) },
        });
        Ok(())
    }

    /// Copie un fichier dans le dossier du thème (sans écraser) ; renvoie son nom.
    pub fn copier_dans_theme(&self, source: &Path) -> Result<String, String> {
        let dossier = self.dossier_theme();
        let base = source.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
        let ext = source.extension().and_then(|s| s.to_str()).unwrap_or("png").to_lowercase();
        if source.parent() == Some(dossier.as_path()) {
            return Ok(source.file_name().unwrap().to_string_lossy().into_owned());
        }
        let mut nom = format!("{base}.{ext}");
        let mut n = 2;
        while dossier.join(&nom).exists() {
            nom = format!("{base}-{n}.{ext}");
            n += 1;
        }
        std::fs::copy(source, dossier.join(&nom)).map_err(|e| e.to_string())?;
        Ok(nom)
    }

    fn inserer(&mut self, c: Calque) {
        self.instantane("ajouter");
        self.derniere_cle.clear();
        self.theme.calques.push(c);
        self.selection = Some(self.theme.calques.len() - 1);
        self.autres.clear();
    }

    /// Change le fond (après import d'une image ou d'une animation).
    pub fn definir_fond(&mut self, fond: Fond) {
        self.instantane("fond");
        self.derniere_cle.clear();
        self.theme.fond = fond;
        self.selection = None;
    }

    // ---- Glisser sur le canevas ----

    /// Appui à (x, y) en pixels de l'écran : sélectionne le calque visible le
    /// plus haut sous le pointeur (le fond si aucun).
    pub fn appuyer(&mut self, x: f32, y: f32, ajouter: bool) {
        let dedans = |b: (f32, f32, f32, f32), m: f32| x >= b.0 - m && x <= b.0 + b.2 + m && y >= b.1 - m && y <= b.1 + b.3 + m;
        let touche = (0..self.theme.calques.len()).rev().find(|&i| {
            self.theme.calques[i].visible && self.boite(i).map(|b| dedans(b, 3.0)).unwrap_or(false)
        });
        self.lasso = None;
        self.cadre_lasso = None;
        if touche.is_none() {
            // Appui dans le vide : cadre de sélection (comme l'Explorateur)
            let base = if ajouter { self.selectionnes() } else { vec![] };
            if !ajouter {
                self.selectionner(None, false);
            }
            self.lasso = Some(((x, y), base));
            self.origines.clear();
            self.appui = None;
            self.glisse = false;
            return;
        }
        if ajouter {
            self.selectionner(touche, true);
        } else {
            // Appui dans la sélection actuelle : on la garde (pour la déplacer en entier)
            let dans_selection = self.selectionnes().into_iter().any(|i| self.boite(i).map(|b| dedans(b, 0.0)).unwrap_or(false));
            if !dans_selection {
                self.selectionner(touche, false);
            }
        }
        self.origines = self.selectionnes().into_iter().map(|i| (i, self.theme.calques[i].x, self.theme.calques[i].y)).collect();
        self.appui = self.selection.map(|i| (self.theme.calques[i].x, self.theme.calques[i].y));
        self.glisse = false;
    }

    /// Cadre englobant toute la sélection.
    pub fn boite_selection(&self) -> Option<(f32, f32, f32, f32)> {
        let boites: Vec<_> = self.selectionnes().into_iter().filter_map(|i| self.boite(i)).collect();
        if boites.is_empty() {
            return None;
        }
        let x0 = boites.iter().map(|b| b.0).fold(f32::MAX, f32::min);
        let y0 = boites.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        let x1 = boites.iter().map(|b| b.0 + b.2).fold(f32::MIN, f32::max);
        let y1 = boites.iter().map(|b| b.1 + b.3).fold(f32::MIN, f32::max);
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    pub fn glisser(&mut self, dx: f32, dy: f32) -> bool {
        if let Some(((x0, y0), base)) = self.lasso.clone() {
            // Cadre de sélection : tous les calques visibles qu'il touche
            let (x1, y1) = (x0 + dx, y0 + dy);
            let cadre = (x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            self.cadre_lasso = Some(cadre);
            let mut choisis = base;
            for i in 0..self.theme.calques.len() {
                if !self.theme.calques[i].visible || choisis.contains(&i) {
                    continue;
                }
                if let Some(b) = self.boite(i) {
                    if b.0 < cadre.0 + cadre.2 && b.0 + b.2 > cadre.0 && b.1 < cadre.1 + cadre.3 && b.1 + b.3 > cadre.1 {
                        choisis.push(i);
                    }
                }
            }
            choisis.sort_unstable();
            self.selection = choisis.first().copied();
            self.autres = choisis.into_iter().skip(1).collect();
            return true;
        }
        if self.origines.is_empty() || self.appui.is_none() {
            return false;
        }
        if !self.glisse {
            if dx.abs() < 1.0 && dy.abs() < 1.0 {
                return false;
            }
            self.instantane("glisser");
            self.derniere_cle.clear();
            self.glisse = true;
        }
        let (mut ddx, mut ddy) = (dx.round(), dy.round());
        self.guides.clear();
        if self.aimant {
            // Cadre de la sélection à sa position d'origine, décalé de (dx, dy)
            let origines = self.origines.clone();
            for (i, x, y) in &origines {
                self.theme.calques[*i].x = *x;
                self.theme.calques[*i].y = *y;
            }
            if let Some((bx, by, bl, bh)) = self.boite_selection() {
                let (cx, cy) = (bx + ddx, by + ddy);
                let sauf: Vec<usize> = origines.iter().map(|o| o.0).collect();
                let (cibles_x, cibles_y) = self.cibles(&sauf);
                if let Some((d, pos)) = aimanter(&[cx, cx + bl / 2.0, cx + bl], &cibles_x) {
                    ddx += d;
                    self.guides.push((true, pos));
                }
                if let Some((d, pos)) = aimanter(&[cy, cy + bh / 2.0, cy + bh], &cibles_y) {
                    ddy += d;
                    self.guides.push((false, pos));
                }
            }
        }
        let mut change = false;
        for (i, x, y) in self.origines.clone() {
            let c = &mut self.theme.calques[i];
            let (nx, ny) = ((x + ddx).round(), (y + ddy).round());
            if (c.x, c.y) != (nx, ny) {
                change = true;
            }
            c.x = nx;
            c.y = ny;
        }
        change
    }

    /// Lignes d'aimantation : bords et centre de l'écran, bords et centres
    /// des autres calques visibles.
    fn cibles(&self, sauf: &[usize]) -> (Vec<f32>, Vec<f32>) {
        let (l, h) = (self.theme.largeur as f32, self.theme.hauteur as f32);
        let mut xs = vec![0.0, l / 2.0, l, MARGE, l - MARGE];
        let mut ys = vec![0.0, h / 2.0, h, MARGE, h - MARGE];
        for j in 0..self.theme.calques.len() {
            if sauf.contains(&j) || !self.theme.calques[j].visible {
                continue;
            }
            if let Some((bx, by, bl, bh)) = self.boite(j) {
                xs.extend([bx, bx + bl / 2.0, bx + bl]);
                ys.extend([by, by + bh / 2.0, by + bh]);
            }
        }
        (xs, ys)
    }

    /// Sélectionne les calques d'indices `a` à `b` (glisser dans la liste).
    pub fn choisir_plage(&mut self, a: usize, b: usize) {
        let n = self.theme.calques.len();
        if n == 0 {
            return;
        }
        let (a, b) = (a.min(b).min(n - 1), a.max(b).min(n - 1));
        self.selection = Some(a);
        self.autres = (a + 1..=b).collect();
    }

    pub fn relacher(&mut self) {
        self.lasso = None;
        self.cadre_lasso = None;
        self.appui = None;
        self.origines.clear();
        self.glisse = false;
        self.guides.clear();
    }

    /// Aligne la sélection (son cadre englobant) sur l'écran : gauche,
    /// centre-h, droite, haut, centre-v, bas, ou centre (les deux).
    pub fn aligner(&mut self, mode: &str) -> bool {
        let Some((bx, by, bl, bh)) = self.boite_selection() else { return false };
        let (l, h) = (self.theme.largeur as f32, self.theme.hauteur as f32);
        let (mut dx, mut dy) = (0.0, 0.0);
        match mode {
            "gauche" => dx = MARGE - bx,
            "droite" => dx = l - MARGE - (bx + bl),
            "centre-h" => dx = l / 2.0 - (bx + bl / 2.0),
            "haut" => dy = MARGE - by,
            "bas" => dy = h - MARGE - (by + bh),
            "centre-v" => dy = h / 2.0 - (by + bh / 2.0),
            "centre" => { dx = l / 2.0 - (bx + bl / 2.0); dy = h / 2.0 - (by + bh / 2.0); }
            _ => return false,
        }
        let (dx, dy) = (dx.round(), dy.round());
        if dx == 0.0 && dy == 0.0 {
            return false;
        }
        self.instantane("aligner");
        self.derniere_cle.clear();
        for i in self.selectionnes() {
            let c = &mut self.theme.calques[i];
            c.x += dx;
            c.y += dy;
        }
        true
    }

    // ---- Redimensionner avec les poignées ----

    /// Début du redimensionnement par le coin `coin` (0 haut-gauche, 1 haut-droite,
    /// 2 bas-gauche, 3 bas-droite).
    pub fn redim_debut(&mut self, coin: i32) {
        let Some(i) = self.selection else { return };
        if !self.autres.is_empty() {
            // Plusieurs calques (un groupe) : tout est mis à l'échelle ensemble
            let Some(b) = self.boite_selection() else { return };
            let origines = self.selectionnes().into_iter().map(|j| (j, self.theme.calques[j].clone())).collect();
            self.redim_groupe = Some((coin, origines, b));
            self.glisse = false;
            return;
        }
        let Some(b) = self.boite(i) else { return };
        self.redim = Some((coin, self.theme.calques[i].clone(), b));
        self.glisse = false;
    }

    /// Déplacement du coin de (dx, dy) depuis le début, en pixels de l'écran.
    /// `proportions` garde le rapport largeur/hauteur (toujours le cas pour
    /// les anneaux et les textes).
    pub fn redimensionner(&mut self, dx: f32, dy: f32, proportions: bool) -> bool {
        if self.redim_groupe.is_some() {
            return self.redimensionner_groupe(dx, dy);
        }
        let (Some(i), Some((coin, origine, (bx, by, bl, bh)))) = (self.selection, self.redim.clone()) else { return false };
        if !self.glisse {
            if dx.abs() < 1.0 && dy.abs() < 1.0 {
                return false;
            }
            self.instantane("redimensionner");
            self.derniere_cle.clear();
            self.glisse = true;
        }
        let droite = coin == 1 || coin == 3;
        let bas = coin == 2 || coin == 3;
        let mut nl = (if droite { bl + dx } else { bl - dx }).max(6.0);
        let mut nh = (if bas { bh + dy } else { bh - dy }).max(6.0);
        let uniforme = proportions || matches!(&origine.contenu,
            Contenu::Texte { .. } | Contenu::Horloge { .. } | Contenu::Image { .. } | Contenu::Animation { .. } | Contenu::Pochette { .. }
            | Contenu::Capteur { rendu: StyleCapteur::Anneau { .. } | StyleCapteur::Texte, .. });
        if uniforme {
            let (kx, ky) = (nl / bl.max(1.0), nh / bh.max(1.0));
            let k = if (kx - 1.0).abs() >= (ky - 1.0).abs() { kx } else { ky };
            nl = bl * k;
            nh = bh * k;
        }
        let nx = if droite { bx } else { bx + bl - nl };
        let ny = if bas { by } else { by + bh - nh };
        let (kx, ky) = (nl / bl.max(1.0), nh / bh.max(1.0));
        let arrondi = |v: f32| (v * 2.0).round() / 2.0;

        let mut c = origine.clone();
        match &mut c.contenu {
            Contenu::Rectangle { largeur, hauteur, .. } => {
                *largeur = arrondi(nl);
                *hauteur = arrondi(nh);
                c.x = nx.round();
                c.y = ny.round();
            }
            Contenu::Image { largeur, hauteur, .. } => {
                *largeur = Some(nl.round());
                *hauteur = Some(nh.round());
                c.x = nx.round();
                c.y = ny.round();
            }
            Contenu::Vocal { taille, espacement, texte, largeur_ligne, .. } => {
                // Proportionnel : tout suit la largeur
                let k = kx.max(0.05);
                *taille = arrondi((*taille * k).max(8.0));
                *espacement = arrondi(*espacement * k);
                *largeur_ligne = arrondi(*largeur_ligne * k);
                texte.taille = arrondi((texte.taille * k).clamp(4.0, 200.0));
                c.x = nx.round();
                c.y = ny.round();
            }
            Contenu::Pochette { largeur, hauteur, .. } => {
                *largeur = nl.round().max(4.0);
                *hauteur = nh.round().max(4.0);
                c.x = nx.round();
                c.y = ny.round();
            }
            Contenu::Animation { largeur, hauteur, .. } => {
                *largeur = nl.round().max(4.0);
                *hauteur = nh.round().max(4.0);
                c.x = nx.round();
                c.y = ny.round();
            }
            Contenu::Texte { style, .. } | Contenu::Horloge { style, .. } => {
                style.taille = arrondi((style.taille * ky).clamp(4.0, 200.0));
                c.x = ancrer(style.alignement, nx, nl).round();
                c.y = ny.round();
            }
            Contenu::Capteur { rendu, texte, .. } => match rendu {
                StyleCapteur::Anneau { rayon, epaisseur } => {
                    *rayon = arrondi((*rayon * kx).max(3.0));
                    *epaisseur = arrondi((*epaisseur * kx).max(1.0));
                    texte.taille = arrondi((texte.taille * kx).clamp(4.0, 200.0));
                    c.x = arrondi(nx + nl / 2.0);
                    c.y = arrondi(ny + nh / 2.0);
                }
                StyleCapteur::Barre { largeur, hauteur } => {
                    *largeur = arrondi(nl);
                    *hauteur = arrondi((*hauteur * ky).max(1.0));
                    texte.taille = arrondi((texte.taille * ky).clamp(4.0, 200.0));
                    c.x = nx.round();
                    c.y = (ny + texte.taille + 3.0).round();
                }
                StyleCapteur::Colonne { largeur, hauteur } => {
                    let bas = if libelle_vide(&origine) { 0.0 } else { texte.taille + 3.0 };
                    *largeur = arrondi(nl);
                    *hauteur = arrondi((nh - bas).max(2.0));
                    c.x = nx.round();
                    c.y = ny.round();
                }
                StyleCapteur::Texte => {
                    texte.taille = arrondi((texte.taille * ky).clamp(4.0, 200.0));
                    c.x = ancrer(texte.alignement, nx, nl).round();
                    c.y = ny.round();
                }
            },
        }
        if self.theme.calques[i] == c {
            return false;
        }
        self.theme.calques[i] = c;
        true
    }

    /// Mise à l'échelle de toute la sélection depuis le coin opposé à celui tiré,
    /// en gardant les proportions (textes, jauges, cadres, images…).
    fn redimensionner_groupe(&mut self, dx: f32, dy: f32) -> bool {
        let Some((coin, origines, (bx, by, bl, bh))) = self.redim_groupe.clone() else { return false };
        if !self.glisse {
            if dx.abs() < 1.0 && dy.abs() < 1.0 {
                return false;
            }
            self.instantane("redimensionner");
            self.derniere_cle.clear();
            self.glisse = true;
        }
        let droite = coin == 1 || coin == 3;
        let bas = coin == 2 || coin == 3;
        let nl = if droite { bl + dx } else { bl - dx };
        let nh = if bas { bh + dy } else { bh - dy };
        let (kx, ky) = (nl / bl.max(1.0), nh / bh.max(1.0));
        let k = (if (kx - 1.0).abs() >= (ky - 1.0).abs() { kx } else { ky }).clamp(0.1, 10.0);
        // Point fixe : le coin opposé
        let ax = if droite { bx } else { bx + bl };
        let ay = if bas { by } else { by + bh };
        let mut change = false;
        for (i, origine) in &origines {
            let taille_image = match &origine.contenu {
                Contenu::Image { .. } => self.boite(*i).map(|b| (b.2, b.3)),
                _ => None,
            };
            let c = mettre_a_l_echelle(origine, k, ax, ay, taille_image);
            if self.theme.calques[*i] != c {
                self.theme.calques[*i] = c;
                change = true;
            }
        }
        change
    }

    pub fn redim_fin(&mut self) {
        self.redim_groupe = None;
        self.redim = None;
        self.glisse = false;
    }

    pub fn deplacer(&mut self, dx: f32, dy: f32) -> bool {
        let sel = self.selectionnes();
        if sel.is_empty() {
            return false;
        }
        self.instantane("clavier");
        for i in sel {
            let c = &mut self.theme.calques[i];
            c.x = (c.x + dx).round();
            c.y = (c.y + dy).round();
        }
        true
    }

    // ---- Rendu ----

    fn moteur(&mut self) -> Option<&mut Moteur> {
        let sig = signature(&self.theme);
        if self.moteur.is_none() || sig != self.signature {
            match Moteur::nouveau_hd(self.theme.clone(), &self.dossier_theme(), super::ECHELLE_APERCU) {
                Ok(mut m) => {
                    m.demonstration = true;
                    self.avertissements = m.avertissements.clone();
                    self.moteur = Some(m);
                    self.signature = sig;
                }
                Err(e) => {
                    self.avertissements = vec![e.to_string()];
                    self.moteur = None;
                    return None;
                }
            }
        } else if let Some(m) = self.moteur.as_mut() {
            if m.theme != self.theme {
                m.theme = self.theme.clone();
            }
        }
        self.moteur.as_mut()
    }

    pub fn est_anime(&mut self) -> bool {
        self.moteur().map(|m| m.est_anime()).unwrap_or(false)
    }

    pub fn rendre(&mut self, t_ms: u64, capteurs: &ValeursCapteurs) -> Option<cryo_core::Image> {
        let heure = cryo_rendu::horloge::maintenant();
        self.moteur()?.rendre(t_ms, capteurs, heure).ok()
    }

    /// Cadre (x, y, largeur, hauteur) du calque `i`, en pixels de l'écran.
    pub fn boite(&self, i: usize) -> Option<(f32, f32, f32, f32)> {
        let c = self.theme.calques.get(i)?;
        let m = self.moteur.as_ref();
        let mesure = |s: &str, st: &StyleTexte| -> (f32, f32) {
            let l = m.map(|m| m.polices().largeur(s, st.taille, st.police)).unwrap_or(s.chars().count() as f32 * st.taille * 0.6);
            (l, st.taille * 1.17)
        };
        let ancre = |l: f32, a: Alignement| match a {
            Alignement::Gauche => c.x,
            Alignement::Centre => c.x - l / 2.0,
            Alignement::Droite => c.x - l,
        };
        Some(match &c.contenu {
            Contenu::Rectangle { largeur, hauteur, .. } | Contenu::Animation { largeur, hauteur, .. }
            | Contenu::Pochette { largeur, hauteur, .. } => (c.x, c.y, *largeur, *hauteur),
            Contenu::Vocal { taille, colonnes, max, espacement, noms, texte, liste, largeur_ligne, .. } => {
                // Cadre de la grille pleine (le nombre maximal de membres)
                let (l, h) = cryo_rendu::moteur::taille_vocal(*taille, *colonnes, *espacement, *noms, texte.taille, *max,
                                                              *liste, *largeur_ligne);
                (c.x, c.y, l, h)
            }
            Contenu::Image { largeur, hauteur, .. } => {
                let (l, h) = m.and_then(|m| m.taille_image(i)).map(|(l, h)| (l as f32, h as f32))
                    .unwrap_or((largeur.unwrap_or(40.0), hauteur.unwrap_or(40.0)));
                (c.x, c.y, l, h)
            }
            Contenu::Texte { texte, style } => {
                // Variables remplacées par des valeurs de démonstration, une boîte pour toutes les lignes
                let s = cryo_rendu::moteur::substituer(texte, &valeurs_demo(), cryo_rendu::horloge::maintenant());
                let lignes: Vec<&str> = s.lines().collect();
                let l = lignes.iter().map(|ligne| mesure(ligne, style).0).fold(0.0, f32::max);
                let h = (lignes.len().max(1) - 1) as f32 * style.taille * cryo_rendu::moteur::INTERLIGNE + style.taille * 1.17;
                (ancre(l, style.alignement), c.y, l.max(4.0), h)
            }
            Contenu::Horloge { format, style } => {
                let s = cryo_rendu::horloge::formater(format, cryo_rendu::horloge::maintenant());
                let (l, h) = mesure(&s, style);
                (ancre(l, style.alignement), c.y, l.max(4.0), h)
            }
            Contenu::Capteur { rendu, texte, suffixe, decimales, .. } => match rendu {
                StyleCapteur::Anneau { rayon, epaisseur } => {
                    let r = rayon + epaisseur / 2.0;
                    (c.x - r, c.y - r, 2.0 * r, 2.0 * r)
                }
                StyleCapteur::Barre { largeur, hauteur } => {
                    let haut = texte.taille + 3.0;
                    (c.x, c.y - haut, *largeur, hauteur + haut)
                }
                StyleCapteur::Colonne { largeur, hauteur } => {
                    let bas = if libelle_vide(c) { 0.0 } else { texte.taille + 3.0 };
                    (c.x, c.y, *largeur, hauteur + bas)
                }
                StyleCapteur::Texte => {
                    let s = format!("{:.prec$}{suffixe}", 88.0, prec = *decimales as usize);
                    let (l, h) = mesure(&s, texte);
                    (ancre(l, texte.alignement), c.y, l, h)
                }
            },
        })
    }

    pub fn titre_selection(&self) -> String {
        let n = self.selectionnes().len();
        if n > 1 {
            return format!("{n} éléments{}", if self.selection_groupee() { " (groupe)" } else { "" });
        }
        match self.selection.and_then(|i| self.theme.calques.get(i)) {
            Some(c) => nom_calque(c),
            None => "Fond".into(),
        }
    }

    // ---- Propriétés ----

    pub fn proprietes(&self) -> Vec<Prop> {
        if self.selectionnes().len() > 1 {
            // Plusieurs calques : on ne montre que les réglages communs (boutons Grouper…)
            return vec![];
        }
        let Some(c) = self.selection.and_then(|i| self.theme.calques.get(i)) else {
            return self.proprietes_fond();
        };
        let mut v = vec![
            Prop::texte("nom", "Nom du calque", &c.nom),
            Prop::nombre("x", "X", c.x),
            Prop::nombre("y", "Y", c.y),
            Prop::nombre("opacite", "Opacité (%)", c.opacite * 100.0),
        ];
        let texte = |v: &mut Vec<Prop>, st: &StyleTexte, prefixe: &str| {
            v.push(Prop::nombre(&format!("{prefixe}taille"), "Taille du texte", st.taille));
            v.push(Prop::couleur(&format!("{prefixe}couleur_texte"), "Couleur du texte", st.couleur));
            v.push(Prop::choix(&format!("{prefixe}police"), "Police", POLICES, match st.police { Police::Normale => 0, Police::Grasse => 1, Police::Mono => 2, Police::Pixel => 3 }));
            v.push(Prop::choix(&format!("{prefixe}alignement"), "Alignement", ALIGNEMENTS, alignement_indice(st.alignement)));
        };
        match &c.contenu {
            Contenu::Texte { texte: t, style } => {
                v.push(Prop::titre("Texte"));
                let mut p = Prop::texte("texte", "Texte (plusieurs lignes ; {cpu.temperature}, {cpu.charge:1}, {heure:HH:mm}, {musique.titre}, {musique.titre:20} (coupé), {video.titre}, {musique.temps} sont remplacés)", t);
                p.genre = "texte-long";
                v.push(p);
                texte(&mut v, style, "");
            }
            Contenu::Horloge { format, style } => {
                v.push(Prop::titre("Heure et date"));
                let modeles: Vec<String> = FORMATS_HEURE.iter().map(|(f, ex)| format!("{ex}  ({f})")).collect();
                let i = FORMATS_HEURE.iter().position(|(f, _)| f == format);
                let mut p = Prop::choix("modele", "Modèle", &modeles.iter().map(String::as_str).collect::<Vec<_>>(), i.unwrap_or(0));
                if i.is_none() {
                    p.indice = -1;
                    p.valeur = String::new();
                }
                v.push(p);
                v.push(Prop::texte("format", "Format (HH mm ss · d dd ddd dddd · MM MMMM · yyyy)", format));
                texte(&mut v, style, "");
            }
            Contenu::Rectangle { largeur, hauteur, couleur, rayon, contour, couleur_contour } => {
                v.push(Prop::titre("Panneau"));
                v.push(Prop::nombre("largeur", "Largeur", *largeur));
                v.push(Prop::nombre("hauteur", "Hauteur", *hauteur));
                v.push(Prop::nombre("rayon", "Arrondi des coins", *rayon));
                v.push(Prop::couleur("couleur", "Couleur (l'opacité du calque règle la transparence)", *couleur));
                v.push(Prop::nombre("contour", "Épaisseur du contour (0 = aucun)", *contour));
                if *contour > 0.0 {
                    v.push(Prop::couleur("couleur_contour", "Couleur du contour", *couleur_contour));
                }
            }
            Contenu::Vocal { taille, colonnes, max, espacement, couleur_parole, noms, texte: st, liste, largeur_ligne } => {
                v.push(Prop::titre("Vocal Discord"));
                v.push(Prop::choix("disposition", "Disposition", &["Grille", "Liste"], if *liste { 1 } else { 0 }));
                if *liste {
                    v.push(Prop::nombre("largeur_ligne", "Largeur d'une ligne", *largeur_ligne));
                }
                v.push(Prop::nombre("taille", "Taille des avatars", *taille));
                v.push(Prop::nombre("colonnes", "Colonnes", *colonnes as f32));
                v.push(Prop::nombre("max", "Membres affichés au plus", *max as f32));
                v.push(Prop::nombre("espacement", "Espacement", *espacement));
                v.push(Prop::couleur("couleur_parole", "Anneau quand on parle", *couleur_parole));
                v.push(Prop::choix("noms", "Pseudos", &["Affichés", "Cachés"], if *noms { 0 } else { 1 }));
                v.push(Prop::nombre("nom_taille", "Taille des pseudos", st.taille));
                v.push(Prop::couleur("nom_couleur", "Couleur des pseudos", st.couleur));
                v.push(Prop::choix("nom_police", "Police", POLICES, match st.police { Police::Normale => 0, Police::Grasse => 1, Police::Mono => 2, Police::Pixel => 3 }));
            }
            Contenu::Pochette { source, largeur, hauteur, rayon } => {
                v.push(Prop::titre("Image en direct"));
                v.push(Prop::choix("source", "Image", &["Pochette de l'album", "Miniature de la vidéo"],
                                   if source.starts_with("video") { 1 } else { 0 }));
                v.push(Prop::nombre("largeur", "Largeur", *largeur));
                v.push(Prop::nombre("hauteur", "Hauteur", *hauteur));
                v.push(Prop::nombre("rayon", "Arrondi des coins", *rayon));
            }
            Contenu::Animation { largeur, hauteur, .. } => {
                v.push(Prop::titre("GIF / vidéo"));
                v.push(Prop::nombre("largeur", "Largeur", *largeur));
                v.push(Prop::nombre("hauteur", "Hauteur", *hauteur));
            }
            Contenu::Image { fichier, largeur, hauteur } => {
                v.push(Prop::titre("Image"));
                v.push(Prop::fichier("fichier", "Fichier", fichier));
                v.push(Prop::texte("largeur", "Largeur (vide = taille réelle)", &largeur.map(nombre).unwrap_or_default()));
                v.push(Prop::texte("hauteur", "Hauteur (vide = proportionnelle)", &hauteur.map(nombre).unwrap_or_default()));
            }
            Contenu::Capteur { capteur, rendu, min, max, decimales, suffixe, libelle, couleur, couleur_piste, seuils, texte: st } => {
                v.push(Prop::titre("Capteur"));
                let mut ids = self.capteurs_connus.clone();
                if !ids.contains(capteur) {
                    ids.push(capteur.clone());
                }
                let noms: Vec<String> = ids.iter().map(|i| format!("{} ({i})", nom_capteur(i))).collect();
                let pos = ids.iter().position(|i| i == capteur).unwrap_or(0);
                v.push(Prop::choix("capteur", "Valeur affichée", &noms.iter().map(String::as_str).collect::<Vec<_>>(), pos));
                let style = match rendu { StyleCapteur::Texte => 0, StyleCapteur::Anneau { .. } => 1, StyleCapteur::Barre { .. } => 2, StyleCapteur::Colonne { .. } => 3 };
                v.push(Prop::choix("style", "Style", STYLES, style));
                match rendu {
                    StyleCapteur::Anneau { rayon, epaisseur } => {
                        v.push(Prop::nombre("rayon", "Rayon", *rayon));
                        v.push(Prop::nombre("epaisseur", "Épaisseur", *epaisseur));
                    }
                    StyleCapteur::Barre { largeur, hauteur } | StyleCapteur::Colonne { largeur, hauteur } => {
                        v.push(Prop::nombre("largeur", "Largeur", *largeur));
                        v.push(Prop::nombre("hauteur", "Hauteur", *hauteur));
                    }
                    StyleCapteur::Texte => {}
                }
                v.push(Prop::nombre("min", "Minimum", *min));
                v.push(Prop::nombre("max", "Maximum", *max));
                v.push(Prop::nombre("decimales", "Décimales", *decimales as f32));
                v.push(Prop::texte("suffixe", "Après la valeur (ex. °, %, tr/min)", suffixe));
                v.push(Prop::texte("libelle", "Libellé (ex. CPU)", libelle));
                if !matches!(rendu, StyleCapteur::Texte) {
                    v.push(Prop::couleur("couleur", "Couleur de la jauge", *couleur));
                    v.push(Prop::couleur("couleur_piste", "Couleur du fond de jauge", *couleur_piste));
                }
                v.push(Prop::titre("Couleur selon la valeur"));
                for n in 0..2 {
                    let s = seuils.get(n);
                    v.push(Prop::texte(&format!("seuil{n}"), &format!("Seuil {} (vide = aucun)", n + 1),
                                       &s.map(|s| nombre(s.a_partir_de)).unwrap_or_default()));
                    if let Some(s) = s {
                        v.push(Prop::couleur(&format!("couleur_seuil{n}"), &format!("Couleur à partir du seuil {}", n + 1), s.couleur));
                    }
                }
                v.push(Prop::titre("Texte"));
                texte(&mut v, st, "");
            }
        }
        v
    }

    fn proprietes_fond(&self) -> Vec<Prop> {
        let t = &self.theme;
        let mut v = vec![
            Prop::texte("nom_theme", "Nom du thème", &t.nom),
            Prop::choix("forme", "Forme de l'écran", FORMES, if t.hauteur > t.largeur { 1 } else { 0 }),
        ];
        // Palette : recolore tout le thème d'un coup (gris et alertes gardés)
        v.push(Prop::titre("Palette de couleurs"));
        let mut noms = vec!["Choisir…"];
        noms.extend(cryo_rendu::palette::PALETTES.iter().map(|p| p.0));
        v.push(Prop::choix("palette", "Teinte du thème", &noms, 0));
        let actuelle = cryo_rendu::palette::teinte_dominante(t)
            .map(|h| cryo_rendu::palette::depuis_tsl(h, 0.8, 0.6, 255)).unwrap_or(Couleur::rgb(0x7f, 0xd8, 0xff));
        v.push(Prop::couleur("palette_perso", "Ou ta couleur (pipette, code)", actuelle));
        v.push(Prop::titre("Fond"));
        match &t.fond {
            Fond::Couleur { couleur } => {
                v.push(Prop::choix("fond_type", "Type", FONDS, 0));
                v.push(Prop::couleur("fond_couleur", "Couleur", *couleur));
            }
            Fond::Degrade { haut, bas } => {
                v.push(Prop::choix("fond_type", "Type", FONDS, 1));
                v.push(Prop::couleur("fond_haut", "Couleur du haut", *haut));
                v.push(Prop::couleur("fond_bas", "Couleur du bas", *bas));
            }
            Fond::Image { fichier } => {
                v.push(Prop::choix("fond_type", "Type", FONDS, 2));
                v.push(Prop::fichier("fond_fichier", "Image", fichier));
            }
            Fond::Pochette { source, style } => {
                v.push(Prop::choix("fond_type", "Type", FONDS, 4));
                v.push(Prop::choix("fond_source", "Pochette de", SOURCES_POCHETTE, if source.starts_with("video") { 1 } else { 0 }));
                v.push(Prop::choix("fond_style", "Style", STYLES_POCHETTE, if style == "flou" { 1 } else { 0 }));
            }
            Fond::Animation { fichier } => {
                v.push(Prop::choix("fond_type", "Type", FONDS, 3));
                v.push(Prop::fichier("fond_fichier", "Animation (.cryoanim)", fichier));
            }
        }
        v
    }

    /// Applique une valeur saisie. Renvoie vrai si le thème a changé.
    /// Une valeur invalide (nombre mal écrit…) est ignorée.
    pub fn modifier(&mut self, cle: &str, valeur: &str) -> bool {
        let avant = self.theme.clone();
        let ok = self.appliquer(cle, valeur);
        if !ok || self.theme == avant {
            self.theme = avant;
            return false;
        }
        let apres = std::mem::replace(&mut self.theme, avant);
        self.instantane(cle);
        self.theme = apres;
        true
    }

    pub fn modifier_couleur(&mut self, cle: &str, c: Couleur) -> bool {
        self.modifier(cle, &c.en_hex())
    }

    fn appliquer(&mut self, cle: &str, valeur: &str) -> bool {
        let n = lire_nombre(valeur);
        let coul = Couleur::depuis_hex(valeur.trim());
        // --- fond / thème ---
        match cle {
            "nom_theme" => { self.theme.nom = valeur.to_string(); return true; }
            "palette" | "palette_perso" => {
                let cible = if cle == "palette" {
                    cryo_rendu::palette::PALETTES.iter().find(|p| p.0 == valeur).map(|p| p.1)
                } else {
                    coul
                };
                let Some(cible) = cible else { return false };
                let nouveau = cryo_rendu::palette::recolorer(&self.theme, cible);
                if nouveau == self.theme {
                    return false;
                }
                self.theme = nouveau;
                return true;
            }
            "forme" => {
                let portrait = valeur.starts_with("Portrait");
                let (l, h) = if portrait { (240, 320) } else { (320, 240) };
                if (self.theme.largeur, self.theme.hauteur) != (l, h) {
                    // Les calques sont replacés à la même position relative
                    let (kx, ky) = (l as f32 / self.theme.largeur as f32, h as f32 / self.theme.hauteur as f32);
                    for c in &mut self.theme.calques {
                        c.x = (c.x * kx).round();
                        c.y = (c.y * ky).round();
                    }
                    self.theme.largeur = l;
                    self.theme.hauteur = h;
                    // Une animation à l'ancienne taille ne convient plus
                    if matches!(self.theme.fond, Fond::Animation { .. }) {
                        self.theme.fond = Fond::Degrade { haut: Couleur::rgb(0x16, 0x32, 0x4f), bas: Couleur::rgb(5, 7, 12) };
                    }
                }
                return true;
            }
            "fond_type" => {
                let i = FONDS.iter().position(|f| *f == valeur);
                let actuel = match &self.theme.fond { Fond::Couleur { couleur } => *couleur, Fond::Degrade { haut, .. } => *haut, _ => Couleur::rgb(0x16, 0x32, 0x4f) };
                self.theme.fond = match i {
                    Some(0) => Fond::Couleur { couleur: actuel },
                    Some(1) => Fond::Degrade { haut: actuel, bas: Couleur::rgb(5, 7, 12) },
                    Some(2) => Fond::Image { fichier: String::new() },
                    Some(3) => Fond::Animation { fichier: String::new() },
                    Some(4) => Fond::Pochette { source: "musique".into(), style: "degrade".into() },
                    _ => return false,
                };
                return true;
            }
            "fond_couleur" => { if let (Fond::Couleur { couleur }, Some(c)) = (&mut self.theme.fond, coul) { *couleur = c; return true; } return false; }
            "fond_haut" => { if let (Fond::Degrade { haut, .. }, Some(c)) = (&mut self.theme.fond, coul) { *haut = c; return true; } return false; }
            "fond_bas" => { if let (Fond::Degrade { bas, .. }, Some(c)) = (&mut self.theme.fond, coul) { *bas = c; return true; } return false; }
            "fond_style" => {
                if let Fond::Pochette { style, .. } = &mut self.theme.fond {
                    *style = if valeur == STYLES_POCHETTE[1] { "flou" } else { "degrade" }.into();
                    return true;
                }
                return false;
            }
            "fond_source" => {
                if let Fond::Pochette { source, .. } = &mut self.theme.fond {
                    *source = if valeur == SOURCES_POCHETTE[1] { "video" } else { "musique" }.into();
                    return true;
                }
                return false;
            }
            "fond_fichier" => {
                match &mut self.theme.fond { Fond::Image { fichier } | Fond::Animation { fichier } => { *fichier = valeur.to_string(); return true; } _ => return false }
            }
            _ => {}
        }
        // --- calque sélectionné ---
        let Some(i) = self.selection else { return false };
        let ids = self.capteurs_connus.clone();
        let c = &mut self.theme.calques[i];
        match cle {
            "nom" => { c.nom = valeur.to_string(); return true; }
            "x" => { if let Some(v) = n { c.x = v; return true; } return false; }
            "y" => { if let Some(v) = n { c.y = v; return true; } return false; }
            "opacite" => { if let Some(v) = n { c.opacite = (v / 100.0).clamp(0.0, 1.0); return true; } return false; }
            _ => {}
        }
        let style = match &mut c.contenu {
            Contenu::Texte { style, .. } | Contenu::Horloge { style, .. } => Some(style),
            Contenu::Capteur { texte, .. } => Some(texte),
            _ => None,
        };
        if let Some(st) = style {
            match cle {
                "taille" => { if let Some(v) = n.filter(|v| *v >= 4.0 && *v <= 200.0) { st.taille = v; return true; } return false; }
                "couleur_texte" => { if let Some(v) = coul { st.couleur = v; return true; } return false; }
                "police" => {
                    st.police = match valeur { "Grasse" => Police::Grasse, "Mono" => Police::Mono, "Pixel" => Police::Pixel, _ => Police::Normale };
                    return true;
                }
                "alignement" => {
                    st.alignement = match valeur { "Centre" => Alignement::Centre, "Droite" => Alignement::Droite, _ => Alignement::Gauche };
                    return true;
                }
                _ => {}
            }
        }
        match &mut c.contenu {
            Contenu::Texte { texte, .. } if cle == "texte" => { *texte = valeur.to_string(); true }
            Contenu::Horloge { format, .. } => match cle {
                "format" if !valeur.is_empty() => { *format = valeur.to_string(); true }
                "modele" => {
                    let f = valeur.rsplit_once('(').map(|(_, f)| f.trim_end_matches(')').to_string());
                    match f { Some(f) => { *format = f; true } None => false }
                }
                _ => false,
            },
            Contenu::Rectangle { largeur, hauteur, couleur, rayon, contour, couleur_contour } => match cle {
                "contour" => n.filter(|v| (0.0..=20.0).contains(v)).map(|v| {
                    if *contour == 0.0 && v > 0.0 && couleur_contour.a == 0 {
                        *couleur_contour = Couleur::rgba(0xdc, 0xe6, 0xf8, 0x90);
                    }
                    *contour = v;
                }).is_some(),
                "couleur_contour" => coul.map(|v| *couleur_contour = v).is_some(),
                "largeur" => n.filter(|v| *v > 0.0).map(|v| *largeur = v).is_some(),
                "hauteur" => n.filter(|v| *v > 0.0).map(|v| *hauteur = v).is_some(),
                "rayon" => n.filter(|v| *v >= 0.0).map(|v| *rayon = v).is_some(),
                "couleur" => coul.map(|v| *couleur = v).is_some(),
                _ => false,
            },
            Contenu::Vocal { taille, colonnes, max, espacement, couleur_parole, noms, texte, liste, largeur_ligne } => match cle {
                "disposition" => { *liste = valeur == "Liste"; true }
                "largeur_ligne" => n.filter(|v| *v >= 20.0).map(|v| *largeur_ligne = v).is_some(),
                "taille" => n.filter(|v| *v >= 8.0).map(|v| *taille = v).is_some(),
                "colonnes" => n.filter(|v| *v >= 1.0).map(|v| *colonnes = v as u32).is_some(),
                "max" => n.filter(|v| *v >= 1.0).map(|v| *max = (v as u32).min(25)).is_some(),
                "espacement" => n.filter(|v| *v >= 0.0).map(|v| *espacement = v).is_some(),
                "couleur_parole" => coul.map(|v| *couleur_parole = v).is_some(),
                "noms" => { *noms = valeur.starts_with("Affich"); true }
                "nom_taille" => n.filter(|v| (4.0..=100.0).contains(v)).map(|v| texte.taille = v).is_some(),
                "nom_couleur" => coul.map(|v| texte.couleur = v).is_some(),
                "nom_police" => {
                    texte.police = match valeur { "Grasse" => Police::Grasse, "Mono" => Police::Mono, "Pixel" => Police::Pixel, _ => Police::Normale };
                    true
                }
                _ => false,
            },
            Contenu::Pochette { source, largeur, hauteur, rayon } => match cle {
                "source" => {
                    *source = if valeur.starts_with("Miniature") { "video.pochette" } else { "musique.pochette" }.into();
                    true
                }
                "largeur" => n.filter(|v| *v > 0.0).map(|v| *largeur = v).is_some(),
                "hauteur" => n.filter(|v| *v > 0.0).map(|v| *hauteur = v).is_some(),
                "rayon" => n.filter(|v| *v >= 0.0).map(|v| *rayon = v).is_some(),
                _ => false,
            },
            Contenu::Animation { largeur, hauteur, .. } => match cle {
                "largeur" => n.filter(|v| *v > 0.0).map(|v| *largeur = v).is_some(),
                "hauteur" => n.filter(|v| *v > 0.0).map(|v| *hauteur = v).is_some(),
                _ => false,
            },
            Contenu::Image { fichier, largeur, hauteur } => match cle {
                "fichier" => { *fichier = valeur.to_string(); true }
                "largeur" => { if valeur.trim().is_empty() { *largeur = None; true } else { n.filter(|v| *v > 0.0).map(|v| *largeur = Some(v)).is_some() } }
                "hauteur" => { if valeur.trim().is_empty() { *hauteur = None; true } else { n.filter(|v| *v > 0.0).map(|v| *hauteur = Some(v)).is_some() } }
                _ => false,
            },
            Contenu::Capteur { capteur, rendu, min, max, decimales, suffixe, libelle, couleur, couleur_piste, seuils, .. } => match cle {
                "capteur" => {
                    let id = valeur.rsplit_once('(').map(|(_, f)| f.trim_end_matches(')').to_string());
                    match id.filter(|i| ids.contains(i) || !i.is_empty()) {
                        Some(id) => {
                            // Unité et bornes adaptées au nouveau capteur
                            let u = unite_capteur(&id);
                            if *capteur != id {
                                match u {
                                    "°C" => { *suffixe = "°".into(); *min = 20.0; *max = 100.0; }
                                    "%" => { *suffixe = " %".into(); *min = 0.0; *max = 100.0; }
                                    "tr/min" => { *suffixe = " tr/min".into(); *min = 0.0; *max = 3000.0; }
                                    "MHz" => { *suffixe = " MHz".into(); *min = 0.0; *max = 5500.0; }
                                    "W" => { *suffixe = " W".into(); *min = 0.0; *max = 200.0; }
                                    "Go" => { *suffixe = " Go".into(); *min = 0.0; *max = 64.0; *decimales = 1; }
                                    _ => {}
                                }
                            }
                            *capteur = id;
                            true
                        }
                        None => false,
                    }
                }
                "style" => {
                    *rendu = match valeur {
                        "Anneau" => StyleCapteur::Anneau { rayon: 50.0, epaisseur: 10.0 },
                        "Barre" => StyleCapteur::Barre { largeur: 150.0, hauteur: 10.0 },
                        "Colonne" => StyleCapteur::Colonne { largeur: 12.0, hauteur: 80.0 },
                        _ => StyleCapteur::Texte,
                    };
                    true
                }
                "rayon" => match rendu { StyleCapteur::Anneau { rayon, .. } => n.filter(|v| *v > 2.0).map(|v| *rayon = v).is_some(), _ => false },
                "epaisseur" => match rendu { StyleCapteur::Anneau { epaisseur, .. } => n.filter(|v| *v > 0.5).map(|v| *epaisseur = v).is_some(), _ => false },
                "largeur" => match rendu { StyleCapteur::Barre { largeur, .. } | StyleCapteur::Colonne { largeur, .. } => n.filter(|v| *v > 2.0).map(|v| *largeur = v).is_some(), _ => false },
                "hauteur" => match rendu { StyleCapteur::Barre { hauteur, .. } | StyleCapteur::Colonne { hauteur, .. } => n.filter(|v| *v > 0.5).map(|v| *hauteur = v).is_some(), _ => false },
                "min" => n.map(|v| *min = v).is_some(),
                "max" => n.map(|v| *max = v).is_some(),
                "decimales" => n.filter(|v| *v >= 0.0 && *v <= 3.0).map(|v| *decimales = v as u8).is_some(),
                "suffixe" => { *suffixe = valeur.to_string(); true }
                "libelle" => { *libelle = valeur.to_string(); true }
                "couleur" => coul.map(|v| *couleur = v).is_some(),
                "couleur_piste" => coul.map(|v| *couleur_piste = v).is_some(),
                "seuil0" | "seuil1" => {
                    let k = if cle == "seuil0" { 0 } else { 1 };
                    if valeur.trim().is_empty() {
                        if k < seuils.len() { seuils.remove(k); }
                        return true;
                    }
                    let Some(v) = n else { return false };
                    if k < seuils.len() {
                        seuils[k].a_partir_de = v;
                    } else {
                        let defaut = if seuils.is_empty() { Couleur::rgb(0xff, 0xb4, 0x54) } else { Couleur::rgb(0xff, 0x6b, 0x6b) };
                        seuils.push(Seuil { a_partir_de: v, couleur: defaut });
                    }
                    seuils.sort_by(|a, b| a.a_partir_de.total_cmp(&b.a_partir_de));
                    true
                }
                "couleur_seuil0" | "couleur_seuil1" => {
                    let k = if cle == "couleur_seuil0" { 0 } else { 1 };
                    match (seuils.get_mut(k), coul) { (Some(s), Some(c)) => { s.couleur = c; true } _ => false }
                }
                _ => false,
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editeur_test() -> (tempfile::TempDir, Editeur) {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("t")).unwrap();
        let theme = crate::ui::bibliotheque::theme_modele("Essai");
        theme.enregistrer(&d.path().join("t").join("theme.json")).unwrap();
        let e = Editeur::ouvrir(d.path(), "t").unwrap();
        (d, e)
    }

    #[test]
    fn ajouter_glisser_annuler() {
        let (_d, mut e) = editeur_test();
        let n = e.theme.calques.len();
        assert!(e.ajouter("anneau"));
        assert_eq!(e.theme.calques.len(), n + 1);
        assert_eq!(e.vers_ui(e.selection), 0, "le nouveau calque est en haut de la liste");
        e.rendre(0, &valeurs_demo()).expect("rendu");
        let (x, y) = (e.theme.calques[n].x, e.theme.calques[n].y);
        e.aimant = false;
        e.appuyer(x, y, false);
        assert_eq!(e.selection, Some(n));
        assert!(e.glisser(10.4, -5.6));
        e.relacher();
        assert_eq!((e.theme.calques[n].x, e.theme.calques[n].y), (x + 10.0, y - 6.0));
        assert!(e.annuler());
        assert_eq!((e.theme.calques[n].x, e.theme.calques[n].y), (x, y));
        assert!(e.annuler());
        assert_eq!(e.theme.calques.len(), n);
        assert!(e.retablir());
        assert_eq!(e.theme.calques.len(), n + 1);
    }

    #[test]
    fn proprietes_et_modification() {
        let (_d, mut e) = editeur_test();
        e.ajouter("anneau");
        let p = e.proprietes();
        assert!(p.iter().any(|p| p.cle == "rayon" && p.valeur == "50"));
        assert!(e.modifier("rayon", "60"));
        assert!(!e.modifier("rayon", "abc"), "valeur invalide ignorée");
        assert!(e.modifier("style", "Barre"));
        assert!(e.proprietes().iter().any(|p| p.cle == "largeur"));
        assert!(e.modifier("capteur", "Pompe (pompe)"));
        if let Contenu::Capteur { capteur, suffixe, .. } = &e.theme.calques.last().unwrap().contenu {
            assert_eq!(capteur, "pompe");
            assert_eq!(suffixe, " tr/min");
        } else { panic!() }
        assert!(e.modifier("seuil0", "2000"));
        assert!(e.modifier_couleur("couleur_seuil0", Couleur::rgb(255, 0, 0)));
        // Saisies rapprochées d'une même propriété = une seule annulation
        e.modifier("x", "1");
        e.modifier("x", "12");
        e.modifier("x", "123");
        e.annuler();
        assert_ne!(e.theme.calques.last().unwrap().x, 1.0);
    }

    #[test]
    fn fond_et_forme() {
        let (_d, mut e) = editeur_test();
        e.selection = None;
        assert!(e.modifier("fond_type", "Couleur"));
        assert!(e.modifier("fond_couleur", "#102030"));
        assert!(matches!(e.theme.fond, Fond::Couleur { couleur } if couleur == Couleur::rgb(0x10, 0x20, 0x30)));
        assert!(e.modifier("forme", "Portrait 240 × 320"));
        assert_eq!((e.theme.largeur, e.theme.hauteur), (240, 320));
        let img = e.rendre(0, &valeurs_demo()).unwrap();
        assert_eq!((img.largeur, img.hauteur), (240 * super::super::ECHELLE_APERCU, 320 * super::super::ECHELLE_APERCU));
        e.enregistrer().unwrap();
        assert!(!e.modifie);
    }

    #[test]
    fn aimantation_et_alignement() {
        let (_d, mut e) = editeur_test();
        e.theme.calques.clear();
        e.ajouter("panneau"); // 140 × 90, centré
        e.rendre(0, &valeurs_demo());
        let (x0, y0) = (e.theme.calques[0].x, e.theme.calques[0].y);
        assert_eq!((x0, y0), (90.0, 75.0));
        e.appuyer(x0 + 5.0, y0 + 5.0, false);
        // 3 px de trop : ramené au centre de l'écran par l'aimant
        e.glisser(3.0, 30.0);
        assert_eq!(e.theme.calques[0].x, 90.0);
        assert!(e.guides.iter().any(|(v, p)| *v && *p == 160.0));
        e.relacher();
        assert!(e.guides.is_empty());
        e.aimant = false;
        e.appuyer(x0 + 5.0, y0 + 35.0, false);
        e.glisser(3.0, 0.0);
        assert_eq!(e.theme.calques[0].x, 93.0);
        e.relacher();
        assert!(e.aligner("droite"));
        let (bx, _, bl, _) = e.boite(0).unwrap();
        assert_eq!(bx + bl, 320.0 - MARGE);
        assert!(e.aligner("centre"));
        assert_eq!((e.theme.calques[0].x, e.theme.calques[0].y), (90.0, 75.0));
    }

    #[test]
    fn redimensionner_par_les_coins() {
        let (_d, mut e) = editeur_test();
        e.theme.calques.clear();
        e.ajouter("anneau"); // centre (160, 120), rayon 50, épaisseur 10 : cadre 110 × 110
        e.rendre(0, &valeurs_demo());
        let (bx, by, bl, _) = e.boite(0).unwrap();
        assert_eq!(bl, 110.0);
        // Coin bas-droite tiré de 22 px : 20 % plus grand, coin haut-gauche fixe
        e.redim_debut(3);
        assert!(e.redimensionner(22.0, 5.0, false));
        e.redim_fin();
        if let Contenu::Capteur { rendu: StyleCapteur::Anneau { rayon, epaisseur }, .. } = &e.theme.calques[0].contenu {
            assert_eq!((*rayon, *epaisseur), (60.0, 12.0));
        } else { panic!() }
        let (nbx, nby, nbl, _) = e.boite(0).unwrap();
        assert!((nbx - bx).abs() < 0.6 && (nby - by).abs() < 0.6, "le coin opposé ne bouge pas");
        assert!((nbl - 132.0).abs() < 0.6);
        assert!(e.annuler());
        // Panneau : largeur et hauteur indépendantes, coin haut-gauche tiré
        e.ajouter("panneau");
        e.rendre(0, &valeurs_demo());
        e.redim_debut(0);
        e.redimensionner(-10.0, 20.0, false);
        e.redim_fin();
        if let Contenu::Rectangle { largeur, hauteur, .. } = &e.theme.calques[1].contenu {
            assert_eq!((*largeur, *hauteur), (150.0, 70.0));
        } else { panic!() }
        assert_eq!((e.theme.calques[1].x, e.theme.calques[1].y), (80.0, 95.0));
    }

    #[test]
    fn selection_multiple_et_groupes() {
        let (_d, mut e) = editeur_test();
        e.theme.calques.clear();
        e.ajouter("panneau");
        e.ajouter("texte");
        e.ajouter("heure");
        e.rendre(0, &valeurs_demo());
        e.choisir_ui(0, false); // heure
        e.choisir_ui(2, true); // + panneau (Ctrl)
        assert_eq!(e.selectionnes(), vec![0, 2]);
        assert!(e.grouper());
        // Un clic simple sur un membre prend tout le groupe
        e.choisir_ui(1, false);
        assert_eq!(e.selectionnes(), vec![1]);
        e.choisir_ui(0, false);
        assert_eq!(e.selectionnes(), vec![0, 2]);
        // Le groupe se déplace d'un bloc
        let avant: Vec<(f32, f32)> = e.theme.calques.iter().map(|c| (c.x, c.y)).collect();
        e.aimant = false;
        let (bx, by, _, _) = e.boite(2).unwrap();
        e.appuyer(bx + 2.0, by + 2.0, false);
        assert!(e.glisser(10.0, 5.0));
        e.relacher();
        assert_eq!((e.theme.calques[0].x, e.theme.calques[0].y), (avant[0].0 + 10.0, avant[0].1 + 5.0));
        assert_eq!((e.theme.calques[2].x, e.theme.calques[2].y), (avant[2].0 + 10.0, avant[2].1 + 5.0));
        assert_eq!((e.theme.calques[1].x, e.theme.calques[1].y), avant[1], "le texte hors du groupe ne bouge pas");
        // Copie du groupe = nouveau groupe, puis suppression des deux copies
        e.dupliquer();
        assert_eq!(e.theme.calques.len(), 5);
        assert!(e.selection_groupee());
        assert_ne!(e.theme.calques[3].groupe, e.theme.calques[0].groupe);
        e.supprimer();
        assert_eq!(e.theme.calques.len(), 3);
        e.choisir_ui(0, false);
        assert!(e.degrouper());
        e.choisir_ui(0, false);
        assert_eq!(e.selectionnes().len(), 1);
    }

    #[test]
    fn cadre_de_selection_et_groupe_redimensionne() {
        let (_d, mut e) = editeur_test();
        e.theme.calques.clear();
        e.ajouter("musique");
        e.rendre(0, &valeurs_demo());
        let b = e.boite_selection().unwrap();
        // Cadre depuis le coin haut gauche de l'écran jusqu'au milieu du bloc
        e.appuyer(1.0, 1.0, false);
        assert!(e.selectionnes().is_empty());
        assert!(e.glisser(b.0 + b.2 / 2.0, b.1 + 10.0));
        assert!(!e.selectionnes().is_empty(), "le cadre touche le titre");
        e.relacher();
        assert!(e.cadre_lasso.is_none());
        // Groupe entier, agrandi par le coin bas droit : tout double
        e.choisir_plage(0, 3);
        assert_eq!(e.selectionnes(), vec![0, 1, 2, 3]);
        let taille = |e: &Editeur| match &e.theme.calques[1].contenu { Contenu::Texte { style, .. } => style.taille, _ => 0.0 };
        let avant = taille(&e);
        e.redim_debut(3);
        assert!(e.redimensionner(b.2, b.3, true));
        e.redim_fin();
        assert!((taille(&e) - avant * 2.0).abs() < 1.0, "{} -> {}", avant, taille(&e));
        match &e.theme.calques[3].contenu {
            Contenu::Capteur { rendu: StyleCapteur::Barre { largeur, .. }, .. } => assert_eq!(*largeur, 448.0),
            c => panic!("{c:?}"),
        }
        assert_eq!((e.theme.calques[0].x, e.theme.calques[0].y), (b.0, b.1), "le coin opposé ne bouge pas");
    }

    #[test]
    fn ordre_des_calques() {
        let (_d, mut e) = editeur_test();
        e.ajouter("texte");
        e.ajouter("heure");
        let haut = e.theme.calques.len() - 1;
        e.choisir_ui(1, false); // le texte, juste sous l'heure
        assert_eq!(e.selection, Some(haut - 1));
        e.monter();
        assert_eq!(e.selection, Some(haut));
        assert!(matches!(e.theme.calques[haut].contenu, Contenu::Texte { .. }));
        e.supprimer();
        assert!(matches!(e.theme.calques.last().unwrap().contenu, Contenu::Horloge { .. }));
    }
}
