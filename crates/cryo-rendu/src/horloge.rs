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

pub fn formater(format: &str, t: NaiveDateTime) -> String {
    let jetons: [(&str, Box<dyn Fn() -> String>); 11] = [
        ("yyyy", Box::new(move || format!("{:04}", t.year()))),
        ("MMMM", Box::new(move || MOIS[t.month0() as usize].to_string())),
        ("dddd", Box::new(move || JOURS[t.weekday().num_days_from_monday() as usize].to_string())),
        ("ddd", Box::new(move || format!("{}.", &JOURS[t.weekday().num_days_from_monday() as usize][..3]))),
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
