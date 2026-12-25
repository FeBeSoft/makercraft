//! Aide contextuelle (t166) : sous le titre de l'écran (« ÉTAPE 7 / 8 Simulation »), une zone
//! calibrée bordée de deux règles montre le début de la page du livre ; un clic dans la zone, ou
//! Maj+F1, ouvre la page entière dans une fenêtre surgissante. L'ampoule placée après le titre
//! masque l'aide de cet écran (« Je maîtrise ») ou la fait revenir ; la liste des aides masquées
//! se revoit dans Options > Général. Les pages sont celles du livre (`docs/aide/src`), compilées
//! dans l'exe pour marcher sans le dossier `aide`.
//!
//! L'état (aide active, rubriques maîtrisées, fenêtre ouverte) passe par la mémoire d'egui :
//! l'application le pose en début d'image et le reprend en fin d'image, ce qui évite de le faire
//! descendre jusque dans chaque atelier.
//!
//! Le rendu ne couvre que ce que le livre utilise : titres, paragraphes, listes, tableaux, gras,
//! code et liens (affichés comme du texte). Les blocs HTML (schémas SVG) sont sautés : on les voit
//! avec F1 dans le livre complet.

use makercraft_langue::{t, tf};
use std::collections::BTreeSet;

use eframe::egui::{self, Color32, FontId, RichText, text::LayoutJob};

/// Pages du livre compilées dans l'exe : nom HTML (comme `aide::TOPICS`), source Markdown.
const PAGES: &[(&str, &str)] = &[
    ("cnc-machine.html", include_str!("../../../docs/aide/src/cnc-machine.md")),
    ("cnc-brut.html", include_str!("../../../docs/aide/src/cnc-brut.md")),
    ("cnc-dessin.html", include_str!("../../../docs/aide/src/cnc-dessin.md")),
    ("cnc-usinage.html", include_str!("../../../docs/aide/src/cnc-usinage.md")),
    ("machines-pilotage.html", include_str!("../../../docs/aide/src/machines-pilotage.md")),
    ("machines-fiche.html", include_str!("../../../docs/aide/src/machines-fiche.md")),
    ("machines-calibrage.html", include_str!("../../../docs/aide/src/machines-calibrage.md")),
    ("classe-webdav.html", include_str!("../../../docs/aide/src/classe-webdav.md")),
    ("cnc-texte.html", include_str!("../../../docs/aide/src/cnc-texte.md")),
    ("cnc-piece.html", include_str!("../../../docs/aide/src/cnc-piece.md")),
    ("cnc-formats.html", include_str!("../../../docs/aide/src/cnc-formats.md")),
    ("cnc-relief.html", include_str!("../../../docs/aide/src/cnc-relief.md")),
    ("cnc-forme.html", include_str!("../../../docs/aide/src/cnc-forme.md")),
    ("cnc-gadgets.html", include_str!("../../../docs/aide/src/cnc-gadgets.md")),
    ("cnc-imbrication.html", include_str!("../../../docs/aide/src/cnc-imbrication.md")),
    ("cnc-parcours.html", include_str!("../../../docs/aide/src/cnc-parcours.md")),
    ("cnc-simulation.html", include_str!("../../../docs/aide/src/cnc-simulation.md")),
    ("cnc-correction-rayon.html", include_str!("../../../docs/aide/src/cnc-correction-rayon.md")),
    ("cnc-resultat-rate.html", include_str!("../../../docs/aide/src/cnc-resultat-rate.md")),
    ("machines-reglages.html", include_str!("../../../docs/aide/src/machines-reglages.md")),
    ("outils-reception.html", include_str!("../../../docs/aide/src/outils-reception.md")),
    ("outils-fiche.html", include_str!("../../../docs/aide/src/outils-fiche.md")),
    ("outils-accessoires.html", include_str!("../../../docs/aide/src/outils-accessoires.md")),
    ("outils-stock.html", include_str!("../../../docs/aide/src/outils-stock.md")),
    ("outils-statistiques.html", include_str!("../../../docs/aide/src/outils-statistiques.md")),
    ("extensions.html", include_str!("../../../docs/aide/src/extensions.md")),
];

