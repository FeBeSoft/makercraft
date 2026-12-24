//! Unités d'affichage : millimètres ou pouces.
//!
//! Tout se calcule et s'enregistre en mm. Le passage en pouces se fait au dernier moment, à
//! l'affichage, et la saisie revient aussitôt en mm : un projet ne garde aucune trace du réglage.
//! Dans une phrase, `tf!` convertit de lui-même une valeur suivie de « mm » ou « mm/min ».

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::decimale;

/// Millimètres dans un pouce.
pub const POUCE: f64 = 25.4;

static POUCES: AtomicBool = AtomicBool::new(false);

thread_local! {
    static ICI: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Affiche et lit les longueurs en pouces (`true`) ou en mm.
pub fn activer(pouces: bool) {
    POUCES.store(pouces, Ordering::Relaxed);
}

/// Vrai quand l'affichage est en pouces.
pub fn pouces() -> bool {
    ICI.get().unwrap_or_else(|| POUCES.load(Ordering::Relaxed))
}

/// Exécute `f` dans l'unité donnée, sans toucher au réglage : un G-code en mm garde ses
/// commentaires en mm même si l'écran est en pouces.
pub fn avec<R>(pouces: bool, f: impl FnOnce() -> R) -> R {
    struct Remettre(Option<bool>);
    impl Drop for Remettre {
        fn drop(&mut self) {
            ICI.set(self.0);
        }
    }
    let _r = Remettre(ICI.replace(Some(pouces)));
    f()
}

/// Unité de longueur affichée, pour une unité écrite en mm dans le code. Une autre unité (`°`,
/// `min`) est rendue telle quelle.
pub fn unite(u: &str) -> &str {
    if !pouces() {
        return u;
    }
    match u {
        "mm" => "in",
        "mm/min" => "in/min",
        "mm/s" => "in/s",
        "mm²" => "in²",
        u => u,
    }
}

/// Vrai pour une unité que [`unite`] convertit : `mm`, `mm/min`, `mm/s`.
pub fn est_longueur(u: &str) -> bool {
    matches!(u, "mm" | "mm/min" | "mm/s")
}

/// La longueur `mm` dans l'unité affichée.
pub fn valeur(mm: f64) -> f64 {
    if pouces() { mm / POUCE } else { mm }
}

/// Une longueur saisie dans l'unité affichée, en mm.
pub fn en_mm(v: f64) -> f64 {
    if pouces() { v * POUCE } else { v }
}

/// Décimales en pouces pour une valeur que l'on écrit avec `d` décimales en mm.
fn decimales(d: usize, avance: bool) -> usize {
    match (avance, d) {
        (true, d) => d + 1,
        (false, d) => (d + 2).min(4),
    }
}

/// Écrit `v` avec `d` décimales au plus, sans zéros inutiles, avec le signe décimal de la langue.
pub fn net(v: f64, d: usize) -> String {
    let t = format!("{v:.d$}");
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    decimale(if t == "-0" { "0" } else { t })
}

/// Le nombre seul, dans l'unité affichée : 3 décimales au plus en mm, 4 en pouces.
pub fn nombre(mm: f64) -> String {
    if pouces() { net(mm / POUCE, 4) } else { net(mm, 3) }
}

/// Une valeur écrite avec `d` décimales en mm (`{:.d}`), à une précision équivalente en pouces. Pour
/// une valeur sans unité à côté d'une autre qui en a une.
pub fn pres(mm: f64, d: usize) -> String {
    if pouces() { net(mm / POUCE, decimales(d, false)) } else { decimale(&format!("{mm:.d$}")) }
}

/// Une longueur et son unité : `12,7 mm`, `0.5 in`.
pub fn longueur(mm: f64) -> String {
    format!("{} {}", nombre(mm), unite("mm"))
}

/// Une avance et son unité : `800 mm/min`, `31.5 in/min`.
pub fn avance(mm_min: f64) -> String {
    let n = if pouces() { net(mm_min / POUCE, 1) } else { net(mm_min, 0) };
    format!("{n} {}", unite("mm/min"))
}

/// Une valeur en mm insérée par `tf!` devant son unité. `format` est celui de la phrase (`:.2`).
pub trait EnPouces {
    fn en_pouces(&self, format: &str, avance: bool) -> String;
}

macro_rules! nombres {
    ($($t:ty),*) => {$(
        impl EnPouces for $t {
            fn en_pouces(&self, format: &str, avance: bool) -> String {
                #[allow(clippy::unnecessary_cast)]
                let v = *self as f64 / POUCE;
                let d = format.split_once('.').and_then(|(_, p)| p.parse().ok()).unwrap_or(if avance { 0 } else { 3 });
                let signe = if format.contains('+') && v >= 0.0 { "+" } else { "" };
                format!("{signe}{}", net(v, decimales(d, avance)))
            }
        }
    )*};
}
nombres!(f64, f32, u8, u16, u32, u64, usize, i32, i64);

impl EnPouces for str {
    fn en_pouces(&self, _: &str, avance: bool) -> String {
        convertir(self, if avance { 1 } else { 4 })
    }
}

impl EnPouces for String {
    fn en_pouces(&self, format: &str, avance: bool) -> String {
        self.as_str().en_pouces(format, avance)
    }
}

impl<T: EnPouces + ?Sized> EnPouces for &T {
    fn en_pouces(&self, format: &str, avance: bool) -> String {
        (**self).en_pouces(format, avance)
    }
}

/// Un morceau de texte : un nombre, ou ce qui sépare deux nombres.
fn morceaux(texte: &str) -> Vec<(bool, &str)> {
    let mut v: Vec<(bool, &str)> = Vec::new();
    let o = texte.as_bytes();
    let (mut debut, mut i) = (0, 0);
    while i < o.len() {
        // « ER11 », « G21 » : un chiffre collé à une lettre n'est pas une mesure
        let colle = i > 0 && texte[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() && c != 'x');
        if !o[i].is_ascii_digit() || colle {
            i += 1;
            while !texte.is_char_boundary(i) {
                i += 1;
            }
            continue;
        }
        let mut fin = i;
        while fin < o.len() && (o[fin].is_ascii_digit() || (matches!(o[fin], b',' | b'.') && o.get(fin + 1).is_some_and(u8::is_ascii_digit))) {
            fin += 1;
        }
        v.extend((debut < i).then(|| (false, &texte[debut..i])));
        v.push((true, &texte[i..fin]));
        (debut, i) = (fin, fin);
    }
    v.extend((debut < o.len()).then(|| (false, &texte[debut..])));
    v
}

/// Convertit chaque nombre d'un texte déjà écrit en mm (`3,175`, `10 x 20`).
fn convertir(texte: &str, d: usize) -> String {
    let en = |n: &str| n.replace(',', ".").parse().map_or_else(|_| n.to_owned(), |v: f64| net(v / POUCE, d));
    morceaux(texte).into_iter().map(|(nombre, m)| if nombre { en(m) } else { m.to_owned() }).collect()
}

/// L'unité écrite au début de `s`, après une espace, et sa longueur en octets.
fn unite_en_tete(s: &str) -> Option<(&'static str, usize)> {
    let r = s.strip_prefix([' ', '\u{a0}', '\u{202f}'])?;
    let u = ["mm/min", "mm/s", "mm"].into_iter().find(|u| {
        r.strip_prefix(u).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || "/²³".contains(c)))
    })?;
    Some((u, s.len() - r.len() + u.len()))
}

