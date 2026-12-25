//! Pages Ventilateurs et Clavier de l'interface.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use cryo::clavier::{self, ClavierBranche};
use cryo::langue::t;
use cryo::ventilos::{self, ConfigVentilos, EtatVentilos};
use cryo_core::via::{self, Definition};

use super::{avec, choisir_fichier, depuis_fil, maj_modele, AppWindow, Appli, ClavierVue, CodeVue, Etat, PointCourbe, SourceVue, ToucheVue, ControleVue, CourbeVue};

/// État des deux pages, gardé dans [`Appli`].
pub struct Pages {
    pub ventilos_config: Arc<Mutex<ConfigVentilos>>,
    pub ventilos_etat: Arc<Mutex<EtatVentilos>>,
    /// Sélection de la page Ventilateurs : ("controle" | "courbe", identifiant)
    pub(crate) vsel: (String, String),
    pub(crate) m_controles: Rc<VecModel<ControleVue>>,
    pub(crate) m_courbes: Rc<VecModel<CourbeVue>>,
    pub(crate) m_sources: Rc<VecModel<SourceVue>>,
    pub(crate) m_points: Rc<VecModel<PointCourbe>>,

    claviers: Vec<ClavierBranche>,
    choisi: Option<ClavierBranche>,
    def: Option<Definition>,
    /// Codes de toutes les couches (lus une fois) : [couche][touche].
    codes: Vec<Vec<u16>>,
    couche: u8,
    couches: u8,
    sel: i32,
    occupe: bool,
    message: String,
    m_touches: Rc<VecModel<ToucheVue>>,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            ventilos_config: Default::default(), ventilos_etat: Default::default(), vsel: Default::default(),
            m_controles: Rc::new(VecModel::default()), m_courbes: Rc::new(VecModel::default()), m_sources: Rc::new(VecModel::default()), m_points: Rc::new(VecModel::default()),
            claviers: Vec::new(), choisi: None, def: None, codes: Vec::new(), couche: 0, couches: 1, sel: -1,
            occupe: false, message: String::new(), m_touches: Rc::new(VecModel::default()),
        }
    }
}

impl Appli {
    /// Démarre le fil des ventilateurs (au lancement).
    pub(super) fn demarrer_ventilos(&mut self) {
        let mut v = self.cfg().ventilos.clone();
        if !v.reglages.is_empty() {
            v.migrer();
            let c = v.clone();
            self.service.modifier_interface(|x| x.ventilos = c);
        }
        *self.pages.ventilos_config.lock().unwrap() = v;
        ventilos::demarrer(self.pages.ventilos_config.clone(), self.pages.ventilos_etat.clone());
        self.pages.claviers = clavier::lister();
    }

    pub(super) fn brancher_pages(&mut self, w: &AppWindow) {
        let e = w.global::<Etat>();
        self.brancher_ventilos(w);
        e.set_clavier_touches(ModelRc::from(self.pages.m_touches.clone()));
        self.maj_codes_clavier();
        e.on_clavier_choisir_disposition(|azerty| avec(move |a| {
            a.service.modifier_interface(|c| c.clavier_azerty = azerty);
            a.maj_codes_clavier();
            a.maj_clavier();
        }));


        e.on_clavier_actualiser(|| avec(|a| {
            a.pages.codes.clear();
            a.entrer_clavier();
        }));
        e.on_clavier_choisir(|c| avec(move |a| {
            a.pages.choisi = a.pages.claviers.iter().find(|k| k.chemin == c.as_str()).cloned();
            a.pages.def = None;
            a.clavier_charger();
        }));
        let f = w.as_weak();
        e.on_clavier_charger_fichier(move || {
            if let Some(p) = choisir_fichier(&f, "Fichier VIA du clavier", &["json"]) {
                avec(move |a| {
                    let Some(k) = a.pages.choisi.clone() else { return };
                    match clavier::importer(&p, k.vid, k.pid) {
                        Ok((d, avert)) => {
                            a.pages.message = format!("{} : {} {}", d.nom, d.touches.len(), t("touches"));
                            a.pages.def = Some(d);
                            if let Some(w) = avert {
                                a.message(format!("Fichier VIA chargé, mais {w}"), false);
                            }
                            a.clavier_lire();
                        }
                        Err(e) => a.message(format!("Fichier VIA refusé : {e}"), true),
                    }
                    a.maj_clavier();
                });
            }
        });
        // Toutes les couches sont déjà lues : changement instantané
        e.on_clavier_couche_choisie(|i| avec(move |a| {
            a.pages.couche = i.max(0) as u8;
            a.pages.sel = -1;
            if a.pages.codes.is_empty() {
                a.clavier_lire();
            } else {
                a.maj_clavier();
            }
        }));
        e.on_clavier_touche(|i| avec(move |a| { a.pages.sel = i; a.maj_clavier(); }));
        e.on_clavier_code(|code| avec(move |a| a.clavier_ecrire(code as u16)));
    }

