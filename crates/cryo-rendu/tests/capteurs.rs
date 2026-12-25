//! Tests de la lecture des capteurs LibreHardwareMonitor.

use std::path::Path;
use std::time::Duration;

use cryo_rendu::capteurs::lhm::{associer, lire_ligne, Message, SourceLhm};
use cryo_rendu::Capteurs;

fn lecture_johan() -> Vec<cryo_rendu::capteurs::lhm::CapteurLhm> {
    let txt = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/lhm_johan.json")).unwrap();
    match lire_ligne(&txt).unwrap() {
        Message::Lecture(l) => l,
        m => panic!("{m:?}"),
    }
}

#[test]
fn traduction_vers_les_identifiants_cryo() {
    let v = associer(&lecture_johan());
    let g = |id: &str| v.valeur(id).unwrap_or_else(|| panic!("{id} absent"));
    // Processeur : Tctl/Tdie choisi plutôt que CCD1, moyenne des cœurs
    assert_eq!(g("cpu.temperature"), 52.6);
    assert_eq!(g("cpu.charge"), 12.4);
    assert_eq!(g("cpu.frequence"), 5050.0);
    assert_eq!(g("cpu.puissance"), 41.2);
    // GPU : la RX 9060 XT passe avant l'iGPU intégré
    assert_eq!(g("gpu.temperature"), 38.0);
    assert_eq!(g("gpu.point_chaud"), 45.5);
    assert_eq!(g("gpu.memoire_temperature"), 50.0);
    assert_eq!(g("gpu.charge"), 7.0);
    assert_eq!(g("gpu.ventilateur"), 0.0);
    assert_eq!(g("gpu2.temperature"), 44.0);
    // Carte mère MSI B650M (NCT6687D) : pompe, ventilateurs numérotés et nommés
    assert_eq!(g("pompe"), 2650.0);
    assert_eq!(g("ventilateur.cpu_fan"), 1180.0);
    assert_eq!(g("ventilateur.system_fan_2"), 950.0);
    assert_eq!((g("ventilateur.1"), g("ventilateur.2"), g("ventilateur.3"), g("ventilateur.4")),
               (1180.0, 2650.0, 0.0, 950.0));
    assert!(v.valeur("ventilateur.5").is_none(), "le ventilateur sans valeur ne compte pas");
    assert_eq!(g("carte_mere.temperature"), 33.0);
    assert_eq!(g("carte_mere.vrm"), 45.0);
    assert_eq!(g("carte_mere.chipset"), 50.0);
    // Accès brut
    assert_eq!(g("lhm:/lpc/nct6687d/0/voltage/4"), 1.21);
}

#[test]
fn sans_droits_admin_le_cpu_manque_mais_le_reste_marche() {
    // Sans admin ni PawnIO : pas de températures CPU ni de ventilateurs carte mère
    let lecture: Vec<_> = lecture_johan().into_iter()
        .filter(|c| !(c.type_materiel == "SuperIO" || (c.type_materiel == "Cpu" && c.genre == "Temperature")))
        .collect();
    let v = associer(&lecture);
    assert!(v.valeur("cpu.temperature").is_none());
    assert!(v.valeur("pompe").is_none());
    assert_eq!(v.valeur("gpu.temperature"), Some(38.0));
}

