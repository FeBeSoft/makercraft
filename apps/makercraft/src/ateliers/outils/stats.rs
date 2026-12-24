//! Page Statistiques de l'atelier Outils, d'après la maquette validée le 06/12 : période et
//! machine, cinq tuiles comparées à l'an dernier, heures de coupe par mois, points à
//! surveiller, coupe par outil, casses par cause, durée de vie réelle, bilan à imprimer.
//!
//! Le temps de coupe vient du journal rempli par l'atelier Machines à la fin de chaque
//! programme ; les casses et leur cause viennent des mouvements du magasin.

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, Sense, Stroke, Ui, pos2, vec2};
use makercraft_langue::{monnaie, n, pl, t, tc, tf};
use makercraft_tooldb::{CauseCount, CutEntry, RealLife, State};

use super::{Outils, PERIOD_IDS, Page, Request, fr_date, hours, mm, school_year, wear_color};
use crate::ribbon::{Group, Item, Tone};
use crate::ateliers::machines::equip::today;
use crate::icons::Icon;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Période affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    Annee,
    Trimestre,
    Jours30,
    Tout,
    Dates,
}

impl Period {
    pub const ALL: [Self; 5] = [Self::Annee, Self::Trimestre, Self::Jours30, Self::Tout, Self::Dates];

    pub fn label(self) -> &'static str {
        match self {
            Self::Annee => t!("Année scolaire"),
            Self::Trimestre => t!("Trimestre"),
            Self::Jours30 => t!("30 jours"),
            Self::Tout => t!("Tout"),
            Self::Dates => t!("Dates"),
        }
    }
}

/// Réglages de la page.
#[derive(Debug, Default)]
pub struct StatsView {
    pub period: Period,
    machine: Option<String>,
    /// Machines qui ont du temps de coupe noté (filtre Machine du ruban).
    pub(super) machines: Vec<String>,
    /// Bornes de la période « Dates », en JJ/MM/AAAA.
    from_txt: String,
    to_txt: String,
    /// Budget en cours de saisie.
    budget_txt: Option<String>,
    /// Onglet affiché : 0 Activité, 1 Outils, 2 Casses.
    tab: usize,
}

impl StatsView {
    pub fn set_period(&mut self, p: Period) {
        if p == Period::Dates && self.from_txt.is_empty() {
            let (from, _) = school_year(&today());
            self.from_txt = fr_date(&from);
            self.to_txt = fr_date(&today());
        }
        self.period = p;
    }
}

/// Identifiants des champs et de la liste du ruban.
const DATE_DU: &str = "outils.date.du";
const DATE_AU: &str = "outils.date.au";
const MACHINE_ID: &str = "outils.machine";

const MONTHS: [&str; 12] = [n!("janv."), n!("févr."), n!("mars"), n!("avr."), n!("mai"), n!("juin"), n!("juil."), n!("août"), n!("sept."), n!("oct."), n!("nov."), n!("déc.")];
const MONTHS_LONG: [&str; 12] = [n!("Janvier"), n!("Février"), n!("Mars"), n!("Avril"), n!("Mai"), n!("Juin"), n!("Juillet"), n!("Août"), n!("Septembre"), n!("Octobre"), n!("Novembre"), n!("Décembre")];

// ---- dates (AAAA-MM-JJ) ----

fn ymd(d: &str) -> Option<(i32, u32, u32)> {
    let y = d.get(0..4)?.parse().ok()?;
    let m = d.get(5..7)?.parse().ok()?;
    let j = d.get(8..10)?.parse().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&j)).then_some((y, m, j))
}

