//! Magasin de l'atelier (t168 à t175) : les outils et accessoires réellement présents, leur
//! stock par état, les mouvements, l'usure probable, la liste d'achat et les commandes.
//!
//! Tout est rangé dans la base personnelle (`user_tools.db`), jamais remplacée par une mise à
//! jour de la banque. Chaque outil du magasin porte un numéro unique (t174) : il suit la
//! référence (même outil de la banque et même référence fabricant = même numéro, réappro
//! comprise) et n'est jamais réattribué, même quand l'outil passe en fin de stock. Ce numéro
//! est le `T` du G-code et celui de l'étiquette.

use makercraft_langue::{n, t, tf};
use rusqlite::{OptionalExtension, params};

use crate::{Error, Result, ToolDb};

/// État d'un exemplaire en stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Neuf,
    Service,
    Use,
    Rebut,
}

impl State {
    pub const ALL: [Self; 4] = [Self::Neuf, Self::Service, Self::Use, Self::Rebut];

    pub fn label(self) -> &'static str {
        match self {
            Self::Neuf => t!("neufs"),
            Self::Service => t!("en service"),
            Self::Use => t!("usés"),
            Self::Rebut => t!("rebut"),
        }
    }

    fn column(self) -> &'static str {
        match self {
            Self::Neuf => "n_neuf",
            Self::Service => "n_service",
            Self::Use => "n_use",
            Self::Rebut => "n_rebut",
        }
    }
}

/// Outil du magasin, avec son numéro unique.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StockItem {
    /// Numéro unique (T du G-code), jamais réattribué.
    pub number: u32,
    /// Outil de la banque ou outil personnel décrit par la fiche.
    pub tool_id: String,
    pub name: String,
    /// Référence du fabricant (vide si inconnue).
    pub maker_ref: String,
    pub supplier: String,
    pub price_eur: f64,
    /// Nombre minimal de neufs avant réappro.
    pub threshold: u32,
    /// Exemplaires par état, dans l'ordre de `State::ALL`.
    pub counts: [u32; 4],
    /// Pince à monter (Ø mm), si connue.
    pub collet_mm: Option<f64>,
    pub note: String,
    /// Case « Accessible aux élèves » (t169), gardée jusqu'à la fin de l'atelier Tutorat.
    pub pupils: bool,
    /// Durée de vie estimée d'un exemplaire (minutes de coupe).
    pub life_min: f64,
    /// Temps de coupe de l'exemplaire en service depuis son montage (minutes).
    pub service_min: f64,
    /// Temps de coupe cumulé de tous les exemplaires (minutes).
    pub total_min: f64,
    /// Plus réapprovisionné ; `replaced_by` donne le numéro de son remplaçant s'il y en a un.
    pub end_of_stock: bool,
    pub replaced_by: Option<u32>,
    /// Numéro personnel facultatif (en plus du numéro T donné par MakerCraft).
    pub perso_no: String,
    /// Photo de l'outil (chemin d'un fichier image), vide si aucune.
    pub photo: String,
    /// Exemplaires cassés ou usés dont le temps de coupe est connu : somme (min) et nombre.
    pub ended: (f64, u32),
}

impl StockItem {
    pub fn count(&self, s: State) -> u32 {
        self.counts[s as usize]
    }

    /// Exemplaires utilisables (neufs, en service, usés).
    pub fn usable(&self) -> u32 {
        self.counts[0] + self.counts[1] + self.counts[2]
    }

    /// Usure probable de l'exemplaire en service, de 0 à 1.
    pub fn wear(&self) -> f64 {
        let life = self.life();
        if life <= 0.0 { 0.0 } else { (self.service_min / life).clamp(0.0, 1.0) }
    }

    /// Durée de vie probable (min) : l'estimation de la fiche, qui compte pour deux exemplaires,
    /// recalée sur ceux déjà cassés ou usés.
    pub fn life(&self) -> f64 {
        let (sum, n) = self.ended;
        if self.life_min <= 0.0 { 0.0 } else { (2.0 * self.life_min + sum) / (2.0 + f64::from(n)) }
    }

    /// Coupe restante probable de l'exemplaire en service, à la vitesse conseillée (min).
    pub fn left(&self) -> f64 {
        (self.life() - self.service_min).max(0.0)
    }

    /// Sous le seuil de réappro (jamais pour un outil en fin de stock).
    pub fn below_threshold(&self) -> bool {
        !self.end_of_stock && self.count(State::Neuf) < self.threshold
    }
}

/// Nature d'un mouvement de stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    /// Exemplaires reçus (neufs).
    Entree,
    /// Un neuf est monté sur la machine.
    MiseEnService,
    /// L'exemplaire en service est cassé (rebut) ; un neuf est monté s'il y en a un.
    Casse,
    /// L'exemplaire en service est usé ; un neuf est monté s'il y en a un.
    Usure,
    /// Un usé reprend du service.
    RemiseEnService,
    /// Un usé part au rebut.
    Rebut,
    /// Comptage d'inventaire : les quantités sont remplacées.
    Inventaire,
}

impl MoveKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Entree => "entree",
            Self::MiseEnService => "service",
            Self::Casse => "casse",
            Self::Usure => "usure",
            Self::RemiseEnService => "remise",
            Self::Rebut => "rebut",
            Self::Inventaire => "inventaire",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Self::Entree, Self::MiseEnService, Self::Casse, Self::Usure, Self::RemiseEnService, Self::Rebut, Self::Inventaire]
            .into_iter()
            .find(|k| k.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Entree => t!("entrée"),
            Self::MiseEnService => t!("mise en service"),
            Self::Casse => t!("casse"),
            Self::Usure => t!("usure"),
            Self::RemiseEnService => t!("remise en service"),
            Self::Rebut => t!("mise au rebut"),
            Self::Inventaire => t!("inventaire"),
        }
    }
}

