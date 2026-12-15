//! CSS personnalisé pour la fenêtre de Cryo (à la manière du userChrome.css
//! de Zen/Firefox). Slint n'est pas un moteur web : on lit un sous-ensemble
//! de CSS — des variables `:root` et quelques sélecteurs — qu'on applique aux
//! couleurs, arrondis et police de l'interface.
//!
//! ```css
//! :root {
//!   --accent: #ff4fd8;
//!   --fond: rgba(10, 12, 18, 0.5);
//!   --carte: rgba(255, 255, 255, 0.06);
//!   --rayon: 18px;
//!   --police: "Segoe UI Variable Display";
//! }
//! .barre-laterale { background: linear-gradient(180deg, #ff4fd822, transparent); }
//! ```

use slint::Color;

/// Couleur unie ou dégradé linéaire à deux couleurs (ce que l'interface sait dessiner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinceau {
    pub debut: Color,
    pub fin: Color,
    pub angle: f32,
    pub degrade: bool,
}

/// Ce que le CSS remplace (None = valeur de l'apparence choisie).
#[derive(Clone, Default, Debug)]
pub struct Style {
    pub accent: Option<Color>,
    pub accent_texte: Option<Color>,
    pub fond: Option<Pinceau>,
    pub barre_laterale: Option<Pinceau>,
    pub texte: Option<Color>,
    pub texte2: Option<Color>,
    pub carte: Option<Color>,
    pub bordure: Option<Color>,
    pub champ: Option<Color>,
    pub rayon: Option<f32>,
    pub rayon_petit: Option<f32>,
    pub police: Option<String>,
}

pub const EXEMPLE: &str = r#"/* CSS personnalisé de Cryo
   Variables reconnues dans :root (toutes facultatives) :
     --accent, --accent-texte, --fond, --barre-laterale, --texte,
     --texte-secondaire, --carte, --bordure, --champ, --rayon,
     --rayon-petit, --police
   Sélecteurs reconnus : body, .barre-laterale, .carte, .bouton-principal
   Couleurs : #rgb, #rrggbb, #rrggbbaa, rgb(), rgba(), hsl(), hsla(),
   transparent ; dégradés à deux couleurs : linear-gradient(angle, couleur, couleur) */

:root {
  --accent: #ff4fd8;
  --rayon: 18px;
}