/// Textes entre deux nombres qui partagent l'unité du dernier.
const LIENS: &[&str] = &[" x ", " × ", "x", "×", " à ", " et ", " ou ", " / ", " puis ", " to ", " and ", " or ", " then "];

/// Convertit les longueurs d'un texte tout fait (« 0,2 à 0,5 mm »), unités comprises. `ecrire`
/// reçoit la valeur en pouces et l'unité d'origine.
fn passer(texte: &str, ecrire: impl Fn(f64, &str) -> String) -> String {
    let v = morceaux(texte);
    let mut mesures: Vec<Option<&'static str>> = vec![None; v.len()];
    for i in (0..v.len()).filter(|&i| v[i].0) {
        mesures[i] = v.get(i + 1).and_then(|s| unite_en_tete(s.1)).map(|u| u.0);
    }
    for i in (2..v.len()).rev() {
        if v[i].0 && v[i - 2].0 && mesures[i - 2].is_none() && LIENS.contains(&v[i - 1].1) {
            mesures[i - 2] = mesures[i];
        }
    }
    let mut out = String::with_capacity(texte.len());
    for (i, (nombre, m)) in v.iter().enumerate() {
        match (nombre, i.checked_sub(1).and_then(|k| mesures[k]), mesures[i]) {
            (true, _, Some(u)) => match m.replace(',', ".").parse::<f64>() {
                Ok(x) => out.push_str(&ecrire(x / POUCE, u)),
                Err(_) => out.push_str(m),
            },
            (false, Some(_), _) if let Some((u, n)) = unite_en_tete(m) => {
                out.push(' ');
                out.push_str(unite(u));
                out.push_str(&m[n..]);
            }
            _ => out.push_str(m),
        }
    }
    out
}

/// Un texte tout fait dont les valeurs sont en mm (`format!("{} mm", ...)`), dans l'unité affichée.
pub fn texte(s: String) -> String {
    if pouces() && s.contains("mm") { passer(&s, |v, u| net(v, if u == "mm/min" { 1 } else { 4 })) } else { s }
}

