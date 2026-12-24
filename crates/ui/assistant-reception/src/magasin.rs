//! Fiche et étiquette d'un outil déjà au magasin, fiche d'un accessoire : données imprimées,
//! tirées de la base. Seules les cotes connues de la banque y figurent (aucune valeur par
//! défaut).

use makercraft_langue::unites;
use std::collections::BTreeMap;

use makercraft_langue::{t, tf};
use makercraft_fiches::{Cote, Etiquette, FicheAccessoire, FicheOutil};
use makercraft_tooldb::{Accessory, State, StockItem, Tool};

use crate::dessin::mm;
use crate::formes::{Forme, Formes};

/// Cotes d'une forme, mises en forme pour l'impression ; une cote sans valeur est sautée.
pub(crate) fn cotes(f: &Forme, t: &Formes, valeurs: &BTreeMap<String, f64>) -> Vec<Cote> {
    f.cotes
        .iter()
        .filter_map(|c| {
            let d = t.cote.get(c)?;
            let v = *valeurs.get(c)?;
            let u = if d.unite.is_empty() { String::new() } else { format!(" {}", d.unite) };
            Some(Cote { code: c.clone(), nom: crate::formes::traduit(&d.nom).to_owned(), valeur: if d.entier { format!("{}", v.round() as i64) } else { unites::texte(format!("{}{u}", mm(v))) } })
        })
        .collect()
}

/// Ajoute la ligne si la valeur n'est pas vide.
fn ligne(l: &mut Vec<(String, String)>, k: &str, v: &str) {
    if !v.trim().is_empty() {
        l.push((k.to_owned(), v.trim().to_owned()));
    }
}

fn prix(v: f64) -> String {
    if v > 0.0 { makercraft_langue::monnaie::prix(v) } else { String::new() }
}

/// Longueur totale notée à la réception dans la remarque (« longueur totale 38 mm »).
pub fn longueur_totale(it: &StockItem) -> Option<f64> {
    it.note.strip_prefix("longueur totale ")?.trim_end_matches(" mm").replace(',', ".").parse().ok()
}

/// Fiche d'un outil du magasin.
pub fn fiche_outil(it: &StockItem, tool: Option<&Tool>, date: &str) -> FicheOutil {
    let formes = Formes::integrees();
    let forme = tool.and_then(|t| formes.par_type(&t.kind)).and_then(|i| formes.forme.get(i));
    let l1 = longueur_totale(it);
    let mut v = BTreeMap::new();
    if let Some(t) = tool {
        for (code, x) in [("D1", Some(t.diameter_mm)), ("Z", Some(f64::from(t.flutes))), ("L2", t.flute_length_mm), ("D2", t.shank_mm), ("A", t.angle_deg), ("D3", t.tip_diameter_mm), ("L1", l1)] {
            if let Some(x) = x {
                v.insert(code.to_owned(), x);
            }
        }
    }
    if let Some(f) = forme {
        f.calculer(&mut v);
    }
    let mut achat = Vec::new();
    ligne(&mut achat, t!("Référence"), &it.maker_ref);
    ligne(&mut achat, t!("Fournisseur"), &it.supplier);
    ligne(&mut achat, t!("Prix unitaire TTC"), &prix(it.price_eur));
    ligne(&mut achat, t!("Pince"), &it.collet_mm.map(|c| unites::texte(format!("ER11 {} mm", mm(c)))).unwrap_or_default());
    ligne(&mut achat, t!("Exemplaires"), &tf!("{} neuf(s), {} en service", it.count(State::Neuf), it.count(State::Service)));
    ligne(&mut achat, t!("Seuil de réappro"), &tf!("{} neuf(s)", it.threshold));
    FicheOutil {
        numero: it.number,
        perso: it.perso_no.clone(),
        nom: makercraft_langue::banque(&it.name).to_owned(),
        forme: forme.map(|f| crate::formes::traduit(&f.nom).to_owned()).unwrap_or_default(),
        cotes: forme.map(|f| cotes(f, &formes, &v)).unwrap_or_default(),
        achat,
        // déjà dans les cotes si c'est la longueur totale
        remarque: match l1 {
            Some(_) if tool.is_some() => String::new(),
            Some(l) => tf!("longueur totale {} mm", mm(l)),
            None => it.note.clone(),
        },
        date: date.to_owned(),
    }
}

