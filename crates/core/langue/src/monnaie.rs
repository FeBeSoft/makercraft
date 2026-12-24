//! Monnaie d'affichage des prix. Les prix sont enregistrés en nombres nus : changer de monnaie
//! change le symbole, sa place et les décimales, jamais les montants.

use std::sync::{PoisonError, RwLock};

/// Choix « Automatique » : la monnaie de Windows.
pub const AUTO: &str = "auto";
/// Choix « Autre » : le symbole saisi par l'utilisateur.
pub const AUTRE: &str = "autre";
/// Plus grand prix accepté dans une saisie (le yen ou le franc CFA ont de grands nombres).
pub const PRIX_MAX: f64 = 10_000_000.0;
/// Décimales permises.
pub const DECIMALES_MAX: u8 = 3;

/// Écriture d'un montant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monnaie {
    pub symbole: String,
    /// Symbole devant le montant (`$8.50`), sinon derrière (`8,50 €`).
    pub avant: bool,
    /// Espace entre le montant et le symbole.
    pub espace: bool,
    pub decimales: u8,
}

/// Monnaies proposées : code, symbole, devant, espace, décimales.
pub const LISTE: &[(&str, &str, bool, bool, u8)] = &[
    ("EUR", "€", false, true, 2),
    ("USD", "$", true, false, 2),
    ("GBP", "£", true, false, 2),
    ("CHF", "CHF", true, true, 2),
    ("CAD", "$ CA", false, true, 2),
    ("AUD", "A$", true, false, 2),
    ("JPY", "¥", true, false, 0),
    ("CNY", "CN¥", true, false, 2),
    ("INR", "₹", true, false, 2),
    ("BRL", "R$", true, true, 2),
    ("PLN", "zł", false, true, 2),
    ("CZK", "Kč", false, true, 2),
    ("SEK", "kr", false, true, 2),
    ("MAD", "DH", false, true, 2),
    ("TND", "DT", false, true, 3),
    ("XOF", "FCFA", false, true, 0),
];

static COURANTE: RwLock<Option<Monnaie>> = RwLock::new(None);

impl Default for Monnaie {
    fn default() -> Self {
        Self { symbole: "€".to_owned(), avant: false, espace: true, decimales: 2 }
    }
}

impl Monnaie {
    /// La monnaie de code `code` (ISO 4217), si elle est dans la liste.
    pub fn de_code(code: &str) -> Option<Self> {
        let (_, s, avant, espace, decimales) = LISTE.iter().find(|m| m.0 == code)?;
        Some(Self { symbole: (*s).to_owned(), avant: *avant, espace: *espace, decimales: *decimales })
    }

    /// Celle de Windows (Paramètres régionaux) ; ailleurs, ou si elle manque, l'euro.
    pub fn du_systeme() -> Self {
        systeme().unwrap_or_default()
    }

    /// Un montant, symbole compris.
    pub fn ecrire(&self, v: f64) -> String {
        self.poser(v, usize::from(self.decimales))
    }

    /// Comme [`Self::ecrire`], sans décimales pour un montant rond.
    pub fn court(&self, v: f64) -> String {
        let d = usize::from(self.decimales);
        let p = 10_f64.powi(i32::from(self.decimales));
        self.poser(v, if (v * p).round() % p == 0.0 { 0 } else { d })
    }

    fn poser(&self, v: f64, decimales: usize) -> String {
        let n = crate::decimale(&format!("{:.decimales$}", v.abs()));
        let signe = if v < 0.0 && n.contains(|c: char| ('1'..='9').contains(&c)) { "-" } else { "" };
        format!("{signe}{}{n}{}", self.prefixe(), self.suffixe())
    }

    /// Ce qui s'écrit devant le montant (vide si le symbole est derrière).
    pub fn prefixe(&self) -> String {
        if !self.avant || self.symbole.is_empty() { String::new() } else { format!("{}{}", self.symbole, if self.espace { " " } else { "" }) }
    }