/// Jours depuis le 01/01/1970 (calendrier grégorien).
fn days(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn from_days(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn add_days(d: &str, n: i64) -> String {
    ymd(d).map_or_else(|| d.to_owned(), |(y, m, j)| from_days(days(y, m, j) + n))
}

/// Même date un an plus tôt (le 29/02 devient le 28/02).
fn year_before(d: &str) -> String {
    match ymd(d) {
        Some((y, 2, 29)) => format!("{:04}-02-28", y - 1),
        Some((y, m, j)) => format!("{:04}-{m:02}-{j:02}", y - 1),
        None => d.to_owned(),
    }
}

/// JJ/MM/AAAA en AAAA-MM-JJ.
fn parse_fr(s: &str) -> Option<String> {
    let p: Vec<&str> = s.trim().split(['/', '.', '-']).collect();
    let [j, m, y] = p[..] else { return None };
    let iso = format!("{:04}-{:02}-{:02}", y.parse::<i32>().ok()?, m.parse::<u32>().ok()?, j.parse::<u32>().ok()?);
    ymd(&iso).map(|_| iso)
}

/// Mois (AAAA-MM) de `from` à `to` inclus, au plus les 24 derniers.
fn months_between(from: &str, to: &str) -> Vec<String> {
    let (Some((mut y, mut m, _)), Some((ty, tm, _))) = (ymd(from), ymd(to)) else { return Vec::new() };
    let mut out = Vec::new();
    while (y, m) <= (ty, tm) {
        out.push(format!("{y:04}-{m:02}"));
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    let skip = out.len().saturating_sub(24);
    out.split_off(skip)
}

fn month_index(ym: &str) -> usize {
    ym.get(5..7).and_then(|s| s.parse::<usize>().ok()).map_or(0, |m| m.clamp(1, 12) - 1)
}

/// Durée courte pour le graphique : « 40 min », « 5,2 h ».
fn short_h(min: f64) -> String {
    if min < 60.0 { format!("{:.0} min", min) } else { format!("{} h", mm((min / 6.0).round() / 10.0)) }
}

fn euros(v: f64) -> String {
    monnaie::prix_court(v)
}

// ---- données de la page ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Bad,
    Warn,
    Info,
}

#[derive(Clone, Copy)]
enum Go {
    Achats,
    Tool(u32),
}

struct Alert {
    level: Level,
    title: String,
    text: String,
    action: &'static str,
    go: Go,
}

struct Month {
    ym: String,
    cur: Option<f64>,
    prev: f64,
    breaks: u32,
    current: bool,
}

struct LifeRow {
    number: u32,
    name: String,
    est: f64,
    real: Option<RealLife>,
    price: f64,
}

struct Stats {
    title: String,
    year_label: String,
    year_start: String,
    has_prev: bool,
    cut: f64,
    prev_cut: f64,
    breaks: u32,
    prev_breaks: u32,
    spend: f64,
    prev_spend: f64,
    budget: Option<f64>,
    stock_value: f64,
    new_count: u32,
    below: Vec<u32>,
    months: Vec<Month>,
    by_tool: Vec<(u32, String, f64, f64)>,
    causes: Vec<CauseCount>,
    /// Casses par outil : numéro, nom, nombre.
    breaks_by_tool: Vec<(u32, String, u32)>,
    life: Vec<LifeRow>,
    alerts: Vec<Alert>,
}

enum Act {
    Go(Go),
    Life(u32, f64),
    EditBudget,
    Budget(Option<f64>),
}

impl Outils {
    /// Groupes du ruban de la page Statistiques : période en trois rangées (« Tout » ; année
    /// scolaire, trimestre, 30 jours ; dates du ... au ...), machine, bilan.
    pub(super) fn stats_ribbon(&self, on: bool) -> Vec<Group> {
        let v = &self.stats;
        let bouton = |p: Period| {
            let i = Period::ALL.iter().position(|x| *x == p).unwrap_or(0);
            Item::small(PERIOD_IDS[i], p.label(), Icon::Journal).checked(v.period == p).enabled(on)
        };
        let mut choix = vec![(t!("Toutes les machines").to_owned(), true)];
        choix.extend(v.machines.iter().map(|m| (m.clone(), true)));
        let rang = v.machine.as_ref().and_then(|m| v.machines.iter().position(|x| x == m)).map_or(0, |k| k + 1);
        vec![
            Group {
                label: t!("Période"),
                items: vec![
                    bouton(Period::Tout).cell(0, 0, 3),
                    bouton(Period::Annee).cell(1, 0, 1),
                    bouton(Period::Trimestre).cell(1, 1, 1),
                    bouton(Period::Jours30).cell(1, 2, 1),
                    bouton(Period::Dates).cell(2, 0, 1),
                    Item::field(DATE_DU, t!("du"), &v.from_txt, 104.0).enabled(on).cell(2, 1, 1).tip(t!("Début, en JJ/MM/AAAA")),
                    Item::field(DATE_AU, t!("au"), &v.to_txt, 104.0).enabled(on).cell(2, 2, 1).tip(t!("Fin, en JJ/MM/AAAA")),
                ],
            },
            Group {
                label: t!("Machine"),
                items: vec![Item::choice(MACHINE_ID, t!("Machine"), Icon::Play, choix, rang, 200.0).enabled(on).tip(t!("le filtre porte sur le temps de coupe ; casses et dépenses restent celles de tout l'atelier"))],
            },
            Group {
                label: t!("Bilan"),
                items: vec![Item::large("outils.bilan", t!("Bilan de la période"), Icon::Export).tone(Tone::Component).enabled(on).tip(t!("CSV et page à imprimer ou enregistrer en PDF"))],
            },
        ]
    }

    /// Choix dans une liste du ruban (filtre Machine).
    pub fn choose(&mut self, id: &str, i: usize) {
        if id == MACHINE_ID {
            self.stats.machine = i.checked_sub(1).and_then(|k| self.stats.machines.get(k).cloned());
            self.page = Page::Statistiques;
        }
    }

    /// Saisie dans un champ du ruban (dates de la période) : la période passe à « Dates ».
    pub fn text(&mut self, id: &str, t: &str) {
        let champ = match id {
            DATE_DU => &mut self.stats.from_txt,
            DATE_AU => &mut self.stats.to_txt,
            _ => return,
        };
        t.clone_into(champ);
        self.stats.set_period(Period::Dates);
        self.page = Page::Statistiques;
    }

    /// Bornes de la période choisie et son titre ; `None` si les dates saisies sont illisibles.
    fn stats_range(&self) -> Option<(String, String, String)> {
        let now = today();
        let (ys, ye) = school_year(&now);
        let years = format!("{}-{}", &ys[0..4], &ye[0..4]);
        Some(match self.stats.period {
            Period::Annee => (ys.clone(), ye, tf!("Année scolaire {years}")),
            Period::Trimestre => {
                let m = ymd(&now).map_or(9, |d| d.1);
                let y0 = &ys[0..4];
                let y1 = &ye[0..4];
                match m {
                    9..=12 => (format!("{y0}-09-01"), format!("{y0}-12-31"), tf!("1er trimestre {years}")),
                    1..=3 => (format!("{y1}-01-01"), format!("{y1}-03-31"), tf!("2e trimestre {years}")),
                    _ => (format!("{y1}-04-01"), format!("{y1}-08-31"), tf!("3e trimestre {years}")),
                }
            }
            Period::Jours30 => (add_days(&now, -29), now.clone(), t!("30 derniers jours").to_owned()),
            Period::Tout => {
                let first = self.db.as_ref().and_then(|db| db.first_date().ok().flatten()).unwrap_or_else(|| now.clone());
                (first, now.clone(), t!("Depuis le début").to_owned())
            }
            Period::Dates => {
                let (a, b) = (parse_fr(&self.stats.from_txt)?, parse_fr(&self.stats.to_txt)?);
                if a > b {
                    return None;
                }
                (a, b, t!("Période choisie").to_owned())
            }
        })
    }

    fn compute_stats(&self) -> Option<Stats> {
        let db = self.db.as_ref()?;
        let (from, to, title) = self.stats_range()?;
        let now = today();
        let shown_to = if to > now { now.clone() } else { to.clone() };
        let machine = self.stats.machine.as_deref();
        let has_prev = self.stats.period != Period::Tout;
        // comparaison : même période un an plus tôt, arrêtée à la même date
        let (pf, pt) = (year_before(&from), year_before(&shown_to));
        let total = |v: Vec<(String, f64)>| v.iter().map(|x| x.1).sum::<f64>();
        let cut = total(db.cut_by_month(&from, &to, machine).unwrap_or_default());
        let prev_cut = if has_prev { total(db.cut_by_month(&pf, &pt, machine).unwrap_or_default()) } else { 0.0 };
        let count = |v: Vec<(u32, u32)>| v.iter().map(|x| x.1).sum::<u32>();
        let breaks = count(db.breakages(&from, &to).unwrap_or_default());
        let prev_breaks = if has_prev { count(db.breakages(&pf, &pt).unwrap_or_default()) } else { 0 };
        let spend = db.spending(&from, &to).unwrap_or(0.0);
        let prev_spend = if has_prev { db.spending(&pf, &pt).unwrap_or(0.0) } else { 0.0 };
        let (ys, ye) = school_year(&now);
        let budget = db.budget(&ys).ok().flatten();
        // mois : l'année scolaire entière, sinon la période jusqu'à aujourd'hui
        let last = if self.stats.period == Period::Annee { to.clone() } else { shown_to.clone() };
        let cur_m = db.cut_by_month(&from, &to, machine).unwrap_or_default();
        let prev_m = db.cut_by_month(&year_before(&from), &year_before(&last), machine).unwrap_or_default();
        let brk_m = db.breaks_by_month(&from, &to).unwrap_or_default();
        let now_ym = now.get(0..7).unwrap_or("").to_owned();
        let months = months_between(&from, &last)
            .into_iter()
            .map(|ym| {
                let prev_ym = ym.get(0..4).and_then(|y| y.parse::<i32>().ok()).map_or_else(String::new, |y| format!("{:04}{}", y - 1, &ym[4..]));
                let cur = (ym <= now_ym).then(|| cur_m.iter().find(|x| x.0 == ym).map_or(0.0, |x| x.1));
                Month {
                    prev: if has_prev { prev_m.iter().find(|x| x.0 == prev_ym).map_or(0.0, |x| x.1) } else { 0.0 },
                    breaks: brk_m.iter().find(|x| x.0 == ym).map_or(0, |x| x.1),
                    current: ym == now_ym,
                    cur,
                    ym,
                }
            })
            .collect();
        let name_of = |n: u32| self.items.iter().find(|i| i.number == n).map_or_else(|| if n == 0 { t!("Outil non indiqué (pas de T)").to_owned() } else { t!("hors magasin").to_owned() }, |i| makercraft_langue::banque(&i.name).to_owned());
        let wear_of = |n: u32| self.items.iter().find(|i| i.number == n).map_or(0.0, |i| i.wear());
        let by_tool = db.cut_by_tool(&from, &to, machine).unwrap_or_default().into_iter().map(|(n, m)| (n, name_of(n), m, wear_of(n))).collect();
        let causes = db.breaks_by_cause(&from, &to).unwrap_or_default();
        let breaks_by_tool = db.breakages(&from, &to).unwrap_or_default().into_iter().map(|(n, c)| (n, name_of(n), c)).collect();
        let real = db.real_life().unwrap_or_default();
        let mut life: Vec<LifeRow> = self
            .items
            .iter()
            .filter(|i| !i.end_of_stock)
            .map(|i| LifeRow { number: i.number, name: makercraft_langue::banque(&i.name).to_owned(), est: i.life_min, real: real.iter().find(|r| r.number == i.number).cloned(), price: i.price_eur })
            .collect();
        life.sort_by_key(|r| (r.real.is_none(), r.number));
        life.truncate(8);
        let live: Vec<_> = self.items.iter().filter(|i| !i.end_of_stock).collect();
        let stock_value = live.iter().map(|i| f64::from(i.count(State::Neuf)) * i.price_eur).sum();
        let new_count = live.iter().map(|i| i.count(State::Neuf)).sum();
        let below = live.iter().filter(|i| i.below_threshold()).map(|i| i.number).collect();
        let alerts = self.alerts(db, &now);
        Some(Stats {
            title: tf!("{title} · du {} au {}", fr_date(&from), fr_date(&shown_to)),
            year_label: format!("{}-{}", &ys[0..4], &ye[0..4]),
            year_start: ys,
            has_prev,
            cut,
            prev_cut,
            breaks,
            prev_breaks,
            spend,
            prev_spend,
            budget,
            stock_value,
            new_count,
            below,
            months,
            by_tool,
            causes,
            breaks_by_tool,
            life,
            alerts,
        })
    }

    fn alerts(&self, db: &makercraft_tooldb::ToolDb, now: &str) -> Vec<Alert> {
        let mut out = Vec::new();
        for i in self.items.iter().filter(|i| !i.end_of_stock && i.count(State::Service) > 0 && i.wear() >= 0.8) {
            let neuf = i.count(State::Neuf);
            out.push(Alert {
                level: Level::Bad,
                title: tf!("T{} {} : usée à {:.0} %", i.number, makercraft_langue::banque(&i.name), i.wear() * 100.0),
                text: tf!("{} de coupe sur {} estimées. {} en stock.", hours(i.service_min), hours(i.life_min), pl!(neuf, "{n} neuf", "{n} neufs")),
                action: if neuf <= i.threshold { t!("Commander") } else { t!("Voir") },
                go: if neuf <= i.threshold { Go::Achats } else { Go::Tool(i.number) },
            });
        }
        if !self.purchase.is_empty() {
            let qty: u32 = self.purchase.iter().map(|l| l.qty).sum();
            let cost: f64 = self.purchase.iter().map(|l| l.price_eur * f64::from(l.qty)).sum();
            let list: Vec<String> = self.purchase.iter().map(|l| format!("T{}", l.number)).collect();
            let cost = if cost > 0.0 { tf!(", environ {}", euros(cost)) } else { String::new() };
            out.push(Alert {
                level: Level::Warn,
                title: tf!("{} sous le seuil", pl!(self.purchase.len() as u64, "{n} outil", "{n} outils")),
                text: tf!("{} : {} à commander{cost}.", list.join(", "), pl!(qty, "{n} fraise", "{n} fraises")),
                action: t!("Liste d'achat"),
                go: Go::Achats,
            });
        }
        let d30 = add_days(now, -29);
        let causes = db.breaks_by_cause(&d30, now).unwrap_or_default();
        for (n, c) in db.breakages(&d30, now).unwrap_or_default().into_iter().filter(|b| b.1 >= 2) {
            let name = self.items.iter().find(|i| i.number == n).map_or(String::new(), |i| format!(" {}", makercraft_langue::banque(&i.name)));
            let why: Vec<&str> = causes.iter().filter(|k| k.tools.contains(&n)).map(|k| t!(k.cause.as_str())).collect();
            out.push(Alert {
                level: Level::Warn,
                title: tf!("T{n}{name} cassée {c} fois en 30 jours"),
                text: if why.is_empty() { t!("Cause non précisée.").to_owned() } else { tf!("Cause notée : {}.", why.join(", ").to_lowercase()) },
                action: t!("Voir"),
                go: Go::Tool(n),
            });
        }
        for o in self.orders.iter().filter(|o| o.received.is_none()) {
            let q: u32 = o.lines.iter().map(|l| l.1).sum();
            let age = match (ymd(&o.date), ymd(now)) {
                (Some(a), Some(b)) => days(b.0, b.1, b.2) - days(a.0, a.1, a.2),
                _ => 0,
            };
            out.push(Alert {
                level: Level::Info,
                title: t!("Commande en attente").to_owned(),
                text: tf!("Passée le {} chez {} ({}), il y a {}.", fr_date(&o.date), o.supplier, pl!(q, "{n} fraise", "{n} fraises"), pl!(age.max(0) as u64, "{n} jour", "{n} jours")),
                action: t!("Réceptionner"),
                go: Go::Achats,
            });
        }
        out
    }

    /// Note les temps de coupe d'un programme fini (atelier Machines) ; renvoie le message d'état.
    pub fn log_cuts(&mut self, cuts: &[CutEntry]) -> String {
        let Some(db) = &self.db else { return t!("Temps de coupe non noté : banque d'outils illisible").to_owned() };
        let mut parts = Vec::new();
        for c in cuts {
            match db.log_cut(c) {
                Ok(_) if c.number == 0 => parts.push(tf!("{} sans T (machine seule)", short_h(c.minutes))),
                Ok(_) => parts.push(format!("T{} {}", c.number, short_h(c.minutes))),
                Err(e) => parts.push(tf!("T{} non noté ({e})", c.number)),
            }
        }
        self.reload();
        tf!("Temps de coupe noté : {}", parts.join(", "))
    }

    pub(super) fn stats_page(&mut self, ui: &mut Ui, pal: &Palette, req: &mut Vec<Request>) {
        let st = self.compute_stats();
        let mut acts = Vec::new();
        ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
        // largeur visible, prise avant la barre de filtres : un sous-titre trop long élargit la
        // page, et la dernière tuile sortait alors de la fenêtre
        let visible = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        // barre de filtres, fixe en haut
        self.filter_bar(ui, pal, st.as_ref());
        match &st {
            None => widgets::status_line(ui, pal, Icon::Warn, pal.warn, t!("Dates illisibles : écris-les en JJ/MM/AAAA, la première avant la seconde.")),
            Some(st) => {
                // onglets tout en bas de la fenêtre, façon feuilles d'un classeur Excel
                // tuiles et onglets restent en place ; seul le contenu de la feuille défile
                let mut full = ui.available_rect_before_wrap();
                full.max.x = full.max.x.min(visible.right());
                let bar = egui::Rect::from_min_max(pos2(full.left(), full.bottom() - SHEET_H), full.max);
                let body = egui::Rect::from_min_max(full.min, pos2(full.right(), bar.top() - 6.0));
                ui.allocate_rect(full, Sense::hover());
                let labels = [
                    t!("Activité").to_owned(),
                    t!("Outils").to_owned(),
                    if st.breaks > 0 { tf!("Casses ({})", st.breaks) } else { t!("Casses").to_owned() },
                ];
                let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
                if let Some(t) = sheet_tabs(&mut bui, pal, &labels, self.stats.tab) {
                    self.stats.tab = t;
                }
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(body));
                cui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                let w = body.width();
                self.tiles(&mut cui, pal, st, w, &mut acts);
                egui::ScrollArea::both().id_salt("outils-stats").auto_shrink([false, false]).show(&mut cui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                    let w = ui.available_width();
                    let gap = 14.0;
                    let two = w >= 980.0;
                    let (lw, rw) = if two { let l = ((w - gap) * 0.62).floor(); (l, w - gap - l) } else { (w, w) };
                    let wd = (lw, rw, two);
                    match self.stats.tab {
                        0 => pair(ui, pal, wd, &mut acts, |ui, _| month_chart(ui, pal, st), |ui, acts| alerts_ui(ui, pal, &st.alerts, acts)),
                        1 => pair(ui, pal, wd, &mut acts, |ui, _| tools_ui(ui, pal, st), |ui, acts| life_ui(ui, pal, st, acts)),
                        _ => pair(ui, pal, wd, &mut acts, |ui, _| causes_ui(ui, pal, st), |ui, _| breaks_tools_ui(ui, pal, st)),
                    }
                });
            }
        }
        for a in acts {
            match a {
                Act::Go(Go::Achats) => self.page = Page::Achats,
                Act::Go(Go::Tool(n)) => {
                    self.sel = Some(n);
                    self.page = Page::Outils;
                }
                Act::Life(n, min) => {
                    if let Some(mut it) = self.items.iter().find(|i| i.number == n).cloned() {
                        it.life_min = min.round();
                        self.apply(req, tf!("T{n} : durée de vie estimée portée à {}", hours(it.life_min)), |db| db.update_stock_item(&it));
                    }
                }
                Act::EditBudget => self.stats.budget_txt = Some(st.as_ref().and_then(|s| s.budget).map_or_else(String::new, mm)),
                Act::Budget(v) => {
                    self.stats.budget_txt = None;
                    if let Some(s) = &st {
                        let ys = s.year_start.clone();
                        let label = s.year_label.clone();
                        let msg = v.map_or_else(|| tf!("Budget {label} effacé"), |b| tf!("Budget {label} : {}", euros(b)));
                        self.apply(req, msg, |db| db.set_budget(&ys, v));
                    }
                }
            }
        }
    }

    fn filter_bar(&self, ui: &mut Ui, pal: &Palette, st: Option<&Stats>) {
        egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0, pal.card_line)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(12), theme::alpha(pal.orange, 0.16));
                crate::icons::paint(ui.painter(), r.shrink(11.0), Icon::Journal, pal.orange);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(t!("Statistiques de l'atelier")).font(theme::bold(22.0)).color(pal.text));
                    let mut sub = st.map_or_else(String::new, |s| if s.has_prev { tf!("{} · comparé à la même période un an plus tôt", s.title) } else { s.title.clone() });
                    if let Some(m) = &self.stats.machine {
                        sub.push_str(&tf!(" · temps de coupe de {m}"));
                    }
                    ui.add(egui::Label::new(RichText::new(&sub).size(13.0).color(pal.weak)).truncate()).on_hover_text(&sub);
                });
            });
            // période, machine et bilan sont dans le ruban, pas ici
        });
    }

    fn tiles(&mut self, ui: &mut Ui, pal: &Palette, st: &Stats, w: f32, acts: &mut Vec<Act>) {
        let gap = 14.0;
        let cols = (((w + gap) / (200.0 + gap)).floor() as usize).clamp(1, 5);
        let tw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let year = self.stats.period == Period::Annee;
        let ok = pal.ok;
        let up_down = |d: f64, good_when_up: bool| if d.abs() < 1e-9 { pal.weak } else if (d > 0.0) == good_when_up { ok } else { pal.bad };
        // temps de coupe
        let cut_delta = if !st.has_prev {
            (String::new(), pal.weak)
        } else if st.prev_cut > 0.0 {
            let p = (st.cut - st.prev_cut) / st.prev_cut * 100.0;
            (tf!("{} {:.0} % sur un an", if p >= 0.0 { "+" } else { "-" }, p.abs()), if p >= 0.0 { ok } else { pal.weak })
        } else {
            (t!("rien de noté un an plus tôt").to_owned(), pal.weak)
        };
        let cut_bar = if st.prev_cut > 0.0 { st.cut / st.prev_cut.max(st.cut) } else if st.cut > 0.0 { 1.0 } else { 0.0 };
        // casses et achats ne sont pas notés par machine : les rapporter aux heures de coupe n'a de
        // sens que pour tout l'atelier
        let tout = self.stats.machine.is_none();
        // casses
        let d = f64::from(st.breaks) - f64::from(st.prev_breaks);
        let brk_delta = if !st.has_prev {
            String::new()
        } else if d == 0.0 {
            t!("autant qu'un an plus tôt").to_owned()
        } else {
            tf!("{} {} sur un an", if d > 0.0 { "+" } else { "-" }, d.abs())
        };
        let brk_note = if tout && st.breaks > 0 && st.cut > 0.0 { tf!("1 tous les {}", short_h(st.cut / f64::from(st.breaks))) } else if tout { String::new() } else { t!("toutes machines").to_owned() };
        let brk_bar = f64::from(st.breaks) / f64::from(st.breaks.max(st.prev_breaks).max(1));
        // dépense
        let (spend_delta, spend_col, spend_bar) = match (year, st.budget) {
            (true, Some(b)) => {
                let p = st.spend / b;
                (tf!("{:.0} % du budget", p * 100.0), if p > 1.0 { pal.bad } else if p > 0.9 { pal.warn } else { pal.text }, p)
            }
            _ if st.has_prev && st.prev_spend > 0.0 => {
                let d = st.spend - st.prev_spend;
                (tf!("{} {} sur un an", if d >= 0.0 { "+" } else { "-" }, euros(d.abs())), up_down(d, false), st.spend / st.prev_spend.max(st.spend))
            }
            _ => (String::new(), pal.weak, 0.0),
        };
        // coût par heure de coupe
        let cost = (tout && st.cut > 0.0).then(|| st.spend / (st.cut / 60.0));
        let prev_cost = (tout && st.prev_cut > 0.0).then(|| st.prev_spend / (st.prev_cut / 60.0));
        let (cost_delta, cost_col) = match (cost, prev_cost) {
            (Some(c), Some(p)) => {
                let d = c - p;
                (tf!("{} {} sur un an", if d >= 0.0 { "+" } else { "-" }, euros(d.abs())), up_down(d, false))
            }
            _ => (String::new(), pal.weak),
        };
        let cost_bar = match (cost, prev_cost) {
            (Some(c), Some(p)) if c.max(p) > 0.0 => c / c.max(p),
            _ => 0.0,
        };
        // stock
        let live = self.items.iter().filter(|i| !i.end_of_stock).count().max(1);
        let below = st.below.len();
        let (stock_delta, stock_col) = if below == 0 { (t!("tout est au-dessus des seuils").to_owned(), ok) } else { (tf!("{} sous le seuil", pl!(below as u64, "{n} outil", "{n} outils")), pal.warn) };
        let tiles: [(&str, String, f64, Color32, String, Color32, String); 5] = [
            (t!("Temps de coupe"), hours(st.cut), cut_bar, pal.orange, cut_delta.0, cut_delta.1, if st.has_prev { t!("à date égale").to_owned() } else { String::new() }),
            (t!("Casses"), st.breaks.to_string(), brk_bar, pal.bad, brk_delta, up_down(d, false), brk_note),
            (t!("Dépense en outils"), euros(st.spend), spend_bar, pal.orange, spend_delta, spend_col, String::new()),
            (t!("Coût par heure de coupe"), cost.map_or_else(|| "-".to_owned(), euros), cost_bar, pal.orange, cost_delta, cost_col, if tout { t!("achats / heures") } else { t!("seulement pour toutes les machines") }.to_owned()),
            (t!("Valeur du stock neuf"), euros(st.stock_value), 1.0 - below as f64 / live as f64, pal.ok, stock_delta, stock_col, pl!(st.new_count, "{n} fraise neuve", "{n} fraises neuves")),
        ];
        let mut i = 0;
        for row in tiles.chunks(cols) {
            // chaque tuile a sa place exacte dans la rangée : un contenu trop large ne pousse pas
            // les suivantes hors de la page
            let origine = ui.cursor().min;
            let mut haut = 0.0_f32;
            for (k, (label, value, bar, bar_col, delta, delta_col, note)) in row.iter().enumerate() {
                let place = egui::Rect::from_min_size(pos2(origine.x + k as f32 * (tw + gap), origine.y), vec2(tw, ui.available_height()));
                let mut t = ui.new_child(egui::UiBuilder::new().id_salt(("stats-tuile", i)).max_rect(place));
                t.set_clip_rect(place.expand(1.0).intersect(ui.clip_rect()));
                tile_frame(&mut t, pal, tw, |ui| {
                    ui.add(egui::Label::new(RichText::new(*label).size(13.0).color(pal.weak)).truncate());
                    ui.add(egui::Label::new(RichText::new(value).font(theme::bold(28.0)).color(pal.text)).truncate());
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(3), pal.line2);
                    let mut f = r;
                    f.set_width(r.width() * (*bar).clamp(0.0, 1.0) as f32);
                    ui.painter().rect_filled(f, CornerRadius::same(3), *bar_col);
                    // la note passe à la ligne plutôt que de faire déborder la tuile
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new(delta).size(12.5).strong().color(*delta_col));
                        if i == 2 {
                            // budget de l'année, modifiable
                            if let Some(t) = &mut self.stats.budget_txt {
                                let r = ui.add(egui::TextEdit::singleline(t).hint_text(tf!("budget {}", monnaie::symbole())).desired_width(64.0));
                                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if ui.small_button("OK").clicked() || enter {
                                    acts.push(Act::Budget(monnaie::lire(t)));
                                }
                            } else {
                                let txt = st.budget.map_or_else(|| tf!("budget {} : à fixer", st.year_label), |b| tf!("budget {}", euros(b)));
                                if ui.link(RichText::new(txt).size(12.5)).on_hover_text(t!("Budget en outils de l'année scolaire")).clicked() {
                                    acts.push(Act::EditBudget);
                                }
                            }
                        } else if !note.is_empty() {
                            ui.label(RichText::new(note).size(12.5).color(pal.weak));
                        }
                    });
                });
                haut = haut.max(t.min_rect().height());
                i += 1;
            }
            ui.allocate_exact_size(vec2(w, haut), Sense::hover());
        }
    }

    /// Bilan de la période : un CSV et une page HTML à imprimer (ou enregistrer en PDF).
    pub(super) fn export_report(&mut self, req: &mut Vec<Request>) {
        let Some(st) = self.compute_stats() else { return };
        let default = format!("bilan-outils-{}.html", st.year_label);
        let Some(path) = rfd::FileDialog::new().add_filter(t!("Page à imprimer"), &["html"]).set_file_name(default).save_file() else { return };
        let csv_path = path.with_extension("csv");
        let res = std::fs::write(&path, report_html(&st)).and_then(|()| std::fs::write(&csv_path, report_csv(&st)));
        match res {
            Ok(()) => {
                let url = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
                self.open_url = Some(url);
                req.push(Request::Status(tf!("Bilan enregistré : {} et {}", path.display(), csv_path.display())));
            }
            Err(e) => req.push(Request::Status(tf!("Bilan non enregistré : {e}"))),
        }
    }
}

