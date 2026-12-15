use thiserror::Error;

/// Erreurs de Cryo, avec des messages lisibles par l'utilisateur.
#[derive(Debug, Error)]
pub enum Erreur {
    #[error("aucun écran Thermalright compatible n'est branché")]
    EcranIntrouvable,

    #[error("impossible d'ouvrir l'écran : {0}")]
    Ouverture(String),

    #[error("la poignée de main a échoué : {0}")]
    PoigneeDeMain(String),

    #[error("échec de l'envoi USB : {0}")]
    Envoi(String),

    #[error("image de {recu_l}x{recu_h} au lieu de {attendu_l}x{attendu_h}")]
    TailleImage { attendu_l: u32, attendu_h: u32, recu_l: u32, recu_h: u32 },

    #[error("écran non pris en charge pour l'instant : {0}")]
    NonPrisEnCharge(String),
}

pub type Resultat<T> = Result<T, Erreur>;
