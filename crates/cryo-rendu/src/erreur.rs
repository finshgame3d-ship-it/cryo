use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Erreur {
    #[error("fichier introuvable ou illisible : {chemin} ({detail})")]
    Fichier { chemin: PathBuf, detail: String },

    #[error("thème invalide : {0}")]
    Theme(String),

    #[error("image illisible : {chemin} ({detail})")]
    Image { chemin: PathBuf, detail: String },

    #[error("animation invalide : {0}")]
    Animation(String),

    #[error("ffmpeg introuvable : installe-le (winget install ffmpeg) ou place ffmpeg.exe à côté de Cryo")]
    FfmpegAbsent,

    #[error("conversion vidéo ratée : {0}")]
    Video(String),
}

pub type Resultat<T> = Result<T, Erreur>;

pub(crate) fn fichier(chemin: impl Into<PathBuf>, e: impl std::fmt::Display) -> Erreur {
    Erreur::Fichier { chemin: chemin.into(), detail: e.to_string() }
}