/// Étiquette d'un outil du magasin.
pub fn etiquette(it: &StockItem, tool: Option<&Tool>) -> Etiquette {
    let mut c = Vec::new();
    if let Some(t) = tool {
        c.push(format!("Ø {}", unites::nombre(t.diameter_mm)));
        if let Some(q) = t.shank_mm {
            c.push(tf!("queue {}", unites::nombre(q)));
        }
    }
    Etiquette { numero: it.number, perso: it.perso_no.clone(), nom: makercraft_langue::banque(&it.name).to_owned(), cotes: c.join(" · "), pince: it.collet_mm.map(|c| format!("ER11 {}", unites::nombre(c))).unwrap_or_default() }
}

/// Fiche d'un accessoire ; `outils` : ceux du magasin qui s'en servent.
pub fn fiche_accessoire(a: &Accessory, outils: &[&StockItem], date: &str) -> FicheAccessoire {
    let mut lignes = Vec::new();
    ligne(&mut lignes, t!("En stock"), &a.qty.to_string());
    ligne(&mut lignes, "Ø", &a.diameter_mm.map(|d| unites::texte(format!("{} mm", mm(d)))).unwrap_or_default());
    ligne(&mut lignes, t!("Référence"), &a.maker_ref);
    ligne(&mut lignes, t!("Fournisseur"), &a.supplier);
    ligne(&mut lignes, t!("Prix unitaire TTC"), &prix(a.price_eur));
    if a.threshold > 0 {
        ligne(&mut lignes, t!("Seuil de réappro"), &a.threshold.to_string());
    }
    FicheAccessoire { nom: a.name.clone(), famille: t!(&a.family).to_owned(), lignes, outils: outils.iter().map(|i| format!("T{} {}", i.number, makercraft_langue::banque(&i.name))).collect(), remarque: a.note.clone(), date: date.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outil_du_magasin() {
        let t = Tool { id: "b".into(), name: "Boule 4".into(), kind: "ballnose".into(), diameter_mm: 4.0, flutes: 2, angle_deg: None, tip_diameter_mm: None, flute_length_mm: None, shank_mm: Some(6.0), rpm_max: None };
        let it = StockItem { number: 12, name: "Boule 4".into(), collet_mm: Some(6.0), price_eur: 8.5, note: "longueur totale 50,5 mm".into(), ..StockItem::default() };
        let f = fiche_outil(&it, Some(&t), "2026-12-12");
        assert_eq!(f.forme, "Fraise boule");
        let codes: Vec<&str> = f.cotes.iter().map(|c| c.code.as_str()).collect();
        assert!(codes.contains(&"D1") && codes.contains(&"D2"));
        assert!(!codes.contains(&"L2"), "une cote inconnue ne s'imprime pas");
        assert!(f.achat.contains(&("Prix unitaire TTC".to_owned(), "8,50 €".to_owned())));
        assert!(!f.achat.iter().any(|l| l.0 == "Fournisseur"));
        let e = etiquette(&it, Some(&t));
        assert_eq!((e.cotes.as_str(), e.pince.as_str()), ("Ø 4 · queue 6", "ER11 6"));
        assert!(f.cotes.iter().any(|c| c.code == "L1" && c.valeur == "50,5 mm") && f.remarque.is_empty());
        // outil dont la description a disparu de la banque
        assert!(fiche_outil(&it, None, "").cotes.is_empty());
        assert_eq!(etiquette(&it, None).cotes, "");
    }

    #[test]
    fn accessoire() {
        let a = Accessory { name: "Pince 6".into(), family: "Pinces ER11".into(), qty: 2, diameter_mm: Some(6.0), ..Accessory::default() };
        let it = StockItem { number: 12, name: "Boule 4".into(), ..StockItem::default() };
        let f = fiche_accessoire(&a, &[&it], "2026-12-12");
        assert_eq!(f.outils, ["T12 Boule 4"]);
        assert_eq!(f.lignes, [("En stock".to_owned(), "2".to_owned()), ("Ø".to_owned(), "6 mm".to_owned())]);
    }
}
