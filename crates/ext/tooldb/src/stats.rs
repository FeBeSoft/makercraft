//! Statistiques du magasin : journal de coupe daté (par outil et par machine), casses par
//! cause, durée de vie réelle des exemplaires et budget annuel.
//!
//! Le journal de coupe est rempli par l'atelier Machines à la fin de chaque programme. Les
//! dates sont au format AAAA-MM-JJ, les bornes des requêtes sont incluses.

use makercraft_langue::n;
use rusqlite::{OptionalExtension, params};

use crate::{Result, ToolDb};

/// Causes de casse proposées dans la fenêtre Casse, dans l'ordre de la liste.
pub const BREAK_CAUSES: [&str; 6] =
    [n!("Plongée trop rapide"), n!("Avance trop forte"), n!("Pince mal serrée"), n!("Collision avec une bride"), n!("Matière inadaptée"), n!("Autre")];

/// Libellé d'une casse sans cause choisie (anciens mouvements).
pub const NO_CAUSE: &str = n!("Non précisée");

/// Temps de coupe d'un outil pendant un programme.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutEntry {
    pub date: String,
    /// Nom de la machine (profil choisi dans l'atelier Machines).
    pub machine: String,
    /// Numéro T de l'outil (0 : outil inconnu, le programme n'avait pas de T).
    pub number: u32,
    pub minutes: f64,
    /// Rotation (tr/min, 0 : inconnue) et matière (clé de la banque, vide : inconnue).
    pub rpm: f64,
    pub material: String,
}

/// Exposant de la loi de Taylor (T = C / Vc^k) pour les fraises en carbure.
pub const TAYLOR: f64 = 4.0;

/// Usure d'une minute de coupe à la vitesse `vc`, en minutes à la vitesse conseillée `vc_ref`
/// (t274). Sous la vitesse conseillée la loi promet une vie presque sans fin, ce que les ateliers
/// ne voient pas (frottement, casse) : le gain est borné à la moitié, et la perte à 8.
pub fn taylor_wear(vc: f64, vc_ref: f64) -> f64 {
    if !(vc > 0.0 && vc_ref > 0.0) {
        return 1.0;
    }
    (vc / vc_ref).powf(TAYLOR).clamp(0.5, 8.0)
}

/// Casses d'une cause sur une période.
#[derive(Debug, Clone, PartialEq)]
pub struct CauseCount {
    pub cause: String,
    pub count: u32,
    /// Outils concernés, par numéro croissant.
    pub tools: Vec<u32>,
}

/// Durée de vie réelle d'un outil : coupe moyenne des exemplaires cassés ou usés.
#[derive(Debug, Clone, PartialEq)]
pub struct RealLife {
    pub number: u32,
    pub avg_min: f64,
    /// Exemplaires pris en compte.
    pub samples: u32,
}

