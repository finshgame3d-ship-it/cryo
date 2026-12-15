//! Couleur RGBA, écrite « #rrggbb » ou « #rrggbbaa » dans les thèmes.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Couleur {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Couleur {
    pub const NOIR: Couleur = Couleur::rgb(0, 0, 0);
    pub const BLANC: Couleur = Couleur::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Lit « #rgb », « #rrggbb » ou « #rrggbbaa ».
    pub fn depuis_hex(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#').unwrap_or(s);
        let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match h.len() {
            3 => {
                let c = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).ok().map(|x| x * 17);
                Some(Self::rgb(c(0)?, c(1)?, c(2)?))
            }
            6 => Some(Self::rgb(v(0)?, v(2)?, v(4)?)),
            8 => Some(Self::rgba(v(0)?, v(2)?, v(4)?, v(6)?)),
            _ => None,
        }
    }

    pub fn en_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn avec_opacite(self, opacite: f32) -> Self {
        Self { a: (self.a as f32 * opacite.clamp(0.0, 1.0)).round() as u8, ..self }
    }

    pub(crate) fn skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

impl Serialize for Couleur {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.en_hex())
    }
}

impl<'de> Deserialize<'de> for Couleur {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Couleur::depuis_hex(&s).ok_or_else(|| serde::de::Error::custom(format!("couleur invalide : {s}")))
    }
}