#[test]
fn lignes_info_et_erreur() {
    match lire_ligne(r#"{"info":{"admin":false,"pawnio":"non","lhm":"0.9.6.0"}}"#) {
        Some(Message::Info(i)) => assert!(!i.admin && i.pawnio == "non" && i.lhm == "0.9.6.0"),
        m => panic!("{m:?}"),
    }
    assert!(matches!(lire_ligne(r#"{"erreur":"accès refusé"}"#), Some(Message::Erreur(e)) if e == "accès refusé"));
    assert!(lire_ligne("pas du json").is_none());
    assert!(lire_ligne("").is_none());
}

#[cfg(unix)]
#[test]
fn auxiliaire_lance_lu_puis_arrete() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("faux-auxiliaire.sh");
    let donnees = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/lhm_johan.json");
    std::fs::write(&script, format!(
        "#!/bin/sh\necho '{{\"info\":{{\"admin\":true,\"pawnio\":\"oui\",\"lhm\":\"0.9.6.0\"}}}}'\n\
         while true; do cat '{}'; echo; sleep 0.2; done\n", donnees.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut s = SourceLhm::demarrer(&script, 1000).unwrap();
    assert!(s.attendre_premiere(Duration::from_secs(5)));
    assert!(s.en_vie());
    let info = s.info.clone().unwrap();
    assert!(info.admin && info.pawnio == "oui");
    assert_eq!(s.valeurs().valeur("pompe"), Some(2650.0));
    drop(s); // doit arrêter l'auxiliaire sans bloquer
}

#[test]
fn performance_traduction() {
    let l = lecture_johan();
    let t = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(associer(&l));
    }
    let us = t.elapsed().as_secs_f64() * 1000.0;
    println!("traduction d'une lecture : {us:.1} µs");
    assert!(us < 2000.0);
}

/// Cas réel (PC de Johan, PowerShell non administrateur) : LibreHardwareMonitor
/// renvoie 0 pour le CPU au lieu de « pas de valeur ».
#[test]
fn zeros_sans_droits_admin_ecartes() {
    use cryo_rendu::capteurs::lhm::CapteurLhm;
    let c = |id: &str, mat: &str, tm: &str, nom: &str, genre: &str, x: Option<f32>| CapteurLhm {
        id: id.into(), materiel: mat.into(), type_materiel: tm.into(), nom: nom.into(), genre: genre.into(), valeur: x, controle: false };
    let cpu = "AMD Ryzen 5 8400F";
    let gpu = "AMD Radeon RX 6600 XT";
    let l = vec![
        c("/amdcpu/0/load/0", cpu, "Cpu", "CPU Total", "Load", Some(7.5)),
        c("/amdcpu/0/power/0", cpu, "Cpu", "Package", "Power", Some(0.0)),
        c("/amdcpu/0/clock/1", cpu, "Cpu", "Cores (Average)", "Clock", Some(0.0)),
        c("/amdcpu/0/clock/3", cpu, "Cpu", "Core #1", "Clock", None),
        c("/amdcpu/0/clock/4", cpu, "Cpu", "Core #1 (Effective)", "Clock", Some(0.0)),
        c("/amdcpu/0/temperature/2", cpu, "Cpu", "Core (Tctl/Tdie)", "Temperature", Some(0.0)),
        c("/gpu-amd/0/temperature/0", gpu, "GpuAmd", "GPU Core", "Temperature", Some(28.0)),
        c("/gpu-amd/0/temperature/7", gpu, "GpuAmd", "GPU Hot Spot", "Temperature", Some(28.0)),
        c("/gpu-amd/0/clock/0", gpu, "GpuAmd", "GPU Core", "Clock", Some(0.0)),
        c("/gpu-amd/0/fan/0", gpu, "GpuAmd", "GPU Fan", "Fan", Some(1560.0)),
        c("/gpu-amd/0/power/3", gpu, "GpuAmd", "GPU Package", "Power", Some(4.0)),
    ];
    let v = associer(&l);
    assert_eq!(v.valeur("cpu.charge"), Some(7.5));
    for id in ["cpu.temperature", "cpu.frequence", "cpu.puissance", "gpu.frequence"] {
        assert!(v.valeur(id).is_none(), "{id} devrait être absent (0 impossible)");
    }
    assert_eq!(v.valeur("gpu.temperature"), Some(28.0));
    assert_eq!(v.valeur("gpu.ventilateur"), Some(1560.0));
    assert_eq!(v.valeur("gpu.puissance"), Some(4.0));
}

#[test]
fn frequence_cpu_moyenne_des_coeurs_reels() {
    use cryo_rendu::capteurs::lhm::CapteurLhm;
    let c = |nom: &str, x: f32| CapteurLhm { id: nom.into(), materiel: "cpu".into(), type_materiel: "Cpu".into(),
                                             nom: nom.into(), genre: "Clock".into(), valeur: Some(x), controle: false };
    let v = associer(&[c("Core #1", 4800.0), c("Core #1 (Effective)", 900.0), c("Core #2", 5000.0)]);
    assert_eq!(v.valeur("cpu.frequence"), Some(4900.0));
    let v = associer(&[c("Cores (Average)", 4321.0), c("Core #1 (Effective)", 0.0)]);
    assert_eq!(v.valeur("cpu.frequence"), Some(4321.0));
}