impl ToolDb {
    pub(crate) fn init_stats(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS perso.cut_log(
                 id INTEGER PRIMARY KEY, date TEXT NOT NULL, machine TEXT NOT NULL DEFAULT '',
                 number INTEGER NOT NULL DEFAULT 0, minutes REAL NOT NULL);
             CREATE TABLE IF NOT EXISTS perso.real_size(
                 number INTEGER PRIMARY KEY, diameter_mm REAL NOT NULL, date TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS perso.setting(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        Ok(())
    }

    /// Note un temps de coupe dans le journal. Si l'outil est au magasin, le temps s'ajoute
    /// aussi à son exemplaire en service (usure) ; renvoie vrai dans ce cas.
    pub fn log_cut(&self, e: &CutEntry) -> Result<bool> {
        if !(e.minutes > 0.0 && e.minutes.is_finite()) {
            return Ok(false);
        }
        self.conn
            .execute("INSERT INTO perso.cut_log(date,machine,number,minutes) VALUES(?1,?2,?3,?4)", params![e.date, e.machine, e.number, e.minutes])?;
        let known: bool =
            e.number > 0 && self.conn.query_row("SELECT EXISTS(SELECT 1 FROM perso.stock_item WHERE number=?1)", [e.number], |r| r.get(0))?;
        if known {
            self.add_cut_time(e.number, e.minutes, self.wear_rate(e)?)?;
        }
        Ok(known)
    }

    /// Vitesse d'usure de cette coupe (1 : celle de la vitesse conseillée).
    fn wear_rate(&self, e: &CutEntry) -> Result<f64> {
        let tool = self.tool(&self.stock_item(e.number)?.tool_id).ok();
        let (Some(t), Some((r, _))) = (tool, self.material_ref(&e.material)?) else { return Ok(1.0) };
        Ok(taylor_wear(std::f64::consts::PI * t.diameter_mm * e.rpm / 1000.0, r.vc_m_min))
    }

    /// Diamètre de coupe réel de l'exemplaire en service, déduit d'une pièce mesurée (t271).
    pub fn real_diameter(&self, number: u32) -> Result<Option<f64>> {
        Ok(self.conn.query_row("SELECT diameter_mm FROM perso.real_size WHERE number=?1", [number], |r| r.get(0)).optional()?)
    }

    /// Note (ou oublie, avec `None`) le diamètre réel ; un exemplaire neuf repart du nominal.
    pub fn set_real_diameter(&self, number: u32, mm: Option<f64>, date: &str) -> Result<()> {
        match mm.filter(|v| v.is_finite() && *v > 0.0) {
            Some(v) => self.conn.execute(
                "INSERT INTO perso.real_size(number,diameter_mm,date) VALUES(?1,?2,?3) ON CONFLICT(number) DO UPDATE SET diameter_mm=?2, date=?3",
                params![number, v, date],
            )?,
            None => self.conn.execute("DELETE FROM perso.real_size WHERE number=?1", [number])?,
        };
        Ok(())
    }

    /// Machines présentes dans le journal de coupe.
    pub fn cut_machines(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT DISTINCT machine FROM perso.cut_log WHERE machine<>'' ORDER BY machine")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Minutes de coupe par mois (AAAA-MM), éventuellement pour une seule machine.
    pub fn cut_by_month(&self, from: &str, to: &str, machine: Option<&str>) -> Result<Vec<(String, f64)>> {
        let mut st = self.conn.prepare(
            "SELECT substr(date,1,7), SUM(minutes) FROM perso.cut_log
              WHERE date>=?1 AND date<=?2 AND (?3 IS NULL OR machine=?3) GROUP BY 1 ORDER BY 1",
        )?;
        let rows = st.query_map(params![from, to, machine], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Minutes de coupe par outil, de la plus grande à la plus petite.
    pub fn cut_by_tool(&self, from: &str, to: &str, machine: Option<&str>) -> Result<Vec<(u32, f64)>> {
        let mut st = self.conn.prepare(
            "SELECT number, SUM(minutes) FROM perso.cut_log
              WHERE date>=?1 AND date<=?2 AND (?3 IS NULL OR machine=?3) GROUP BY 1 ORDER BY 2 DESC, 1",
        )?;
        let rows = st.query_map(params![from, to, machine], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Date du premier temps de coupe ou du premier mouvement (début de la période « Tout »).
    pub fn first_date(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT MIN(d) FROM (SELECT MIN(date) AS d FROM perso.cut_log UNION ALL SELECT MIN(date) FROM perso.stock_move)", [], |r| {
                r.get(0)
            })
            .optional()?
            .flatten())
    }

    /// Casses par mois (AAAA-MM).
    pub fn breaks_by_month(&self, from: &str, to: &str) -> Result<Vec<(String, u32)>> {
        let mut st = self.conn.prepare(
            "SELECT substr(date,1,7), COUNT(*) FROM perso.stock_move
              WHERE kind='casse' AND date>=?1 AND date<=?2 GROUP BY 1 ORDER BY 1",
        )?;
        let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Casses par cause, la plus fréquente d'abord ; une casse sans cause compte dans
    /// [`NO_CAUSE`].
    pub fn breaks_by_cause(&self, from: &str, to: &str) -> Result<Vec<CauseCount>> {
        let mut st = self.conn.prepare("SELECT cause, number FROM perso.stock_move WHERE kind='casse' AND date>=?1 AND date<=?2 ORDER BY number")?;
        let rows: Vec<(String, u32)> = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut out: Vec<CauseCount> = Vec::new();
        for (cause, n) in rows {
            let cause = if cause.trim().is_empty() { NO_CAUSE.to_owned() } else { cause };
            match out.iter_mut().find(|c| c.cause == cause) {
                Some(c) => {
                    c.count += 1;
                    if !c.tools.contains(&n) {
                        c.tools.push(n);
                    }
                }
                None => out.push(CauseCount { cause, count: 1, tools: vec![n] }),
            }
        }
        out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.cause.cmp(&b.cause)));
        Ok(out)
    }

    /// Durée de vie réelle par outil, depuis le début (exemplaires cassés ou usés dont le temps
    /// de coupe était connu).
    pub fn real_life(&self) -> Result<Vec<RealLife>> {
        let mut st = self.conn.prepare(
            "SELECT number, AVG(minutes), COUNT(*) FROM perso.stock_move
              WHERE kind IN ('casse','usure') AND minutes > 0 GROUP BY number ORDER BY number",
        )?;
        let rows = st.query_map([], |r| Ok(RealLife { number: r.get(0)?, avg_min: r.get(1)?, samples: r.get(2)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Budget en outils de l'année scolaire qui commence à `year_start` (AAAA-09-01).
    pub fn budget(&self, year_start: &str) -> Result<Option<f64>> {
        let v: Option<String> =
            self.conn.query_row("SELECT value FROM perso.setting WHERE key=?1", [format!("budget.{year_start}")], |r| r.get(0)).optional()?;
        Ok(v.and_then(|s| s.parse().ok()))
    }

    /// Fixe (ou efface, avec `None`) le budget d'une année scolaire.
    pub fn set_budget(&self, year_start: &str, eur: Option<f64>) -> Result<()> {
        let key = format!("budget.{year_start}");
        match eur.filter(|v| v.is_finite() && *v > 0.0) {
            Some(v) => self
                .conn
                .execute("INSERT INTO perso.setting(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![key, v.to_string()])?,
            None => self.conn.execute("DELETE FROM perso.setting WHERE key=?1", [key])?,
        };
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::MoveKind;
    use crate::magasin::tests::{db, reception};

    fn cut(date: &str, machine: &str, number: u32, minutes: f64) -> CutEntry {
        CutEntry { date: date.into(), machine: machine.into(), number, minutes, ..CutEntry::default() }
    }

    #[test]
    fn cut_log_feeds_wear_and_months() {
        let db = db();
        let n = db.receive(&reception(2, ""), "2026-09-02").unwrap();
        db.record_move(n, MoveKind::MiseEnService, 1, "", "2026-09-02").unwrap();
        assert!(db.log_cut(&cut("2026-09-10", "3018 Pro", n, 30.0)).unwrap());
        assert!(db.log_cut(&cut("2026-10-01", "Isel", n, 45.0)).unwrap());
        assert!(!db.log_cut(&cut("2026-10-02", "Isel", 0, 10.0)).unwrap(), "outil inconnu : journal seul");
        assert!(!db.log_cut(&cut("2026-10-02", "Isel", n, 0.0)).unwrap(), "rien à noter");
        let it = db.stock_item(n).unwrap();
        assert!((it.service_min - 75.0).abs() < 1e-9);
        assert_eq!(db.cut_by_month("2026-09-01", "2027-08-31", None).unwrap(), vec![("2026-09".to_owned(), 30.0), ("2026-10".to_owned(), 55.0)]);
        assert_eq!(db.cut_by_tool("2026-09-01", "2027-08-31", Some("Isel")).unwrap(), vec![(n, 45.0), (0, 10.0)]);
        assert_eq!(db.cut_machines().unwrap(), vec!["3018 Pro".to_owned(), "Isel".to_owned()]);
        assert_eq!(db.first_date().unwrap().as_deref(), Some("2026-09-02"));
    }

    #[test]
    fn wear_follows_the_cutting_speed() {
        assert!((taylor_wear(100.0, 100.0) - 1.0).abs() < 1e-9);
        assert!((taylor_wear(120.0, 100.0) - 1.2f64.powi(4)).abs() < 1e-9);
        assert!((taylor_wear(10.0, 100.0) - 0.5).abs() < 1e-9);
        assert!((taylor_wear(0.0, 100.0) - 1.0).abs() < 1e-9);
        // le temps en tout reste celui de la montre, l'usure de l'exemplaire suit la vitesse
        let db = db();
        let n = db.receive(&reception(2, ""), "2026-09-02").unwrap();
        db.record_move(n, MoveKind::MiseEnService, 1, "", "2026-09-02").unwrap();
        db.log_cut(&CutEntry { rpm: 200_000.0, material: "acier".into(), ..cut("2026-09-10", "3018 Pro", n, 10.0) }).unwrap();
        let it = db.stock_item(n).unwrap();
        assert!((it.total_min - 10.0).abs() < 1e-9 && (it.service_min - 80.0).abs() < 1e-9, "{it:?}");
        // la casse recale la durée de vie estimée
        assert!((it.life() - it.life_min).abs() < 1e-9);
        db.set_real_diameter(n, Some(2.93), "2026-09-10").unwrap();
        assert_eq!(db.real_diameter(n).unwrap(), Some(2.93));
        db.record_move(n, MoveKind::Casse, 1, "", "2026-09-11").unwrap();
        assert_eq!(db.real_diameter(n).unwrap(), None);
        let it = db.stock_item(n).unwrap();
        assert!((it.life() - (2.0 * it.life_min + 80.0) / 3.0).abs() < 1e-9, "{it:?}");
    }

    #[test]
    fn breaks_by_cause_and_real_life() {
        let db = db();
        let n = db.receive(&reception(3, ""), "2026-09-02").unwrap();
        db.record_move(n, MoveKind::MiseEnService, 1, "", "2026-09-02").unwrap();
        db.add_cut_time(n, 120.0, 1.0).unwrap();
        db.record_move_cause(n, MoveKind::Casse, 1, "", BREAK_CAUSES[0], "2026-10-05").unwrap();
        db.add_cut_time(n, 60.0, 1.0).unwrap();
        db.record_move(n, MoveKind::Casse, 1, "", "2026-11-05").unwrap();
        let c = db.breaks_by_cause("2026-09-01", "2027-08-31").unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].count, 1);
        assert!(c.iter().any(|c| c.cause == NO_CAUSE));
        assert_eq!(db.breaks_by_month("2026-09-01", "2027-08-31").unwrap(), vec![("2026-10".to_owned(), 1), ("2026-11".to_owned(), 1)]);
        let l = db.real_life().unwrap();
        assert_eq!(l, vec![RealLife { number: n, avg_min: 90.0, samples: 2 }]);
    }

    #[test]
    fn budget_round_trip() {
        let db = db();
        assert_eq!(db.budget("2026-09-01").unwrap(), None);
        db.set_budget("2026-09-01", Some(400.0)).unwrap();
        db.set_budget("2026-09-01", Some(450.0)).unwrap();
        assert_eq!(db.budget("2026-09-01").unwrap(), Some(450.0));
        db.set_budget("2026-09-01", None).unwrap();
        assert_eq!(db.budget("2026-09-01").unwrap(), None);
    }
}
