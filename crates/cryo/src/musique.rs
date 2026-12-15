//! Musique et vidéo en cours, lues dans les contrôles média de Windows
//! (aucun compte ni clé). Les deux sont séparées : une vidéo YouTube ne
//! remplace pas le morceau Spotify, et inversement.
//!
//!   {musique.titre} {musique.artiste} {musique.album} {musique.appli}
//!   {musique.etat}  {musique.temps}   {musique.duree}
//!   capteur « musique.progression » (0-100) pour une barre ou un anneau.
//!   Pareil pour la vidéo : {video.titre}, {video.appli}… « video.progression ».

use std::time::Duration;

use cryo_rendu::externes;

pub const VARIABLES: &[(&str, &str)] = &[
    ("musique.titre", "Titre"),
    ("musique.artiste", "Artiste"),
    ("musique.album", "Album"),
    ("musique.appli", "Application (Spotify…)"),
    ("musique.etat", "Lecture / pause"),
    ("musique.temps", "Temps écoulé"),
    ("musique.duree", "Durée"),
];

pub const VARIABLES_VIDEO: &[(&str, &str)] = &[
    ("video.titre", "Titre"),
    ("video.chaine", "Chaîne / auteur"),
    ("video.appli", "Application (YouTube, Netflix…)"),
    ("video.etat", "Lecture / pause"),
    ("video.temps", "Temps écoulé"),
    ("video.duree", "Durée"),
];

/// Musique ou vidéo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    Musique,
    Video,
}

/// Musique ou vidéo ?
/// - Les applis de musique (Spotify, Deezer…) : musique.
/// - Les navigateurs annoncent toujours « musique » à Windows, même pour une
///   vidéo YouTube : on ne les croit pas. Une page qui donne un album
///   (YouTube Music, Deezer web…) ou une chaîne « - Topic » est de la
///   musique, le reste (YouTube, Twitch, Netflix…) de la vidéo.
/// - Les autres applis : le type annoncé par Windows (1 musique, 2 vidéo),
///   sinon vidéo.
pub fn classer(type_windows: i32, appli: &str, artiste: &str, album: &str) -> Genre {
    const MUSIQUE: [&str; 10] = ["Spotify", "Deezer", "Apple Music", "iTunes", "Tidal", "YouTube Music", "foobar2000",
                                 "MusicBee", "Lecteur multimédia", "Amazon Music"];
    const NAVIGATEURS: [&str; 6] = ["Chrome", "Edge", "Firefox", "Opera", "Brave", "Vivaldi"];
    if MUSIQUE.contains(&appli) {
        return Genre::Musique;
    }
    if NAVIGATEURS.contains(&appli) {
        return if !album.trim().is_empty() || artiste.trim_end().ends_with("- Topic") { Genre::Musique } else { Genre::Video };
    }
    match type_windows {
        1 => Genre::Musique,
        _ => Genre::Video,
    }
}

/// Ce que lit la source (pour les tests et l'interface).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Morceau {
    pub titre: String,
    pub artiste: String,
    pub album: String,
    pub appli: String,
    pub en_lecture: bool,
    /// Secondes
    pub position: f64,
    pub duree: f64,
    /// Pochette (fichier image encodé : PNG ou JPEG)
    pub pochette: Option<std::sync::Arc<Vec<u8>>>,
}

