//! Vue 3D de droite, en lecture seule : l'image vient du moteur de rendu de SolidCraft
//! (`makercraft_cao::view3d`). On peut tourner autour, se déplacer et zoomer, avec les gestes choisis
//! dans les Options (`crate::souris`) ; rien ne s'y modifie. L'image n'est recalculée que si la scène, le point de vue ou la taille changent.

use eframe::egui::{self, Align2, ColorImage, CornerRadius, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_cao::view3d::{Orbit, Scene3, render};

use crate::icons::{self, Icon};
use crate::souris::{Action, Etat, Geste, Souris, Suivi};
use crate::theme::{self, Palette};

#[derive(Default)]
pub struct View3d {
    pub orbit: Orbit,
    /// On tourne ou on zoome : la scène peut se simplifier le temps du geste.
    pub bouge: bool,
    /// Geste de souris commencé dans cette vue.
    tenue: bool,
    suivi: Suivi,
    /// Icônes allumées un instant après un coup de molette ou un retour à la vue de départ : jusqu'à
    /// quand (s).
    zoome: f64,
    revenu: f64,
    last: Option<(Scene3, Orbit, [usize; 2], bool)>,
    tex: Option<TextureHandle>,
}

impl View3d {
    pub fn home(&mut self) {
        self.orbit = Orbit::default();
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, scene: &Scene3, caption: &str) {
        let resp = ui.interact(rect, ui.scope_id().with("vue-3d"), Sense::click_and_drag());
        let souris = crate::souris::courante();
        let (etat, d, appui) = ui.input(|i| {
            let tenu = |b| i.pointer.button_down(b);
            let d = i.pointer.delta();
            let e = Etat {
                gauche: tenu(egui::PointerButton::Primary),
                milieu: tenu(egui::PointerButton::Middle),
                droit: tenu(egui::PointerButton::Secondary),
                maj: i.modifiers.shift,
                ctrl: i.modifiers.command,
                chemin: d.length(),
                t: i.time,
            };
            (e, d, i.pointer.any_pressed())
        });
        // un geste commence dans la vue et peut en sortir ; egui arrête son « glisser » dès qu'un des
        // deux boutons est relâché, d'où ce suivi
        if !(etat.gauche || etat.milieu || etat.droit) {
            self.tenue = false;
        } else if appui && resp.contains_pointer() {
            self.tenue = true;
        }
        let action = if self.tenue { self.suivi.action(etat, &souris) } else { None };
        let mut zoom = 0.0;
        match action {
            Some(Action::Deplacer) => {
                let h = f64::from(rect.height().max(1.0));
                self.orbit.pan[0] = (self.orbit.pan[0] + f64::from(d.x) / h).clamp(-20.0, 20.0);
                self.orbit.pan[1] = (self.orbit.pan[1] + f64::from(d.y) / h).clamp(-20.0, 20.0);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            Some(Action::Tourner) => {
                self.orbit.yaw -= f64::from(d.x) * 0.01;
                self.orbit.pitch = (self.orbit.pitch + f64::from(d.y) * 0.01).clamp(-1.5, 1.5);
            }
            Some(Action::Zoomer) => {
                zoom = -f64::from(d.y * souris.vitesse) * 3.0;
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            None => {}
        }
        if resp.hovered() {
            zoom += souris.molette(ui.input(|i| i.smooth_scroll_delta.y));
        }
        if zoom != 0.0 {
            let avant = self.orbit.zoom;
            self.orbit.zoom = (avant * (zoom / 300.0).exp()).clamp(0.2, 20.0);
            // le centre de la vue reste sur le même point de la pièce
            for v in &mut self.orbit.pan {
                *v *= self.orbit.zoom / avant;
            }
        }
        if resp.double_clicked() {
            self.home();
            self.revenu = ui.input(|i| i.time) + ECLAT;
        }
        let ppp = ui.ctx().pixels_per_point();
        // pendant qu'on tourne, image à demi-résolution pour rester fluide
        let moving = action.is_some() || zoom != 0.0;
        if moving || self.bouge {
            // une image de plus pour revenir à la finesse normale
            ui.ctx().request_repaint();
        }
        self.bouge = moving;
        let k = if moving { 0.5 } else { 1.0 };
        let size = [(rect.width() * ppp * k).max(1.0) as usize, (rect.height() * ppp * k).max(1.0) as usize];
        let key = (scene.clone(), self.orbit, size, pal.dark);
        if self.last.as_ref() != Some(&key) {
            let bg = |c: egui::Color32| [c.r(), c.g(), c.b()];
            let rgba = render(scene, &self.orbit, size[0], size[1], (bg(pal.canvas), bg(theme::mix(pal.canvas, pal.panel, 0.6))));
            if rgba.len() == size[0] * size[1] * 4 {
                let img = ColorImage::from_rgba_unmultiplied(size, &rgba);
                match &mut self.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => self.tex = Some(ui.ctx().load_texture("vue-3d", img, TextureOptions::LINEAR)),
                }
            }
            self.last = Some(key);
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, CornerRadius::same(10), pal.canvas);
        if let Some(t) = &self.tex {
            p.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        p.text(rect.left_top() + vec2(12.0, 10.0), Align2::LEFT_TOP, "3D", theme::bold(12.0), pal.weak);
        // la légende s'arrête avant les icônes
        let place = Rect::from_min_max(rect.min, pos2(rect.right() - ICONES.len() as f32 * PAS - 14.0, rect.bottom()));
        p.with_clip_rect(place.intersect(p.clip_rect())).text(rect.left_top() + vec2(36.0, 10.0), Align2::LEFT_TOP, caption, theme::regular(12.0), pal.dim);
        let t = ui.input(|i| i.time);
        if zoom != 0.0 {
            self.zoome = t + ECLAT;
        }
        if self.icones(ui, rect, pal, &souris, action, t) {
            self.home();
            self.revenu = t + ECLAT;
            ui.ctx().request_repaint();
        }
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, pal.card_line), StrokeKind::Inside);
    }

    /// Tourner, déplacer, zoomer, vue de départ : chaque icône s'allume pendant son geste (t414) et le
    /// rappelle quand on la survole. Renvoie `true` si la vue de départ est demandée.
    fn icones(&self, ui: &mut Ui, rect: Rect, pal: &Palette, souris: &Souris, action: Option<Action>, t: f64) -> bool {
        let g = souris.gestes();
        let mut depart = false;
        for (k, icone) in ICONES.into_iter().enumerate() {
            let coin = pos2(rect.right() - 8.0 - (ICONES.len() - k) as f32 * PAS, rect.top() + 6.0);
            let r = Rect::from_min_size(coin, vec2(PAS - 4.0, PAS - 4.0));
            let (allumee, aide) = match icone {
                Icon::Rotate => (action == Some(Action::Tourner), tf!("Tourner : {}", g[0].label())),
                Icon::Move => (action == Some(Action::Deplacer), tf!("Déplacer : {}", g[1].label())),
                Icon::Home => (t < self.revenu, t!("Vue de départ : cliquer ici, ou double-clic dans la vue").to_owned()),
                _ if g[2] == Geste::Aucun => (t < self.zoome, t!("Zoomer : molette").to_owned()),
                _ => (action == Some(Action::Zoomer) || t < self.zoome, tf!("Zoomer : molette, ou {}", g[2].label())),
            };
            let resp = ui.interact(r, ui.scope_id().with(("vue-3d-icone", k)), Sense::click()).on_hover_text(aide);
            let p = ui.painter_at(rect);
            if allumee {
                p.rect_filled(r, CornerRadius::same(5), pal.orange);
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(5), pal.panel);
            }
            icons::paint(&p, r.shrink(4.0), icone, if allumee { pal.canvas } else { pal.weak });
            depart |= icone == Icon::Home && resp.clicked();
        }
        let fin = self.zoome.max(self.revenu);
        if fin > t {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((fin - t).min(ECLAT)));
        }
        depart
    }
}

/// Icônes des vues 3D, en haut à droite, et pas entre deux.
const ICONES: [Icon; 4] = [Icon::Rotate, Icon::Move, Icon::Loupe, Icon::Home];
const PAS: f32 = 26.0;
/// Durée d'allumage d'une icône après un geste d'un instant (s).
const ECLAT: f64 = 0.35;