/// Un texte d'aide, dont les ordres de grandeur en mm (« 0,2 mm de plus ») s'arrondissent à deux
/// chiffres en pouces. Le résultat est gardé : les mêmes textes reviennent à chaque image.
pub(crate) fn aide(s: &str) -> Option<&'static str> {
    static VUS: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);
    if !pouces() || !s.contains("mm") {
        return None;
    }
    let mut g = VUS.lock().unwrap_or_else(PoisonError::into_inner);
    let vus = g.get_or_insert_default();
    // la clé porte le signe décimal : la langue peut changer
    let cle = format!("{}{s}", decimale("."));
    if let Some(t) = vus.get(&cle) {
        return Some(t);
    }
    let t: &'static str = passer(s, |v, _| net(v, deux_chiffres(v))).leak();
    vus.insert(cle, t);
    Some(t)
}

/// Décimales qui gardent deux chiffres significatifs.
fn deux_chiffres(v: f64) -> usize {
    if v <= 0.0 { 0 } else { (1.0 - v.log10().floor()).clamp(0.0, 5.0) as usize }
}

/// Lit une longueur tapée dans l'unité affichée, en mm. L'unité peut être forcée (`3mm`, `0.5in`,
/// `1/2"`) et une fraction est acceptée (`1/8`, `1 1/2`).
pub fn lire(texte: &str) -> Option<f64> {
    let t = texte.trim().to_lowercase().replace(['\u{202f}', '\u{a0}'], " ").replace('\u{2212}', "-").replace(',', ".");
    let (t, k) = [("mm", 1.0), ("cm", 10.0), ("in", POUCE), ("po", POUCE), ("\"", POUCE), ("''", POUCE)]
        .iter()
        .find_map(|(u, k)| t.strip_suffix(u).map(|r| (r.trim().to_owned(), *k)))
        .unwrap_or_else(|| (t.clone(), if pouces() { POUCE } else { 1.0 }));
    let v = if let Some((a, b)) = t.split_once('/') {
        let (neg, a) = a.trim().strip_prefix('-').map_or((false, a.trim()), |r| (true, r.trim()));
        let (entier, haut) = a.rsplit_once(' ').map_or((0.0, a), |(e, h)| (e.trim().parse().unwrap_or(f64::NAN), h));
        let v = entier + haut.parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?;
        if neg { -v } else { v }
    } else {
        t.replace(' ', "").parse().ok()?
    };
    // au nanomètre : 1,5 x 25,4 donne 38,1 et non 38,099999999999994
    Some((v * k * 1e6).round() / 1e6).filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tf;

    #[test]
    fn affichage_et_saisie_en_pouces() {
        assert_eq!([longueur(12.7), avance(800.0)], ["12,7 mm", "800 mm/min"]);
        assert_eq!([lire("3,175"), lire("1/8in"), lire("1 1/2\""), lire("abc"), lire("1/0")], [Some(3.175), Some(3.175), Some(38.1), None, None]);
        let (d, f, x) = (3.175, 800.0, "25,4 x 12,7");
        let phrases = || [
            tf!("Ø {:.2} mm, {f:.0} mm/min", d),
            tf!("{x} mm"),
            tf!("{} mm", net(3.0, 3)),
            tf!("{d} x {f:.1} x {} mm", 50.8),
            tf!("{f:.0} tr/min"),
        ];
        let lus = || [lire("0.125"), lire("1/8"), lire("3mm"), lire("-1 1/2")];
        let mots = || [unite("mm"), unite("mm/min"), unite("°")];
        let textes = || [longueur(12.7), avance(800.0), longueur(-0.0)];
        assert_eq!(avec(true, phrases), ["Ø 0,125 in, 31,5 in/min", "1 x 0,5 in", "0,1181 in", "0,125 x 31,496 x 2 in", "800 tr/min"]);
        assert_eq!(avec(true, lus), [Some(3.175), Some(3.175), Some(3.0), Some(-38.1)]);
        assert_eq!(avec(true, mots), ["in", "in/min", "°"]);
        assert_eq!(avec(true, textes), ["0,5 in", "31,5 in/min", "0 in"]);
    }

    #[test]
    fn nombres_dans_un_texte() {
        assert_eq!(convertir("25,4, puis 50.8.", 4), "1, puis 2.");
        assert_eq!(convertir("-", 4), "-");
        let t = |s: &str| avec(true, || texte(s.to_owned()));
        assert_eq!(t("ER11 6,35 mm"), "ER11 0,25 in");
        assert_eq!(t("T3 : 25.4 x 50.8 mm, 254 mm/min, 12 mm²"), "T3 : 1 x 2 in, 10 in/min, 12 mm²");
        assert_eq!(texte("6,35 mm".to_owned()), "6,35 mm");
    }

    #[test]
    fn textes_d_aide() {
        let t = |s| avec(true, || crate::t(s));
        assert_eq!(t("autour de 0,2 à 0,5 mm."), "autour de 0,0079 à 0,02 in.");
        assert_eq!(t("Étiquette de 50 x 25 mm"), "Étiquette de 2 x 0,98 in");
        assert_eq!(t("Impulsions par mm, fin de 3 mois"), "Impulsions par mm, fin de 3 mois");
    }
}