/// Les mêmes pages en anglais.
const PAGES_EN: &[(&str, &str)] = &[
    ("cnc-machine.html", include_str!("../../../docs/aide-en/src/cnc-machine.md")),
    ("cnc-brut.html", include_str!("../../../docs/aide-en/src/cnc-brut.md")),
    ("cnc-dessin.html", include_str!("../../../docs/aide-en/src/cnc-dessin.md")),
    ("cnc-usinage.html", include_str!("../../../docs/aide-en/src/cnc-usinage.md")),
    ("machines-pilotage.html", include_str!("../../../docs/aide-en/src/machines-pilotage.md")),
    ("machines-fiche.html", include_str!("../../../docs/aide-en/src/machines-fiche.md")),
    ("machines-calibrage.html", include_str!("../../../docs/aide-en/src/machines-calibrage.md")),
    ("classe-webdav.html", include_str!("../../../docs/aide-en/src/classe-webdav.md")),
    ("cnc-texte.html", include_str!("../../../docs/aide-en/src/cnc-texte.md")),
    ("cnc-piece.html", include_str!("../../../docs/aide-en/src/cnc-piece.md")),
    ("cnc-formats.html", include_str!("../../../docs/aide-en/src/cnc-formats.md")),
    ("cnc-relief.html", include_str!("../../../docs/aide-en/src/cnc-relief.md")),
    ("cnc-forme.html", include_str!("../../../docs/aide-en/src/cnc-forme.md")),
    ("cnc-gadgets.html", include_str!("../../../docs/aide-en/src/cnc-gadgets.md")),
    ("cnc-imbrication.html", include_str!("../../../docs/aide-en/src/cnc-imbrication.md")),
    ("cnc-parcours.html", include_str!("../../../docs/aide-en/src/cnc-parcours.md")),
    ("cnc-simulation.html", include_str!("../../../docs/aide-en/src/cnc-simulation.md")),
    ("cnc-correction-rayon.html", include_str!("../../../docs/aide-en/src/cnc-correction-rayon.md")),
    ("cnc-resultat-rate.html", include_str!("../../../docs/aide-en/src/cnc-resultat-rate.md")),
    ("machines-reglages.html", include_str!("../../../docs/aide-en/src/machines-reglages.md")),
    ("outils-reception.html", include_str!("../../../docs/aide-en/src/outils-reception.md")),
    ("outils-fiche.html", include_str!("../../../docs/aide-en/src/outils-fiche.md")),
    ("outils-accessoires.html", include_str!("../../../docs/aide-en/src/outils-accessoires.md")),
    ("outils-stock.html", include_str!("../../../docs/aide-en/src/outils-stock.md")),
    ("outils-statistiques.html", include_str!("../../../docs/aide-en/src/outils-statistiques.md")),
    ("extensions.html", include_str!("../../../docs/aide-en/src/extensions.md")),
];

/// Hauteur de la zone d'aide sous le titre (4 lignes de texte).
pub const ZONE_H: f32 = 74.0;

/// État partagé de l'aide contextuelle pour l'image en cours.
#[derive(Debug, Clone, Default)]
pub struct Etat {
    pub actif: bool,
    pub maitrisees: BTreeSet<String>,
    /// Rubrique affichée dans la fenêtre surgissante.
    pub fenetre: Option<String>,
    /// Ouvrir le livre complet (F1) sur la rubrique en cours.
    pub livre: bool,
    pub accent: Color32,
}

fn id_etat() -> egui::Id {
    egui::Id::unique("makercraft-aide-contexte")
}

fn lire(ctx: &egui::Context) -> Etat {
    ctx.data(|d| d.get_temp::<Etat>(id_etat())).unwrap_or_default()
}

fn ecrire(ctx: &egui::Context, e: Etat) {
    ctx.data_mut(|d| d.insert_temp(id_etat(), e));
}

