//! Aucune valeur en mm ne doit s'afficher telle quelle quand l'écran est en pouces : ce test
//! relit les sources et signale les écritures qui passent à côté de la conversion.
//!
//! `tf!("{} mm", v)` convertit de lui-même. Partout ailleurs, il faut `unites::texte(...)`,
//! `unites::longueur(...)`, `unites::nombre(...)` ou `.unite(" mm")` pour un champ de saisie.

use std::path::{Path, PathBuf};

/// Fichiers où les mm sont voulus : programmes écrits en mm, textes relus par un programme.
const EN_MM: &[&str] = &["ncp.rs", "carte.rs", "emulator.rs", "unites.rs"];

fn sources(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && !p.ends_with("target") && !p.ends_with("tests") {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// La ligne écrit-elle une longueur sans passer par `unites` ?
fn oubli(l: &str) -> bool {
    if l.trim_start().starts_with("//") || l.contains("unites::") || l.contains("en mm voulu") {
        return false;
    }
    let format_nu = l.contains("format!(\"") && !l.contains("tf!(") && ["} mm\"", "} mm ", "} mm,", "} mm/min"].iter().any(|u| l.contains(u));
    let suffixe = l.contains(".suffix(\" mm");
    let diametre = l.contains("Ø {}\"") && ["cote(", "num(", "mm("].iter().any(|f| l.contains(f));
    format_nu || suffixe || diametre
}

#[test]
fn every_length_shown_follows_the_unit() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut fichiers = Vec::new();
    for d in ["apps/makercraft/src", "crates"] {
        sources(&racine.join(d), &mut fichiers);
    }
    assert!(fichiers.len() > 100, "sources introuvables");
    let mut oublis = Vec::new();
    for f in fichiers.iter().filter(|f| !EN_MM.iter().any(|n| f.ends_with(n))) {
        let texte = std::fs::read_to_string(f).unwrap_or_default();
        for (i, l) in texte.lines().enumerate().take_while(|(_, l)| !l.contains("#[cfg(test)]")) {
            if oubli(l) {
                oublis.push(format!("{}:{} {}", f.display(), i + 1, l.trim()));
            }
        }
    }
    assert!(oublis.is_empty(), "longueurs sans conversion :\n{}", oublis.join("\n"));
}

#[test]
fn the_check_sees_the_usual_mistakes() {
    for l in [r#"format!("{} mm", v)"#, r#".suffix(" mm")"#, r#"format!("Ø {}", num(d))"#] {
        assert!(oubli(l), "{l}");
    }
    assert!(!oubli(r#"tf!("{} mm", v)"#) && !oubli(r#"unites::texte(format!("{} mm", v))"#));
}
