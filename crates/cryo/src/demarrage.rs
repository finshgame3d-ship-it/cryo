//! Lancement de Cryo à l'ouverture de session, avec les droits administrateur.
//!
//! Les températures CPU et les ventilateurs ne se lisent qu'en
//! administrateur. Plutôt qu'une fenêtre UAC à chaque démarrage, on crée une
//! tâche planifiée « exécuter avec les autorisations maximales » déclenchée à
//! l'ouverture de session : Windows la lance sans rien demander. Créer ou
//! supprimer la tâche demande, une seule fois, une autorisation.

use std::path::Path;

pub const NOM_TACHE: &str = "Cryo";
/// Tâche sans déclencheur, lancée à la demande : quand on ouvre Cryo
/// normalement, il la lance et s'arrête. Windows exécute alors Cryo en
/// administrateur sans fenêtre UAC (si la session est administrateur).
pub const NOM_TACHE_ADMIN: &str = "Cryo (administrateur)";

fn echapper_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Définition XML de la tâche (format du Planificateur de tâches).
/// Par rapport à `schtasks /Create` simple : pas d'arrêt au bout de 3 jours,
/// pas de condition « sur secteur », priorité normale.
pub fn xml_tache(exe: &Path, utilisateur: &str) -> String {
    xml_generique(exe, utilisateur, true, "--demarrage")
}

/// Tâche « toujours en administrateur » : pas de déclencheur, lancée par Cryo.
pub fn xml_tache_admin(exe: &Path, utilisateur: &str) -> String {
    xml_generique(exe, utilisateur, false, "--attendre")
}

fn xml_generique(exe: &Path, utilisateur: &str, a_l_ouverture: bool, arguments: &str) -> String {
    let declencheur = if a_l_ouverture {
        format!("<Triggers>\n    <LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>{}</UserId>\n      <Delay>PT5S</Delay>\n    </LogonTrigger>\n  </Triggers>", echapper_xml(utilisateur))
    } else {
        String::new() // pas de déclencheur : élément omis (facultatif)
    };
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Cryo : affiche ton thème sur l'écran Thermalright.</Description>
  </RegistrationInfo>
  {declencheur}
  <Principals>
    <Principal id="Auteur">
      <UserId>{u}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Auteur">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>{arguments}</Arguments>
    </Exec>
  </Actions>
</Task>
"#, u = echapper_xml(utilisateur), exe = echapper_xml(&exe.display().to_string()))
}

/// Encode en UTF-16 LE avec BOM (ce qu'attend `schtasks /XML`).
pub fn utf16_bom(s: &str) -> Vec<u8> {
    let mut v = vec![0xFF, 0xFE];
    for u in s.encode_utf16() {
        v.extend_from_slice(&u.to_le_bytes());
    }
    v
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const SANS_FENETRE: u32 = 0x0800_0000;

    pub fn est_admin() -> bool {
        unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
    }

    pub fn tache_installee() -> bool {
        existe(NOM_TACHE)
    }

    pub fn tache_admin_installee() -> bool {
        existe(NOM_TACHE_ADMIN)
    }

    fn existe(nom: &str) -> bool {
        Command::new("schtasks").args(["/Query", "/TN", nom])
            .stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(SANS_FENETRE)
            .status().map(|s| s.success()).unwrap_or(false)
    }

    /// Lance `schtasks` avec ces arguments, en demandant l'élévation si besoin.
    fn schtasks(args: &[String]) -> Result<(), String> {
        let statut = if est_admin() {
            Command::new("schtasks").args(args).stdout(Stdio::null()).stderr(Stdio::null())
                .creation_flags(SANS_FENETRE).status()
        } else {
            // Une seule fenêtre UAC, puis plus jamais au démarrage
            let liste = args.iter().map(|a| format!("'{}'", a.replace('\'', "''"))).collect::<Vec<_>>().join(",");
            Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command",
                       &format!("$p = Start-Process schtasks -ArgumentList {liste} -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode")])
                .creation_flags(SANS_FENETRE).status()
        };
        match statut {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("schtasks a échoué (code {:?}) — autorisation refusée ?", s.code())),
            Err(e) => Err(e.to_string()),
        }
    }

    fn creer(nom: &str, faire_xml: fn(&Path, &str) -> String) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let utilisateur = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(),
                                  std::env::var("USERNAME").unwrap_or_default());
        let xml = std::env::temp_dir().join("cryo-tache.xml");
        std::fs::write(&xml, utf16_bom(&faire_xml(&exe, &utilisateur))).map_err(|e| e.to_string())?;
        let r = schtasks(&["/Create".into(), "/TN".into(), nom.into(), "/XML".into(),
                           xml.display().to_string(), "/F".into()]);
        let _ = std::fs::remove_file(&xml);
        r
    }

    pub fn installer_tache() -> Result<(), String> {
        creer(NOM_TACHE, xml_tache)
    }

    pub fn supprimer_tache() -> Result<(), String> {
        schtasks(&["/Delete".into(), "/TN".into(), NOM_TACHE.into(), "/F".into()])
    }

    pub fn installer_tache_admin() -> Result<(), String> {
        creer(NOM_TACHE_ADMIN, xml_tache_admin)
    }

    pub fn supprimer_tache_admin() -> Result<(), String> {
        schtasks(&["/Delete".into(), "/TN".into(), NOM_TACHE_ADMIN.into(), "/F".into()])
    }

    /// Lance la tâche administrateur (aucune fenêtre UAC) ; vrai si lancée.
    pub fn lancer_tache_admin() -> bool {
        Command::new("schtasks").args(["/Run", "/TN", NOM_TACHE_ADMIN])
            .stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(SANS_FENETRE)
            .status().map(|s| s.success()).unwrap_or(false)
    }

    /// Relance Cryo en administrateur (fenêtre UAC) ; vrai si le nouveau
    /// processus a été lancé (l'appelant doit alors s'arrêter).
    pub fn relancer_en_admin() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command",
                   &format!("Start-Process '{}' -ArgumentList '--attendre' -Verb RunAs", exe.display().to_string().replace('\'', "''"))])
            .creation_flags(SANS_FENETRE).status().map(|s| s.success()).unwrap_or(false)
    }
}

#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod autres {
    pub fn est_admin() -> bool {
        std::env::var("USER").map(|u| u == "root").unwrap_or(false)
    }
    pub fn tache_installee() -> bool {
        false
    }
    pub fn installer_tache() -> Result<(), String> {
        Err("le démarrage automatique n'existe que sous Windows".into())
    }
    pub fn supprimer_tache() -> Result<(), String> {
        Ok(())
    }
    pub fn tache_admin_installee() -> bool {
        false
    }
    pub fn installer_tache_admin() -> Result<(), String> {
        Err("le lancement en administrateur n'existe que sous Windows".into())
    }
    pub fn supprimer_tache_admin() -> Result<(), String> {
        Ok(())
    }
    pub fn lancer_tache_admin() -> bool {
        false
    }
    pub fn relancer_en_admin() -> bool {
        false
    }
}

#[cfg(not(windows))]
pub use autres::*;
