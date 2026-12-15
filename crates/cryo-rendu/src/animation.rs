//! Fonds animés pré-calculés (format `.cryoanim`).
//!
//! Un GIF ou une vidéo est converti **une seule fois** : chaque image est
//! mise à la taille de l'écran puis compressée en JPEG (qualité 92 : l'écran
//! étant en RGB565, la perte est invisible). À la lecture, l'image du moment
//! est lue **sur le disque** et décodée (~1 ms) : la mémoire utilisée ne
//! dépend pas de la durée de la vidéo.
//!
//! Format v2 : `CRYOANIM` | version u32 | largeur u32 | hauteur u32 | n u32 |
//! n × durée (ms, u32) | n × taille (u32) | n × image JPEG.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::imageops::FilterType;
use image::{AnimationDecoder, ImageDecoder, RgbaImage};

use crate::erreur::{fichier, Erreur, Resultat};

const MAGIC: &[u8; 8] = b"CRYOANIM";
const VERSION: u32 = 2;
const QUALITE_JPEG: u8 = 92;

#[derive(Debug)]
enum Source {
    /// Pendant une conversion : images JPEG en mémoire.
    Memoire(Vec<Vec<u8>>),
    /// Après chargement : seules les positions sont en mémoire.
    Fichier { f: File, positions: Vec<(u64, u32)> },
}

#[derive(Debug)]
pub struct Animation {
    pub largeur: u32,
    pub hauteur: u32,
    pub durees_ms: Vec<u32>,
    source: Source,
    total_ms: u64,
    // Dernière image décodée (RGB), pour ne pas la redécoder
    derniere: Option<(usize, Vec<u8>)>,
    tampon: Vec<u8>,
}

impl Animation {
    pub fn nouvelle(largeur: u32, hauteur: u32) -> Self {
        Self { largeur, hauteur, durees_ms: vec![], source: Source::Memoire(vec![]), total_ms: 0,
               derniere: None, tampon: vec![] }
    }

    /// Ajoute une image RGB (largeur × hauteur × 3 octets).
    pub fn ajouter(&mut self, rgb: &[u8], duree_ms: u32) {
        debug_assert_eq!(rgb.len(), (self.largeur * self.hauteur * 3) as usize);
        let mut jpeg = Vec::with_capacity(32 * 1024);
        JpegEncoder::new_with_quality(&mut jpeg, QUALITE_JPEG)
            .encode(rgb, self.largeur, self.hauteur, image::ExtendedColorType::Rgb8)
            .expect("encodage JPEG en mémoire");
        match &mut self.source {
            Source::Memoire(v) => v.push(jpeg),
            Source::Fichier { .. } => panic!("animation chargée depuis un fichier : lecture seule"),
        }
        let duree_ms = duree_ms.max(1);
        self.durees_ms.push(duree_ms);
        self.total_ms += duree_ms as u64;
    }

    pub fn nb_images(&self) -> usize {
        self.durees_ms.len()
    }

    pub fn duree_totale_ms(&self) -> u64 {
        self.total_ms
    }

    /// Taille des images compressées (sur disque).
    pub fn taille_octets(&self) -> usize {
        match &self.source {
            Source::Memoire(v) => v.iter().map(Vec::len).sum(),
            Source::Fichier { positions, .. } => positions.iter().map(|p| p.1 as usize).sum(),
        }
    }

    /// Indice de l'image à afficher au temps `t_ms` (lecture en boucle).
    pub fn indice(&self, t_ms: u64) -> usize {
        if self.total_ms == 0 {
            return 0;
        }
        let mut t = t_ms % self.total_ms;
        for (i, &d) in self.durees_ms.iter().enumerate() {
            if t < d as u64 {
                return i;
            }
            t -= d as u64;
        }
        self.durees_ms.len() - 1
    }

    /// Image RGB n° `i` (décodée, gardée si redemandée).
    pub fn image(&mut self, i: usize) -> Resultat<&[u8]> {
        if self.derniere.as_ref().map(|(j, _)| *j) != Some(i) {
            if i >= self.nb_images() {
                return Err(Erreur::Animation(format!("image {i} absente")));
            }
            let jpeg: &[u8] = match &mut self.source {
                Source::Memoire(v) => &v[i],
                Source::Fichier { f, positions } => {
                    let (pos, taille) = positions[i];
                    self.tampon.resize(taille as usize, 0);
                    f.seek(SeekFrom::Start(pos)).and_then(|_| f.read_exact(&mut self.tampon))
                        .map_err(|e| Erreur::Animation(format!("lecture de l'image {i} : {e}")))?;
                    &self.tampon
                }
            };
            let dec = JpegDecoder::new(std::io::Cursor::new(jpeg)).map_err(|e| Erreur::Animation(e.to_string()))?;
            let mut rgb = self.derniere.take().map(|(_, b)| b).unwrap_or_default();
            rgb.resize(dec.total_bytes() as usize, 0);
            dec.read_image(&mut rgb).map_err(|e| Erreur::Animation(e.to_string()))?;
            if rgb.len() != (self.largeur * self.hauteur * 3) as usize {
                return Err(Erreur::Animation(format!("image {i} de taille inattendue")));
            }
            self.derniere = Some((i, rgb));
        }
        Ok(&self.derniere.as_ref().unwrap().1)
    }

