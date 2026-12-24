//! Import d'une bibliothèque d'outils Fusion ou Vectric (t124) : choix des outils, groupe par
//! groupe, puis reprise des valeurs de coupe pour une matière et une machine de MakerCraft.

use std::collections::BTreeMap;

use eframe::egui::{self, ComboBox, Painter, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use makercraft_langue::{t, tf};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_tooldb::imports::{Bibliotheque, Import};

pub struct ImporterOutils {
    fichier: String,
    outils: Vec<(Import, bool)>,
    ignores: usize,
    filtre: String,
    /// (id, libellé) des matières et des machines de MakerCraft.
    matieres: Vec<(String, String)>,
    machines: Vec<(String, String)>,
    /// Matières nommées par l'auteur du fichier.
    sources: Vec<String>,
    garder: bool,
    source: usize,
    matiere: usize,
    machine: usize,
    magasin: bool,
    page_aide: Option<String>,
}

impl ImporterOutils {
    pub fn new(
        fichier: String,
        b: Bibliotheque,
        matieres: Vec<(String, String)>,
        machines: Vec<(String, String)>,
        page_aide: Option<String>,
    ) -> Self {
        let mut sources: Vec<String> = b.outils.iter().flat_map(|o| &o.coupes).map(|c| c.matiere.clone()).collect();
        sources.sort();
        sources.dedup();
        Self {
            fichier,
            outils: b.outils.into_iter().map(|o| (o, false)).collect(),
            ignores: b.ignores,
            filtre: String::new(),
            matieres,
            machines,
            garder: false,
            sources,
            source: 0,
            matiere: 0,
            machine: 0,
            magasin: false,
            page_aide,
        }
    }

    pub fn choisis(&self) -> Vec<Import> {
        self.outils.iter().filter(|o| o.1).map(|o| o.0.clone()).collect()
    }

    /// Matière et machine auxquelles rattacher les valeurs du fichier, puis la matière d'origine.
    pub fn valeurs(&self) -> Option<(String, String, String)> {
        let id = |l: &[(String, String)], i: usize| l.get(i).map(|x| x.0.clone());
        self.garder
            .then(|| Some((id(&self.matieres, self.matiere)?, id(&self.machines, self.machine)?, self.sources.get(self.source)?.clone())))
            .flatten()
    }

    /// Faut-il ouvrir une fiche au magasin pour chaque outil ?
    pub fn au_magasin(&self) -> bool {
        self.magasin
    }

    fn liste(&mut self, ui: &mut Ui) {
        champs::texte(ui, &mut self.filtre, t!("Filtrer par nom ou diamètre"), 260.0);
        let filtre = self.filtre.trim().to_lowercase();
        let mut groupes: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, (o, _)) in self.outils.iter().enumerate() {
            if filtre.is_empty()
                || o.outil.name.to_lowercase().contains(&filtre)
                || makercraft_langue::banque(&o.outil.name).to_lowercase().contains(&filtre)
                || format!("{:.2}", o.outil.diameter_mm).replace('.', ",").starts_with(&filtre.replace('.', ","))
            {
                groupes.entry(o.groupe.clone()).or_default().push(i);
            }
        }
        egui::ScrollArea::vertical().max_height(330.0).auto_shrink([false, true]).show(ui, |ui| {
            for (g, ids) in &groupes {
                let mut tous = ids.iter().all(|i| self.outils[*i].1);
                let titre = if g.is_empty() { t!("Sans groupe") } else { g };
                if ui.checkbox(&mut tous, RichText::new(format!("{titre} ({})", ids.len())).strong()).changed() {
                    ids.iter().for_each(|i| self.outils[*i].1 = tous);
                }
                ui.indent(g, |ui| {
                    for i in ids {
                        let (o, pris) = &mut self.outils[*i];
                        let coupe = if o.coupes.is_empty() { "" } else { t!(", avec valeurs de coupe") };
                        let detail =
                            makercraft_langue::decimale(&tf!("Ø {} mm, {} dent(s){coupe}", (o.outil.diameter_mm * 100.0).round() / 100.0, o.outil.flutes));
                        ui.checkbox(pris, makercraft_langue::banque(&o.outil.name)).on_hover_text(if o.reference.is_empty() {
                            detail.clone()
                        } else {
                            format!("{detail}\n{}", o.reference)
                        });
                    }
                });
            }
        });
    }
}

