//! Image RGB 8 bits par canal, stockée ligne par ligne.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub largeur: u32,
    pub hauteur: u32,
    /// `largeur * hauteur * 3` octets, R G B.
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn unie(largeur: u32, hauteur: u32, couleur: [u8; 3]) -> Self {
        let n = (largeur * hauteur) as usize;
        let mut rgb = Vec::with_capacity(n * 3);
        for _ in 0..n {
            rgb.extend_from_slice(&couleur);
        }
        Self { largeur, hauteur, rgb }
    }

    /// Construit une image en appelant `f(x, y)` pour chaque pixel.
    pub fn depuis_fn(largeur: u32, hauteur: u32, mut f: impl FnMut(u32, u32) -> [u8; 3]) -> Self {
        let mut rgb = Vec::with_capacity((largeur * hauteur * 3) as usize);
        for y in 0..hauteur {
            for x in 0..largeur {
                rgb.extend_from_slice(&f(x, y));
            }
        }
        Self { largeur, hauteur, rgb }
    }

    /// Image RGBA (non prémultipliée) -> RGB, alpha ignoré.
    pub fn depuis_rgba(largeur: u32, hauteur: u32, rgba: &[u8]) -> Self {
        let rgb = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        Self { largeur, hauteur, rgb }
    }

    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.largeur + x) * 3) as usize;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    #[inline]
    pub fn definir(&mut self, x: u32, y: u32, c: [u8; 3]) {
        if x < self.largeur && y < self.hauteur {
            let i = ((y * self.largeur + x) * 3) as usize;
            self.rgb[i..i + 3].copy_from_slice(&c);
        }
    }

    /// Rectangle plein (coordonnées hors image ignorées).
    pub fn rectangle(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        let (xa, xb) = (x0.max(0) as u32, (x1.max(0) as u32).min(self.largeur));
        let (ya, yb) = (y0.max(0) as u32, (y1.max(0) as u32).min(self.hauteur));
        for y in ya..yb {
            for x in xa..xb {
                self.definir(x, y, c);
            }
        }
    }

    /// Mélange `c` sur le pixel avec une couverture 0-255 (pour le texte lissé).
    #[inline]
    pub fn melanger(&mut self, x: i32, y: i32, c: [u8; 3], couverture: u8) {
        if x < 0 || y < 0 || x as u32 >= self.largeur || y as u32 >= self.hauteur || couverture == 0 {
            return;
        }
        let (x, y) = (x as u32, y as u32);
        let a = couverture as u32;
        let p = self.pixel(x, y);
        let m = |f: u8, b: u8| ((f as u32 * a + b as u32 * (255 - a) + 127) / 255) as u8;
        self.definir(x, y, [m(c[0], p[0]), m(c[1], p[1]), m(c[2], p[2])]);
    }
}