/// Mouvement enregistré.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    /// Date AAAA-MM-JJ.
    pub date: String,
    pub number: u32,
    pub kind: MoveKind,
    pub qty: u32,
    pub note: String,
}

/// Ligne de la liste d'achat.
#[derive(Debug, Clone, PartialEq)]
pub struct PurchaseLine {
    pub number: u32,
    pub name: String,
    pub maker_ref: String,
    pub supplier: String,
    pub qty: u32,
    pub reason: String,
    pub price_eur: f64,
}

/// Accessoire de l'atelier (pinces, écrous et clés, brides, sondes, martyrs, pièces à imprimer).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Accessory {
    pub id: i64,
    pub family: String,
    pub name: String,
    pub qty: u32,
    pub note: String,
    pub maker_ref: String,
    /// Nom du fournisseur (table `supplier`), vide si inconnu.
    pub supplier: String,
    /// Prix unitaire TTC.
    pub price_eur: f64,
    /// Quantité minimale avant réappro (0 : pas de suivi).
    pub threshold: u32,
    /// Quantité ajoutée à la main à la liste d'achat.
    pub wanted: u32,
    /// Ø nominal pour une pince (mm), si c'en est une.
    pub diameter_mm: Option<f64>,
    /// Image ou modèle SolidCraft (.sc) de l'accessoire, vide si aucun.
    pub image: String,
}

/// Ligne d'accessoire de la liste d'achat.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessoryLine {
    pub id: i64,
    pub family: String,
    pub name: String,
    pub supplier: String,
    pub qty: u32,
    pub reason: String,
    pub price_eur: f64,
}

/// Familles d'accessoires, dans l'ordre de l'atelier.
pub const ACCESSORY_FAMILIES: [&str; 6] = [n!("Pinces ER11"), n!("Écrous et clés"), n!("Brides"), n!("Sondes"), n!("Martyrs"), n!("Pièces à imprimer")];

/// Commande passée à un fournisseur.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub id: i64,
    pub date: String,
    pub supplier: String,
    /// (numéro d'outil, quantité)
    pub lines: Vec<(u32, u32)>,
    /// Date de réception, si reçue.
    pub received: Option<String>,
}

/// Fiche saisie à la réception d'un outil acheté (assistant t172).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reception {
    pub tool_id: String,
    pub name: String,
    pub maker_ref: String,
    pub supplier: String,
    pub price_eur: f64,
    pub qty: u32,
    pub threshold: u32,
    pub collet_mm: Option<f64>,
    /// Numéro personnel facultatif.
    pub perso_no: String,
    /// Photo de l'outil (chemin), vide si aucune.
    pub photo: String,
}

/// Durée de vie par défaut d'un exemplaire (minutes de coupe), à ajuster par outil.
pub const DEFAULT_LIFE_MIN: f64 = 600.0;

const ITEM_COLS: &str = "number,tool_id,name,maker_ref,supplier,price_eur,threshold,n_neuf,n_service,n_use,n_rebut,collet_mm,note,pupils,life_min,service_min,total_min,end_of_stock,replaced_by,perso_no,photo,
(SELECT COALESCE(SUM(m.minutes),0.0) FROM perso.stock_move m WHERE m.number=stock_item.number AND m.kind IN ('casse','usure') AND m.minutes>0),
(SELECT COUNT(*) FROM perso.stock_move m WHERE m.number=stock_item.number AND m.kind IN ('casse','usure') AND m.minutes>0)";

fn row_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<StockItem> {
    Ok(StockItem {
        number: r.get(0)?,
        tool_id: r.get(1)?,
        name: r.get(2)?,
        maker_ref: r.get(3)?,
        supplier: r.get(4)?,
        price_eur: r.get(5)?,
        threshold: r.get(6)?,
        counts: [r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?],
        collet_mm: r.get(11)?,
        note: r.get(12)?,
        pupils: r.get(13)?,
        life_min: r.get(14)?,
        service_min: r.get(15)?,
        total_min: r.get(16)?,
        end_of_stock: r.get(17)?,
        replaced_by: r.get(18)?,
        perso_no: r.get(19)?,
        photo: r.get(20)?,
        ended: (r.get(21)?, r.get(22)?),
    })
}

fn stock_err(s: impl Into<String>) -> Error {
    Error::Stock(s.into())
}