    // ------------------------------------------------------------ clavier

    /// La page Clavier s'ouvre : claviers branchés, puis lecture.
    pub(super) fn entrer_clavier(&mut self) {
        self.maj_codes_clavier();
        self.pages.claviers = clavier::lister();
        // Captures d'écran sans matériel (CRYO_DEMO) : un R75 inventé
        if self.pages.claviers.is_empty() && std::env::var_os("CRYO_DEMO").is_some() {
            let k = ClavierBranche { chemin: "demo".into(), nom: "R75 QMK".into(), vid: 0x342D, pid: 0xE483 };
            if let Some(d) = clavier::definition(k.vid, k.pid) {
                let base: Vec<u16> = [0x29u16].into_iter().chain(0x3A..0x46).chain([0x4C, 0xA8, 0x35]).chain(0x1E..0x28)
                    .chain([0x2D, 0x2E, 0x2A, 0x4A, 0x2B]).chain([0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x28, 0x4B])
                    .chain([0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x31, 0x4E])
                    .chain([0xE1, 0x64, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x52])
                    .chain([0xE0, 0xE3, 0xE2, 0x2C, 0xE6, 0x5221, 0x50, 0x51, 0x4F]).collect();
                let fn1: Vec<u16> = (0..d.touches.len()).map(|i| if i % 7 == 3 { 0xAE } else { 0x01 }).collect();
                self.pages.codes = vec![(0..d.touches.len()).map(|i| base.get(i).copied().unwrap_or(0x01)).collect(), fn1];
                self.pages.couches = 2;
                self.pages.message = format!("{} · 2 {}", k.nom, t("couche(s)"));
                self.pages.def = Some(d);
                self.pages.claviers = vec![k.clone()];
                self.pages.choisi = Some(k);
            }
            return self.maj_clavier();
        }
        // Même clavier, déjà lu : rien à relire
        let present = self.pages.choisi.as_ref().map(|k| self.pages.claviers.iter().any(|x| x.chemin == k.chemin)).unwrap_or(false);
        if present && !self.pages.codes.is_empty() {
            return self.maj_clavier();
        }
        if let Some(k) = self.pages.choisi.clone() {
            if !self.pages.claviers.iter().any(|x| x.chemin == k.chemin) {
                self.pages.choisi = None;
                self.pages.def = None;
            }
        }
        self.clavier_charger();
    }

    /// Choisit un clavier (le premier par défaut) et sa disposition connue.
    pub(super) fn clavier_charger(&mut self) {
        if self.pages.choisi.is_none() {
            self.pages.choisi = self.pages.claviers.first().cloned();
        }
        self.pages.sel = -1;
        self.pages.codes.clear();
        if let Some(k) = &self.pages.choisi {
            if self.pages.def.is_none() {
                self.pages.def = clavier::definition(k.vid, k.pid);
            }
        }
        if self.pages.def.is_some() {
            self.clavier_lire();
        } else {
            self.pages.message = if self.pages.choisi.is_some() { String::new() } else { t("Aucun clavier") };
            self.maj_clavier();
        }
    }

    /// Lit la couche affichée dans le clavier (dans un autre fil).
    fn clavier_lire(&mut self) {
        let (Some(k), Some(d)) = (self.pages.choisi.clone(), self.pages.def.clone()) else { return self.maj_clavier() };
        if self.pages.occupe {
            return;
        }
        self.pages.occupe = true;
        self.pages.message = t("Lecture du clavier…");
        self.maj_clavier();
        std::thread::spawn(move || {
            let r = clavier::lire_tout(&k, &d);
            depuis_fil(move |a| {
                a.pages.occupe = false;
                match r {
                    Ok(codes) => {
                        a.pages.couches = codes.len().max(1) as u8;
                        a.pages.couche = a.pages.couche.min(a.pages.couches - 1);
                        a.pages.codes = codes;
                        a.pages.message = format!("{} · {} {}", k.nom, a.pages.couches, t("couche(s)"));
                    }
                    Err(e) => {
                        a.pages.codes.clear();
                        a.pages.message = format!("{} : {e}", t("Lecture impossible"));
                    }
                }
                a.maj_clavier();
            });
        });
    }

