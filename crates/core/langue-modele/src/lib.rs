//! Ce que partagent la macro `tf!` et `cargo xtask langues` : la clé d'une phrase à valeurs,
//! telle qu'elle est écrite dans les fichiers de langue, et le relevé des textes du code.
//!
//! La phrase du code garde l'écriture de `format!` ; la clé ne montre au traducteur que des noms :
//! `"Ø {:.2} mm, {nom}"` avec `o.diametre` devient
//! `Ø {diametre} {unite}, {nom}`.

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, LitStr, Member, Token};

/// Contexte des lignes de pluriel (`{n} pièce|{n} pièces`).
pub const PLURIEL: &str = "pluriel";

/// Une valeur insérée dans la phrase : son nom dans la clé, son format (`:.2`) et son expression.
pub struct Valeur {
    pub nom: String,
    pub format: String,
    pub expr: Expr,
    /// Longueur en mm à convertir quand l'affichage est en pouces.
    pub mesure: Option<Mesure>,
}

/// Nature d'une valeur suivie d'une unité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mesure {
    Longueur,
    Avance,
}

/// Une phrase à valeurs, prête à traduire.
pub struct Phrase {
    pub cle: String,
    pub valeurs: Vec<Valeur>,
    pub span: Span,
}

struct Args {
    texte: LitStr,
    anonymes: Vec<Expr>,
    nommes: Vec<(Ident, Expr)>,
}

impl Parse for Args {
    fn parse(s: ParseStream) -> syn::Result<Self> {
        let mut a = Self { texte: s.parse()?, anonymes: Vec::new(), nommes: Vec::new() };
        while !s.is_empty() {
            s.parse::<Token![,]>()?;
            if s.is_empty() {
                break;
            }
            if s.peek(Ident) && s.peek2(Token![=]) && !s.peek2(Token![==]) {
                let nom = s.parse()?;
                s.parse::<Token![=]>()?;
                a.nommes.push((nom, s.parse()?));
            } else {
                a.anonymes.push(s.parse()?);
            }
        }
        Ok(a)
    }
}

/// Nom parlant tiré d'une expression simple : `x`, `self.x`, `*x`, `&a.x`.
fn nom_de(e: &Expr) -> Option<String> {
    match e {
        Expr::Path(p) => p.path.get_ident().map(ToString::to_string),
        Expr::Field(f) => match &f.member {
            Member::Named(n) => Some(n.to_string()),
            Member::Unnamed(_) => None,
        },
        Expr::Reference(r) => nom_de(&r.expr),
        Expr::Unary(u) => nom_de(&u.expr),
        Expr::Paren(p) => nom_de(&p.expr),
        _ => None,
    }
}