// ---- éléments de la page ----

fn panel<R>(ui: &mut Ui, pal: &Palette, w: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.card_line))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width((w - 38.0).max(80.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                add(ui)
            })
            .inner
        })
        .inner
}

fn tile_frame(ui: &mut Ui, pal: &Palette, w: f32, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.card_line))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width((w - 38.0).max(80.0));
            ui.set_max_width((w - 38.0).max(80.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                add(ui);
            });
        });
}

fn head(ui: &mut Ui, pal: &Palette, title: &str, sub: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(title).font(theme::bold(16.0)).color(pal.text));
        ui.label(RichText::new(sub).size(12.5).color(pal.weak));
    });
}

/// Deux blocs côte à côte (`widths` : gauche, droite, côte à côte ou l'un sous l'autre).
fn pair(ui: &mut Ui, pal: &Palette, widths: (f32, f32, bool), acts: &mut Vec<Act>, left: impl FnOnce(&mut Ui, &mut Vec<Act>), right: impl FnOnce(&mut Ui, &mut Vec<Act>)) {
    let (lw, rw, two) = widths;
    if two {
        ui.horizontal_top(|ui| {
            panel(ui, pal, lw, |ui| left(ui, acts));
            panel(ui, pal, rw, |ui| right(ui, acts));
        });
    } else {
        panel(ui, pal, lw, |ui| left(ui, acts));
        panel(ui, pal, rw, |ui| right(ui, acts));
    }
}

