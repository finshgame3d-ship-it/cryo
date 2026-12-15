//! Journal dans un fichier (cryo.log), limité à ~1 Mo (l'ancien devient cryo.log.1).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

struct Journal {
    chemin: PathBuf,
    console: bool,
    verrou: Mutex<()>,
}

impl log::Log for Journal {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let ligne = format!("{} {:<5} {}\n", chrono_court(), r.level(), r.args());
        if self.console {
            print!("{ligne}");
        }
        let _g = self.verrou.lock();
        if std::fs::metadata(&self.chemin).map(|m| m.len() > 1_000_000).unwrap_or(false) {
            let _ = std::fs::rename(&self.chemin, self.chemin.with_extension("log.1"));
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.chemin) {
            let _ = f.write_all(ligne.as_bytes());
        }
    }

    fn flush(&self) {}
}

fn chrono_court() -> String {
    cryo_rendu::horloge::formater("yyyy-MM-dd HH:mm:ss", cryo_rendu::horloge::maintenant())
}

pub fn initialiser(chemin: PathBuf, console: bool) {
    if let Some(d) = chemin.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let j = Box::leak(Box::new(Journal { chemin, console, verrou: Mutex::new(()) }));
    let _ = log::set_logger(j).map(|()| log::set_max_level(log::LevelFilter::Info));
}