impl ToolDb {
    /// Tables du magasin dans la base personnelle (appelé à l'ouverture).
    pub(crate) fn init_magasin(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS perso.stock_item(
                 number INTEGER PRIMARY KEY, tool_id TEXT NOT NULL, name TEXT NOT NULL,
                 maker_ref TEXT NOT NULL DEFAULT '', supplier TEXT NOT NULL DEFAULT '',
                 price_eur REAL NOT NULL DEFAULT 0, threshold INTEGER NOT NULL DEFAULT 0,
                 n_neuf INTEGER NOT NULL DEFAULT 0, n_service INTEGER NOT NULL DEFAULT 0,
                 n_use INTEGER NOT NULL DEFAULT 0, n_rebut INTEGER NOT NULL DEFAULT 0,
                 collet_mm REAL, note TEXT NOT NULL DEFAULT '', pupils INTEGER NOT NULL DEFAULT 0,
                 life_min REAL NOT NULL DEFAULT 600, service_min REAL NOT NULL DEFAULT 0,
                 total_min REAL NOT NULL DEFAULT 0, end_of_stock INTEGER NOT NULL DEFAULT 0,
                 replaced_by INTEGER);
             CREATE TABLE IF NOT EXISTS perso.stock_move(
                 id INTEGER PRIMARY KEY, date TEXT NOT NULL, number INTEGER NOT NULL,
                 kind TEXT NOT NULL, qty INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '');
             CREATE TABLE IF NOT EXISTS perso.accessory(
                 id INTEGER PRIMARY KEY, family TEXT NOT NULL, name TEXT NOT NULL,
                 qty INTEGER NOT NULL DEFAULT 0, note TEXT NOT NULL DEFAULT '');
             CREATE TABLE IF NOT EXISTS perso.stock_order(
                 id INTEGER PRIMARY KEY, date TEXT NOT NULL, supplier TEXT NOT NULL, received TEXT);
             CREATE TABLE IF NOT EXISTS perso.stock_order_line(
                 order_id INTEGER NOT NULL, number INTEGER NOT NULL, qty INTEGER NOT NULL);",
        )?;
        // colonnes ajoutées après la bêta 20261205 : cause d'une casse (liste `BREAK_CAUSES`)
        // et temps de coupe de l'exemplaire au moment de sa casse ou de son usure
        for (col, def) in [("cause", "TEXT NOT NULL DEFAULT ''"), ("minutes", "REAL")] {
            let has: bool =
                self.conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('stock_move', 'perso') WHERE name=?1)", [col], |r| r.get(0))?;
            if !has {
                self.conn.execute_batch(&format!("ALTER TABLE perso.stock_move ADD COLUMN {col} {def}"))?;
            }
        }
        let add_cols = |table: &str, cols: &[(&str, &str)]| -> Result<()> {
            for (col, def) in cols {
                let has: bool =
                    self.conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1, 'perso') WHERE name=?2)", [table, col], |r| r.get(0))?;
                if !has {
                    self.conn.execute_batch(&format!("ALTER TABLE perso.{table} ADD COLUMN {col} {def}"))?;
                }
            }
            Ok(())
        };
        // colonnes de la 0.1.2 : numéro personnel et photo de l'outil ; achat des accessoires
        add_cols("stock_item", &[("perso_no", "TEXT NOT NULL DEFAULT ''"), ("photo", "TEXT NOT NULL DEFAULT ''")])?;
        add_cols(
            "accessory",
            &[
                ("maker_ref", "TEXT NOT NULL DEFAULT ''"),
                ("supplier", "TEXT NOT NULL DEFAULT ''"),
                ("price_eur", "REAL NOT NULL DEFAULT 0"),
                ("threshold", "INTEGER NOT NULL DEFAULT 0"),
                ("wanted", "INTEGER NOT NULL DEFAULT 0"),
                ("diameter_mm", "REAL"),
                ("image", "TEXT NOT NULL DEFAULT ''"),
            ],
        )?;
        self.init_suppliers()?;
        self.init_stats()
    }

    /// Outils du magasin par numéro croissant.
    pub fn stock_items(&self) -> Result<Vec<StockItem>> {
        let mut st = self.conn.prepare(&format!("SELECT {ITEM_COLS} FROM perso.stock_item ORDER BY number"))?;
        let rows = st.query_map([], row_item)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn stock_item(&self, number: u32) -> Result<StockItem> {
        self.conn
            .query_row(&format!("SELECT {ITEM_COLS} FROM perso.stock_item WHERE number=?1"), [number], row_item)
            .optional()?
            .ok_or_else(|| Error::NotFound(tf!("outil T{number} du magasin")))
    }

    /// Prochain numéro libre : jamais un numéro déjà donné, même à un outil en fin de stock.
    pub fn next_number(&self) -> Result<u32> {
        let max: Option<u32> = self.conn.query_row("SELECT MAX(number) FROM perso.stock_item", [], |r| r.get(0))?;
        Ok(max.map_or(1, |m| m + 1))
    }

    /// Numéro d'un outil déjà au magasin pour cette référence : même outil de la banque et même
    /// référence fabricant (la référence vide ne vaut que pour une fiche sans référence).
    pub fn number_for(&self, tool_id: &str, maker_ref: &str) -> Result<Option<u32>> {
        Ok(self
            .conn
            .query_row(
                "SELECT number FROM perso.stock_item WHERE tool_id=?1 AND maker_ref=?2 AND end_of_stock=0 ORDER BY number LIMIT 1",
                params![tool_id, maker_ref.trim()],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Réception d'un outil acheté : réappro sur le numéro existant si la référence est déjà
    /// au magasin, sinon nouvel outil avec un nouveau numéro. Renvoie le numéro.
    pub fn receive(&self, r: &Reception, date: &str) -> Result<u32> {
        if r.qty == 0 {
            return Err(stock_err(t!("quantité reçue nulle")));
        }
        self.tool(&r.tool_id)?;
        self.ensure_supplier(&r.supplier)?;
        let number = match self.number_for(&r.tool_id, &r.maker_ref)? {
            Some(n) => {
                if r.price_eur > 0.0 {
                    self.conn
                        .execute("UPDATE perso.stock_item SET price_eur=?2, supplier=?3 WHERE number=?1", params![n, r.price_eur, r.supplier])?;
                }
                n
            }
            None => {
                let n = self.next_number()?;
                self.conn.execute(
                    "INSERT INTO perso.stock_item(number,tool_id,name,maker_ref,supplier,price_eur,threshold,collet_mm,life_min,perso_no,photo)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![
                        n,
                        r.tool_id,
                        r.name,
                        r.maker_ref.trim(),
                        r.supplier,
                        r.price_eur,
                        r.threshold,
                        r.collet_mm,
                        DEFAULT_LIFE_MIN,
                        r.perso_no.trim(),
                        r.photo
                    ],
                )?;
                n
            }
        };
        self.record_move(number, MoveKind::Entree, r.qty, "", date)?;
        Ok(number)
    }

    /// Numéro ou outil du profil déjà au magasin.
    fn profile_tool_taken(&self, number: u32, tool_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM perso.stock_item WHERE number=?1 OR (tool_id=?2 AND end_of_stock=0))",
            params![number, tool_id],
            |r| r.get(0),
        )?)
    }

    /// Outils du profil qui ne sont pas encore au magasin (0 : l'import est déjà fait).
    pub fn profile_missing(&self, profile: &str) -> Result<u32> {
        let mut n = 0;
        for pt in self.profile_tools(profile)? {
            if !self.profile_tool_taken(pt.number, &pt.tool.id)? {
                n += 1;
            }
        }
        Ok(n)
    }

    /// Importe les outils numérotés d'un atelier (profil de la banque) : chaque outil garde son
    /// numéro d'atelier comme numéro de magasin (T du G-code), avec un exemplaire en service.
    /// Un numéro déjà pris ou un outil déjà au magasin est laissé tel quel. Renvoie le nombre
    /// d'outils ajoutés.
    pub fn import_profile(&self, profile: &str, date: &str) -> Result<u32> {
        let note = tf!("inventaire de l'atelier {profile}");
        let mut added = 0;
        for pt in self.profile_tools(profile)? {
            if self.profile_tool_taken(pt.number, &pt.tool.id)? {
                continue;
            }
            self.conn.execute(
                "INSERT INTO perso.stock_item(number,tool_id,name,collet_mm,life_min) VALUES(?1,?2,?3,?4,?5)",
                params![pt.number, pt.tool.id, pt.tool.name, pt.collet_mm, DEFAULT_LIFE_MIN],
            )?;
            self.record_move(pt.number, MoveKind::Entree, 1, &note, date)?;
            self.record_move(pt.number, MoveKind::MiseEnService, 1, &note, date)?;
            added += 1;
        }
        Ok(added)
    }

    /// Met à jour les champs modifiables d'une fiche (pas les quantités, qui passent par les
    /// mouvements, ni le numéro).
    pub fn update_stock_item(&self, it: &StockItem) -> Result<()> {
        self.ensure_supplier(&it.supplier)?;
        let n = self.conn.execute(
            "UPDATE perso.stock_item SET name=?2, maker_ref=?3, supplier=?4, price_eur=?5, threshold=?6,
                 collet_mm=?7, note=?8, pupils=?9, life_min=?10, end_of_stock=?11, replaced_by=?12, perso_no=?13, photo=?14 WHERE number=?1",
            params![
                it.number,
                it.name,
                it.maker_ref.trim(),
                it.supplier,
                it.price_eur,
                it.threshold,
                it.collet_mm,
                it.note,
                it.pupils,
                it.life_min,
                it.end_of_stock,
                it.replaced_by,
                it.perso_no.trim(),
                it.photo
            ],
        )?;
        if n == 0 { Err(Error::NotFound(tf!("outil T{} du magasin", it.number))) } else { Ok(()) }
    }

    /// Enregistre un mouvement et met les quantités à jour. Pour un inventaire, `qty` est le
    /// nombre de neufs comptés : utiliser [`ToolDb::inventory`] pour tous les états.
    pub fn record_move(&self, number: u32, kind: MoveKind, qty: u32, note: &str, date: &str) -> Result<()> {
        self.record_move_cause(number, kind, qty, note, "", date)
    }

    /// Comme [`ToolDb::record_move`], avec la cause d'une casse (une de `BREAK_CAUSES`, ou vide).
    /// Pour une casse ou une usure, le temps de coupe de l'exemplaire est noté avec le mouvement :
    /// il sert à la durée de vie réelle des statistiques.
    pub fn record_move_cause(&self, number: u32, kind: MoveKind, qty: u32, note: &str, cause: &str, date: &str) -> Result<()> {
        let mut it = self.stock_item(number)?;
        let life = matches!(kind, MoveKind::Casse | MoveKind::Usure).then_some(it.service_min).filter(|m| *m > 0.0);
        let c = &mut it.counts;
        let take = |c: &mut [u32; 4], s: State, what: &str| -> Result<()> {
            let v = &mut c[s as usize];
            if *v == 0 {
                return Err(stock_err(tf!("T{number} : aucun exemplaire {} pour « {what} »", s.label())));
            }
            *v -= 1;
            Ok(())
        };
        match kind {
            MoveKind::Entree => c[0] += qty,
            MoveKind::MiseEnService => {
                take(c, State::Neuf, kind.label())?;
                c[1] += 1;
                it.service_min = 0.0;
            }
            MoveKind::Casse | MoveKind::Usure => {
                take(c, State::Service, kind.label())?;
                c[if kind == MoveKind::Casse { 3 } else { 2 }] += 1;
                it.service_min = 0.0;
                if c[0] > 0 {
                    c[0] -= 1;
                    c[1] += 1;
                }
            }
            MoveKind::RemiseEnService => {
                take(c, State::Use, kind.label())?;
                c[1] += 1;
            }
            MoveKind::Rebut => {
                take(c, State::Use, kind.label())?;
                c[3] += 1;
            }
            MoveKind::Inventaire => c[0] = qty,
        }
        self.write_counts(&it)?;
        if matches!(kind, MoveKind::MiseEnService | MoveKind::Casse | MoveKind::Usure) {
            self.set_real_diameter(number, None, date)?;
        }
        self.conn.execute(
            "INSERT INTO perso.stock_move(date,number,kind,qty,note,cause,minutes) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![date, number, kind.id(), qty, note, cause, life],
        )?;
        Ok(())
    }

    /// Inventaire : les quantités comptées remplacent celles du magasin (un mouvement noté).
    pub fn inventory(&self, number: u32, counts: [u32; 4], date: &str) -> Result<()> {
        let mut it = self.stock_item(number)?;
        let before = it.counts;
        it.counts = counts;
        self.write_counts(&it)?;
        let note = tf!(
            "avant {} / {} / {} / {}, compté {} / {} / {} / {}",
            before[0], before[1], before[2], before[3], counts[0], counts[1], counts[2], counts[3]
        );
        self.conn.execute(
            "INSERT INTO perso.stock_move(date,number,kind,qty,note) VALUES(?1,?2,?3,?4,?5)",
            params![date, number, MoveKind::Inventaire.id(), counts[0], note],
        )?;
        Ok(())
    }

    fn write_counts(&self, it: &StockItem) -> Result<()> {
        let sql = format!(
            "UPDATE perso.stock_item SET {}=?2, {}=?3, {}=?4, {}=?5, service_min=?6 WHERE number=?1",
            State::Neuf.column(),
            State::Service.column(),
            State::Use.column(),
            State::Rebut.column()
        );
        self.conn.execute(&sql, params![it.number, it.counts[0], it.counts[1], it.counts[2], it.counts[3], it.service_min])?;
        Ok(())
    }

    /// Ajoute du temps de coupe à l'exemplaire en service (fin d'usinage).
    /// `wear` : usure par minute, 1 à la vitesse conseillée.
    pub fn add_cut_time(&self, number: u32, minutes: f64, wear: f64) -> Result<()> {
        if minutes <= 0.0 {
            return Ok(());
        }
        self.stock_item(number)?;
        self.conn.execute(
            "UPDATE perso.stock_item SET service_min=service_min+?2*?3, total_min=total_min+?2 WHERE number=?1",
            params![number, minutes, wear],
        )?;
        Ok(())
    }

    /// Mouvements, du plus récent au plus ancien ; `number` limite à un outil.
    pub fn moves(&self, number: Option<u32>, limit: u32) -> Result<Vec<Move>> {
        let mut st = self.conn.prepare(
            "SELECT date, number, kind, qty, note FROM perso.stock_move
              WHERE ?1 IS NULL OR number=?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![number, limit], |r| {
            let kind: String = r.get(2)?;
            Ok(Move {
                date: r.get(0)?,
                number: r.get(1)?,
                kind: MoveKind::from_id(&kind).unwrap_or(MoveKind::Inventaire),
                qty: r.get(3)?,
                note: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Liste d'achat : outils sous le seuil, plus un neuf d'avance si l'exemplaire en service
    /// est usé à 80 % ou plus. Les outils en fin de stock n'y sont jamais.
    pub fn purchase_list(&self) -> Result<Vec<PurchaseLine>> {
        let mut out = Vec::new();
        for it in self.stock_items()? {
            if it.end_of_stock {
                continue;
            }
            let neuf = it.count(State::Neuf);
            let worn = it.count(State::Service) > 0 && it.wear() >= 0.8;
            let mut qty = it.threshold.saturating_sub(neuf);
            if worn && neuf == 0 {
                qty = qty.max(1);
            }
            if qty == 0 {
                continue;
            }
            let mut reason = tf!("{neuf} neuf(s), seuil {}", it.threshold);
            if worn {
                reason.push_str(&tf!(", exemplaire en service usé à {:.0} %", it.wear() * 100.0));
            }
            out.push(PurchaseLine {
                number: it.number,
                name: it.name,
                maker_ref: it.maker_ref,
                supplier: it.supplier,
                qty,
                reason,
                price_eur: it.price_eur,
            });
        }
        out.sort_by(|a, b| a.supplier.cmp(&b.supplier).then(a.number.cmp(&b.number)));
        Ok(out)
    }

    /// Casses enregistrées entre deux dates incluses (AAAA-MM-JJ), par outil.
    pub fn breakages(&self, from: &str, to: &str) -> Result<Vec<(u32, u32)>> {
        let mut st = self.conn.prepare(
            "SELECT number, COUNT(*) FROM perso.stock_move WHERE kind='casse' AND date>=?1 AND date<=?2
              GROUP BY number ORDER BY 2 DESC, 1",
        )?;
        let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Dépense en outils entre deux dates incluses : entrées multipliées par le prix actuel.
    pub fn spending(&self, from: &str, to: &str) -> Result<f64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(m.qty * i.price_eur), 0) FROM perso.stock_move m JOIN perso.stock_item i ON i.number=m.number
              WHERE m.kind='entree' AND m.date>=?1 AND m.date<=?2",
            params![from, to],
            |r| r.get(0),
        )?)
    }

    pub fn accessories(&self) -> Result<Vec<Accessory>> {
        let mut st = self.conn.prepare(
            "SELECT id, family, name, qty, note, maker_ref, supplier, price_eur, threshold, wanted, diameter_mm, image
               FROM perso.accessory ORDER BY family, name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Accessory {
                id: r.get(0)?,
                family: r.get(1)?,
                name: r.get(2)?,
                qty: r.get(3)?,
                note: r.get(4)?,
                maker_ref: r.get(5)?,
                supplier: r.get(6)?,
                price_eur: r.get(7)?,
                threshold: r.get(8)?,
                wanted: r.get(9)?,
                diameter_mm: r.get(10)?,
                image: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Ajoute (id 0) ou met à jour un accessoire ; renvoie son id. Le fournisseur rejoint la
    /// liste des fournisseurs s'il n'y est pas encore.
    pub fn save_accessory(&self, a: &Accessory) -> Result<i64> {
        self.ensure_supplier(&a.supplier)?;
        if a.id == 0 {
            self.conn.execute(
                "INSERT INTO perso.accessory(family,name,qty,note,maker_ref,supplier,price_eur,threshold,wanted,diameter_mm,image)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    a.family,
                    a.name,
                    a.qty,
                    a.note,
                    a.maker_ref.trim(),
                    a.supplier.trim(),
                    a.price_eur,
                    a.threshold,
                    a.wanted,
                    a.diameter_mm,
                    a.image
                ],
            )?;
            Ok(self.conn.last_insert_rowid())
        } else {
            self.conn.execute(
                "UPDATE perso.accessory SET family=?2, name=?3, qty=?4, note=?5, maker_ref=?6, supplier=?7, price_eur=?8,
                     threshold=?9, wanted=?10, diameter_mm=?11, image=?12 WHERE id=?1",
                params![
                    a.id,
                    a.family,
                    a.name,
                    a.qty,
                    a.note,
                    a.maker_ref.trim(),
                    a.supplier.trim(),
                    a.price_eur,
                    a.threshold,
                    a.wanted,
                    a.diameter_mm,
                    a.image
                ],
            )?;
            Ok(a.id)
        }
    }

    /// Pince ER11 du Ø demandé (à 0,01 mm près), d'après le Ø noté ou le nom (« ER11 3,175 »).
    pub fn collet_for(&self, d: f64) -> Result<Option<Accessory>> {
        let txt = format!("{d:.3}").trim_end_matches('0').trim_end_matches('.').to_owned();
        let names = [txt.clone(), txt.replace('.', ",")];
        Ok(self.accessories()?.into_iter().filter(|a| a.family == ACCESSORY_FAMILIES[0]).find(|a| match a.diameter_mm {
            Some(x) => (x - d).abs() < 0.01,
            None => names.iter().any(|n| a.name.split([' ', '\u{a0}']).any(|w| w == n)),
        }))
    }

    /// Ajoute `qty` exemplaires d'un accessoire à la liste d'achat.
    pub fn want_accessory(&self, id: i64, qty: u32) -> Result<()> {
        let n = self.conn.execute("UPDATE perso.accessory SET wanted=wanted+?2 WHERE id=?1", params![id, qty])?;
        if n == 0 { Err(Error::NotFound(format!("accessoire {id}"))) } else { Ok(()) }
    }

    /// Accessoires à acheter : sous leur seuil, ou ajoutés à la main.
    pub fn accessory_purchase_list(&self) -> Result<Vec<AccessoryLine>> {
        let mut out = Vec::new();
        for a in self.accessories()? {
            let low = a.threshold.saturating_sub(a.qty);
            let qty = low.max(a.wanted);
            if qty == 0 {
                continue;
            }
            let reason = if a.wanted >= low { t!("ajouté à la liste").to_owned() } else { tf!("{} en stock, seuil {}", a.qty, a.threshold) };
            out.push(AccessoryLine { id: a.id, family: a.family, name: a.name, supplier: a.supplier, qty, reason, price_eur: a.price_eur });
        }
        out.sort_by(|a, b| a.supplier.cmp(&b.supplier).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    /// Accessoires reçus : la quantité augmente et la demande manuelle est soldée.
    pub fn receive_accessory(&self, id: i64, qty: u32) -> Result<()> {
        let n = self.conn.execute("UPDATE perso.accessory SET qty=qty+?2, wanted=MAX(0, wanted-?2) WHERE id=?1", params![id, qty])?;
        if n == 0 { Err(Error::NotFound(format!("accessoire {id}"))) } else { Ok(()) }
    }

    pub fn delete_accessory(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM perso.accessory WHERE id=?1", [id])?;
        Ok(())
    }

    /// Passe une commande d'après des lignes de la liste d'achat ; renvoie son id.
    pub fn place_order(&self, supplier: &str, lines: &[(u32, u32)], date: &str) -> Result<i64> {
        if lines.is_empty() {
            return Err(stock_err(t!("commande vide")));
        }
        self.conn.execute("INSERT INTO perso.stock_order(date,supplier) VALUES(?1,?2)", params![date, supplier])?;
        let id = self.conn.last_insert_rowid();
        for (n, q) in lines {
            self.conn.execute("INSERT INTO perso.stock_order_line(order_id,number,qty) VALUES(?1,?2,?3)", params![id, n, q])?;
        }
        Ok(id)
    }

    pub fn orders(&self) -> Result<Vec<Order>> {
        let heads: Vec<(i64, String, String, Option<String>)> = {
            let mut st = self.conn.prepare("SELECT id, date, supplier, received FROM perso.stock_order ORDER BY id DESC")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let mut st = self.conn.prepare("SELECT number, qty FROM perso.stock_order_line WHERE order_id=?1 ORDER BY number")?;
        heads
            .into_iter()
            .map(|(id, date, supplier, received)| {
                let lines = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
                Ok(Order { id, date, supplier, lines, received })
            })
            .collect()
    }

    /// Réception d'une commande : une entrée par ligne, commande marquée reçue.
    pub fn receive_order(&self, id: i64, date: &str) -> Result<()> {
        let Some(o) = self.orders()?.into_iter().find(|o| o.id == id) else {
            return Err(Error::NotFound(format!("commande {id}")));
        };
        if o.received.is_some() {
            return Err(stock_err(tf!("commande {id} déjà reçue")));
        }
        for (n, q) in &o.lines {
            self.record_move(*n, MoveKind::Entree, *q, &format!("commande {id}"), date)?;
        }
        self.conn.execute("UPDATE perso.stock_order SET received=?2 WHERE id=?1", params![id, date])?;
        Ok(())
    }
}

/// Champs qu'une IA peut préremplir pour l'assistant de réception (t175).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiDraft {
    pub kind: Option<String>,
    pub diameter_mm: Option<f64>,
    pub flute_length_mm: Option<f64>,
    pub total_length_mm: Option<f64>,
    pub shank_mm: Option<f64>,
    pub flutes: Option<u32>,
    pub angle_deg: Option<f64>,
    pub coating: Option<String>,
    pub name: Option<String>,
}

/// Consigne à coller dans l'IA de l'utilisateur : elle décrit l'outil acheté et demande une
/// réponse en lignes « clé : valeur » que [`parse_ai_answer`] sait relire.
pub fn ai_prompt(maker_ref: &str, product_text: &str) -> String {
    format!(
        "Je reçois un outil de fraisage pour une petite fraiseuse CNC. Référence : {maker_ref}.\n\
Description du vendeur :\n{product_text}\n\n\
Réponds uniquement par les lignes ci-dessous, une valeur par ligne, en millimètres, sans texte autour. \
Écris « inconnu » si l'information n'est pas sûre ; ne devine pas.\n\
nom : \n\
type : (plate, boule, torique, v, pointe, foret, forme, lamer)\n\
diametre : \n\
longueur_coupe : \n\
longueur_totale : \n\
queue : \n\
dents : \n\
angle : (degrés, pour un outil en V)\n\
revetement : "
    )
}

/// Relit la réponse de l'IA (lignes « clé : valeur », virgule ou point décimal). Les valeurs
/// « inconnu » ou illisibles restent vides : l'utilisateur les mesure outil en main.
pub fn parse_ai_answer(text: &str) -> AiDraft {
    let mut d = AiDraft::default();
    let num = |v: &str| -> Option<f64> {
        let t: String = v.trim().replace(',', ".").chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        t.parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0)
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let k = k.trim().trim_start_matches(['-', '*', ' ']).to_lowercase().replace(['é', 'è', 'ê'], "e");
        let v = v.trim();
        if v.is_empty() || v.to_lowercase().starts_with("inconnu") {
            continue;
        }
        match k.as_str() {
            "nom" => d.name = Some(v.to_owned()),
            "type" => {
                let t = v.to_lowercase();
                let kind = [
                    ("plate", "flat"),
                    ("boule", "ballnose"),
                    ("torique", "bullnose"),
                    ("v", "vbit"),
                    ("pointe", "engraver"),
                    ("foret", "drill"),
                    ("forme", "form"),
                    ("lamer", "counterbore"),
                    ("fileter", "thread"),
                    ("serrure", "keyhole"),
                ]
                .into_iter()
                .find(|(fr, _)| t == *fr || t.starts_with(&format!("{fr} ")) || (fr.len() > 1 && t.starts_with(fr)));
                d.kind = kind.map(|(_, id)| id.to_owned());
            }
            "diametre" => d.diameter_mm = num(v),
            "longueur_coupe" => d.flute_length_mm = num(v),
            "longueur_totale" => d.total_length_mm = num(v),
            "queue" => d.shank_mm = num(v),
            "dents" => d.flutes = num(v).map(|x| x.round() as u32).filter(|n| (1..=8).contains(n)),
            "angle" => d.angle_deg = num(v).filter(|a| *a < 180.0),
            "revetement" => d.coating = Some(v.to_owned()),
            _ => {}
        }
    }
    d
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn db() -> ToolDb {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("mc-magasin-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        ToolDb::open(&d).unwrap()
    }

    pub(crate) fn reception(qty: u32, maker_ref: &str) -> Reception {
        Reception {
            tool_id: "flat-2f-3.175".into(),
            name: "Fraise plate 3,175".into(),
            maker_ref: maker_ref.into(),
            supplier: "Sorotec".into(),
            price_eur: 12.5,
            qty,
            threshold: 2,
            collet_mm: Some(3.175),
            ..Reception::default()
        }
    }

    #[test]
    fn workshop_inventory_keeps_its_numbers() {
        let db = db();
        assert_eq!(db.profile_missing("genmitsu-3018-pro").unwrap(), 11);
        let n = db.import_profile("genmitsu-3018-pro", "2026-12-05").unwrap();
        assert_eq!(n, 11);
        assert_eq!(db.profile_missing("genmitsu-3018-pro").unwrap(), 0);
        let items = db.stock_items().unwrap();
        assert_eq!(items.iter().map(|i| i.number).collect::<Vec<_>>(), (1..=11).collect::<Vec<_>>());
        assert_eq!(items[1].tool_id, "atelier-3018-02");
        assert_eq!(items[1].count(State::Service), 1);
        assert_eq!(items[1].count(State::Neuf), 0);
        // un second import n'ajoute rien, la suite reprend à 12
        assert_eq!(db.import_profile("genmitsu-3018-pro", "2026-12-06").unwrap(), 0);
        assert_eq!(db.next_number().unwrap(), 12);
    }

    #[test]
    fn numbers_follow_the_reference_and_are_never_reused() {
        let db = db();
        let a = db.receive(&reception(2, "S-123"), "2026-12-05").unwrap();
        assert_eq!(a, 1);
        // réappro : même référence, même numéro
        assert_eq!(db.receive(&reception(3, "S-123"), "2026-12-06").unwrap(), 1);
        assert_eq!(db.stock_item(1).unwrap().count(State::Neuf), 5);
        // autre référence : nouvel outil
        assert_eq!(db.receive(&reception(1, "AUTRE-9"), "2026-12-06").unwrap(), 2);
        // fin de stock : le numéro 1 n'est plus réapprovisionné ni redonné
        let mut it = db.stock_item(1).unwrap();
        it.end_of_stock = true;
        it.replaced_by = Some(2);
        db.update_stock_item(&it).unwrap();
        assert_eq!(db.receive(&reception(1, "S-123"), "2026-12-07").unwrap(), 3);
        assert_eq!(db.next_number().unwrap(), 4);
    }

    #[test]
    fn moves_update_the_counts() {
        let db = db();
        let n = db.receive(&reception(2, ""), "2026-12-05").unwrap();
        db.record_move(n, MoveKind::MiseEnService, 1, "", "2026-12-05").unwrap();
        db.add_cut_time(n, 90.0, 1.0).unwrap();
        assert!((db.stock_item(n).unwrap().wear() - 0.15).abs() < 1e-9);
        // casse : en service vers rebut, le dernier neuf est monté
        db.record_move(n, MoveKind::Casse, 1, "plongée trop rapide", "2026-12-06").unwrap();
        let it = db.stock_item(n).unwrap();
        assert_eq!(it.counts, [0, 1, 0, 1]);
        assert_eq!(it.service_min, 0.0);
        assert!((it.total_min - 90.0).abs() < 1e-9);
        // usure sans neuf : rien à monter
        db.record_move(n, MoveKind::Usure, 1, "", "2026-12-07").unwrap();
        assert_eq!(db.stock_item(n).unwrap().counts, [0, 0, 1, 1]);
        assert!(db.record_move(n, MoveKind::Casse, 1, "", "2026-12-07").is_err(), "plus rien en service");
        db.record_move(n, MoveKind::RemiseEnService, 1, "", "2026-12-08").unwrap();
        assert_eq!(db.stock_item(n).unwrap().counts, [0, 1, 0, 1]);
        db.inventory(n, [1, 1, 0, 0], "2026-12-09").unwrap();
        assert_eq!(db.stock_item(n).unwrap().counts, [1, 1, 0, 0]);
        let m = db.moves(Some(n), 10).unwrap();
        assert_eq!(m.first().map(|m| m.kind), Some(MoveKind::Inventaire));
        assert_eq!(db.breakages("2026-09-01", "2027-08-31").unwrap(), vec![(n, 1)]);
        assert!((db.spending("2026-09-01", "2027-08-31").unwrap() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn purchase_list_and_orders() {
        let db = db();
        let n = db.receive(&reception(1, "S-1"), "2026-12-05").unwrap();
        let p = db.purchase_list().unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].qty, 1, "seuil 2, 1 neuf");
        let id = db.place_order("Sorotec", &[(n, 3)], "2026-12-05").unwrap();
        db.receive_order(id, "2026-12-10").unwrap();
        assert_eq!(db.stock_item(n).unwrap().count(State::Neuf), 4);
        assert!(db.purchase_list().unwrap().is_empty());
        assert!(db.receive_order(id, "2026-12-11").is_err(), "pas deux fois");
        assert_eq!(db.orders().unwrap()[0].received.as_deref(), Some("2026-12-10"));
    }

    #[test]
    fn accessories_are_kept() {
        let db = db();
        let id = db
            .save_accessory(&Accessory {
                id: 0,
                family: "Pinces ER11".into(),
                name: "ER11 5 mm".into(),
                qty: 1,
                note: "reçue le 02/12".into(),
                ..Accessory::default()
            })
            .unwrap();
        db.save_accessory(&Accessory {
            id,
            family: "Pinces ER11".into(),
            name: "ER11 5 mm".into(),
            qty: 2,
            supplier: "Sorotec".into(),
            threshold: 3,
            ..Accessory::default()
        })
        .unwrap();
        assert_eq!(db.accessories().unwrap()[0].qty, 2);
        assert_eq!(db.collet_for(5.0).unwrap().map(|a| a.id), Some(id), "trouvée par son nom");
        assert!(db.collet_for(3.175).unwrap().is_none());
        assert_eq!(db.suppliers().unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sorotec"]);
        let l = db.accessory_purchase_list().unwrap();
        assert_eq!((l.len(), l[0].qty), (1, 1), "seuil 3, 2 en stock");
        db.want_accessory(id, 4).unwrap();
        assert_eq!(db.accessory_purchase_list().unwrap()[0].qty, 4);
        db.receive_accessory(id, 4).unwrap();
        assert!(db.accessory_purchase_list().unwrap().is_empty());
        db.delete_accessory(id).unwrap();
        assert!(db.accessories().unwrap().is_empty());
    }

    #[test]
    fn ai_answer() {
        let p = ai_prompt("HAM 40-5680-4-3-6", "fraise boule");
        assert!(p.contains("HAM 40-5680-4-3-6") && p.contains("longueur_coupe"));
        let d = parse_ai_answer(
            "nom : Fraise boule HAM Ø4\ntype : boule\ndiamètre : 4,0 mm\nlongueur_coupe : inconnu\nqueue: 6\ndents : 2\n- revêtement : TA",
        );
        assert_eq!(d.kind.as_deref(), Some("ballnose"));
        assert_eq!(d.diameter_mm, Some(4.0));
        assert_eq!(d.flute_length_mm, None);
        assert_eq!(d.shank_mm, Some(6.0));
        assert_eq!(d.flutes, Some(2));
        assert_eq!(d.coating.as_deref(), Some("TA"));
    }
}
