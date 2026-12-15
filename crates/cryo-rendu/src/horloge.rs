//! Formats d'heure et de date en français, sans dépendre des réglages
//! régionaux de Windows.
//!
//! Jetons : HH (heure 00-23), mm, ss, dd (jour 01-31), d (1-31), MM (mois
//! 01-12), MMMM (janvier…), yyyy, dddd (lundi…), ddd (lun.…). Le reste est
//! recopié tel quel.

use chrono::{Datelike, NaiveDateTime, Timelike};

const JOURS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                          "septembre", "octobre", "novembre", "décembre"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August",
                            "September", "October", "November", "December"];

static ANGLAIS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Noms des jours et des mois en anglais (interface de Cryo en anglais).
pub fn definir_anglais(oui: bool) {
    ANGLAIS.store(oui, std::sync::atomic::Ordering::Relaxed);
}

/// Interface en anglais ? (choisi par Cryo)
pub fn anglais() -> bool {
    ANGLAIS.load(std::sync::atomic::Ordering::Relaxed)
}

fn noms() -> (&'static [&'static str; 7], &'static [&'static str; 12], bool) {
    if ANGLAIS.load(std::sync::atomic::Ordering::Relaxed) { (&DAYS, &MONTHS, true) } else { (&JOURS, &MOIS, false) }
}

pub fn formater(format: &str, t: NaiveDateTime) -> String {
    let (jours, mois, en) = noms();
    let jetons: [(&str, Box<dyn Fn() -> String>); 11] = [
        ("yyyy", Box::new(move || format!("{:04}", t.year()))),
        ("MMMM", Box::new(move || mois[t.month0() as usize].to_string())),
        ("dddd", Box::new(move || jours[t.weekday().num_days_from_monday() as usize].to_string())),
        // « sam. » en français, « Sat » en anglais
        ("ddd", Box::new(move || {
            let j = &jours[t.weekday().num_days_from_monday() as usize][..3];
            if en { j.to_string() } else { format!("{j}.") }
        })),
        ("HH", Box::new(move || format!("{:02}", t.hour()))),
        ("mm", Box::new(move || format!("{:02}", t.minute()))),
        ("ss", Box::new(move || format!("{:02}", t.second()))),
        ("dd", Box::new(move || format!("{:02}", t.day()))),
        ("MM", Box::new(move || format!("{:02}", t.month()))),
        ("d", Box::new(move || t.day().to_string())),
        ("H", Box::new(move || t.hour().to_string())),
    ];
    let mut out = String::new();
    let mut reste = format;
    'externe: while !reste.is_empty() {
        for (jeton, valeur) in &jetons {
            if let Some(suite) = reste.strip_prefix(jeton) {
                out.push_str(&valeur());
                reste = suite;
                continue 'externe;
            }
        }
        let c = reste.chars().next().unwrap();
        out.push(c);
        reste = &reste[c.len_utf8()..];
    }
    out
}

/// Heure locale du système.
pub fn maintenant() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}
