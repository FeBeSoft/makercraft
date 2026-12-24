//! Macros des phrases à valeurs. Elles s'emploient par `makercraft_langue`.

use makercraft_langue_modele::{Mesure, Pluriel, phrase};
use proc_macro::TokenStream;
use quote::quote;
use syn::LitStr;

/// Comme `format!`, mais la phrase est cherchée dans la langue choisie. Une valeur en mm suivie de
/// « mm » ou « mm/min » passe en pouces avec l'affichage.
#[proc_macro]
pub fn tf(entree: TokenStream) -> TokenStream {
    let p = match phrase(entree.into()) {
        Ok(p) => p,
        Err(e) => return e.to_compile_error().into(),
    };
    let cle = LitStr::new(&p.cle, p.span);
    let noms = p.valeurs.iter().map(|v| &v.nom);
    let valeurs = p.valeurs.iter().map(|v| {
        let f = LitStr::new(&format!("{{{}}}", v.format), p.span);
        let e = &v.expr;
        let ecrit = quote!(::std::format!(#f, #e));
        let Some(m) = v.mesure else { return ecrit };
        let (f, avance) = (LitStr::new(&v.format, p.span), m == Mesure::Avance);
        quote!(if ::makercraft_langue::unites::pouces() {
            ::makercraft_langue::unites::EnPouces::en_pouces(&(#e), #f, #avance)
        } else {
            #ecrit
        })
    });
    quote!(::makercraft_langue::rendre(#cle, &[#((#noms, #valeurs)),*])).into()
}

/// `pl!(n, "{n} pièce", "{n} pièces")` : la forme qui convient au nombre, dans la langue choisie.
#[proc_macro]
pub fn pl(entree: TokenStream) -> TokenStream {
    let p = match syn::parse::<Pluriel>(entree) {
        Ok(p) => p,
        Err(e) => return e.to_compile_error().into(),
    };
    let cle = LitStr::new(&p.cle(), p.un.span());
    let n = &p.nombre;
    quote!(::makercraft_langue::pluriel(#cle, (#n) as u64)).into()
}