/// Début d'image : l'application pose ses préférences (la fenêtre ouverte est gardée).
pub fn poser(ctx: &egui::Context, actif: bool, maitrisees: &BTreeSet<String>, accent: Color32) {
    let mut e = lire(ctx);
    e.actif = actif;
    e.maitrisees.clone_from(maitrisees);
    e.accent = accent;
    e.livre = false;
    ecrire(ctx, e);
}

/// Fin d'image : ce que l'utilisateur a changé (rubriques maîtrisées, livre demandé).
pub fn reprendre(ctx: &egui::Context) -> Etat {
    lire(ctx)
}

/// Ouvre la fenêtre surgissante sur une rubrique (Maj+F1).
pub fn ouvrir(ctx: &egui::Context, topic: &str) {
    if markdown(topic).is_some() {
        let mut e = lire(ctx);
        e.fenetre = Some(topic.to_owned());
        ecrire(ctx, e);
    }
}

/// Titre de la page d'une rubrique (premier titre du livre), pour la liste des Options.
pub fn titre(topic: &str) -> String {
    markdown(topic)
        .and_then(|md| blocs(md).into_iter().find_map(|b| if let Bloc::Titre(_, t) = b { Some(t) } else { None }))
        .unwrap_or_else(|| topic.to_owned())
}

/// Source Markdown de la page d'une rubrique, si elle a une page à elle (pas l'accueil).
pub fn markdown(topic: &str) -> Option<&'static str> {
    let page = crate::aide::page(topic);
    let pages = if crate::aide::en_francais() { PAGES } else { PAGES_EN };
    let md = pages.iter().find(|(p, _)| *p == page).map(|(_, md)| *md)?;
    match crate::aide::ancre(topic) {
        Some(a) => section(md, a),
        None => Some(md),
    }
}

/// Section d'une page, de son titre `## ... {#ancre}` au titre suivant du même niveau.
fn section(md: &'static str, ancre: &str) -> Option<&'static str> {
    let marque = md.find(&format!("{{#{ancre}}}"))?;
    let debut = md[..marque].rfind("\n## ")? + 1;
    let fin = md[marque..].find("\n## ").map_or(md.len(), |f| marque + f);
    Some(md[debut..fin].trim_end())
}

/// Titre sans son ancre `{#...}`.
fn sans_ancre(t: &str) -> String {
    t.split(" {#").next().unwrap_or(t).to_owned()
}

/// Bloc d'une page.
#[derive(Debug, Clone, PartialEq)]
enum Bloc {
    Titre(u8, String),
    Paragraphe(String),
    Puce(String),
    Tableau(Vec<Vec<String>>),
}

/// Découpe une page Markdown en blocs (HTML sauté).
fn blocs(md: &str) -> Vec<Bloc> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    let mut html = false;
    let fin_para = |para: &mut Vec<&str>, out: &mut Vec<Bloc>| {
        if !para.is_empty() {
            out.push(Bloc::Paragraphe(para.join(" ")));
            para.clear();
        }
    };
    for ligne in md.lines() {
        let l = ligne.trim();
        if html {
            html = !l.starts_with("</svg") && !l.ends_with("</svg>");
            continue;
        }
        if !l.starts_with('|') && !table.is_empty() {
            out.push(Bloc::Tableau(std::mem::take(&mut table)));
        }
        if l.starts_with('<') {
            fin_para(&mut para, &mut out);
            html = l.starts_with("<svg") && !l.ends_with("</svg>");
        } else if l.is_empty() {
            fin_para(&mut para, &mut out);
        } else if let Some(t) = l.strip_prefix("### ") {
            fin_para(&mut para, &mut out);
            out.push(Bloc::Titre(3, sans_ancre(t)));
        } else if let Some(t) = l.strip_prefix("## ") {
            fin_para(&mut para, &mut out);
            out.push(Bloc::Titre(2, sans_ancre(t)));
        } else if let Some(t) = l.strip_prefix("# ") {
            fin_para(&mut para, &mut out);
            out.push(Bloc::Titre(1, sans_ancre(t)));
        } else if let Some(t) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            fin_para(&mut para, &mut out);
            out.push(Bloc::Puce(t.to_owned()));
        } else if l.starts_with('|') {
            fin_para(&mut para, &mut out);
            let cases: Vec<String> = l.trim_matches('|').split('|').map(|c| c.trim().to_owned()).collect();
            if !cases.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')) {
                table.push(cases);
            }
        } else if matches!(out.last(), Some(Bloc::Puce(_))) && para.is_empty() && ligne.starts_with("  ") {
            // suite d'une puce sur la ligne suivante
            if let Some(Bloc::Puce(p)) = out.last_mut() {
                p.push(' ');
                p.push_str(l);
            }
        } else {
            para.push(l);
        }
    }
    fin_para(&mut para, &mut out);
    if !table.is_empty() {
        out.push(Bloc::Tableau(table));
    }
    out
}

