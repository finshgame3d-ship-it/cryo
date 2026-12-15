//! Tests du cœur contre le faux écran (aucun matériel nécessaire).
//!     cargo test -p cryo-core --no-default-features --features faux

use cryo_core::conflits::analyser;
use cryo_core::encodage::{encoder_image, tourner_horaire, Orientation, OptionsEncodage};
use cryo_core::faux::FauxEcran;
use cryo_core::registre;
use cryo_core::transport::{choisir_interface, InterfaceHid};
use cryo_core::{Erreur, Image, PanneauHidType2};
use sha2::{Digest, Sha256};

const ORIENTATIONS: [Orientation; 4] = [
    Orientation::Paysage, Orientation::Portrait, Orientation::PaysageInverse, Orientation::PortraitInverse,
];

/// Même motif que dans le script Python qui a produit les empreintes.
fn motif(l: u32, h: u32) -> Image {
    Image::depuis_fn(l, h, |x, y| {
        [(x * 255 / (l - 1)) as u8, (y * 255 / (h - 1)) as u8, ((x * 7 + y * 13) % 256) as u8]
    })
}

fn sha(d: &[u8]) -> String {
    Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

/// Les trames Rust doivent être identiques à celles du prototype Python
/// Vitrail, validé sur le vrai écran (Frozen Warframe, PM=51).
#[test]
fn trames_identiques_au_prototype_valide_sur_materiel() {
    let attendu = [
        (0, false, "d94b2e35b7031f7caea546054553866b5d6ef592515ab9e5693596bdeeb40d48"),
        (0, true, "1a6c1f362bba1f5cb0dab5f8c67788c90577591645a3a8a2582e3d6135f50084"),
        (90, false, "09e2f0605bcc91b80ac6739113d64d71b67378e9cae51e6a80c9316e7f5b8dfb"),
        (90, true, "c2353ca905d4ad0c9cfdfee7fcffd06cf3b2cb46ba67bf461f0c924d8197320a"),
        (180, false, "f3fad0862c1dcfdad573491362a3e8b959fb130188cd56cbb95acb74cb7fe5b9"),
        (180, true, "066347d4eb2bf6143119320e9dba5c7a6b73b90be73efc23120f5c8e6335a89e"),
        (270, false, "73c6945bc684bdab019ada7f61529840ebaca85325732772c093709eb9f46eb2"),
        (270, true, "9c988356187044c3d3f240337bdb4ce3f4a7255ca4d97a5da1fae86ab2475c84"),
    ];
    for (deg, zero, empreinte) in attendu {
        let o = Orientation::depuis_degres(deg).unwrap();
        let (l, h) = o.taille_canevas();
        let opts = OptionsEncodage { orientation: o, gros_boutiste: false, zero_fin_ligne: zero };
        let trame = encoder_image(&motif(l, h), opts).unwrap();
        assert_eq!(trame.len(), 154_112, "{deg}° zero={zero}");
        assert_eq!(sha(&trame), empreinte, "{deg}° zero_fin_ligne={zero}");
    }
    let opts = OptionsEncodage { gros_boutiste: true, ..Default::default() };
    assert_eq!(sha(&encoder_image(&motif(320, 240), opts).unwrap()),
               "49c75826fb7c15986147376252b145e27dcf0b7561fdf47ee72daa2aa164569e");
}

#[test]
fn entete_comme_la_capture_usb() {
    let trame = encoder_image(&Image::unie(320, 240, [0, 0, 0]), OptionsEncodage::default()).unwrap();
    // DA DB DC DD | 02 00 | 01 00 | F0 00 40 01 | 02 00 00 00 | 00 58 02 00
    assert_eq!(&trame[..20], &[0xDA, 0xDB, 0xDC, 0xDD, 2, 0, 1, 0, 0xF0, 0, 0x40, 1, 2, 0, 0, 0,
                                0x00, 0x58, 0x02, 0x00]);
    assert_eq!(trame.len() % 512, 0);
}

#[test]
fn poignee_de_main_frozen_warframe() {
    let (faux, etat) = FauxEcran::nouveau();
    let mut p = PanneauHidType2::nouveau(faux, OptionsEncodage::default());
    let infos = p.poignee_de_main().unwrap().clone();
    assert_eq!((infos.pm, infos.sub), (51, 0));
    assert_eq!(infos.nom_modele(), "Frozen Warframe (320x240)");
    assert_eq!(etat.lock().unwrap().poignees, 1);
}

fn ecart_max(a: &Image, b: &Image) -> u8 {
    a.rgb.iter().zip(&b.rgb).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

#[test]
fn image_reconstituee_dans_les_4_orientations() {
    for o in ORIENTATIONS {
        let (faux, etat) = FauxEcran::nouveau();
        let mut p = PanneauHidType2::nouveau(faux, OptionsEncodage { orientation: o, ..Default::default() });
        p.poignee_de_main().unwrap();
        let (l, h) = o.taille_canevas();
        let mut src = motif(l, h);
        src.rectangle(5, 5, 60, 30, [255, 255, 255]); // repère en haut à gauche
        p.afficher(&src).unwrap();
        let e = etat.lock().unwrap();
        assert!(e.erreurs.is_empty(), "{:?}", e.erreurs);
        assert_eq!(e.images.len(), 1);
        // Le panneau montre le canevas tourné de `orientation` (sens anti-horaire).
        let attendu = tourner_horaire(&src, (360 - o.degres()) % 360);
        assert!(ecart_max(&e.images[0], &attendu) <= 8, "{o:?}");
    }
}

#[test]
fn couleurs_pures() {
    let (faux, etat) = FauxEcran::nouveau();
    let mut p = PanneauHidType2::nouveau(faux, OptionsEncodage::default());
    let couleurs = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0]];
    for c in couleurs {
        p.afficher(&Image::unie(320, 240, c)).unwrap();
    }
    let e = etat.lock().unwrap();
    for (img, c) in e.images.iter().zip(couleurs) {
        assert_eq!(img.pixel(160, 120), c);
    }
}

