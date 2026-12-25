//! Ce que l'application sait du projet et de ses outils, et le choix de l'outil proposé.

use eframe::egui::{self, Align2, CornerRadius, FontFamily, FontId, Sense, Stroke, StrokeKind, Ui, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::Style;
use makercraft_mkc::{PathKind, PathTool};

/// Un calque du dessin qui peut être usiné.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Calque {
    pub nom: String,
    pub fermes: usize,
    pub ouverts: usize,
    /// Plus petite largeur d'un contour fermé (mm) : un outil plus gros n'y entre pas.
    pub largeur_min: Option<f64>,
    /// Diamètre commun si tous les contours fermés sont des cercles égaux (perçage).
    pub cercle: Option<f64>,
    /// Plus grande dimension d'un contour fermé (mm).
    pub longueur_max: Option<f64>,
    /// Diamètres des cercles du calque, et leur nombre.
    pub trous: Vec<(f64, usize)>,
    /// Tracés du calque, pour l'aperçu du dessin.
    pub traces: Vec<Trace>,
}

/// Un tracé du dessin, en ligne brisée (mm).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trace {
    pub points: Vec<[f64; 2]>,
    pub ferme: bool,
    /// Diamètre si c'est un cercle.
    pub cercle: Option<f64>,
}

/// Valeurs de coupe d'un outil pour la matière et la machine du projet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Coupe {
    pub stepdown: f64,
    pub stepover: Option<f64>,
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
    /// D'où viennent ces valeurs, en clair.
    pub source: String,
}

/// Outil proposé au choix.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OutilDispo {
    pub outil: PathTool,
    /// Déjà retenu pour la pièce (onglet Outils).
    pub retenu: bool,
    /// Rangé dans le magasin ou le profil de la machine (sinon : banque seulement).
    pub atelier: bool,
    /// Déjà utilisé par un parcours du projet.
    pub utilise: bool,
    /// Raison de ne pas le prendre (plus un seul en état, trop gros pour la broche...).
    pub souci: Option<String>,
    /// Le seul souci est un diamètre au-dessus de celui conseillé pour la machine.
    pub gros: bool,
    /// Trop gros pour la broche, et aucune pince de l'atelier ne prend sa queue : il ne peut pas
    /// se monter (sans pince adaptée, un outil au-dessus du Ø conseillé reste permis).
    pub sans_pince: bool,
    /// Le seul souci est sa vitesse maxi, sous le minimum de la broche.
    pub lent: bool,
    /// Longueur de coupe (mm), si la banque la connaît.
    pub longueur: Option<f64>,
    pub coupe: Option<Coupe>,
}

/// Ce que l'application donne à l'assistant.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Contexte {
    /// Épaisseur du brut (mm).
    pub epaisseur: f64,
    /// Matière du brut, en clair (vide : pas choisie).
    pub matiere: String,
    pub calques: Vec<Calque>,
    pub outils: Vec<OutilDispo>,
    /// Compte élève : les réglages avancés ne sont pas montrés.
    pub eleve: bool,
    /// Hauteur de sécurité du projet, brides comprises (mm).
    pub degagement: f64,
    /// Profils de perçage enregistrés (t331).
    pub profils: Vec<crate::ProfilPercage>,
    /// Page d'aide (adresse complète).
    pub aide: Option<String>,
}

impl Contexte {
    /// Plus petite largeur et diamètre de cercle des calques choisis.
    pub(crate) fn mesures(&self, choisis: &[String]) -> (Option<f64>, Option<f64>) {
        let v: Vec<&Calque> = self.calques.iter().filter(|c| choisis.contains(&c.nom)).collect();
        let largeur = v.iter().filter_map(|c| c.largeur_min).min_by(f64::total_cmp);
        let cercle = v.first().and_then(|c| c.cercle).filter(|d| v.iter().all(|c| c.cercle.is_some_and(|x| (x - d).abs() < 0.01)));
        (largeur, cercle)
    }
}

/// Genres d'outils adaptés à un type de parcours, du préféré au dernier recours.
fn genres(kind: PathKind) -> &'static [&'static str] {
    match kind {
        PathKind::Percage => &["drill", "flat"],
        // une petite fraise droite grave aussi, à fond plat : en dernier recours
        PathKind::Gravure => &["engraver", "vbit", "tapered_ballnose", "ballnose", "flat"],
        PathKind::GravureV | PathKind::Chanfrein => &["vbit", "engraver"],
        PathKind::Texture => &["ballnose", "tapered_ballnose", "vbit", "engraver"],
        _ => &["flat"],
    }
}

/// Outil proposé pour un parcours, et pourquoi. Dans l'ordre : le bon genre, la taille qui entre
/// dans les contours, puis un outil déjà en place (un changement de moins), retenu pour la pièce,
/// présent à l'atelier ; à égalité, le plus gros pour les contours et poches, il casse moins.
/// `trou` : diamètre des seuls cercles à percer.
pub fn proposer(kind: PathKind, ctx: &Contexte, calques: &[String], trou: Option<f64>) -> Option<(usize, String)> {
    choisir(kind, genres(kind), true, ctx, calques, trou)
}