fn choix(ui: &mut Ui, st: &Style, libelle: &str, valeur: &mut usize, liste: &[String]) {
    champs::ligne(ui, st, libelle, |ui| {
        ComboBox::from_id_salt(libelle).selected_text(liste.get(*valeur).cloned().unwrap_or_default()).show_ui(ui, |ui| {
            for (i, l) in liste.iter().enumerate() {
                ui.selectable_value(valeur, i, l);
            }
        });
    });
}

impl Assistant for ImporterOutils {
    fn titre(&self) -> String {
        t!("Importer une bibliothèque d'outils").to_owned()
    }

    fn icone(&self, p: &Painter, r: Rect, c: egui::Color32) {
        // fraise qui descend dans un bac
        let (s, x) = (Stroke::new(1.6, c), r.center().x);
        p.line_segment([pos2(x, r.top() + 1.0), pos2(x, r.bottom() - 5.0)], s);
        p.line_segment([pos2(x - 3.0, r.bottom() - 8.0), pos2(x, r.bottom() - 5.0)], s);
        p.line_segment([pos2(x + 3.0, r.bottom() - 8.0), pos2(x, r.bottom() - 5.0)], s);
        p.line_segment([r.left_bottom() + vec2(1.0, -1.0), r.right_bottom() + vec2(-1.0, -1.0)], s);
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("outils", t!("Outils à prendre"), true), Etape::new("valeurs", t!("Valeurs de coupe"), !self.sources.is_empty())]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "outils" => tf!("{} outil(s) lus dans {}. Coche ceux que tu veux ajouter à tes outils personnels.", self.outils.len(), self.fichier),
            _ => t!("Les réglages du fichier ont été écrits pour une autre machine : reprends-les seulement si elle ressemble à la tienne.").to_owned(),
        }
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "outils" {
            self.liste(ui);
            ui.add_space(6.0);
            let n = self.outils.iter().filter(|o| o.1).count();
            champs::note(ui, st, &tf!("{n} outil(s) choisi(s)."));
            if self.ignores > 0 {
                champs::note(
                    ui,
                    st,
                    &tf!("{} outil(s) laissé(s) de côté : tournage, palpeurs ou formes que MakerCraft ne connaît pas.", self.ignores),
                );
            }
            ui.checkbox(&mut self.magasin, t!("J'ai ces outils : ouvrir une fiche au magasin, avec un exemplaire neuf"));
            return;
        }
        ui.checkbox(&mut self.garder, t!("Reprendre les valeurs de coupe du fichier"));
        if self.garder {
            let noms = |l: &[(String, String)]| l.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
            let sources: Vec<String> = self.sources.iter().map(|s| if s.is_empty() { t!("Réglage sans nom").to_owned() } else { s.clone() }).collect();
            choix(ui, st, t!("Réglage du fichier"), &mut self.source, &sources);
            choix(ui, st, t!("Pour la matière"), &mut self.matiere, &noms(&self.matieres));
            choix(ui, st, t!("Sur la machine"), &mut self.machine, &noms(&self.machines));
            champs::alerte(ui, st, t!("Ces valeurs passeront avant le calcul de MakerCraft. Vérifie-les sur une chute avant la vraie pièce."));
        } else {
            champs::note(
                ui,
                st,
                t!("Sans elles, MakerCraft calcule la vitesse, l'avance et la passe selon la matière et la machine, comme pour les autres outils."),
            );
        }
    }

    fn bloque(&self, _etape: &str) -> Option<String> {
        (!self.outils.iter().any(|o| o.1)).then(|| t!("Coche au moins un outil.").to_owned())
    }

    fn aide(&self, _etape: &str) -> Aide {
        crate::aide(
            t!("Un second import du même fichier met les outils à jour, sans doublon. Le fichier d'origine n'est jamais modifié."),
            &self.page_aide,
        )
    }

    fn libelle_fin(&self) -> String {
        t!("Ajouter les outils").to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn taille(&self) -> Vec2 {
        vec2(760.0, 640.0)
    }
}