/// Texte avec **gras**, *italique*, `code` et [liens](...) (gardés en texte).
fn en_ligne(texte: &str, taille: f32, couleur: Color32, fort: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut reste = texte;
    let mut gras = false;
    let mut italique = false;
    let mut morceau = String::new();
    let pousser = |job: &mut LayoutJob, m: &mut String, gras: bool, italique: bool, code: bool| {
        if m.is_empty() {
            return;
        }
        let format = egui::TextFormat {
            font_id: if code { FontId::monospace(taille - 1.0) } else { FontId::proportional(taille) },
            color: if gras { fort } else { couleur },
            italics: italique,
            ..Default::default()
        };
        job.append(m, 0.0, format);
        m.clear();
    };
    while let Some(c) = reste.chars().next() {
        if let Some(r) = reste.strip_prefix("**") {
            pousser(&mut job, &mut morceau, gras, italique, false);
            gras = !gras;
            reste = r;
        } else if c == '`' {
            pousser(&mut job, &mut morceau, gras, italique, false);
            let r = &reste[1..];
            let n = r.find('`').unwrap_or(r.len());
            morceau.push_str(&r[..n]);
            pousser(&mut job, &mut morceau, gras, italique, true);
            reste = r.get(n + 1..).unwrap_or("");
        } else if c == '*' {
            pousser(&mut job, &mut morceau, gras, italique, false);
            italique = !italique;
            reste = &reste[1..];
        } else if c == '['
            && let Some(fin) = reste.find("](")
            && let Some(par) = reste[fin..].find(')')
        {
            morceau.push_str(&reste[1..fin]);
            reste = &reste[fin + par + 1..];
        } else {
            morceau.push(c);
            reste = &reste[c.len_utf8()..];
        }
    }
    pousser(&mut job, &mut morceau, gras, italique, false);
    job
}

/// Ampoule dessinée au pinceau (pas d'emoji). Pleine : aide affichée ; en trait : aide masquée.
pub fn ampoule(ui: &mut egui::Ui, couleur: Color32, allumee: bool) -> egui::Response {
    let (r, rep) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::click());
    let c = if rep.hovered() { couleur } else { couleur.gamma_multiply(0.75) };
    let p = ui.painter();
    let centre = egui::pos2(r.center().x, r.top() + 7.5);
    if allumee {
        p.circle_filled(centre, 5.5, c.gamma_multiply(0.35));
    }
    p.circle_stroke(centre, 5.5, egui::Stroke::new(1.4, c));
    p.line_segment([egui::pos2(centre.x - 2.8, r.top() + 15.0), egui::pos2(centre.x + 2.8, r.top() + 15.0)], egui::Stroke::new(1.4, c));
    p.line_segment([egui::pos2(centre.x - 2.0, r.top() + 18.0), egui::pos2(centre.x + 2.0, r.top() + 18.0)], egui::Stroke::new(1.4, c));
    rep
}