/// Hauteur de la barre des onglets du bas.
const SHEET_H: f32 = 32.0;

/// Onglets du bas, façon feuilles d'un classeur Excel : l'onglet actif fait corps avec la
/// page (fond de carte, filet orange dessous), les autres restent en retrait. Renvoie
/// l'onglet cliqué.
fn sheet_tabs(ui: &mut Ui, pal: &Palette, labels: &[String], sel: usize) -> Option<usize> {
    let mut out = None;
    let row = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(row, CornerRadius::ZERO, pal.bar);
    p.hline(row.x_range(), row.top() + 0.5, Stroke::new(1.0, pal.line2));
    let mut x = row.left() + 10.0;
    for (i, t) in labels.iter().enumerate() {
        let on = i == sel;
        let font = if on { theme::bold(13.5) } else { theme::regular(13.5) };
        let tw = p.layout_no_wrap(t.clone(), font.clone(), pal.text).size().x;
        let r = egui::Rect::from_min_size(pos2(x, row.top()), vec2(tw + 30.0, row.height() - 3.0));
        let resp = ui.interact(r, ui.scope_id().with(("stats-feuille", i)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, t));
        let rounded = CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 };
        if on {
            p.rect_filled(r, rounded, pal.card);
            p.rect_stroke(r, rounded, Stroke::new(1.0, pal.line2), egui::StrokeKind::Inside);
            // l'onglet actif efface le filet du haut : il prolonge la page
            p.hline(r.shrink2(vec2(1.0, 0.0)).x_range(), row.top() + 0.5, Stroke::new(1.5, pal.card));
            p.rect_filled(egui::Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 3.0), pos2(r.right() - 6.0, r.bottom() - 1.0)), CornerRadius::same(1), pal.orange);
        } else if resp.hovered() {
            p.rect_filled(r.shrink2(vec2(1.0, 2.0)), rounded, pal.hover);
        }
        p.text(r.center(), Align2::CENTER_CENTER, t, font, if on { pal.text } else { pal.weak });
        if !on && i + 1 != sel && i + 1 < labels.len() {
            p.vline(r.right() + 2.0, r.y_range().shrink(7.0), Stroke::new(1.0, pal.line2));
        }
        if resp.clicked() {
            out = Some(i);
        }
        x = r.right() + 4.0;
    }
    out
}

