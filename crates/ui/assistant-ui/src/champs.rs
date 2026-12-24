//! Briques de saisie communes aux assistants : groupes à barre orange, coches à libellé
//! changeant, lignes libellé / réglage, boutons, notes.

use std::cell::RefCell;
use std::rc::Rc;

use makercraft_langue::unites;
use eframe::egui::{self, Align2, CornerRadius, DragValue, Response, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::Style;

/// Largeur de la colonne des libellés dans [`ligne`].
pub const LIBELLE: f32 = 190.0;

/// Groupe de champs : barre orange à gauche du titre, contenu dessous.
pub fn groupe<R>(ui: &mut Ui, st: &Style, titre: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(egui::Rect::from_min_size(r.left_top() + vec2(0.0, 2.0), vec2(3.0, 16.0)), CornerRadius::same(2), st.accent);
    p.text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, titre, egui::FontId::new(14.0, egui::FontFamily::Name("bold".into())), st.texte);
    ui.add_space(2.0);
    let out = ui.indent(("groupe", titre), add).inner;
    ui.add_space(6.0);
    out
}

/// Ligne libellé / réglage.
pub fn ligne<R>(ui: &mut Ui, st: &Style, libelle: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(LIBELLE, 24.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, libelle, egui::FontId::new(13.5, egui::FontFamily::Proportional), st.faible);
        // les réglages trop larges passent à la ligne, au lieu de sortir de la carte
        ui.horizontal_wrapped(add).inner
    })
    .inner
}

/// Coche (interrupteur) dont le libellé change selon l'état, comme « Achat (cotes catalogue) »
/// ou « Déjà en stock (cotes mesurées) ». Renvoie la réponse, marquée changée au clic.
pub fn coche(ui: &mut Ui, st: &Style, on: &mut bool, oui: &str, non: &str) -> Response {
    let texte = if *on { oui } else { non };
    let police = egui::FontId::new(13.5, egui::FontFamily::Proportional);
    let tw = ui.painter().layout_no_wrap(texte.to_owned(), police.clone(), st.texte).size().x;
    let (r, mut resp) = ui.allocate_exact_size(vec2(46.0 + tw, 26.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, texte));
    let p = ui.painter();
    let t = ui.ctx().animate_bool(resp.id, *on);
    let sw = egui::Rect::from_min_size(pos2(r.left(), r.center().y - 10.0), vec2(38.0, 20.0));
    p.rect_filled(sw, CornerRadius::same(255), Style::melange(st.filet, st.accent, t));
    let x = sw.left() + 10.0 + t * (sw.width() - 20.0);
    p.circle_filled(pos2(x, sw.center().y), 7.0, if *on { st.sur_accent } else { st.texte });
    p.text(pos2(sw.right() + 8.0, r.center().y), Align2::LEFT_CENTER, texte, police, if *on { st.texte } else { st.faible });
    resp
}

/// Bouton : principal (orange plein) ou simple.
pub fn bouton(ui: &mut Ui, st: &Style, texte: &str, principal: bool, actif: bool) -> Response {
    let police = egui::FontId::new(14.0, if principal { egui::FontFamily::Name("bold".into()) } else { egui::FontFamily::Proportional });
    let tw = ui.painter().layout_no_wrap(texte.to_owned(), police.clone(), st.texte).size().x;
    let (r, resp) = ui.allocate_exact_size(vec2((tw + 30.0).max(88.0), 32.0), if actif { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, actif, texte));
    let p = ui.painter();
    let (fond, bord, coul) = match (principal, actif) {
        (true, true) => (if resp.hovered() { Style::melange(st.accent, st.texte, 0.12) } else { st.accent }, st.accent, st.sur_accent),
        (true, false) => (st.accent_doux, st.accent_doux, st.discret),
        (false, a) => (if a && resp.hovered() { st.survol } else { st.fond }, st.filet, if a { st.texte } else { st.discret }),
    };
    p.rect_filled(r, CornerRadius::same(8), fond);
    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, bord), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, texte, police, coul);
    if actif { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Petite note discrète sur toute la largeur.
pub fn note(ui: &mut Ui, st: &Style, texte: &str) {
    ui.add(egui::Label::new(RichText::new(texte).size(12.5).color(st.faible)).wrap());
}

/// Message d'alerte (orange foncé) sur toute la largeur.
pub fn alerte(ui: &mut Ui, st: &Style, texte: &str) {
    egui::Frame::new().fill(Style::alpha(st.alerte, 0.12)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(texte).size(12.5).color(st.texte)).wrap());
    });
}