/// Icône d'aide à placer juste après le titre de l'écran. Rien si l'écran n'a pas de page ou si
/// l'aide contextuelle est coupée dans les Options.
pub fn icone(ui: &mut egui::Ui, topic: &str) {
    let mut e = lire(ui.ctx());
    if !e.actif || markdown(topic).is_none() {
        return;
    }
    let masquee = e.maitrisees.contains(topic);
    let bulle = if masquee {
        t!("Aide masquée : cliquer pour la réafficher")
    } else {
        t!("Je maîtrise : masquer l'aide de cet écran (Maj+F1 la montre quand même)")
    };
    if ampoule(ui, e.accent, !masquee).on_hover_text(bulle).clicked() {
        if masquee {
            e.maitrisees.remove(topic);
        } else {
            e.maitrisees.insert(topic.to_owned());
        }
        ecrire(ui.ctx(), e);
    }
}

/// Début de la page : les paragraphes et puces qui suivent le premier titre.
fn extrait(md: &str) -> String {
    let mut out = Vec::new();
    for b in blocs(md) {
        match b {
            Bloc::Titre(1, _) => {}
            Bloc::Titre(..) if out.is_empty() => {}
            Bloc::Paragraphe(t) => out.push(t),
            Bloc::Puce(t) => out.push(format!("• {t}")),
            _ if !out.is_empty() => break,
            _ => {}
        }
        if out.len() >= 3 {
            break;
        }
    }
    out.join(" ")
}

/// Zone calibrée sous le titre : deux règles, le début de la page sur 4 lignes au plus. Un clic
/// ouvre la page entière. Rien si l'écran n'a pas de page, si l'aide est coupée ou masquée.
pub fn zone(ui: &mut egui::Ui, topic: &str) {
    let e = lire(ui.ctx());
    let Some(md) = markdown(topic) else { return };
    if !e.actif || e.maitrisees.contains(topic) {
        return;
    }
    let largeur = ui.available_width();
    let (r, rep) = ui.allocate_exact_size(egui::vec2(largeur, ZONE_H), egui::Sense::click());
    let rep = rep.on_hover_text(t!("Cliquer pour lire toute l'aide de cet écran (Maj+F1)"));
    let v = ui.visuals();
    let regle = egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color);
    let p = ui.painter();
    if rep.hovered() {
        p.rect_filled(r, 2.0, v.faint_bg_color);
    }
    // règles graduées en haut et en bas
    for y in [r.top() + 0.5, r.bottom() - 0.5] {
        p.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], regle);
        let sens = if y < r.center().y { 1.0 } else { -1.0 };
        let mut x = r.left();
        let mut n = 0;
        while x <= r.right() {
            let h = if n % 5 == 0 { 4.0 } else { 2.0 };
            p.line_segment([egui::pos2(x, y), egui::pos2(x, y + sens * h)], regle);
            x += 8.0;
            n += 1;
        }
    }
    let mut job = en_ligne(&extrait(md), 12.5, v.text_color(), v.strong_text_color());
    job.wrap.max_width = (largeur - 10.0).max(40.0);
    // la dernière ligne de la zone est réservée au lien « Lire la suite »
    job.wrap.max_rows = 3;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(r.left() + 5.0, r.top() + 7.0), galley, v.text_color());
    let suite = t!("Lire la suite");
    ui.painter().text(egui::pos2(r.right() - 4.0, r.bottom() - 4.0), egui::Align2::RIGHT_BOTTOM, suite, FontId::proportional(11.0), e.accent);
    if rep.clicked() {
        ouvrir(ui.ctx(), topic);
    }
}