fn legend(ui: &mut Ui, pal: &Palette, c: Color32, t: &str, dot: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    if dot {
        ui.painter().circle_filled(r.center(), 4.0, c);
    } else {
        ui.painter().rect_filled(r, CornerRadius::same(3), c);
    }
    ui.label(RichText::new(t).size(12.5).color(pal.weak));
}

fn month_chart(ui: &mut Ui, pal: &Palette, st: &Stats) {
    let best = st.months.iter().filter(|m| m.cur.unwrap_or(0.0) > 0.0).max_by(|a, b| a.cur.unwrap_or(0.0).total_cmp(&b.cur.unwrap_or(0.0)));
    let (title, sub) = match best {
        Some(m) => (
            tf!("{}, mois le plus chargé : {} de coupe et {}", t!(MONTHS_LONG[month_index(&m.ym)]), short_h(m.cur.unwrap_or(0.0)), pl!(m.breaks, "{n} casse", "{n} casses")),
            if st.has_prev { t!("Heures de coupe par mois, cette période et un an plus tôt ; points rouges : casses") } else { t!("Heures de coupe par mois ; points rouges : casses") },
        ),
        None => (t!("Aucun temps de coupe noté sur la période").to_owned(), t!("Le temps se note tout seul à la fin de chaque programme envoyé depuis l'atelier Machines.")),
    };
    head(ui, pal, &title, sub);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        legend(ui, pal, pal.orange, t!("période"), false);
        if st.has_prev {
            ui.add_space(8.0);
            legend(ui, pal, prev_color(pal), t!("un an plus tôt"), false);
        }
        ui.add_space(8.0);
        legend(ui, pal, pal.bad, t!("casse"), true);
    });
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 240.0), Sense::hover());
    let n = st.months.len().max(1);
    let col = rect.width() / n as f32;
    let top = rect.top() + 18.0;
    let base = rect.bottom() - 34.0;
    let max = st.months.iter().map(|m| m.cur.unwrap_or(0.0).max(m.prev)).fold(1.0_f64, f64::max);
    let bw = (col * 0.3).clamp(3.0, 22.0);
    let p = ui.painter();
    let hover = resp.hover_pos().filter(|h| rect.contains(*h)).map(|h| (((h.x - rect.left()) / col) as usize).min(n - 1));
    for (i, m) in st.months.iter().enumerate() {
        let cx = rect.left() + col * (i as f32 + 0.5);
        if hover == Some(i) {
            p.rect_filled(egui::Rect::from_min_max(pos2(cx - col / 2.0 + 1.0, rect.top()), pos2(cx + col / 2.0 - 1.0, base)), CornerRadius::same(6), pal.hover);
        }
        let h = |v: f64| ((v / max) as f32 * (base - top)).max(0.0);
        if st.has_prev && m.prev > 0.0 {
            let r = egui::Rect::from_min_max(pos2(cx - bw - 1.5, base - h(m.prev)), pos2(cx - 1.5, base));
            p.rect_filled(r, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, prev_color(pal));
        }
        if let Some(v) = m.cur.filter(|v| *v > 0.0) {
            let x0 = if st.has_prev { cx + 1.5 } else { cx - bw / 2.0 };
            let r = egui::Rect::from_min_max(pos2(x0, base - h(v)), pos2(x0 + bw, base));
            p.rect_filled(r, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, if m.current { theme::alpha(pal.orange, 0.65) } else { pal.orange });
            if col >= 34.0 {
                p.text(pos2(r.center().x, r.top() - 3.0), Align2::CENTER_BOTTOM, short_h(v), theme::regular(11.0), pal.text);
            }
        }
        if m.breaks > 0 {
            let k = m.breaks.min(4);
            let x0 = cx - (k as f32 - 1.0) * 4.5;
            for j in 0..k {
                p.circle_filled(pos2(x0 + j as f32 * 9.0, base + 9.0), 3.5, pal.bad);
            }
            if m.breaks > 4 {
                p.text(pos2(x0 + k as f32 * 9.0, base + 9.0), Align2::LEFT_CENTER, format!("+{}", m.breaks - 4), theme::regular(10.5), pal.bad);
            }
        }
        let label = t!(MONTHS[month_index(&m.ym)]);
        if col >= 30.0 || i % 2 == 0 {
            p.text(pos2(cx, base + 24.0), Align2::CENTER_CENTER, label, theme::regular(11.5), pal.weak);
        }
    }
    p.hline(rect.x_range(), base, Stroke::new(1.0, pal.line2));
    if let Some(i) = hover
        && let Some(m) = st.months.get(i)
    {
        let year = m.ym.get(0..4).unwrap_or("");
        let mut t = format!("{} {year}\n{}", t!(MONTHS_LONG[month_index(&m.ym)]), m.cur.map_or_else(|| t!("à venir").to_owned(), |v| tf!("{} de coupe", hours(v))));
        if st.has_prev {
            t.push_str(&tf!("\nun an plus tôt : {}", hours(m.prev)));
        }
        t.push_str(&format!("\n{}", pl!(m.breaks, "{n} casse", "{n} casses")));
        if m.current {
            t.push_str(t!("\nmois en cours"));
        }
        resp.on_hover_text_at_pointer(t);
    }
}