/// Lit les arguments de `tf!` (les mêmes que ceux de `format!`).
pub fn phrase(tokens: TokenStream) -> syn::Result<Phrase> {
    let a: Args = syn::parse2(tokens)?;
    let span = a.texte.span();
    let err = |m: &str| syn::Error::new(span, m);
    let texte = a.texte.value();
    let mut cle = String::with_capacity(texte.len());
    let mut valeurs: Vec<(String, Valeur)> = Vec::new();
    let mut suivant = 0usize;
    let mut reste = texte.as_str();
    // chaque valeur à sa place : son rang, le texte qui la précède, l'unité qui la suit
    let mut places: Vec<(usize, String, Option<Mesure>)> = Vec::new();
    let mut avant = String::new();
    while let Some(i) = reste.find(['{', '}']) {
        cle.push_str(&reste[..i]);
        avant.push_str(&reste[..i]);
        let apres = &reste[i..];
        if apres.starts_with("{{") || apres.starts_with("}}") {
            cle.push_str(&apres[..2]);
            avant.push_str(&apres[..2]);
            reste = &apres[2..];
            continue;
        }
        let fin = apres.find('}').filter(|_| apres.starts_with('{')).ok_or_else(|| err("accolade seule dans la phrase"))?;
        let dedans = &apres[1..fin];
        reste = &apres[fin + 1..];
        let (qui, format) = dedans.split_at(dedans.find(':').unwrap_or(dedans.len()));
        if format.contains(['$', '*']) {
            return Err(err("tf! : largeur ou précision variable, à calculer avant la phrase"));
        }
        let qui = qui.trim();
        let (expr, repere) = if qui.is_empty() || qui.chars().all(|c| c.is_ascii_digit()) {
            let n = if qui.is_empty() {
                suivant += 1;
                suivant - 1
            } else {
                qui.parse().map_err(|_| err("numéro de valeur illisible"))?
            };
            (a.anonymes.get(n).cloned().ok_or_else(|| err("il manque une valeur"))?, format!("{n}{format}"))
        } else {
            let e = a.nommes.iter().find(|(n, _)| n == qui).map(|(_, e)| e.clone());
            (e.map_or_else(|| syn::parse_str::<Ident>(qui).map(|i| ident(i, span)), Ok)?, format!("{qui}{format}"))
        };
        // l'unité qui suit une valeur est elle aussi une valeur : les fichiers de langue ne changeront
        // pas quand l'affichage passera en pouces
        let unite = UNITES.iter().find(|(u, _)| {
            reste.strip_prefix(' ').and_then(|r| r.strip_prefix(u)).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || "/²³".contains(c)))
        });
        let mesure = unite.map(|(u, _)| if *u == "mm" { Mesure::Longueur } else { Mesure::Avance });
        // la même valeur écrite deux fois garde le même nom
        if let Some((k, (_, v))) = valeurs.iter().enumerate().find(|(_, (r, _))| *r == repere) {
            places.push((k, std::mem::take(&mut avant), mesure));
            cle.push_str(&format!("{{{}}}", v.nom));
            reste = ajouter_unite(&mut cle, &mut valeurs, unite, reste)?;
            continue;
        }
        let voulu = if a.nommes.iter().any(|(n, _)| n == qui) { Some(qui.to_owned()) } else { nom_de(&expr) };
        let base = voulu.unwrap_or_else(|| (valeurs.len() + 1).to_string());
        let mut nom = base.clone();
        let mut k = 2;
        while valeurs.iter().any(|(_, v)| v.nom == nom) {
            nom = format!("{base}_{k}");
            k += 1;
        }
        cle.push_str(&format!("{{{nom}}}"));
        places.push((valeurs.len(), std::mem::take(&mut avant), mesure));
        valeurs.push((repere, Valeur { nom, format: format.to_owned(), expr, mesure: None }));
        reste = ajouter_unite(&mut cle, &mut valeurs, unite, reste)?;
    }
    cle.push_str(reste);
    // « 10 x 20 mm » : l'unité écrite une fois vaut pour toute la suite de valeurs
    let mut i = places.len();
    while i > 1 {
        i -= 1;
        let (_, entre, m) = &places[i];
        let (m, lie) = (*m, LIENS.contains(&entre.as_str()));
        if lie && places[i - 1].2.is_none() {
            places[i - 1].2 = m;
        }
    }
    for (k, v) in valeurs.iter_mut().enumerate() {
        let mut vues = places.iter().filter(|p| p.0 == k).map(|p| p.2);
        v.1.mesure = vues.next().flatten();
        if vues.any(|m| m != v.1.mesure) {
            return Err(err("tf! : la même valeur est écrite avec et sans unité, lui donner deux noms"));
        }
    }
    Ok(Phrase { cle, valeurs: valeurs.into_iter().map(|(_, v)| v).collect(), span })
}

/// Unités reconnues derrière une valeur, et leur nom dans la clé.
const UNITES: &[(&str, &str)] = &[("mm/min", "unite_avance"), ("mm", "unite")];