    /// Ce qui s'écrit derrière le montant (vide si le symbole est devant).
    pub fn suffixe(&self) -> String {
        if self.avant || self.symbole.is_empty() { String::new() } else { format!("{}{}", if self.espace { " " } else { "" }, self.symbole) }
    }
}

/// Affiche les prix dans la monnaie `m`.
pub fn activer(m: Monnaie) {
    *COURANTE.write().unwrap_or_else(PoisonError::into_inner) = Some(m);
}

/// Monnaie affichée.
pub fn courante() -> Monnaie {
    COURANTE.read().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

/// Un prix dans la monnaie affichée : `8,50 €`.
pub fn prix(v: f64) -> String {
    courante().ecrire(v)
}

/// Un prix, sans décimales s'il est rond : `186 €`.
pub fn prix_court(v: f64) -> String {
    courante().court(v)
}

/// Symbole seul, pour un titre de colonne.
pub fn symbole() -> String {
    courante().symbole
}

/// Lit un montant tapé, avec ou sans symbole.
pub fn lire(texte: &str) -> Option<f64> {
    let s = symbole();
    let t = texte.trim();
    let t = t.strip_prefix(s.as_str()).unwrap_or(t);
    let t = t.strip_suffix(s.as_str()).unwrap_or(t);
    let net: String = t.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
    net.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0)
}

#[cfg(windows)]
fn systeme() -> Option<Monnaie> {
    let k = windows_registry::CURRENT_USER.open("Control Panel\\International").ok()?;
    let lire = |n: &str| k.get_string(n).ok();
    de_windows(&lire("sCurrency")?, &lire("iCurrency").unwrap_or_default(), &lire("iCurrDigits").unwrap_or_default())
}

#[cfg(not(windows))]
fn systeme() -> Option<Monnaie> {
    None
}

/// Réglages de Windows : symbole, place (0 `$1`, 1 `1$`, 2 `$ 1`, 3 `1 $`), décimales.
#[cfg_attr(not(windows), allow(dead_code))]
fn de_windows(symbole: &str, place: &str, decimales: &str) -> Option<Monnaie> {
    let symbole = symbole.trim();
    let place: u8 = place.trim().parse().unwrap_or(3);
    (!symbole.is_empty()).then(|| Monnaie {
        symbole: symbole.to_owned(),
        avant: place == 0 || place == 2,
        espace: place >= 2,
        decimales: decimales.trim().parse().unwrap_or(2).min(DECIMALES_MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_monnaie_a_son_ecriture() {
        let e = |c: &str, v: f64| Monnaie::de_code(c).map(|m| m.ecrire(v)).unwrap_or_default();
        assert_eq!(e("EUR", 8.5), "8,50 €");
        assert_eq!(e("USD", 8.5), "$8,50");
        assert_eq!(e("USD", -8.5), "-$8,50");
        assert_eq!(e("CHF", 8.5), "CHF 8,50");
        assert_eq!(e("JPY", 1250.4), "¥1250");
        assert_eq!(e("EUR", -0.001), "0,00 €");
    }

    #[test]
    fn montant_rond_sans_decimales() {
        let m = Monnaie::default();
        assert_eq!([m.court(186.0), m.court(6.6), m.court(0.001)], ["186 €", "6,60 €", "0 €"]);
    }

    #[test]
    fn reglages_de_windows() {
        let m = |s: &str, p: &str, d: &str| de_windows(s, p, d).map(|m| m.ecrire(1.5));
        assert_eq!(m("$", "0", "2").as_deref(), Some("$1,50"));
        assert_eq!(m("€", "3", "2").as_deref(), Some("1,50 €"));
        assert_eq!(m("Fr.", "2", "2").as_deref(), Some("Fr. 1,50"));
        assert_eq!(m("  ", "2", "2"), None);
    }

    #[test]
    fn montant_lu_avec_ou_sans_symbole() {
        assert_eq!([lire("1 250,5 €"), lire("12.5"), lire("-3"), lire("abc")], [Some(1250.5), Some(12.5), None, None]);
    }
}