fn prev_color(pal: &Palette) -> Color32 {
    theme::mix(pal.line2, pal.weak, 0.35)
}

fn alerts_ui(ui: &mut Ui, pal: &Palette, alerts: &[Alert], acts: &mut Vec<Act>) {
    ui.label(RichText::new(t!("À surveiller")).font(theme::bold(16.0)).color(pal.text));
    if alerts.is_empty() {
        widgets::status_line(ui, pal, Icon::Ok, pal.ok, t!("Rien à signaler : usure, seuils et commandes sont en ordre."));
    }
    for a in alerts {
        egui::Frame::new().fill(pal.panel).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let c = match a.level {
                    Level::Bad => pal.bad,
                    Level::Warn => pal.warn,
                    Level::Info => pal.blue,
                };
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                ui.painter().circle_filled(pos2(r.center().x, r.top() + 9.0), 5.0, c);
                let bw = ui.painter().layout_no_wrap(a.action.to_owned(), theme::bold(14.0), pal.text).size().x + 28.0;
                let tw = (ui.available_width() - bw - 10.0).max(60.0);
                ui.vertical(|ui| {
                    ui.set_width(tw);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&a.title).strong().color(pal.text));
                    ui.label(RichText::new(&a.text).size(12.5).color(pal.weak));
                });
                if widgets::button(ui, pal, None, a.action, Kind::Plain, true).clicked() {
                    acts.push(Act::Go(a.go));
                }
            });
        });
    }
}

