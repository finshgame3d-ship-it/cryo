//! Page Ventilateurs (façon Fan Control) : contrôles, courbes, réglages.

use slint::{ComponentHandle, ModelRc, VecModel};

use cryo::langue::t;
use cryo::ventilos::{self, ConfigVentilos};

use super::{avec, maj_modele, AppWindow, Appli, ControleVue, CourbeVue, Etat, PointCourbe, PuceVue, SourceVue};

fn puce(id: &str, nom: impl Into<String>, actif: bool) -> PuceVue {
    PuceVue { id: id.into(), nom: nom.into().into(), actif }
}

impl Appli {
    pub(super) fn brancher_ventilos(&mut self, w: &AppWindow) {
        let e = w.global::<Etat>();
        e.set_ventilos_sources_rapides(ModelRc::from(self.pages.m_sources.clone()));
        e.set_ventilo_sel_points(ModelRc::from(self.pages.m_points.clone()));
        e.set_ventilos_controles(ModelRc::from(self.pages.m_controles.clone()));
        e.set_ventilos_courbes(ModelRc::from(self.pages.m_courbes.clone()));

        e.on_ventilos_basculer(|| avec(|a| a.ventilos_modifier(|c| c.actif = !c.actif)));
        e.on_ventilos_choisir(|genre, id| avec(move |a| {
            a.pages.vsel = (genre.to_string(), id.to_string());
            a.maj_ventilos();
        }));
        e.on_ventilos_ajouter_courbe(|genre| avec(move |a| {
            let mut id = String::new();
            a.ventilos_modifier(|c| id = c.ajouter_courbe(&genre));
            a.pages.vsel = ("courbe".into(), id);
            a.maj_ventilos();
        }));
        e.on_ventilos_renommer(|nom| avec(move |a| {
            let (genre, id) = a.pages.vsel.clone();
            let nom = nom.trim().to_string();
            a.ventilos_modifier(|c| {
                if genre == "controle" {
                    c.controle_mut(&id).nom = nom;
                } else if let Some(k) = c.courbe_mut(&id) {
                    if !nom.is_empty() {
                        k.nom = nom;
                    }
                }
            });
        }));
        e.on_ventilos_supprimer_courbe(|| avec(|a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| c.supprimer_courbe(&id));
            a.pages.vsel = Default::default();
            a.maj_ventilos();
        }));
        // Tous les curseurs : (clé, valeur)
        e.on_ventilos_valeur(|cle, v| avec(move |a| {
            let (genre, id) = a.pages.vsel.clone();
            a.ventilos_modifier(|c| {
                if genre == "controle" {
                    let k = c.controle_mut(&id);
                    match cle.as_str() {
                        "montee" => k.montee = v,
                        "descente" => k.descente = v,
                        "minimum" => k.minimum = v,
                        "demarrage" => k.demarrage = v,
                        "decalage" => k.decalage = v,
                        _ => {}
                    }
                } else if let Some(k) = c.courbe_mut(&id) {
                    match cle.as_str() {
                        "t_min" => k.t_min = v.min(k.t_max - 1.0),
                        "t_max" => k.t_max = v.max(k.t_min + 1.0),
                        "p_min" => k.p_min = v,
                        "p_max" => k.p_max = v,
                        "fixe" => k.fixe = v,
                        "decalage_courbe" => k.decalage = v,
                        "hysteresis" => k.hysteresis = v,
                        "reponse" => k.reponse = v,
                        _ => {}
                    }
                }
            });
        }));
        e.on_vctl_courbe(|courbe| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| {
                c.controle_mut(&id).courbe = courbe.to_string();
                // Choisir une courbe, c'est vouloir que Cryo pilote
                if !courbe.is_empty() {
                    c.actif = true;
                }
            });
        }));
        e.on_vctl_basculer_arret(|| avec(|a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| { let k = c.controle_mut(&id); k.arret = !k.arret; });
        }));
        e.on_vcb_choisir_source(|s| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| if let Some(k) = c.courbe_mut(&id) { k.source = s.to_string(); });
        }));
        e.on_vcb_profil(|p| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            if let Some((_, _, points)) = ventilos::profils().into_iter().find(|x| x.0 == p.as_str()) {
                a.ventilos_modifier(|c| if let Some(k) = c.courbe_mut(&id) { k.points = points; });
            }
        }));
        e.on_vcb_choisir_fonction(|f| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| if let Some(k) = c.courbe_mut(&id) { k.fonction = f.to_string(); });
        }));
        e.on_vcb_basculer_melange(|x| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            if x.as_str() == id {
                return;
            }
            a.ventilos_modifier(|c| if let Some(k) = c.courbe_mut(&id) {
                if let Some(i) = k.courbes.iter().position(|y| y == x.as_str()) { k.courbes.remove(i); } else { k.courbes.push(x.to_string()); }
            });
        }));
        e.on_vcb_choisir_controle(|x| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            a.ventilos_modifier(|c| if let Some(k) = c.courbe_mut(&id) { k.controle = x.to_string(); });
        }));
        // Glissement d'un point du graphique : en direct, enregistré au relâchement
        e.on_ventilo_point(|i, temp, pct| avec(move |a| {
            let id = a.pages.vsel.1.clone();
            {
                let mut c = a.pages.ventilos_config.lock().unwrap();
                if let Some(r) = c.courbe_mut(&id) {
                    r.normaliser();
                    let i = i as usize;
                    let n = r.points.len();
                    if i < n {
                        // Un point reste entre ses voisins
                        let bas = if i > 0 { r.points[i - 1].0 + 1.0 } else { 20.0 };
                        let haut = if i + 1 < n { r.points[i + 1].0 - 1.0 } else { 100.0 };
                        r.points[i] = (temp.clamp(bas, haut.max(bas)).round(), pct.clamp(0.0, 100.0).round());
                    }
                }
            }
            a.maj_ventilos();
        }));
        e.on_ventilo_point_fin(|| avec(|a| a.ventilos_enregistrer()));
    }

    fn ventilos_modifier(&mut self, f: impl FnOnce(&mut ConfigVentilos)) {
        f(&mut self.pages.ventilos_config.lock().unwrap());
        self.ventilos_enregistrer();
        self.maj_ventilos();
    }

    fn ventilos_enregistrer(&mut self) {
        let c = self.pages.ventilos_config.lock().unwrap().clone();
        self.service.modifier_interface(|x| x.ventilos = c);
    }

    pub(super) fn maj_ventilos(&mut self) {
        let Some(w) = &self.fenetre else { return };
        let e = w.global::<Etat>();
        let cfg = self.pages.ventilos_config.lock().unwrap().clone();
        let etat = self.pages.ventilos_etat.lock().unwrap().clone();
        e.set_ventilos_actif(cfg.actif);
        e.set_ventilos_alerte(etat.alerte);
        let message = if etat.alerte {
            format!("{} ({:.0} °C)", t(&etat.message), etat.chaud)
        } else if etat.message == "ventilateur(s) réglable(s)" {
            format!("{} {}", etat.ventilos.len(), t(&etat.message))
        } else {
            t(&etat.message)
        };
        e.set_ventilos_message(message.into());
        let nom_courbe = |id: &str| cfg.courbe(id).map(|c| c.nom.clone()).unwrap_or_else(|| t("Auto (carte mère)"));
        let pct = |x: Option<f32>| x.map(|v| format!("{v:.0} %")).unwrap_or_else(|| "—".into());

        maj_modele(&self.pages.m_controles, etat.ventilos.iter().map(|v| {
            let ctl = cfg.controle(&v.id);
            let vitesse = match v.tours {
                Some(tr) => format!("{tr:.0} {} · {}", t("tr/min"), pct(v.pourcent)),
                None => pct(v.pourcent),
            };
            let courbe = if cfg.actif && !ctl.courbe.is_empty() {
                format!("{} → {}", nom_courbe(&ctl.courbe), pct(v.cible))
            } else {
                t("Auto (carte mère)")
            };
            ControleVue {
                id: v.id.clone().into(), nom: v.nom.clone().into(), materiel: v.materiel.clone().into(),
                vitesse: vitesse.into(), courbe: courbe.into(), refuse: v.refuse,
            }
        }).collect());
        maj_modele(&self.pages.m_courbes, cfg.courbes.iter().map(|c| CourbeVue {
            id: c.id.clone().into(),
            nom: c.nom.clone().into(),
            genre: t(ventilos::GENRES.iter().find(|g| g.0 == c.genre).map(|g| g.1).unwrap_or("")).into(),
            valeur: pct(etat.courbes.get(&c.id).copied()).into(),
        }).collect());

        // Sélection disparue : rien de choisi
        let (genre, id) = self.pages.vsel.clone();
        let existe = match genre.as_str() {
            "controle" => etat.ventilos.iter().any(|v| v.id == id),
            "courbe" => cfg.courbe(&id).is_some(),
            _ => false,
        };
        if !existe && !genre.is_empty() && !(genre == "controle" && etat.ventilos.is_empty()) {
            self.pages.vsel = Default::default();
        }
        let (genre, id) = self.pages.vsel.clone();
        e.set_vsel_genre(genre.clone().into());
        e.set_vsel_id(id.clone().into());
        if genre == "controle" {
            let ctl = cfg.controle(&id);
            let v = etat.ventilos.iter().find(|v| v.id == id);
            e.set_vsel_nom(v.map(|v| v.nom.clone()).unwrap_or_default().into());
            let mut choix = vec![puce("", t("Auto (carte mère)"), ctl.courbe.is_empty())];
            choix.extend(cfg.courbes.iter().map(|c| puce(&c.id, c.nom.clone(), c.id == ctl.courbe)));
            e.set_vctl_choix_courbes(ModelRc::new(VecModel::from(choix)));
            e.set_vctl_montee(ctl.montee);
            e.set_vctl_descente(ctl.descente);
            e.set_vctl_minimum(ctl.minimum);
            e.set_vctl_demarrage(ctl.demarrage);
            e.set_vctl_decalage(ctl.decalage);
            e.set_vctl_arret(ctl.arret);
            let nom = v.map(|v| v.nom.to_lowercase()).unwrap_or_default();
            e.set_vctl_pompe(nom.contains("pump") || nom.contains("pompe") || nom.contains("aio"));
            let diag = match v {
                Some(v) if v.refuse => {
                    let gpu = v.materiel.to_lowercase().contains("radeon") || v.id.contains("gpu-amd");
                    let mut d = format!("{} ({} {}, {} {}).",
                        t("Le matériel n'applique pas la vitesse demandée"),
                        t("demandé"), pct(v.cible), t("lu"), pct(v.pourcent));
                    d += " ";
                    d += &if gpu {
                        t("Le ventilateur de cette carte graphique AMD ne se pilote pas par LibreHardwareMonitor : règle-le dans AMD Adrenalin (Performance → Réglage).")
                    } else {
                        t("Dans le BIOS, mets ce connecteur en mode manuel (PWM ou DC, pas « Smart Fan »), puis réessaie.")
                    };
                    d
                }
                _ => String::new(),
            };
            e.set_vctl_diagnostic(diag.into());
        } else if let Some(c) = cfg.courbe(&id) {
            let mut c = c.clone();
            c.normaliser();
            e.set_vsel_nom(c.nom.clone().into());
            e.set_vcb_genre(c.genre.clone().into());
            e.set_vcb_genre_nom(t(ventilos::GENRES.iter().find(|g| g.0 == c.genre).map(|g| g.1).unwrap_or("")).into());
            e.set_vcb_valeur(pct(etat.courbes.get(&c.id).copied()).into());
            e.set_vcb_source(c.source.clone().into());
            e.set_vcb_temp(etat.sources.iter().find(|s| s.0 == c.source).map(|s| s.2).unwrap_or(-1.0));
            maj_modele(&self.pages.m_points, c.points.iter().map(|&(t, p)| PointCourbe { t, p }).collect());
            e.set_vcb_fixe(c.fixe);
            e.set_vcb_tmin(c.t_min);
            e.set_vcb_tmax(c.t_max);
            e.set_vcb_pmin(c.p_min);
            e.set_vcb_pmax(c.p_max);
            e.set_vcb_fonction(c.fonction.clone().into());
            e.set_vcb_decalage(c.decalage);
            e.set_vcb_hysteresis(c.hysteresis);
            e.set_vcb_reponse(c.reponse);
            e.set_vcb_melange(ModelRc::new(VecModel::from(cfg.courbes.iter().filter(|x| x.id != c.id)
                .map(|x| puce(&x.id, x.nom.clone(), c.courbes.contains(&x.id))).collect::<Vec<_>>())));
            e.set_vcb_controles(ModelRc::new(VecModel::from(etat.ventilos.iter()
                .map(|v| puce(&v.id, v.nom.clone(), v.id == c.controle)).collect::<Vec<_>>())));
            // Sources : les principales, et celle choisie si c'en est une autre
            let mut rapides: Vec<SourceVue> = etat.sources.iter()
                .filter(|s| !s.0.starts_with("lhm:") || s.0 == c.source)
                .take(5)
                .map(|(id, nom, v)| SourceVue { id: id.clone().into(), nom: t(nom).into(), valeur: format!("{v:.0} °C").into() })
                .collect();
            if rapides.is_empty() {
                rapides.push(SourceVue { id: c.source.clone().into(), nom: t("Processeur").into(), valeur: "—".into() });
            }
            maj_modele(&self.pages.m_sources, rapides);
        }
    }
}