/// « 125.4 » -> « 2:05 »
pub fn minutes(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Nom lisible de l'application (« Spotify.exe », « SpotifyAB.SpotifyMusic_… »).
pub fn nom_appli(id: &str) -> String {
    let bas = id.to_lowercase();
    for (motif, nom) in [("spotify", "Spotify"), ("deezer", "Deezer"), ("applemusic", "Apple Music"), ("itunes", "iTunes"),
                         ("tidal", "Tidal"), ("chrome", "Chrome"), ("msedge", "Edge"), ("firefox", "Firefox"),
                         ("opera", "Opera"), ("brave", "Brave"), ("vivaldi", "Vivaldi"), ("vlc", "VLC"), ("zunemusic", "Lecteur multimédia"),
                         ("308046b0af4a39cb", "Firefox"), ("amazon", "Amazon Music"), ("netflix", "Netflix"),
                         ("disney", "Disney+"), ("primevideo", "Prime Video"), ("twitch", "Twitch"),
                         ("youtube", "YouTube Music"), ("foobar", "foobar2000"), ("musicbee", "MusicBee")] {
        if bas.contains(motif) {
            return nom.to_string();
        }
    }
    id.trim_end_matches(".exe").rsplit(['\\', '!']).next().unwrap_or(id).to_string()
}

/// Publie le morceau pour les thèmes (ou efface tout si rien ne joue).
pub fn publier(m: Option<&Morceau>) {
    publier_genre(Genre::Musique, m);
}

/// Publie une musique (`musique.*`) ou une vidéo (`video.*`).
pub fn publier_genre(genre: Genre, m: Option<&Morceau>) {
    let (p, vide) = match genre {
        Genre::Musique => ("musique", crate::langue::t("Aucune musique")),
        Genre::Video => ("video", crate::langue::t("Aucune vidéo")),
    };
    let id = |n: &str| format!("{p}.{n}");
    let Some(m) = m else {
        externes::effacer(&format!("{p}."));
        externes::definir_texte(&id("titre"), vide);
        for n in ["artiste", "chaine", "album", "appli", "etat", "temps", "duree"] {
            externes::definir_texte(&id(n), "");
        }
        return;
    };
    externes::definir_texte(&id("titre"), m.titre.clone());
    externes::definir_texte(&id("artiste"), m.artiste.clone());
    externes::definir_texte(&id("chaine"), m.artiste.clone());
    externes::definir_texte(&id("album"), m.album.clone());
    externes::definir_texte(&id("appli"), m.appli.clone());
    externes::definir_texte(&id("etat"), crate::langue::t(if m.en_lecture { "lecture" } else { "pause" }));
    externes::definir_texte(&id("temps"), minutes(m.position));
    externes::definir_texte(&id("duree"), minutes(m.duree));
    externes::definir_nombre(&id("progression"),
                             (m.duree > 0.0).then(|| (m.position / m.duree * 100.0).clamp(0.0, 100.0) as f32));
}

/// Décode la pochette et la pose pour les thèmes (`musique.pochette`).
fn publier_pochette(genre: Genre, octets: Option<&[u8]>) {
    let id = match genre {
        Genre::Musique => "musique.pochette",
        Genre::Video => "video.pochette",
    };
    externes::definir_image(id, octets.and_then(decoder_pochette));
}

#[cfg(feature = "interface")]
fn decoder_pochette(octets: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(octets).ok()?;
    // Au plus 480 px : assez pour un grand écran, léger en mémoire
    let img = if img.width().max(img.height()) > 480 { img.thumbnail(480, 480) } else { img };
    let rgba = img.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

#[cfg(not(feature = "interface"))]
fn decoder_pochette(_octets: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    None
}

/// Lance le fil qui lit la musique et la vidéo en cours toutes les secondes.
pub fn demarrer() {
    publier_genre(Genre::Musique, None);
    publier_genre(Genre::Video, None);
    std::thread::Builder::new().name("musique".into()).spawn(|| {
        let mut source = imp::Source::nouvelle();
        let mut precedent: (Option<Morceau>, Option<Morceau>) = (None, None);
        loop {
            let (m, v) = source.as_mut().map(|s| s.lire()).unwrap_or((None, None));
            if m != precedent.0 {
                publier_genre(Genre::Musique, m.as_ref());
                if m.as_ref().map(|x| &x.pochette) != precedent.0.as_ref().map(|x| &x.pochette) {
                    publier_pochette(Genre::Musique, m.as_ref().and_then(|x| x.pochette.as_deref()).map(|v| v.as_slice()));
                }
            }
            if v != precedent.1 {
                publier_genre(Genre::Video, v.as_ref());
                if v.as_ref().map(|x| &x.pochette) != precedent.1.as_ref().map(|x| &x.pochette) {
                    publier_pochette(Genre::Video, v.as_ref().and_then(|x| x.pochette.as_deref()).map(|v| v.as_slice()));
                }
            }
            precedent = (m, v);
            std::thread::sleep(Duration::from_millis(1000));
            if source.is_none() {
                std::thread::sleep(Duration::from_secs(30));
                source = imp::Source::nouvelle();
            }
        }
    }).ok();
}

#[cfg(windows)]
mod imp {
    use super::{classer, nom_appli, Genre, Morceau};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Proprietes,
        GlobalSystemMediaTransportControlsSessionManager as Gestionnaire,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as EtatLecture,
    };

    pub struct Source {
        gestionnaire: Gestionnaire,
        /// Dernières pochettes lues : (titre + artiste) -> octets
        pochettes: Vec<(String, std::sync::Arc<Vec<u8>>)>,
    }

    impl Source {
        pub fn nouvelle() -> Option<Self> {
            let g = Gestionnaire::RequestAsync().ok()?.join().ok()?;
            Some(Self { gestionnaire: g, pochettes: Vec::new() })
        }

        /// (musique, vidéo) : pour chaque genre, la session qui joue, sinon
        /// la première en pause.
        pub fn lire(&mut self) -> (Option<Morceau>, Option<Morceau>) {
            let mut musique: Option<Morceau> = None;
            let mut video: Option<Morceau> = None;
            let Ok(sessions) = self.gestionnaire.GetSessions() else { return (None, None) };
            let n = sessions.Size().unwrap_or(0);
            for i in 0..n {
                let Ok(s) = sessions.GetAt(i) else { continue };
                let Some((genre, mut m, props)) = lire_session(&s) else { continue };
                // Pochette : lue une fois par morceau (Windows la redonne à chaque appel)
                let cle = format!("{}\u{1f}{}", m.titre, m.artiste);
                m.pochette = match self.pochettes.iter().find(|(c, _)| *c == cle) {
                    Some((_, p)) => Some(p.clone()),
                    None => {
                        let p = lire_pochette(&props).map(std::sync::Arc::new);
                        if let Some(p) = &p {
                            self.pochettes.push((cle, p.clone()));
                            if self.pochettes.len() > 8 {
                                self.pochettes.remove(0);
                            }
                        }
                        p
                    }
                };
                let place = if genre == Genre::Musique { &mut musique } else { &mut video };
                let mieux = match place {
                    None => true,
                    Some(actuel) => m.en_lecture && !actuel.en_lecture,
                };
                if mieux {
                    *place = Some(m);
                }
            }
            (musique, video)
        }
    }

    /// Octets de l'image (PNG/JPEG) donnée par l'appli, s'il y en a une.
    fn lire_pochette(props: &Proprietes) -> Option<Vec<u8>> {
        use windows::Storage::Streams::DataReader;
        let reference = props.Thumbnail().ok()?;
        let flux = reference.OpenReadAsync().ok()?.join().ok()?;
        let taille = flux.Size().ok()?;
        if taille == 0 || taille > 8 * 1024 * 1024 {
            return None;
        }
        let entree = flux.GetInputStreamAt(0).ok()?;
        let lecteur = DataReader::CreateDataReader(&entree).ok()?;
        let lus = lecteur.LoadAsync(taille as u32).ok()?.join().ok()?;
        let mut octets = vec![0u8; lus as usize];
        lecteur.ReadBytes(&mut octets).ok()?;
        Some(octets)
    }

    fn lire_session(session: &Session) -> Option<(Genre, Morceau, Proprietes)> {
        let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let titre = props.Title().map(|t| t.to_string()).unwrap_or_default();
        if titre.is_empty() {
            return None;
        }
        let infos = session.GetPlaybackInfo().ok();
        let lecture = infos.as_ref()
            .and_then(|i| i.PlaybackStatus().ok())
            .map(|s| s == EtatLecture::Playing)
            .unwrap_or(false);
        let type_windows = infos.as_ref()
            .and_then(|i| i.PlaybackType().ok())
            .and_then(|r| r.Value().ok())
            .map(|t| t.0)
            .unwrap_or(0);
        let (position, duree) = session.GetTimelineProperties().ok()
            .map(|t| {
                // TimeSpan : unités de 100 ns
                let s = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 10_000_000.0;
                (t.Position().map(s).unwrap_or(0.0), t.EndTime().map(s).unwrap_or(0.0))
            })
            .unwrap_or((0.0, 0.0));
        let m = Morceau {
            pochette: None,
            titre,
            artiste: props.Artist().map(|t| t.to_string()).unwrap_or_default(),
            album: props.AlbumTitle().map(|t| t.to_string()).unwrap_or_default(),
            appli: session.SourceAppUserModelId().map(|t| nom_appli(&t.to_string())).unwrap_or_default(),
            en_lecture: lecture,
            position,
            duree,
        };
        Some((classer(type_windows, &m.appli, &m.artiste, &m.album), m, props))
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Morceau;
    pub struct Source;
    impl Source {
        pub fn nouvelle() -> Option<Self> {
            None
        }
        pub fn lire(&mut self) -> (Option<Morceau>, Option<Morceau>) {
            (None, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_minutes() {
        assert_eq!(minutes(125.4), "2:05");
        assert_eq!(nom_appli("Spotify.exe"), "Spotify");
        assert_eq!(nom_appli("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(nom_appli("MSEdge"), "Edge");
    }

    #[test]
    fn musique_et_video_separees() {
        // Une vidéo YouTube dans Chrome est annoncée « musique » (1) par Windows
        assert_eq!(classer(1, "Chrome", "Hardware FR", ""), Genre::Video);
        assert_eq!(classer(1, "Edge", "Daft Punk - Topic", ""), Genre::Musique);
        assert_eq!(classer(1, "Firefox", "Daft Punk", "Discovery"), Genre::Musique);
        assert_eq!(classer(2, "Spotify", "", ""), Genre::Musique);
        assert_eq!(classer(2, "VLC", "", ""), Genre::Video);
        assert_eq!(classer(1, "VLC", "Artiste", ""), Genre::Musique);
        assert_eq!(classer(0, "Netflix", "", ""), Genre::Video);
        assert_eq!(nom_appli("308046B0AF4A39CB"), "Firefox");
        let v = Morceau { titre: "Vidéo".into(), duree: 100.0, position: 50.0, ..Default::default() };
        publier_genre(Genre::Video, Some(&v));
        assert_eq!(externes::texte("video.titre").as_deref(), Some("Vidéo"));
        assert_eq!(externes::nombre("video.progression"), Some(50.0));
        publier_genre(Genre::Video, None);
        assert_eq!(externes::texte("video.titre").as_deref(), Some("Aucune vidéo"));
    }

    #[test]
    fn publication_pour_les_themes() {
        let m = Morceau { titre: "Titre".into(), artiste: "Artiste".into(), en_lecture: true, position: 30.0, duree: 120.0, ..Default::default() };
        publier(Some(&m));
        assert_eq!(externes::texte("musique.temps").as_deref(), Some("0:30"));
        assert_eq!(externes::nombre("musique.progression"), Some(25.0));
        publier(None);
        assert_eq!(externes::texte("musique.titre").as_deref(), Some("Aucune musique"));
        assert_eq!(externes::nombre("musique.progression"), None);
    }
}