/// Textes entre deux valeurs qui partagent l'unité de la dernière.
const LIENS: &[&str] = &[" x ", " × ", "x", "×", " à ", " et ", " ou ", " / ", " Y ", ", Y ", " ; Y ", " / Y ", " / Z ", ", Z "];

/// Remplace l'unité écrite au début de `reste` par une valeur.
fn ajouter_unite<'a>(
    cle: &mut String,
    valeurs: &mut Vec<(String, Valeur)>,
    unite: Option<&(&str, &str)>,
    reste: &'a str,
) -> syn::Result<&'a str> {
    let Some((u, nom)) = unite else { return Ok(reste) };
    cle.push_str(&format!(" {{{nom}}}"));
    if !valeurs.iter().any(|(_, v)| v.nom == *nom) {
        let expr = syn::parse_str(&format!("::makercraft_langue::unite({u:?})"))?;
        valeurs.push((format!("unité {u}"), Valeur { nom: (*nom).to_owned(), format: String::new(), expr, mesure: None }));
    }
    Ok(&reste[u.len() + 1..])
}

fn ident(i: Ident, span: Span) -> Expr {
    let i = Ident::new(&i.to_string(), span);
    Expr::Path(syn::ExprPath { attrs: Vec::new(), qself: None, path: i.into() })
}

/// Arguments de `pl!` : le nombre, la forme au singulier, la forme au pluriel.
pub struct Pluriel {
    pub nombre: Expr,
    pub un: LitStr,
    pub plusieurs: LitStr,
}

impl Parse for Pluriel {
    fn parse(s: ParseStream) -> syn::Result<Self> {
        let nombre = s.parse()?;
        s.parse::<Token![,]>()?;
        let un = s.parse()?;
        s.parse::<Token![,]>()?;
        let plusieurs = s.parse()?;
        let _: Option<Token![,]> = s.parse()?;
        Ok(Self { nombre, un, plusieurs })
    }
}

impl Pluriel {
    pub fn cle(&self) -> String {
        format!("{}|{}", self.un.value(), self.plusieurs.value())
    }
}

/// Un texte relevé dans le code : contexte, clé et ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texte {
    pub contexte: String,
    pub cle: String,
    pub ligne: usize,
}

/// Relève les textes passés à `t!`, `tc!`, `n!`, `tf!` et `pl!` dans un fichier Rust.
pub fn releve(source: &str) -> syn::Result<Vec<Texte>> {
    let mut out = Vec::new();
    parcourir(source.parse::<TokenStream>().map_err(|e| syn::Error::new(Span::call_site(), e))?, &mut out)?;
    Ok(out)
}

/// Retire le point de `v0 = .0`, une écriture de `thiserror` qui n'est pas du Rust.
fn sans_point(ts: TokenStream) -> TokenStream {
    let est = |t: Option<&TokenTree>, c: char| matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c);
    let v: Vec<TokenTree> = ts.into_iter().collect();
    (0..v.len()).filter(|&i| !(est(v.get(i), '.') && i > 0 && est(v.get(i - 1), '='))).map(|i| v[i].clone()).collect()
}

/// L'erreur avec la ligne de la macro : `syn` ne la donne pas dans son message.
fn situer(ligne: usize, e: &syn::Error) -> syn::Error {
    syn::Error::new(Span::call_site(), format!("ligne {ligne} : {e}"))
}