    fn clavier_ecrire(&mut self, code: u16) {
        let (Some(k), Some(d)) = (self.pages.choisi.clone(), self.pages.def.clone()) else { return };
        let Some(tch) = usize::try_from(self.pages.sel).ok().and_then(|i| d.touches.get(i)).cloned() else { return };
        if self.pages.occupe {
            return;
        }
        self.pages.occupe = true;
        self.maj_clavier();
        let (couche, i) = (self.pages.couche, self.pages.sel as usize);
        std::thread::spawn(move || {
            let r = clavier::ecrire(&k, couche, tch.ligne, tch.colonne, code);
            depuis_fil(move |a| {
                a.pages.occupe = false;
                match r {
                    Ok(()) => {
                        if let Some(c) = a.pages.codes.get_mut(couche as usize).and_then(|c| c.get_mut(i)) {
                            *c = code;
                        }
                        a.pages.message = format!("{} → {}", t("Touche changée"), t(&via::nom_code(code)));
                        a.pages.sel = -1;
                    }
                    Err(e) => a.message(format!("Touche non changée : {e}"), true),
                }
                a.maj_clavier();
            });
        });
    }

    /// Liste des fonctions à choisir, étiquetées selon la disposition.
    fn maj_codes_clavier(&mut self) {
        let azerty = self.cfg().clavier_azerty;
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        e.set_clavier_azerty(azerty);
        e.set_clavier_codes(ModelRc::new(VecModel::from(
            via::codes().into_iter().map(|(c, n)| {
                let nom = if azerty { via::azerty(c).map(|x| x.to_string()).unwrap_or_else(|| t(&n)) } else { t(&n) };
                CodeVue { code: c as i32, nom: nom.into() }
            }).collect::<Vec<_>>(),
        )));
    }

    pub(super) fn maj_clavier(&mut self) {
        let azerty = self.cfg().clavier_azerty;
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        let liste: Vec<ClavierVue> = self.pages.claviers.iter().map(|k| ClavierVue {
            chemin: k.chemin.clone().into(),
            nom: k.nom.clone().into(),
            info: format!("{:04X}:{:04X}", k.vid, k.pid).into(),
        }).collect();
        e.set_clavier_liste(ModelRc::new(VecModel::from(liste)));
        e.set_clavier_choisi(self.pages.choisi.as_ref().map(|k| k.chemin.clone()).unwrap_or_default().into());
        e.set_clavier_message(self.pages.message.clone().into());
        e.set_clavier_occupe(self.pages.occupe);
        e.set_clavier_couche(self.pages.couche as i32);
        e.set_clavier_sel(self.pages.sel);
        let noms: Vec<slint::SharedString> = (0..self.pages.couches.max(1)).map(|i| format!("{i}").into()).collect();
        e.set_clavier_noms_couches(ModelRc::new(VecModel::from(noms)));
        let touches: Vec<ToucheVue> = match &self.pages.def {
            Some(d) => d.touches.iter().enumerate().map(|(i, k)| ToucheVue {
                x: k.x, y: k.y, l: k.l, h: k.h,
                texte: self.pages.codes.get(self.pages.couche as usize).and_then(|c| c.get(i))
                    .map(|c| t(&via::nom_court_disposition(*c, &d.perso, azerty))).unwrap_or_default().into(),
            }).collect(),
            None => Vec::new(),
        };
        let (l, h) = self.pages.def.as_ref().map(|d| {
            (d.touches.iter().map(|k| k.x + k.l).fold(1.0f32, f32::max), d.touches.iter().map(|k| k.y + k.h).fold(1.0f32, f32::max))
        }).unwrap_or((1.0, 1.0));
        e.set_clavier_largeur(l);
        e.set_clavier_hauteur(h);
        if self.pages.m_touches.row_count() != touches.len() {
            self.pages.m_touches.set_vec(touches);
        } else {
            maj_modele(&self.pages.m_touches, touches);
        }
    }
}
