//! Format des thèmes Cryo (fichier `theme.json` + ses ressources à côté).
//!
//! Un thème = un fond + une pile de calques dessinés dans l'ordre. Les
//! chemins de fichiers sont relatifs au dossier du thème, pour qu'un thème
//! se partage en copiant simplement son dossier.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::couleur::Couleur;
use crate::erreur::{fichier, Erreur, Resultat};

pub const VERSION_FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub nom: String,
    #[serde(default = "version_format")]
    pub version: u32,
    /// Taille du canevas : 320x240 en paysage, 240x320 en portrait.
    #[serde(default = "largeur_defaut")]
    pub largeur: u32,
    #[serde(default = "hauteur_defaut")]
    pub hauteur: u32,
    pub fond: Fond,
    #[serde(default)]
    pub calques: Vec<Calque>,
}

fn version_format() -> u32 { VERSION_FORMAT }
fn largeur_defaut() -> u32 { 320 }
fn hauteur_defaut() -> u32 { 240 }
fn vrai() -> bool { true }
fn largeur_ligne() -> f32 { 140.0 }
fn est_largeur_ligne(v: &f32) -> bool { *v == 140.0 }
fn un() -> f32 { 1.0 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Fond {
    Couleur { couleur: Couleur },
    /// Dégradé vertical.
    Degrade { haut: Couleur, bas: Couleur },
    /// Image fixe (PNG, JPEG, WebP, BMP), recadrée pour remplir l'écran.
    Image { fichier: String },
    /// Animation pré-calculée (.cryoanim), issue d'un GIF ou d'une vidéo.
    Animation { fichier: String },
    /// Aux couleurs de la pochette en cours (façon Spotify) : `source` vaut
    /// « musique » ou « video » ; `style` « degrade » (couleur dominante) ou
    /// « flou » (la pochette elle-même, très floutée et assombrie).
    /// Avec `source` « rgb » : l'effet RGB du PC en direct (style « lumiere »
    /// pour l'image agrandie telle quelle).
    Pochette {
        #[serde(default = "source_musique")]
        source: String,
        #[serde(default = "style_degrade")]
        style: String,
    },
}

fn source_musique() -> String { "musique".into() }
fn style_degrade() -> String { "degrade".into() }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calque {
    #[serde(default)]
    pub nom: String,
    #[serde(default = "vrai")]
    pub visible: bool,
    /// Point d'ancrage (coin haut gauche, ou centre pour les anneaux).
    pub x: f32,
    pub y: f32,
    #[serde(default = "un")]
    pub opacite: f32,
    /// Numéro de groupe dans l'éditeur (0 = aucun) : les calques d'un même
    /// groupe se sélectionnent et se déplacent ensemble.
    #[serde(default, skip_serializing_if = "est_zero_u32")]
    pub groupe: u32,
    #[serde(flatten)]
    pub contenu: Contenu,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignement {
    #[default]
    Gauche,
    Centre,
    Droite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Police {
    Normale,
    #[default]
    Grasse,
    /// Chasse fixe (style terminal, dessins ASCII)
    Mono,
    /// Gros pixels carrés (horloge façon écran LED), 3 × 5 cases par caractère
    Pixel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleTexte {
    #[serde(default = "taille_texte")]
    pub taille: f32,
    #[serde(default = "blanc")]
    pub couleur: Couleur,
    #[serde(default)]
    pub police: Police,
    #[serde(default)]
    pub alignement: Alignement,
}

fn taille_texte() -> f32 { 18.0 }
fn blanc() -> Couleur { Couleur::BLANC }

impl Default for StyleTexte {
    fn default() -> Self {
        Self { taille: taille_texte(), couleur: Couleur::BLANC, police: Police::Grasse, alignement: Alignement::Gauche }
    }
}

/// Couleur qui change selon la valeur (ex. vert < 70 °C < orange < 85 °C < rouge).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seuil {
    pub a_partir_de: f32,
    pub couleur: Couleur,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "style", rename_all = "snake_case")]
pub enum StyleCapteur {
    /// Juste la valeur, en texte.
    Texte,
    /// Jauge circulaire de 270°, valeur au centre ; (x, y) = centre.
    Anneau { rayon: f32, epaisseur: f32 },
    /// Barre horizontale ; (x, y) = coin haut gauche.
    Barre { largeur: f32, hauteur: f32 },
    /// Barre verticale qui se remplit vers le haut ; (x, y) = coin haut gauche.
    Colonne { largeur: f32, hauteur: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Contenu {
    /// Superposition PNG (transparence respectée).
    Image {
        fichier: String,
        #[serde(default)]
        largeur: Option<f32>,
        #[serde(default)]
        hauteur: Option<f32>,
    },
    /// GIF ou vidéo pré-calculé (.cryoanim) posé comme un calque : on peut
    /// le déplacer et changer sa taille ; (x, y) = coin haut gauche.
    Animation {
        fichier: String,
        largeur: f32,
        hauteur: f32,
    },
    /// Image fournie en direct par Cryo : pochette de la musique
    /// (`musique.pochette`), miniature de la vidéo (`video.pochette`)…
    /// Remplit le cadre (recadrée), coins arrondis de `rayon`.
    Pochette {
        source: String,
        largeur: f32,
        hauteur: f32,
        #[serde(default)]
        rayon: f32,
    },
    /// Salon vocal Discord : avatars ronds des membres (grille), anneau de
    /// `couleur_parole` autour de ceux qui parlent, pseudos dessous.
    /// (x, y) = coin haut gauche de la grille.
    Vocal {
        /// Diamètre d'un avatar
        taille: f32,
        colonnes: u32,
        /// Membres affichés au plus
        max: u32,
        espacement: f32,
        couleur_parole: Couleur,
        #[serde(default = "vrai")]
        noms: bool,
        texte: StyleTexte,
        /// Une ligne par membre (avatar puis pseudo) au lieu d'une grille.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        liste: bool,
        /// Largeur d'une ligne en mode liste.
        #[serde(default = "largeur_ligne", skip_serializing_if = "est_largeur_ligne")]
        largeur_ligne: f32,
    },
    /// Panneau plein, éventuellement arrondi et semi-transparent.
    Rectangle {
        largeur: f32,
        hauteur: f32,
        couleur: Couleur,
        #[serde(default)]
        rayon: f32,
        /// Contour fin (0 = aucun), style « fenêtre de terminal »
        #[serde(default, skip_serializing_if = "est_zero")]
        contour: f32,
        #[serde(default = "transparent", skip_serializing_if = "est_transparent")]
        couleur_contour: Couleur,
    },
    Texte {
        texte: String,
        #[serde(flatten)]
        style: StyleTexte,
    },
    /// Heure / date ; format : HH mm ss dd MM yyyy, dddd (jour), MMMM (mois).
    Horloge {
        #[serde(default = "format_heure")]
        format: String,
        #[serde(flatten)]
        style: StyleTexte,
    },
    Capteur {
        /// Identifiant, ex. "cpu.charge", "cpu.temperature", "ram.pourcentage".
        capteur: String,
        #[serde(flatten)]
        rendu: StyleCapteur,
        #[serde(default)]
        min: f32,
        #[serde(default = "cent")]
        max: f32,
        #[serde(default)]
        decimales: u8,
        /// Texte après la valeur, ex. "°", " %", " tr/min".
        #[serde(default)]
        suffixe: String,
        /// Petit libellé (ex. "CPU") sous la valeur des anneaux.
        #[serde(default)]
        libelle: String,
        #[serde(default = "couleur_jauge")]
        couleur: Couleur,
        #[serde(default = "couleur_piste")]
        couleur_piste: Couleur,
        #[serde(default)]
        seuils: Vec<Seuil>,
        #[serde(default)]
        texte: StyleTexte,
    },
}

fn format_heure() -> String { "HH:mm".into() }
fn cent() -> f32 { 100.0 }
fn couleur_jauge() -> Couleur { Couleur::rgb(0x3e, 0xc7, 0xff) }
fn couleur_piste() -> Couleur { Couleur::rgba(255, 255, 255, 40) }

impl Theme {
    pub fn charger(chemin: &Path) -> Resultat<Self> {
        let txt = std::fs::read_to_string(chemin).map_err(|e| fichier(chemin, e))?;
        let t: Theme = serde_json::from_str(&txt).map_err(|e| Erreur::Theme(format!("{}: {e}", chemin.display())))?;
        t.verifier()?;
        Ok(t)
    }

    pub fn enregistrer(&self, chemin: &Path) -> Resultat<()> {
        let txt = serde_json::to_string_pretty(self).expect("thème sérialisable");
        std::fs::write(chemin, txt).map_err(|e| fichier(chemin, e))
    }

    pub fn verifier(&self) -> Resultat<()> {
        let ok = matches!((self.largeur, self.hauteur), (320, 240) | (240, 320));
        if !ok {
            return Err(Erreur::Theme(format!("taille {}x{} : 320x240 ou 240x320 attendu", self.largeur, self.hauteur)));
        }
        if self.version > VERSION_FORMAT {
            return Err(Erreur::Theme(format!("format v{} trop récent pour cette version de Cryo", self.version)));
        }
        Ok(())
    }
}

fn est_zero(v: &f32) -> bool {
    *v == 0.0
}

fn transparent() -> Couleur {
    Couleur::rgba(0, 0, 0, 0)
}

fn est_transparent(c: &Couleur) -> bool {
    c.a == 0
}

fn est_zero_u32(v: &u32) -> bool {
    *v == 0
}