fn parcourir(ts: TokenStream, out: &mut Vec<Texte>) -> syn::Result<()> {
    let v: Vec<TokenTree> = ts.into_iter().collect();
    for (i, tt) in v.iter().enumerate() {
        let TokenTree::Group(g) = tt else { continue };
        let macro_ = (i >= 2 && matches!(&v[i - 1], TokenTree::Punct(p) if p.as_char() == '!'))
            .then(|| if let TokenTree::Ident(id) = &v[i - 2] { id.to_string() } else { String::new() })
            .filter(|_| g.delimiter() == Delimiter::Parenthesis);
        let ligne = g.span_open().start().line;
        let mut ajoute = |contexte: &str, cle: String| out.push(Texte { contexte: contexte.to_owned(), cle, ligne });
        match macro_.as_deref() {
            Some("t" | "n") => {
                if let Ok(l) = syn::parse2::<LitStr>(g.stream()) {
                    ajoute("", l.value());
                }
            }
            Some("tc") => {
                let l = Punctuated::<LitStr, Token![,]>::parse_terminated.parse2(g.stream())?;
                if let (Some(c), Some(x)) = (l.first(), l.get(1)) {
                    ajoute(&c.value(), x.value());
                }
            }
            Some("tf") => ajoute("", phrase(sans_point(g.stream())).map_err(|e| situer(ligne, &e))?.cle),
            Some("pl") => ajoute(PLURIEL, syn::parse2::<Pluriel>(g.stream())?.cle()),
            _ => {}
        }
        // une phrase peut en contenir une autre dans ses valeurs
        parcourir(g.stream(), out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cle(src: &str) -> String {
        match src.parse().map_err(|_| ()).and_then(|t| phrase(t).map_err(|_| ())) {
            Ok(p) => p.cle,
            Err(()) => "refus".into(),
        }
    }

    #[test]
    fn la_cle_ne_montre_que_des_noms() {
        assert_eq!(cle(r#""Parcours « {nom} » ajouté""#), "Parcours « {nom} » ajouté");
        assert_eq!(cle(r#""Ø {:.2} mm, {}", o.diametre, f(x)"#), "Ø {diametre} {unite}, {3}");
        assert_eq!(cle(r#""{a:.1} à {a:.3}, {a:.1}""#), "{a} à {a_2}, {a}");
        assert_eq!(cle(r#""{a} mm à {b} mm/min, {d} mm² {c} mmx""#), "{a} {unite} à {b} {unite_avance}, {d} mm² {c} mmx");
        assert_eq!(cle(r#""{a} mm, soit {a} pas""#), "refus", "une valeur ne peut être à la fois convertie et laissée telle quelle");
        assert_eq!(cle(r#""{x} {{fixe}}", x = 1 + 2"#), "{x} {{fixe}}");
        assert_eq!(cle(r#""{0} et {0}", p.0"#), "{1} et {1}");
        assert_eq!(cle(r#""{:>1$}", a, b"#), "refus");
        assert_eq!(cle(r#""{} {}", a"#), "refus");
    }

    #[test]
    fn une_unite_vaut_pour_la_suite_de_valeurs() {
        let mesures = |src: &str| -> Vec<Option<Mesure>> {
            src.parse().ok().and_then(|t| phrase(t).ok()).map(|p| p.valeurs.iter().map(|v| v.mesure).collect()).unwrap_or_default()
        };
        let mm = Some(Mesure::Longueur);
        // la dernière valeur est le mot de l'unité lui-même
        assert_eq!(mesures(r#""{l} x {h} mm""#), [mm, mm, None]);
        assert_eq!(mesures(r#""{n} trous de {d} mm""#), [None, mm, None]);
        assert_eq!(mesures(r#""{v} mm/min""#), [Some(Mesure::Avance), None]);
    }

    #[test]
    fn releve_dans_les_macros_imbriquees() {
        let src = r#"fn f() { let v = vec![t!("Un"), n!("Deux")]; g(tf!("Le {}", t!("tour"))); pl!(k, "{n} pièce", "{n} pièces"); tc!("verbe", "Avance"); t!(x); }"#;
        let v = releve(src).unwrap_or_default();
        let l: Vec<_> = v.iter().map(|t| (t.contexte.as_str(), t.cle.as_str())).collect();
        assert_eq!(l, [("", "Un"), ("", "Deux"), ("", "Le {1}"), ("", "tour"), ("pluriel", "{n} pièce|{n} pièces"), ("verbe", "Avance")]);
    }
}