/// Outil proposé pour pointer les trous : une pointe à graver ou une fraise en V, sinon un foret,
/// quel que soit le diamètre des trous.
pub(crate) fn proposer_pointage(ctx: &Contexte, calques: &[String]) -> Option<(usize, String)> {
    choisir(PathKind::Percage, &["engraver", "vbit", "drill"], false, ctx, calques, None)
}

/// Outil d'un trou parmi les genres donnés, du préféré au dernier recours ; `trou` : diamètre à
/// usiner quand il diffère des cercles dessinés (avant-trou, alésage), `None` pour un outil qui
/// ne dépend pas du diamètre (fraise à fileter).
pub(crate) fn proposer_genres(liste: &[&str], ctx: &Contexte, calques: &[String], trou: Option<f64>, au_trou: bool) -> Option<(usize, String)> {
    choisir(PathKind::Percage, liste, au_trou, ctx, calques, trou)
}

/// Outil pour l'ébauche ou la finition d'un relief : aucun contour n'en limite la taille, et la
/// finition demande un bout rond.
pub(crate) fn proposer_relief(finition: bool, ctx: &Contexte) -> Option<(usize, String)> {
    let liste: &[&str] = if finition { &["ballnose", "tapered_ballnose", "flat"] } else { &["flat", "ballnose"] };
    choisir(PathKind::Relief3d, liste, false, ctx, &[], None)
}

/// Rang de l'outil proposé pour un relief.
pub fn outil_relief(finition: bool, ctx: &Contexte) -> Option<usize> {
    proposer_relief(finition, ctx).map(|p| p.0)
}

/// Choix parmi les genres donnés ; `au_trou` : un perçage cherche le diamètre des trous.
fn choisir(kind: PathKind, liste: &[&str], au_trou: bool, ctx: &Contexte, calques: &[String], trou: Option<f64>) -> Option<(usize, String)> {
    let (largeur, cercle) = ctx.mesures(calques);
    let cercle = trou.or(cercle);
    let interieur = matches!(kind, PathKind::ContourInterieur | PathKind::Poche);
    let mut best: Option<(usize, [f64; 6])> = None;
    for (i, o) in ctx.outils.iter().enumerate() {
        let d = o.outil.diameter;
        let Some(genre) = liste.iter().position(|g| *g == o.outil.kind) else { continue };
        // sans angle connu, ni la profondeur ni la largeur ne se calculent
        if kind.needs_angle() && o.outil.angle < 5.0 {
            continue;
        }
        if o.souci.is_some() || (interieur && largeur.is_some_and(|l| d > l - 0.05)) {
            continue;
        }
        let taille = match kind {
            // perçage : le diamètre des trous d'abord
            PathKind::Percage if au_trou => match cercle {
                Some(c) if (c - d).abs() < 0.06 => 2.0,
                Some(c) if d > c => continue,
                _ => 0.0,
            },
            // relief : la forme du bout passe avant l'outil déjà monté
            PathKind::Relief3d => -(genre as f64),
            _ => 0.0,
        };
        let oui = |b: bool| if b { 1.0 } else { 0.0 };
        let grosseur = if kind == PathKind::Gravure { -d } else { d };
        let note = [taille, oui(o.retenu), oui(o.atelier), oui(o.utilise), -(genre as f64), grosseur];
        if best.as_ref().is_none_or(|(_, b)| note.iter().zip(b).find(|(x, y)| (*x - *y).abs() > 1e-9).is_some_and(|(x, y)| x > y)) {
            best = Some((i, note));
        }
    }
    let (i, note) = best?;
    let o = &ctx.outils[i];
    let pourquoi = if note[0] > 1.0 {
        t!("il a le diamètre des trous").to_owned()
    } else if o.utilise {
        t!("il sert déjà à un autre parcours : pas de changement d'outil").to_owned()
    } else if interieur && largeur.is_some() {
        tf!("c'est le plus gros qui entre dans des contours de {:.1} mm", largeur.unwrap_or_default())
    } else if o.retenu {
        t!("il fait partie des outils retenus pour la pièce").to_owned()
    } else if o.atelier {
        t!("il est à l'atelier et convient à ce type de parcours").to_owned()
    } else {
        t!("il convient à ce type de parcours, mais il n'est pas au magasin").to_owned()
    };
    Some((i, pourquoi))
}

/// Genre d'outil en clair.
pub(crate) fn genre(kind: &str) -> &'static str {
    match kind {
        "flat" => t!("fraise droite"),
        "ballnose" => t!("fraise boule"),
        "tapered_ballnose" => t!("boule conique"),
        "vbit" => t!("fraise en V"),
        "engraver" => t!("pointe à graver"),
        "form" => t!("outil de forme"),
        "drill" => t!("foret"),
        "counterbore" => t!("fraise à lamer"),
        "thread" => t!("fraise à fileter"),
        "keyhole" => t!("fraise en T (trou de serrure)"),
        "bowl" => t!("fraise à bol"),
        _ => t!("fraise de forme"),
    }
}