    pub fn enregistrer(&self, chemin: &Path) -> Resultat<()> {
        let Source::Memoire(images) = &self.source else {
            return Err(Erreur::Animation("seule une animation convertie peut être enregistrée".into()));
        };
        let mut f = std::io::BufWriter::new(File::create(chemin).map_err(|e| fichier(chemin, e))?);
        let mut ecrire = |b: &[u8]| f.write_all(b).map_err(|e| fichier(chemin, e));
        ecrire(MAGIC)?;
        for v in [VERSION, self.largeur, self.hauteur, images.len() as u32] {
            ecrire(&v.to_le_bytes())?;
        }
        for d in &self.durees_ms {
            ecrire(&d.to_le_bytes())?;
        }
        for img in images {
            ecrire(&(img.len() as u32).to_le_bytes())?;
        }
        for img in images {
            ecrire(img)?;
        }
        f.flush().map_err(|e| fichier(chemin, e))
    }

    /// Ouvre une animation : seul l'index est lu, les images restent sur le disque.
    pub fn charger(chemin: &Path) -> Resultat<Self> {
        let invalide = || Erreur::Animation(format!("{} : fichier tronqué ou invalide", chemin.display()));
        let f = File::open(chemin).map_err(|e| fichier(chemin, e))?;
        let longueur = f.metadata().map_err(|e| fichier(chemin, e))?.len();
        let mut r = BufReader::new(f);
        let lire_u32 = |r: &mut BufReader<File>| -> Resultat<u32> {
            let mut b = [0u8; 4];
            r.read_exact(&mut b).map_err(|_| invalide())?;
            Ok(u32::from_le_bytes(b))
        };
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic).map_err(|_| invalide())?;
        if &magic != MAGIC {
            return Err(invalide());
        }
        let version = lire_u32(&mut r)?;
        if version != VERSION {
            return Err(Erreur::Animation(format!(
                "{} : format v{version}, reconvertis le GIF ou la vidéo", chemin.display())));
        }
        let (l, h, n) = (lire_u32(&mut r)?, lire_u32(&mut r)?, lire_u32(&mut r)?);
        if n == 0 || n > 1_000_000 || l == 0 || h == 0 || l > 4096 || h > 4096 {
            return Err(invalide());
        }
        let durees: Vec<u32> = (0..n).map(|_| lire_u32(&mut r)).collect::<Resultat<_>>()?;
        let tailles: Vec<u32> = (0..n).map(|_| lire_u32(&mut r)).collect::<Resultat<_>>()?;
        let mut pos = 8 + 16 + 8 * n as u64;
        let mut positions = Vec::with_capacity(n as usize);
        for t in tailles {
            positions.push((pos, t));
            pos += t as u64;
        }
        if pos > longueur {
            return Err(invalide());
        }
        let total_ms = durees.iter().map(|&d| d as u64).sum();
        Ok(Self { largeur: l, hauteur: h, durees_ms: durees, source: Source::Fichier { f: r.into_inner(), positions },
                  total_ms, derniere: None, tampon: vec![] })
    }
}

/// Met une image à la taille (l, h) en remplissant et recadrant au centre.
pub fn ajuster(img: &RgbaImage, l: u32, h: u32) -> RgbaImage {
    if img.dimensions() == (l, h) {
        return img.clone();
    }
    let e = (l as f32 / img.width() as f32).max(h as f32 / img.height() as f32);
    let (nl, nh) = (((img.width() as f32 * e).round() as u32).max(l), ((img.height() as f32 * e).round() as u32).max(h));
    let grande = image::imageops::resize(img, nl, nh, FilterType::Lanczos3);
    image::imageops::crop_imm(&grande, (nl - l) / 2, (nh - h) / 2, l, h).to_image()
}

/// RGBA -> RGB sur fond noir (la transparence d'un GIF laisse voir du noir).
fn vers_rgb(img: &RgbaImage) -> Vec<u8> {
    img.pixels()
        .flat_map(|p| {
            let a = p[3] as u32;
            [0, 1, 2].map(|i| ((p[i] as u32 * a + 127) / 255) as u8)
        })
        .collect()
}