/// Lit un nombre tapé au clavier : virgule ou point décimal, espaces (milliers) ignorés, signe
/// moins typographique accepté. À passer à `DragValue::custom_parser` sur toutes les saisies.
pub fn lire_nombre(t: &str) -> Option<f64> {
    let net: String = t.chars().filter(|c| !c.is_whitespace() && *c != '\u{202f}').map(|c| match c {
        ',' => '.',
        '\u{2212}' => '-',
        c => c,
    }).collect();
    net.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Champ numérique avec unité.
pub fn nombre(ui: &mut Ui, v: &mut f64, min: f64, max: f64, unite: &str) -> Response {
    let pas = if max <= 50.0 { 0.01 } else { 0.1 };
    let mut d = DragValue::new(v).custom_parser(lire_nombre).range(min..=max).speed(pas).max_decimals(3);
    if !unite.is_empty() {
        d = d.unite(&format!(" {unite}"));
    }
    ui.add_sized(vec2(130.0, 26.0), d)
}

/// Unité d'un champ numérique. La valeur liée au champ reste en mm : seuls le texte affiché et le
/// texte tapé passent en pouces.
pub trait Unite: Sized {
    /// Remplace `custom_parser` et `suffix` pour les longueurs et les avances (`" mm"`,
    /// `" mm/min"`) ; à placer en dernier. Une autre unité est un simple suffixe.
    #[must_use]
    fn unite(self, unite: &str) -> Self;
}

/// Écrit en pouces une valeur en mm, et relit le texte tapé.
type Ecrire = Box<dyn Fn(f64) -> String>;
type Lire = Box<dyn Fn(&str) -> Option<f64>>;

fn conversion(mesure: &str) -> Option<(Ecrire, Lire)> {
    if !unites::pouces() {
        return None;
    }
    let decimales = if mesure == "mm/min" { 2 } else { 4 };
    // le texte affiché, relu sans changement, redonne la valeur exacte : 3 mm ne devient pas 2,9997
    let affiche = Rc::new(RefCell::new((String::new(), 0.0)));
    let relu = Rc::clone(&affiche);
    let ecrire = move |v: f64| {
        let t = unites::net(v / unites::POUCE, decimales);
        *affiche.borrow_mut() = (t.clone(), v);
        t
    };
    let lire = move |t: &str| {
        let (texte, v) = &*relu.borrow();
        if t == texte { Some(*v) } else { unites::lire(t) }
    };
    Some((Box::new(ecrire), Box::new(lire)))
}

macro_rules! champ_a_unite {
    ($t:ty) => {
        impl Unite for $t {
            fn unite(self, unite: &str) -> Self {
                // « mm, 0 : aucun » : l'unité, puis une précision déjà traduite
                let (mesure, suite) = unite.find(',').map_or((unite, ""), |i| unite.split_at(i));
                let mesure = mesure.trim();
                if !unites::est_longueur(mesure) {
                    return self.suffix(unite);
                }
                let d = self.suffix(format!(" {}{suite}", unites::unite(mesure)));
                match conversion(mesure) {
                    Some((ecrire, lire)) => d.custom_formatter(move |v, _| ecrire(v)).custom_parser(lire),
                    None => d.custom_parser(unites::lire),
                }
            }
        }
    };
}
champ_a_unite!(DragValue<'_>);
champ_a_unite!(egui::Slider<'_>);

/// Saisie d'un prix dans la monnaie affichée ; `par` complète l'unité (`/h`, `/m²`).
pub fn saisie_prix<'a>(v: &'a mut f64, par: &str) -> DragValue<'a> {
    let m = makercraft_langue::monnaie::courante();
    let d = DragValue::new(v).custom_parser(makercraft_langue::monnaie::lire).range(0.0..=makercraft_langue::monnaie::PRIX_MAX);
    d.speed(0.1).max_decimals(usize::from(m.decimales)).prefix(m.prefixe()).suffix(format!("{}{par}", m.suffixe()))
}

/// Champ de prix.
pub fn prix(ui: &mut Ui, v: &mut f64) -> Response {
    ui.add_sized(vec2(130.0, 26.0), saisie_prix(v, ""))
}

/// Champ entier.
pub fn entier(ui: &mut Ui, v: &mut u32, min: u32, max: u32, unite: &str) -> Response {
    let mut d = DragValue::new(v).custom_parser(lire_nombre).range(min..=max);
    if !unite.is_empty() {
        d = d.suffix(format!(" {unite}"));
    }
    ui.add_sized(vec2(130.0, 26.0), d)
}

/// Champ texte d'une ligne, largeur donnée.
pub fn texte(ui: &mut Ui, v: &mut String, indice: &str, largeur: f32) -> Response {
    ui.add(egui::TextEdit::singleline(v).hint_text(indice).desired_width(largeur))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Key, Modifiers, RawInput};

    /// Entre dans le champ au clavier, tape `texte`, valide ; rend la valeur, en mm.
    fn taper(v: f64, texte: Option<&str>) -> f64 {
        let ctx = Context::default();
        let mut v = v;
        let mut image = |events: Vec<Event>, prendre: bool| {
            let entree = RawInput { events, focused: true, ..RawInput::default() };
            let mut sortie = ctx.run_ui(entree, |ui| {
                let r = nombre(ui, &mut v, 0.0, 500.0, "mm");
                if prendre {
                    r.request_focus();
                }
            });
            sortie.textures_delta.clear();
        };
        image(Vec::new(), true);
        image(Vec::new(), false);
        let touche = |key, pressed, modifiers| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        if let Some(t) = texte {
            image(vec![touche(Key::A, true, Modifiers::COMMAND), touche(Key::A, false, Modifiers::COMMAND)], false);
            image(vec![Event::Text(t.to_owned())], false);
        }
        image(vec![touche(Key::Enter, true, Modifiers::NONE), touche(Key::Enter, false, Modifiers::NONE)], false);
        image(Vec::new(), false);
        v
    }

    #[test]
    fn a_field_in_inches_gives_millimetres_and_keeps_an_untouched_value() {
        let en_pouces = |v, t| unites::avec(true, || taper(v, t));
        assert_eq!(en_pouces(3.0, None), 3.0, "champ parcouru sans rien changer");
        assert_eq!(en_pouces(3.0, Some("1/16")), 1.5875);
        assert_eq!(en_pouces(3.0, Some("2mm")), 2.0);
        assert_eq!(unites::avec(false, || taper(3.0, Some("0.5in"))), 12.7);
        assert_eq!(unites::avec(false, || taper(3.0, Some("4,5"))), 4.5);
    }
}