/// Page entière, découpée en blocs, dans `ui`.
fn page(ui: &mut egui::Ui, md: &str, accent: Color32) {
    let texte = ui.visuals().text_color();
    let fort = ui.visuals().strong_text_color();
    for b in blocs(md) {
        match b {
            Bloc::Titre(n, t) => {
                ui.add_space(if n == 1 { 2.0 } else { 8.0 });
                let taille = match n {
                    1 => 18.0,
                    2 => 15.0,
                    _ => 14.0,
                };
                ui.add(egui::Label::new(RichText::new(t).size(taille).strong().color(fort)).wrap());
            }
            Bloc::Paragraphe(t) => {
                ui.add(egui::Label::new(en_ligne(&t, 13.5, texte, fort)).wrap());
                ui.add_space(4.0);
            }
            Bloc::Puce(t) => {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("•").color(accent));
                    ui.add(egui::Label::new(en_ligne(&t, 13.5, texte, fort)).wrap());
                });
            }
            Bloc::Tableau(lignes) => {
                ui.add_space(4.0);
                // largeurs de colonnes posées à la main : toute la largeur de la fenêtre, les
                // premières colonnes à leur largeur naturelle (plafonnée), la dernière prend le reste
                let total = ui.available_width();
                let largeurs = colonnes(ui, &lignes, total);
                let bande = ui.visuals().faint_bg_color;
                for (i, l) in lignes.iter().enumerate() {
                    let fond = if i % 2 == 1 { bande } else { Color32::TRANSPARENT };
                    egui::Frame::new().fill(fond).inner_margin(egui::Margin::symmetric(0, 3)).show(ui, |ui| {
                        ui.set_width(total);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = ESPACE_COL;
                            for (case, w) in l.iter().zip(&largeurs) {
                                ui.vertical(|ui| {
                                    ui.set_width(*w);
                                    if i == 0 {
                                        ui.add(egui::Label::new(RichText::new(en_ligne(case, 13.0, texte, fort).text).strong().color(fort)).wrap());
                                    } else {
                                        ui.add(egui::Label::new(en_ligne(case, 13.0, texte, fort)).wrap());
                                    }
                                });
                            }
                        });
                    });
                }
                ui.add_space(4.0);
            }
        }
    }
}

/// Écart entre deux colonnes d'un tableau.
const ESPACE_COL: f32 = 14.0;

/// Largeurs des colonnes d'un tableau sur `total` pixels : chaque colonne sauf la dernière à la
/// largeur de son plus long texte sur une ligne, plafonnée à 40 % ; la dernière prend le reste,
/// au moins 30 %.
fn colonnes(ui: &egui::Ui, lignes: &[Vec<String>], total: f32) -> Vec<f32> {
    let n = lignes.iter().map(Vec::len).max().unwrap_or(0);
    if n == 0 {
        return Vec::new();
    }
    let dispo = (total - ESPACE_COL * (n as f32 - 1.0)).max(40.0 * n as f32);
    let naturelle = |j: usize| {
        lignes
            .iter()
            .filter_map(|l| l.get(j))
            .map(|c| {
                ui.painter()
                    .layout_no_wrap(en_ligne(c, 13.0, Color32::WHITE, Color32::WHITE).text, FontId::proportional(13.5), Color32::WHITE)
                    .size()
                    .x
                    + 4.0
            })
            .fold(0.0_f32, f32::max)
    };
    largeurs(&(0..n).map(naturelle).collect::<Vec<_>>(), dispo)
}

/// Répartition des largeurs (sans egui, pour les tests).
fn largeurs(naturelles: &[f32], dispo: f32) -> Vec<f32> {
    let n = naturelles.len();
    let mut w: Vec<f32> = naturelles.iter().take(n.saturating_sub(1)).map(|x| x.min(dispo * 0.4)).collect();
    let debut: f32 = w.iter().sum();
    let reste_min = if n > 1 { dispo * 0.3 } else { dispo };
    if debut > dispo - reste_min && debut > 0.0 {
        let k = (dispo - reste_min) / debut;
        w.iter_mut().for_each(|x| *x *= k);
    }
    let debut: f32 = w.iter().sum();
    w.push((dispo - debut).max(40.0));
    w
}