/// Ligne « T2 | nom + barre | valeur ».
fn bar_row(ui: &mut Ui, pal: &Palette, left: &str, name: &str, right: &str, frac: f64, color: Color32) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let p = ui.painter();
    p.text(pos2(r.left(), r.top() + 9.0), Align2::LEFT_CENTER, left, theme::bold(12.5), pal.weak);
    let x = r.left() + 40.0;
    let rw = 70.0;
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), theme::regular(13.0), pal.text);
    job.wrap.max_width = (r.right() - rw - x).max(20.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    p.galley(pos2(x, r.top()), p.layout_job(job), pal.text);
    let track = egui::Rect::from_min_max(pos2(x, r.top() + 21.0), pos2(r.right() - rw, r.top() + 29.0));
    p.rect_filled(track, CornerRadius::same(4), pal.line2);
    let mut f = track;
    f.set_width(track.width() * frac.clamp(0.0, 1.0) as f32);
    if f.width() > 0.5 {
        p.rect_filled(f, CornerRadius::same(4), color);
    }
    p.text(pos2(r.right(), r.top() + 16.0), Align2::RIGHT_CENTER, right, theme::bold(13.0), pal.text);
    resp.on_hover_text(name);
}

fn tools_ui(ui: &mut Ui, pal: &Palette, st: &Stats) {
    let total: f64 = st.by_tool.iter().map(|t| t.2).sum();
    let title = match st.by_tool.first() {
        Some((n, _, m, _)) if total > 0.0 => tf!("{} fait {:.0} % de la coupe", if *n == 0 { t!("L'outil non indiqué").to_owned() } else { format!("T{n}") }, m / total * 100.0),
        _ => t!("Coupe par outil").to_owned(),
    };
    head(ui, pal, &title, t!("Heures de coupe par outil sur la période, couleur selon l'usure de l'exemplaire en service"));
    if st.by_tool.is_empty() {
        ui.label(RichText::new(t!("Pas encore de temps de coupe sur la période.")).color(pal.weak));
    }
    let max = st.by_tool.first().map_or(1.0, |t| t.2.max(1.0));
    for (n, name, m, wear) in st.by_tool.iter().take(8) {
        let left = if *n == 0 { "?".to_owned() } else { format!("T{n}") };
        let c = if *n == 0 { pal.weak } else if *wear >= 0.6 { wear_color(pal, *wear) } else { pal.orange };
        bar_row(ui, pal, &left, name, &hours(*m), m / max, c);
    }
}

fn causes_ui(ui: &mut Ui, pal: &Palette, st: &Stats) {
    let n: u32 = st.causes.iter().map(|c| c.count).sum();
    let title = st.causes.first().map_or_else(|| t!("Aucune casse sur la période").to_owned(), |c| tf!("Casses : {} d'abord", t!(&c.cause).to_lowercase()));
    let sub = if n == 0 { t!("La cause se choisit dans la fenêtre Casse.").to_owned() } else { tf!("{} classées par cause, choisie à la saisie", pl!(n, "{n} casse", "{n} casses")) };
    head(ui, pal, &title, &sub);
    let max = st.causes.first().map_or(1, |c| c.count.max(1));
    for c in &st.causes {
        let tools: Vec<String> = c.tools.iter().map(|t| format!("T{t}")).collect();
        bar_row(ui, pal, &c.count.to_string(), &format!("{}  ·  {}", t!(&c.cause), tools.join(", ")), "", f64::from(c.count) / f64::from(max), pal.bad);
    }
    let tip = match st.causes.first().map(|c| c.cause.as_str()) {
        Some("Plongée trop rapide") => Some(t!("Piste : baisser la vitesse de plongée par défaut des petites fraises.")),
        Some("Avance trop forte") => Some(t!("Piste : réduire l'avance des fraises de moins de 2 mm et des passes de finition.")),
        Some("Pince mal serrée") => Some(t!("Piste : rappeler le serrage de la pince, clé et contre-clé, avant chaque usinage.")),
        Some("Collision avec une bride") => Some(t!("Piste : vérifier la place des brides dans la simulation avant l'envoi.")),
        Some("Matière inadaptée") => Some(t!("Piste : contrôler la matière choisie dans le projet avant l'envoi.")),
        _ => None,
    };
    if let Some(t) = tip {
        egui::Frame::new().fill(theme::alpha(pal.orange, 0.12)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t).size(12.5).color(pal.text));
        });
    }
}

fn breaks_tools_ui(ui: &mut Ui, pal: &Palette, st: &Stats) {
    let title = match st.breaks_by_tool.first() {
        Some((n, _, c)) if *c > 1 => tf!("T{n} casse le plus : {}", pl!(*c, "{n} fois", "{n} fois")),
        Some(_) => t!("Casses par outil").to_owned(),
        None => t!("Aucune casse sur la période").to_owned(),
    };
    head(ui, pal, &title, t!("Nombre de casses par outil sur la période"));
    let max = st.breaks_by_tool.first().map_or(1, |b| b.2.max(1));
    for (n, name, c) in st.breaks_by_tool.iter().take(10) {
        bar_row(ui, pal, &format!("T{n}"), name, &c.to_string(), f64::from(*c) / f64::from(max), pal.bad);
    }
}

fn life_ui(ui: &mut Ui, pal: &Palette, st: &Stats, acts: &mut Vec<Act>) {
    head(ui, pal, t!("Durée de vie réelle et coût"), t!("Coupe moyenne avant casse ou usure, depuis le début, comparée à l'estimation de la fiche"));
    if st.life.is_empty() {
        ui.label(RichText::new(t!("Aucun outil au magasin.")).color(pal.weak));
        return;
    }
    egui::Grid::new("stats-vie").num_columns(5).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
        for h in [t!("Outil"), t!("Estimée"), t!("Réelle"), &format!("{} / h", monnaie::symbole()), ""] {
            ui.label(RichText::new(h).size(12.0).color(pal.weak));
        }
        ui.end_row();
        for r in &st.life {
            ui.add(egui::Label::new(format!("T{} {}", r.number, r.name)).truncate()).on_hover_text(&r.name);
            ui.label(RichText::new(hours(r.est)).color(pal.weak));
            let short = r.real.as_ref().is_some_and(|l| l.avg_min < r.est * 0.75);
            match &r.real {
                Some(l) => {
                    ui.label(RichText::new(hours(l.avg_min)).strong().color(if short { pal.bad } else { pal.ok })).on_hover_text(tf!("moyenne de {}", pl!(l.samples, "{n} exemplaire", "{n} exemplaires")));
                }
                None => {
                    ui.label(RichText::new("-").color(pal.weak));
                }
            }
            let life = r.real.as_ref().map_or(r.est, |l| l.avg_min);
            ui.label(if r.price > 0.0 && life > 0.0 { euros(r.price / (life / 60.0)) } else { "-".to_owned() });
            if short && let Some(l) = &r.real {
                if ui.small_button(tc!("durée de vie", "Ajuster")).on_hover_text(t!("Prendre la durée réelle comme estimation dans la fiche")).clicked() {
                    acts.push(Act::Life(r.number, l.avg_min));
                }
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
    ui.label(RichText::new(t!("Une durée réelle en rouge (moins des trois quarts de l'estimation) peut remplacer l'estimation de la fiche.")).size(12.0).color(pal.weak));
}

// ---- bilan ----

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() }
}

