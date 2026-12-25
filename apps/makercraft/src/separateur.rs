//! Virgule ou point dans les champs numériques : les deux touches se valent, le texte prend le
//! signe décimal de la langue dès la frappe. Les autres champs (noms, commandes du dessin où la
//! virgule sépare les coordonnées, console de la machine) restent tels que tapés.

use eframe::egui::output::OutputEvent;
use eframe::egui::{Context, Event, Id, RawInput, Role};
use makercraft_langue::decimale;

fn cle() -> Id {
    Id::unique("champ-numerique")
}

/// À appeler en fin d'image : retient le champ numérique qui vient de prendre la main.
pub fn retenir(ctx: &Context) {
    let role = ctx.output(|o| {
        o.events
            .iter()
            .rev()
            .find_map(|e| match e {
                OutputEvent::Clicked(i) | OutputEvent::DoubleClicked(i) | OutputEvent::TripleClicked(i) | OutputEvent::FocusGained(i) => Some(i.role),
                _ => None,
            })
    });
    if let Some(role) = role {
        let champ = if role == Role::SpinButton { ctx.memory(|m| m.focused()) } else { None };
        ctx.data_mut(|d| d.insert_temp(cle(), champ));
    }
}

/// Texte tapé ou collé, avec le signe décimal de la langue. Un nombre collé qui contient déjà les
/// deux signes (`1.234,5`) est laissé tel quel.
fn accorder(t: &mut String) {
    if t.contains(['.', ',']) && !(t.contains('.') && t.contains(',')) {
        *t = decimale(&t.replace(',', "."));
    }
}

/// Corrige la frappe avant qu'egui ne la traite.
pub fn corriger(ctx: &Context, entree: &mut RawInput) {
    let Some(champ) = ctx.data(|d| d.get_temp::<Option<Id>>(cle())).flatten() else { return };
    if ctx.memory(|m| m.focused()) != Some(champ) {
        return;
    }
    for e in &mut entree.events {
        if let Event::Text(t) | Event::Paste(t) = e {
            accorder(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{DragValue, Key, Modifiers, TextEdit};

    #[test]
    fn a_point_typed_in_a_number_becomes_a_comma() {
        for (source, voulu) in [(".", ","), (",", ","), ("12.5", "12,5"), ("1.234,5", "1.234,5"), ("mm", "mm")] {
            let mut t = source.to_owned();
            accorder(&mut t);
            assert_eq!(t, voulu);
        }
    }

    #[test]
    fn only_the_focused_number_is_corrected() {
        let ctx = Context::default();
        let (mut v, mut nom) = (1.0, String::new());
        let mut image = |events: Vec<Event>, champ: usize| {
            let mut entree = RawInput { events, ..Default::default() };
            corriger(&ctx, &mut entree);
            let mut o = ctx.run_ui(entree, |ui| {
                let a = ui.add(DragValue::new(&mut v).custom_parser(makercraft_assistant_ui::champs::lire_nombre).range(0.0..=100.0));
                let b = ui.add(TextEdit::singleline(&mut nom));
                match champ {
                    1 => a.request_focus(),
                    2 => b.request_focus(),
                    _ => {}
                }
                retenir(ui.ctx());
            });
            o.textures_delta.clear();
            (v, nom.clone())
        };
        let texte = |t: &str| vec![Event::Text(t.to_owned())];
        image(vec![], 1);
        image(vec![], 0);
        image(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }], 0);
        image(texte("2"), 0);
        image(texte("."), 0);
        assert_eq!(image(texte("5"), 0).0, 2.5);
        image(vec![], 2);
        image(vec![], 0);
        assert_eq!(image(texte("a.b"), 0).1, "a.b");
    }
}