/// Ligne d'un outil dans une liste : numéro, nom, cote et remarques. Vrai au clic.
pub(crate) fn ligne_outil(ui: &mut Ui, st: &Style, o: &OutilDispo, choisi: bool) -> egui::Response {
    let t = &o.outil;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let numero = t.number.map(|n| format!("T{n}"));
    let nom = format!("{} {}", numero.as_deref().unwrap_or(t!("Sans numéro")), makercraft_langue::banque(&t.name));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, choisi, &nom));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    let r = r.shrink2(vec2(0.0, 1.0));
    let fond = if choisi { st.accent_doux } else if resp.hovered() { st.survol } else { st.fond };
    p.rect_filled(r, CornerRadius::same(7), fond);
    if choisi {
        p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.2, st.accent), StrokeKind::Inside);
    }
    let gras = FontId::new(13.5, FontFamily::Name("bold".into()));
    let petit = FontId::new(12.0, FontFamily::Proportional);
    let x = r.left() + 10.0;
    p.text(egui::pos2(x, r.center().y), Align2::LEFT_CENTER, numero.as_deref().unwrap_or("-"), gras.clone(), st.accent);
    let zone = egui::Rect::from_min_max(egui::pos2(x + 44.0, r.top()), egui::pos2(r.right() - 96.0, r.bottom()));
    let p2 = p.with_clip_rect(zone);
    p2.text(egui::pos2(zone.left(), r.center().y - 8.0), Align2::LEFT_CENTER, makercraft_langue::banque(&t.name), FontId::new(13.5, FontFamily::Proportional), st.texte);
    let mut d = tf!("{}, {} dent(s)", genre(&t.kind), t.flutes);
    if t.angle > 0.0 {
        d.push_str(&format!(", {:.0}°", t.angle));
    }
    let coul = match &o.souci {
        Some(s) => {
            d = format!("{d} - {s}");
            st.alerte
        }
        None => {
            if !o.atelier {
                d.push_str(t!(" - pas au magasin"));
            }
            st.faible
        }
    };
    p2.text(egui::pos2(zone.left(), r.center().y + 9.0), Align2::LEFT_CENTER, d, petit, coul);
    p.text(egui::pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, tf!("Ø {} mm", cote(t.diameter)), gras, st.texte);
    resp.on_hover_text(makercraft_langue::banque(&t.name))
}

/// Nombre sans zéros inutiles, à la française.
pub(crate) fn cote(v: f64) -> String {
    let s = format!("{v:.3}");
    makercraft_langue::decimale(s.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outil(kind: &str, d: f64) -> OutilDispo {
        OutilDispo { outil: PathTool { kind: kind.into(), diameter: d, name: format!("{kind} {d}"), ..PathTool::default() }, atelier: true, ..OutilDispo::default() }
    }

    fn contexte(largeur: f64, cercle: Option<f64>) -> Contexte {
        Contexte {
            calques: vec![Calque { nom: "C".into(), fermes: 1, largeur_min: Some(largeur), cercle, ..Calque::default() }],
            outils: vec![outil("flat", 6.0), outil("flat", 3.175), outil("flat", 1.0), outil("drill", 2.0), outil("drill", 3.0), outil("vbit", 3.175), outil("engraver", 3.175)],
            ..Contexte::default()
        }
    }

    fn choix(kind: PathKind, c: &Contexte) -> String {
        proposer(kind, c, &["C".to_owned()], None).map(|(i, _)| c.outils[i].outil.name.clone()).unwrap_or_default()
    }

    #[test]
    fn the_proposed_tool_suits_the_path() {
        assert_eq!(choix(PathKind::ContourExterieur, &contexte(40.0, None)), "flat 6");
        assert_eq!(choix(PathKind::Poche, &contexte(5.0, None)), "flat 3.175");
        assert_eq!(choix(PathKind::Poche, &contexte(0.5, None)), "");
        assert_eq!(choix(PathKind::Percage, &contexte(3.0, Some(3.0))), "drill 3");
        // trou sans foret à sa taille : rien de plus gros que le trou
        assert_eq!(choix(PathKind::Percage, &contexte(2.5, Some(2.5))), "drill 2");
        assert_eq!(choix(PathKind::Gravure, &contexte(40.0, None)), "engraver 3.175");
    }

    #[test]
    fn a_tool_already_used_saves_a_change_and_a_worn_out_one_is_skipped() {
        let mut c = contexte(40.0, None);
        c.outils[1].utilise = true;
        assert_eq!(choix(PathKind::ContourExterieur, &c), "flat 3.175");
        c.outils[1].souci = Some("plus un seul en état".into());
        assert_eq!(choix(PathKind::ContourExterieur, &c), "flat 6");
    }

    #[test]
    fn sizes_are_written_the_french_way() {
        assert_eq!((cote(3.175), cote(6.0), cote(0.5)), ("3,175".to_owned(), "6".to_owned(), "0,5".to_owned()));
    }
}