fn report_csv(st: &Stats) -> String {
    let mut o = String::from("\u{feff}");
    let mut row = |cells: &[&str]| {
        o.push_str(&cells.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(";"));
        o.push_str("\r\n");
    };
    row(&[t!("Bilan de l'atelier Outils"), &st.title]);
    row(&[]);
    row(&[t!("Indicateur"), t!("Valeur")]);
    row(&[t!("Temps de coupe (h)"), &mm(st.cut / 60.0)]);
    row(&[t!("Casses"), &st.breaks.to_string()]);
    row(&[&tf!("Dépense en outils ({})", monnaie::symbole()), &mm(st.spend)]);
    if let Some(b) = st.budget {
        row(&[&tf!("Budget {} ({})", st.year_label, monnaie::symbole()), &mm(b)]);
    }
    row(&[&tf!("Valeur du stock neuf ({})", monnaie::symbole()), &mm(st.stock_value)]);
    row(&[]);
    row(&[t!("Mois"), t!("Coupe (h)"), t!("Un an plus tôt (h)"), t!("Casses")]);
    for m in &st.months {
        row(&[&m.ym, &m.cur.map_or_else(String::new, |v| mm((v / 60.0 * 100.0).round() / 100.0)), &mm((m.prev / 60.0 * 100.0).round() / 100.0), &m.breaks.to_string()]);
    }
    row(&[]);
    row(&[t!("Outil"), t!("Nom"), t!("Coupe (h)")]);
    for (n, name, m, _) in &st.by_tool {
        row(&[&format!("T{n}"), name, &mm((m / 60.0 * 100.0).round() / 100.0)]);
    }
    row(&[]);
    row(&[t!("Cause de casse"), t!("Nombre"), t!("Outils")]);
    for c in &st.causes {
        row(&[t!(&c.cause), &c.count.to_string(), &c.tools.iter().map(|t| format!("T{t}")).collect::<Vec<_>>().join(" ")]);
    }
    row(&[]);
    row(&[t!("Outil"), t!("Nom"), t!("Vie estimée (h)"), t!("Vie réelle (h)"), t!("Exemplaires")]);
    for r in &st.life {
        let (real, n) = r.real.as_ref().map_or((String::new(), String::new()), |l| (mm((l.avg_min / 60.0 * 100.0).round() / 100.0), l.samples.to_string()));
        row(&[&format!("T{}", r.number), &r.name, &mm((r.est / 60.0 * 100.0).round() / 100.0), &real, &n]);
    }
    o
}

fn report_html(st: &Stats) -> String {
    let mut rows = String::new();
    let table = |head: &[&str], body: Vec<Vec<String>>| -> String {
        let h: String = head.iter().map(|c| format!("<th>{}</th>", esc(c))).collect();
        let b: String = body.iter().map(|r| format!("<tr>{}</tr>", r.iter().map(|c| format!("<td>{}</td>", esc(c))).collect::<String>())).collect();
        format!("<table><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table>")
    };
    let mut kpi = vec![
        vec![t!("Temps de coupe").to_owned(), hours(st.cut)],
        vec![t!("Casses").to_owned(), st.breaks.to_string()],
        vec![t!("Dépense en outils").to_owned(), euros(st.spend)],
        vec![t!("Valeur du stock neuf").to_owned(), euros(st.stock_value)],
    ];
    if let Some(b) = st.budget {
        kpi.insert(3, vec![tf!("Budget {}", st.year_label), euros(b)]);
    }
    rows.push_str(&format!("<h2>{}</h2>{}", t!("Chiffres clés"), table(&[t!("Indicateur"), t!("Valeur")], kpi)));
    rows.push_str(&format!(
        "<h2>{}</h2>{}",
        t!("Par mois"),
        table(&[t!("Mois"), tc!("durée", "Coupe"), t!("Un an plus tôt"), t!("Casses")], st.months.iter().map(|m| vec![format!("{} {}", t!(MONTHS[month_index(&m.ym)]), m.ym.get(0..4).unwrap_or("")), m.cur.map_or_else(|| "-".to_owned(), hours), hours(m.prev), m.breaks.to_string()]).collect())
    ));
    rows.push_str(&format!("<h2>{}</h2>{}", t!("Coupe par outil"), table(&[t!("Outil"), t!("Nom"), tc!("durée", "Coupe")], st.by_tool.iter().map(|(n, name, m, _)| vec![format!("T{n}"), name.clone(), hours(*m)]).collect())));
    rows.push_str(&format!(
        "<h2>{}</h2>{}",
        t!("Casses par cause"),
        table(&[t!("Cause"), t!("Nombre"), t!("Outils")], st.causes.iter().map(|c| vec![t!(&c.cause).to_owned(), c.count.to_string(), c.tools.iter().map(|t| format!("T{t}")).collect::<Vec<_>>().join(", ")]).collect())
    ));
    rows.push_str(&format!(
        "<h2>{}</h2>{}",
        t!("Durée de vie"),
        table(&[t!("Outil"), t!("Estimée"), t!("Réelle"), t!("Exemplaires")], st.life.iter().map(|r| vec![format!("T{} {}", r.number, r.name), hours(r.est), r.real.as_ref().map_or_else(|| "-".to_owned(), |l| hours(l.avg_min)), r.real.as_ref().map_or_else(String::new, |l| l.samples.to_string())]).collect())
    ));
    let titre = t!("Bilan de l'atelier Outils");
    format!(
        "<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{titre}</title><style>\
body{{font:14px/1.45 'Segoe UI',Arial,sans-serif;color:#15171a;margin:32px auto;max-width:860px;padding:0 16px}}\
h1{{font-size:26px;margin:0}}h2{{font-size:17px;margin:28px 0 8px;color:#c85d10}}p.sub{{color:#555;margin:4px 0 0}}\
table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;padding:6px 8px;border-bottom:1px solid #ddd}}th{{color:#555;font-weight:600}}\
@media print{{body{{margin:0}}h2{{break-after:avoid}}}}</style></head><body>\
<h1>{titre}</h1><p class=\"sub\">{}</p>{rows}<p class=\"sub\" style=\"margin-top:28px\">MakerCraft · {}</p></body></html>",
        makercraft_langue::code(),
        esc(&st.title),
        t!("imprimer ou enregistrer en PDF avec Ctrl+P.")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(add_days("2026-12-06", -29), "2026-11-07");
        assert_eq!(add_days("2027-03-01", -1), "2027-02-28");
        assert_eq!(add_days("2028-03-01", -1), "2028-02-29");
        assert_eq!(year_before("2028-02-29"), "2027-02-28");
        assert_eq!(parse_fr("05/12/2026").as_deref(), Some("2026-12-05"));
        assert_eq!(parse_fr("5/13/2026"), None);
        assert_eq!(months_between("2026-09-01", "2027-08-31").len(), 12);
        assert_eq!(months_between("2026-11-20", "2026-12-06"), vec!["2026-11".to_owned(), "2026-12".to_owned()]);
        assert_eq!(month_index("2026-09"), 8);
    }

    #[test]
    fn small_formats() {
        assert_eq!(short_h(40.0), "40 min");
        assert_eq!(short_h(312.0), "5,2 h");
        assert_eq!(euros(6.6), "6,60 €");
        assert_eq!(euros(186.0), "186 €");
        assert_eq!(csv_field("a;b"), "\"a;b\"");
        assert_eq!(pl!(2u32, "{n} casse", "{n} casses"), "2 casses");
    }
}