/// Convertit un GIF animé en [`Animation`] à la taille de l'écran.
pub fn convertir_gif(entree: &Path, l: u32, h: u32) -> Resultat<Animation> {
    let f = BufReader::new(File::open(entree).map_err(|e| fichier(entree, e))?);
    let dec = image::codecs::gif::GifDecoder::new(f)
        .map_err(|e| Erreur::Image { chemin: entree.into(), detail: e.to_string() })?;
    let mut anim = Animation::nouvelle(l, h);
    for image in dec.into_frames() {
        let image = image.map_err(|e| Erreur::Image { chemin: entree.into(), detail: e.to_string() })?;
        let (num, den) = image.delay().numer_denom_ms();
        let mut ms = if den == 0 { 100 } else { num / den };
        if ms < 20 {
            ms = 100; // comme les navigateurs : un délai de 0-10 ms veut dire « par défaut »
        }
        anim.ajouter(&vers_rgb(&ajuster(image.buffer(), l, h)), ms);
    }
    if anim.nb_images() == 0 {
        return Err(Erreur::Animation("GIF sans image".into()));
    }
    Ok(anim)
}

/// Cherche ffmpeg : à côté de l'exécutable de Cryo, sinon dans le PATH.
pub fn trouver_ffmpeg() -> Option<PathBuf> {
    let nom = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    if let Some(dossier) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        for c in [dossier.join(nom), dossier.join("outils").join(nom)] {
            if c.exists() {
                return Some(c);
            }
        }
    }
    Command::new(nom).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().ok()
        .filter(|s| s.success())
        .map(|_| PathBuf::from(nom))
}

#[derive(Clone, Debug)]
pub struct OptionsVideo {
    /// Images par seconde gardées (l'écran affiche au plus ~12-13 img/s).
    pub ips: u32,
    /// Durée maximale gardée, en secondes (limite la mémoire).
    pub duree_max_s: Option<f32>,
}

impl Default for OptionsVideo {
    fn default() -> Self {
        Self { ips: 12, duree_max_s: Some(120.0) }
    }
}

/// Convertit une vidéo (tout format lu par ffmpeg) en [`Animation`].
/// `progression(n)` est appelée après chaque image convertie.
pub fn convertir_video(entree: &Path, l: u32, h: u32, opts: &OptionsVideo,
                       mut progression: impl FnMut(usize)) -> Resultat<Animation> {
    let ffmpeg = trouver_ffmpeg().ok_or(Erreur::FfmpegAbsent)?;
    if !entree.exists() {
        return Err(fichier(entree, "introuvable"));
    }
    let filtre = format!(
        "fps={ips},scale={l}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={l}:{h}",
        ips = opts.ips.clamp(1, 30)
    );
    let mut cmd = Command::new(&ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"]).arg(entree);
    if let Some(d) = opts.duree_max_s {
        cmd.args(["-t", &format!("{d}")]);
    }
    cmd.args(["-an", "-vf", &filtre, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW : pas de console qui clignote
    }
    let mut enfant = cmd.spawn().map_err(|e| Erreur::Video(format!("lancement de ffmpeg : {e}")))?;
    let mut sortie = enfant.stdout.take().unwrap();
    let mut anim = Animation::nouvelle(l, h);
    let duree = (1000 / opts.ips.clamp(1, 30)).max(1);
    let mut tampon = vec![0u8; (l * h * 3) as usize];
    loop {
        match sortie.read_exact(&mut tampon) {
            Ok(()) => {
                anim.ajouter(&tampon, duree);
                progression(anim.nb_images());
            }
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(Erreur::Video(e.to_string())),
        }
    }
    let mut erreurs = String::new();
    if let Some(mut s) = enfant.stderr.take() {
        let _ = s.read_to_string(&mut erreurs);
    }
    let statut = enfant.wait().map_err(|e| Erreur::Video(e.to_string()))?;
    if !statut.success() || anim.nb_images() == 0 {
        return Err(Erreur::Video(if erreurs.trim().is_empty() {
            "aucune image produite".into()
        } else {
            erreurs.trim().lines().last().unwrap_or("").to_string()
        }));
    }
    Ok(anim)
}

/// Convertit n'importe quel média animé selon son extension.
pub fn convertir(entree: &Path, l: u32, h: u32, opts: &OptionsVideo,
                 progression: impl FnMut(usize)) -> Resultat<Animation> {
    let ext = entree.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "gif" {
        convertir_gif(entree, l, h)
    } else {
        convertir_video(entree, l, h, opts, progression)
    }
}