.barre-laterale {
  background: linear-gradient(180deg, #ff4fd818 0%, transparent 100%);
}
"#;

/// Un exemple différent à chaque appel : police, couleurs, arrondis et
/// dégradé tirés parmi des choix prédéfinis (tous valides et lisibles).
pub fn exemple_aleatoire(graine: u64) -> String {
    const POLICES: [&str; 10] = ["Segoe UI Variable Display", "Cascadia Code", "Consolas", "Bahnschrift", "Georgia",
                                 "Trebuchet MS", "Verdana", "Lucida Console", "Candara", "Corbel"];
    // (nom, accent, teinte de la barre, teinte des cartes)
    const PALETTES: [(&str, &str, &str, &str); 10] = [
        ("rose néon", "#ff4fd8", "#ff4fd8", "#ff4fd8"),
        ("menthe", "#3ddc97", "#1f8f6a", "#3ddc97"),
        ("ambre", "#ffb347", "#b8612a", "#ffb347"),
        ("lagon", "#38d1ff", "#1a6fa8", "#38d1ff"),
        ("lavande", "#b4a2ff", "#6b5bd6", "#b4a2ff"),
        ("corail", "#ff7a6b", "#b3423a", "#ff7a6b"),
        ("citron", "#e6f05a", "#8a9a1f", "#e6f05a"),
        ("glacier", "#bfe8ff", "#5f8fb0", "#bfe8ff"),
        ("sakura", "#ffb7d5", "#b06a8a", "#ffb7d5"),
        ("cuivre", "#e08a4f", "#7a4126", "#e08a4f"),
    ];
    const RAYONS: [(u32, u32); 6] = [(4, 2), (8, 4), (10, 6), (14, 8), (18, 10), (24, 12)];
    const ANGLES: [u32; 5] = [180, 160, 135, 200, 90];
    // Petit générateur pseudo-aléatoire (xorshift)
    let mut x = graine | 1;
    let mut tirer = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    let police = POLICES[tirer(POLICES.len())];
    let (nom, accent, barre, carte) = PALETTES[tirer(PALETTES.len())];
    let (rayon, rayon_petit) = RAYONS[tirer(RAYONS.len())];
    let angle = ANGLES[tirer(ANGLES.len())];
    let force_barre = [18, 24, 30, 40][tirer(4)];
    let force_carte = [8, 10, 14][tirer(3)];
    let force_bord = [30, 40, 55][tirer(3)];
    format!(r#"/* CSS personnalisé de Cryo — exemple « {nom} », police {police}
   (« Exemple » en donne un nouveau à chaque clic)
   Variables reconnues dans :root (toutes facultatives) :
     --accent, --accent-texte, --fond, --barre-laterale, --texte,
     --texte-secondaire, --carte, --bordure, --champ, --rayon,
     --rayon-petit, --police
   Sélecteurs reconnus : body, .barre-laterale, .carte, .bouton-principal
   Couleurs : #rgb, #rrggbb, #rrggbbaa, rgb(), rgba(), hsl(), hsla(),
   transparent ; dégradés à deux couleurs : linear-gradient(angle, couleur, couleur) */

:root {{
  --accent: {accent};
  --rayon: {rayon}px;
  --rayon-petit: {rayon_petit}px;
  --police: "{police}";
  --carte: {carte}{force_carte:02x};
  --bordure: {accent}{force_bord:02x};
}}

.barre-laterale {{
  background: linear-gradient({angle}deg, {barre}{force_barre:02x} 0%, transparent 100%);
}}
"#)
}

/// Lit le CSS : renvoie le style et la liste des problèmes (avec la ligne).
pub fn analyser(source: &str) -> (Style, Vec<String>) {
    let mut style = Style::default();
    let mut erreurs = Vec::new();
    let texte = sans_commentaires(source);
    let ligne_de = |pos: usize| texte[..pos.min(texte.len())].matches('\n').count() + 1;

    let mut reste = 0;
    while let Some(ouvre) = texte[reste..].find('{') {
        let ouvre = reste + ouvre;
        let Some(ferme) = texte[ouvre..].find('}') else {
            erreurs.push(format!("ligne {} : accolade « {{ » jamais fermée", ligne_de(ouvre)));
            break;
        };
        let ferme = ouvre + ferme;
        let selecteurs = texte[reste..ouvre].trim().to_string();
        let corps = &texte[ouvre + 1..ferme];
        let mut pos = ouvre + 1;
        for brut in corps.split(';') {
            let debut = pos + (brut.len() - brut.trim_start().len());
            pos += brut.len() + 1;
            let decl = brut.trim();
            if decl.is_empty() {
                continue;
            }
            let ligne = ligne_de(debut);
            let Some((prop, valeur)) = decl.split_once(':') else {
                erreurs.push(format!("ligne {ligne} : « {decl} » n'est pas de la forme propriété: valeur"));
                continue;
            };
            let (prop, valeur) = (prop.trim().to_lowercase(), valeur.trim().trim_end_matches("!important").trim());
            for sel in selecteurs.split(',').map(str::trim) {
                if let Err(e) = appliquer(&mut style, sel, &prop, valeur) {
                    erreurs.push(format!("ligne {ligne} : {e}"));
                }
            }
        }
        reste = ferme + 1;
    }
    if !texte[reste..].trim().is_empty() {
        erreurs.push(format!("ligne {} : texte en dehors d'un bloc {{ … }}", ligne_de(reste)));
    }
    (style, erreurs)
}

fn sans_commentaires(s: &str) -> String {
    // Les commentaires sont remplacés par des espaces (mêmes retours à la ligne)
    let mut r = String::with_capacity(s.len());
    let mut reste = s;
    while let Some(i) = reste.find("/*") {
        r.push_str(&reste[..i]);
        match reste[i + 2..].find("*/") {
            Some(j) => {
                r.extend(reste[i..i + 2 + j + 2].chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
                reste = &reste[i + 2 + j + 2..];
            }
            None => {
                reste = "";
            }
        }
    }
    r.push_str(reste);
    r
}

/// Associe (sélecteur, propriété) à une variable de l'interface.
fn variable(selecteur: &str, prop: &str) -> Option<&'static str> {
    Some(match (selecteur, prop) {
        (":root" | "*" | "html", p) if p.starts_with("--") => return VARIABLES.iter().find(|v| **v == p).copied(),
        ("body" | ".fenetre", "background" | "background-color") => "--fond",
        ("body" | ".fenetre", "color") => "--texte",
        ("body" | ".fenetre", "font-family") => "--police",
        (".barre-laterale", "background" | "background-color") => "--barre-laterale",
        (".carte", "background" | "background-color") => "--carte",
        (".carte", "border-color") => "--bordure",
        (".carte", "border-radius") => "--rayon",
        (".bouton-principal", "background" | "background-color") => "--accent",
        (".bouton-principal", "color") => "--accent-texte",
        (".bouton", "border-radius" ) => "--rayon-petit",
        (".champ", "background" | "background-color") => "--champ",
        _ => return None,
    })
}

const VARIABLES: &[&str] = &["--accent", "--accent-texte", "--fond", "--barre-laterale", "--texte", "--texte-secondaire",
                             "--carte", "--bordure", "--champ", "--rayon", "--rayon-petit", "--police"];

fn appliquer(style: &mut Style, selecteur: &str, prop: &str, valeur: &str) -> Result<(), String> {
    let Some(var) = variable(selecteur, prop) else {
        return Err(if prop.starts_with("--") {
            format!("variable inconnue « {prop} » (connues : {})", VARIABLES.join(", "))
        } else {
            format!("« {prop} » n'est pas pris en charge pour « {selecteur} »")
        });
    };
    let couleur = || couleur(valeur).ok_or_else(|| format!("couleur illisible « {valeur} »"));
    let pinceau = || pinceau(valeur).ok_or_else(|| format!("couleur ou dégradé illisible « {valeur} »"));
    let longueur = || {
        valeur.trim_end_matches("px").trim().parse::<f32>().ok().filter(|v| (0.0..=100.0).contains(v))
            .ok_or_else(|| format!("longueur illisible « {valeur} » (ex. 14px)"))
    };
    match var {
        "--accent" => style.accent = Some(couleur()?),
        "--accent-texte" => style.accent_texte = Some(couleur()?),
        "--fond" => style.fond = Some(pinceau()?),
        "--barre-laterale" => style.barre_laterale = Some(pinceau()?),
        "--texte" => style.texte = Some(couleur()?),
        "--texte-secondaire" => style.texte2 = Some(couleur()?),
        "--carte" => style.carte = Some(couleur()?),
        "--bordure" => style.bordure = Some(couleur()?),
        "--champ" => style.champ = Some(couleur()?),
        "--rayon" => style.rayon = Some(longueur()?),
        "--rayon-petit" => style.rayon_petit = Some(longueur()?),
        "--police" => {
            let p = valeur.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_string();
            if p.is_empty() {
                return Err("police vide".into());
            }
            style.police = Some(p);
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// Couleur CSS : #rgb, #rgba, #rrggbb, #rrggbbaa, rgb(), rgba(), hsl(), hsla(), transparent, quelques noms.
pub fn couleur(v: &str) -> Option<Color> {
    let v = v.trim().to_lowercase();
    match v.as_str() {
        "transparent" => return Some(Color::from_argb_u8(0, 0, 0, 0)),
        "white" | "blanc" => return Some(Color::from_rgb_u8(255, 255, 255)),
        "black" | "noir" => return Some(Color::from_rgb_u8(0, 0, 0)),
        _ => {}
    }
    if let Some(h) = v.strip_prefix('#') {
        let n = |s: &str| u8::from_str_radix(s, 16).ok();
        let d = |c: char| n(&format!("{c}{c}"));
        let c: Vec<char> = h.chars().collect();
        return match c.len() {
            3 => Some(Color::from_rgb_u8(d(c[0])?, d(c[1])?, d(c[2])?)),
            4 => Some(Color::from_argb_u8(d(c[3])?, d(c[0])?, d(c[1])?, d(c[2])?)),
            6 => Some(Color::from_rgb_u8(n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?)),
            8 => Some(Color::from_argb_u8(n(&h[6..8])?, n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?)),
            _ => None,
        };
    }
    let (nom, args) = v.split_once('(')?;
    let args: Vec<&str> = args.strip_suffix(')')?.split([',', ' ', '/']).map(str::trim).filter(|s| !s.is_empty()).collect();
    let alpha = |s: Option<&&str>| -> Option<f32> {
        match s {
            None => Some(1.0),
            Some(a) => match a.strip_suffix('%') {
                Some(p) => p.parse::<f32>().ok().map(|p| p / 100.0),
                None => a.parse::<f32>().ok(),
            },
        }
    };
    match nom.trim() {
        "rgb" | "rgba" if args.len() >= 3 => {
            let c = |s: &str| -> Option<u8> {
                match s.strip_suffix('%') {
                    Some(p) => p.parse::<f32>().ok().map(|p| (p * 2.55).round().clamp(0.0, 255.0) as u8),
                    None => s.parse::<f32>().ok().map(|v| v.round().clamp(0.0, 255.0) as u8),
                }
            };
            let a = alpha(args.get(3))?.clamp(0.0, 1.0);
            Some(Color::from_argb_u8((a * 255.0).round() as u8, c(args[0])?, c(args[1])?, c(args[2])?))
        }
        "hsl" | "hsla" if args.len() >= 3 => {
            let h = args[0].trim_end_matches("deg").parse::<f32>().ok()?;
            let s = args[1].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
            let l = args[2].trim_end_matches('%').parse::<f32>().ok()? / 100.0;
            let a = alpha(args.get(3))?.clamp(0.0, 1.0);
            let (r, g, b) = hsl_rgb(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
            Some(Color::from_argb_u8((a * 255.0).round() as u8, r, g, b))
        }
        _ => None,
    }
}

fn hsl_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let f = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (f(r), f(g), f(b))
}

/// Couleur unie ou `linear-gradient(angle, couleur, couleur)` (première et
/// dernière couleur gardées si on en donne plus).
pub fn pinceau(v: &str) -> Option<Pinceau> {
    let v = v.trim();
    let Some(dedans) = v.strip_prefix("linear-gradient(").and_then(|r| r.strip_suffix(')')) else {
        return couleur(v).map(|c| Pinceau { debut: c, fin: c, angle: 180.0, degrade: false });
    };
    // Découpe sur les virgules hors parenthèses
    let mut parts = Vec::new();
    let (mut prof, mut debut) = (0, 0);
    for (i, ch) in dedans.char_indices() {
        match ch {
            '(' => prof += 1,
            ')' => prof -= 1,
            ',' if prof == 0 => {
                parts.push(dedans[debut..i].trim());
                debut = i + 1;
            }
            _ => {}
        }
    }
    parts.push(dedans[debut..].trim());
    let mut angle = 180.0;
    if let Some(a) = parts.first().and_then(|p| p.strip_suffix("deg")).and_then(|a| a.trim().parse::<f32>().ok()) {
        angle = a;
        parts.remove(0);
    } else if let Some(dir) = parts.first().and_then(|p| p.strip_prefix("to ")) {
        angle = match dir.trim() { "top" => 0.0, "right" => 90.0, "bottom" => 180.0, "left" => 270.0, _ => return None };
        parts.remove(0);
    }
    if parts.len() < 2 {
        return None;
    }
    // « couleur 30% » : la position est ignorée
    let sans_position = |p: &str| -> String {
        match p.rsplit_once(' ') {
            Some((c, pos)) if pos.ends_with('%') && !c.trim().is_empty() => c.trim().to_string(),
            _ => p.to_string(),
        }
    };
    Some(Pinceau {
        debut: couleur(&sans_position(parts[0]))?,
        fin: couleur(&sans_position(parts[parts.len() - 1]))?,
        angle,
        degrade: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs() {
        assert_eq!(couleur("#f0a").unwrap(), Color::from_rgb_u8(0xff, 0x00, 0xaa));
        assert_eq!(couleur("#ff4fd880").unwrap().alpha(), 0x80);
        assert_eq!(couleur("rgba(10, 20, 30, 0.5)").unwrap(), Color::from_argb_u8(128, 10, 20, 30));
        assert_eq!(couleur("rgb(10 20 30 / 50%)").unwrap(), Color::from_argb_u8(128, 10, 20, 30));
        assert_eq!(couleur("hsl(0, 100%, 50%)").unwrap(), Color::from_rgb_u8(255, 0, 0));
        assert_eq!(couleur("transparent").unwrap().alpha(), 0);
        assert!(couleur("bleu-ciel").is_none());
    }

    #[test]
    fn exemples_aleatoires_valides_et_varies() {
        let mut vus = std::collections::HashSet::new();
        for g in 0..300u64 {
            let t = exemple_aleatoire(g.wrapping_mul(0x9E37_79B9_7F4A_7C15) + 1);
            let (s, e) = analyser(&t);
            assert!(e.is_empty(), "graine {g} : {e:?}\n{t}");
            assert!(s.accent.is_some() && s.police.is_some() && s.rayon.is_some() && s.barre_laterale.is_some());
            vus.insert(t);
        }
        assert!(vus.len() > 100, "trop peu de variété : {}", vus.len());
    }

    #[test]
    fn exemple_valide() {
        let (s, e) = analyser(EXEMPLE);
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(s.accent, Some(Color::from_rgb_u8(0xff, 0x4f, 0xd8)));
        assert_eq!(s.rayon, Some(18.0));
        assert!(matches!(s.barre_laterale, Some(Pinceau { degrade: true, angle, .. }) if angle == 180.0));
    }

    #[test]
    fn erreurs_avec_ligne() {
        let (s, e) = analyser(":root {\n  --accent: #00ff00;\n  --inconnue: 3px;\n}\n.carte { background: pas-une-couleur; border-radius: 12px }\nbody { font-family: \"Inter\", sans-serif; }");
        assert_eq!(s.accent, Some(Color::from_rgb_u8(0, 255, 0)));
        assert_eq!(s.rayon, Some(12.0));
        assert_eq!(s.police.as_deref(), Some("Inter"));
        assert_eq!(e.len(), 2, "{e:?}");
        assert!(e[0].starts_with("ligne 3"), "{e:?}");
        assert!(e[1].starts_with("ligne 5"), "{e:?}");
    }
}
