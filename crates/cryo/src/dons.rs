//! Liens de don, affichés dans Paramètres › Soutenir Cryo.
//!
//! À remplir par l'auteur de Cryo. Un lien vide n'est pas affiché ; si tout est
//! vide, la carte « Soutenir Cryo » et le rappel n'apparaissent pas.
//! (Penser à remplir aussi `.github/FUNDING.yml`, pour le bouton « Sponsor » de GitHub.)

/// Page Ko-fi, ex. "https://ko-fi.com/ton-pseudo"
pub const KOFI: &str = "https://ko-fi.com/hexa_dev";
/// Page GitHub Sponsors, ex. "https://github.com/sponsors/ton-pseudo"
pub const GITHUB_SPONSORS: &str = "";
/// Lien PayPal.Me, ex. "https://paypal.me/ton-pseudo"
pub const PAYPAL: &str = "";
/// Adresse Litecoin (commence par L, M ou ltc1)
pub const LITECOIN: &str = "";

/// Personnes à remercier dans « À propos » : une par ligne, dans
/// assets/donateurs.txt (seulement celles qui ont accepté d'y figurer).
pub fn donateurs() -> Vec<&'static str> {
    include_str!("../../../assets/donateurs.txt")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

pub fn configures() -> bool {
    [KOFI, GITHUB_SPONSORS, PAYPAL, LITECOIN].iter().any(|l| !l.trim().is_empty())
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_liste_ignore_les_commentaires() {
        assert!(super::donateurs().iter().all(|n| !n.starts_with('#')));
    }
}