/// Fenêtre surgissante avec la page entière de la rubrique ouverte par `zone` ou Maj+F1.
pub fn fenetre(ctx: &egui::Context) {
    let mut e = lire(ctx);
    let Some(topic) = e.fenetre.clone() else { return };
    let Some(md) = markdown(&topic) else {
        e.fenetre = None;
        ecrire(ctx, e);
        return;
    };
    let mut ouverte = true;
    let mut fermer = false;
    let masquee = e.maitrisees.contains(&topic);
    let mut maitrise = masquee;
    egui::Window::new(tf!("Aide - {}", titre(&topic)))
        .id(egui::Id::unique("aide-contexte-fenetre"))
        .open(&mut ouverte)
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 560.0])
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut maitrise, t!("Je maîtrise, masquer cette aide"))
                    .on_hover_text(t!("La zone d'aide de cet écran disparaît ; l'ampoule ou les Options la font revenir"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("Fermer")).clicked() {
                        fermer = true;
                    }
                    if ui.button(t!("Tout le livre (F1)")).clicked() {
                        e.livre = true;
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // marges de lecture : le texte ne touche ni le bord ni l'ascenseur
                egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 22, top: 6, bottom: 12 }).show(ui, |ui| page(ui, md, e.accent));
            });
        });
    if maitrise != masquee {
        if maitrise {
            e.maitrisees.insert(topic.clone());
        } else {
            e.maitrisees.remove(&topic);
        }
    }
    if !ouverte || fermer || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        e.fenetre = None;
    }
    ecrire(ctx, e);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_pages_du_livre_se_decoupent() {
        for (page, md) in PAGES {
            let b = blocs(md);
            assert!(matches!(b.first(), Some(Bloc::Titre(1, _))), "{page} : pas de titre");
            assert!(b.iter().all(|x| !matches!(x, Bloc::Paragraphe(t) if t.starts_with('<'))), "{page} : HTML non sauté");
        }
    }

    #[test]
    fn svg_tableau_et_puces() {
        let md = "# T\n\nUn **gras** et `code`.\n\n<svg a>\n<rect/>\n</svg>\n\n| A | B |\n|---|---|\n| x | y |\n\n- un\n  deux\n";
        let b = blocs(md);
        assert_eq!(b[1], Bloc::Paragraphe("Un **gras** et `code`.".into()));
        assert_eq!(b[2], Bloc::Tableau(vec![vec!["A".into(), "B".into()], vec!["x".into(), "y".into()]]));
        assert_eq!(b[3], Bloc::Puce("un deux".into()));
        let job = en_ligne("a **b** [lien](x.md) `c`", 13.0, Color32::GRAY, Color32::WHITE);
        assert_eq!(job.text, "a b lien c");
    }

    #[test]
    fn tableau_sur_toute_la_largeur() {
        let w = largeurs(&[60.0, 300.0], 500.0);
        assert_eq!(w, vec![60.0, 440.0]);
        let w = largeurs(&[400.0, 400.0, 100.0], 600.0);
        assert!((w.iter().sum::<f32>() - 600.0).abs() < 0.01);
        assert!(w[2] >= 180.0 - 0.01);
        assert_eq!(largeurs(&[50.0], 300.0), vec![300.0]);
    }

    /// Chaque commande du ruban de dessin a sa section, courte et sans tableau.
    #[test]
    fn une_section_par_commande_de_dessin() {
        let source = include_str!("ateliers/cnc/mod.rs");
        let mut vues = 0;
        for bout in source.split("\"cnc.cmd.").skip(1) {
            let Some(id) = bout.split('"').next().filter(|i| !i.is_empty() && !i.contains('{')) else { continue };
            let topic = format!("cnc.cmd.{id}");
            let md = markdown(&topic).unwrap_or_else(|| panic!("{topic} : pas de section dans cnc-dessin.md"));
            assert!(md.starts_with("## ") && !titre(&topic).contains('{'), "{topic} : {md}");
            assert!(!extrait(md).is_empty(), "{topic} : rien à montrer");
            vues += 1;
        }
        assert!(vues > 40, "{vues} commandes trouvées");
        assert_eq!(titre("cnc.cmd.dimradius"), "Cote");
        assert!(markdown("cnc.cmd.inconnue").is_none());
    }

    #[test]
    fn extrait_et_titre() {
        let md = "# Titre\n\nPremier.\n\n- une puce\n\n## Section\n\nPlus loin.\n";
        assert_eq!(extrait(md), "Premier. • une puce");
        assert!(titre("cnc.parcours").len() > 3);
        assert_eq!(titre(crate::aide::HOME), crate::aide::HOME);
        for (page, md) in PAGES {
            assert!(!extrait(md).is_empty(), "{page} : rien à montrer dans la zone");
        }
    }
}