#[test]
fn mauvaise_taille_refusee() {
    let (faux, _) = FauxEcran::nouveau();
    let mut p = PanneauHidType2::nouveau(faux, OptionsEncodage::default());
    let err = p.afficher(&Image::unie(240, 320, [0, 0, 0])).unwrap_err();
    assert!(matches!(err, Erreur::TailleImage { .. }));
    assert_eq!(err.to_string(), "image de 240x320 au lieu de 320x240");
}

#[test]
fn debranchement_pendant_un_envoi() {
    let (faux, etat) = FauxEcran::nouveau();
    let mut p = PanneauHidType2::nouveau(faux, OptionsEncodage::default());
    etat.lock().unwrap().panne_dans = Some(50);
    assert!(matches!(p.afficher(&Image::unie(320, 240, [9, 9, 9])), Err(Erreur::Envoi(_))));
    assert!(p.afficher(&Image::unie(320, 240, [9, 9, 9])).is_err()); // toujours débranché
    etat.lock().unwrap().branche = true;
    p.afficher(&Image::unie(320, 240, [9, 9, 9])).unwrap();
}

#[test]
fn choix_de_l_interface_donnees() {
    let itf = |i, page| InterfaceHid { chemin: format!("mi_0{i}"), vid: 0x0416, pid: 0x5302,
                                       interface: i, page_usage: page, usage: 1, produit: "USB-HID-DEMO".into() };
    // Valeurs relevées sur le PC de Johan : MI_00 page 0xFF06, MI_01 = clavier
    let liste = [itf(1, 0x0001), itf(0, 0xFF06)];
    assert_eq!(choisir_interface(&liste).unwrap().chemin, "mi_00");
    assert!(choisir_interface(&[]).is_none());
}

#[test]
fn conflits() {
    let a = analyser([("explorer.exe", 1), ("USBLCDNEW.exe", 2), ("SignalRgb.exe", 3),
                      ("SignalRgbLcdWebHost.exe", 4), ("TRCC.exe", 5)]);
    let noms: Vec<_> = a.bloquants.iter().map(|t| t.processus.as_str()).collect();
    assert_eq!(noms, ["USBLCDNEW.exe", "TRCC.exe"]);
    assert_eq!(a.a_surveiller.len(), 1);
    assert!(a.a_surveiller[0].description.contains("Trofeo"));
    // Le cas réel de Johan : SignalRGB pour les LED ne bloque pas
    let a = analyser([("SignalRgb.exe", 1), ("SignalRgbLauncher.exe", 2), ("SignalRgbService.exe", 3)]);
    assert!(a.bloquants.is_empty() && a.a_surveiller.is_empty());
}

#[test]
fn registre() {
    let m = registre::chercher(0x0416, 0x5302).unwrap();
    assert_eq!(m.statut, registre::Statut::Teste);
    assert!(registre::chercher(0x87AD, 0x70DB).is_some());
    assert!(registre::chercher(0x1234, 0x5678).is_none());
}

#[test]
fn performance_encodage() {
    let img = motif(320, 240);
    let t = std::time::Instant::now();
    for _ in 0..100 {
        std::hint::black_box(encoder_image(&img, OptionsEncodage::default()).unwrap());
    }
    let ms = t.elapsed().as_secs_f64() * 10.0;
    println!("encodage : {ms:.2} ms par image");
    assert!(ms < 20.0, "encodage trop lent : {ms:.2} ms");
}
