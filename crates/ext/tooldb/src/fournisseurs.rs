//! Fournisseurs de l'atelier (0.1.2) : une liste partagée par les outils, les accessoires et
//! les commandes, à la place du texte libre saisi jusque-là.
//!
//! Les fiches gardent le nom du fournisseur : la table ne fait que proposer la liste (avec
//! « Ajouter... » en tête dans l'assistant de réception) et ranger son site et une remarque. À
//! l'ouverture, les noms déjà saisis dans les fiches, les accessoires et les commandes y sont
//! repris une fois pour toutes.

use makercraft_langue::{t, tf};
use rusqlite::params;

use crate::{Error, Result, ToolDb};

/// Fournisseur de la liste.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    /// Adresse du site (vide si inconnue).
    pub site: String,
    pub note: String,
}

impl ToolDb {
    /// Table des fournisseurs et reprise des noms existants (appelé à l'ouverture).
    pub(crate) fn init_suppliers(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS perso.supplier(
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 site TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '');
             INSERT OR IGNORE INTO perso.supplier(name)
                 SELECT DISTINCT TRIM(supplier) FROM perso.stock_item WHERE TRIM(supplier)<>''
                 UNION SELECT DISTINCT TRIM(supplier) FROM perso.stock_order WHERE TRIM(supplier)<>''
                 UNION SELECT DISTINCT TRIM(supplier) FROM perso.accessory WHERE TRIM(supplier)<>'';",
        )?;
        Ok(())
    }

    /// Fournisseurs par ordre alphabétique.
    pub fn suppliers(&self) -> Result<Vec<Supplier>> {
        let mut st = self.conn.prepare("SELECT id, name, site, note FROM perso.supplier ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], |r| Ok(Supplier { id: r.get(0)?, name: r.get(1)?, site: r.get(2)?, note: r.get(3)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Ajoute (id 0) ou met à jour un fournisseur ; renvoie son id. Un nom déjà pris (sans
    /// tenir compte des majuscules) est refusé à l'ajout.
    pub fn save_supplier(&self, s: &Supplier) -> Result<i64> {
        let name = s.name.trim();
        if name.is_empty() {
            return Err(Error::Stock(t!("nom de fournisseur vide").into()));
        }
        if s.id == 0 {
            let n = self.conn.execute("INSERT OR IGNORE INTO perso.supplier(name, site, note) VALUES(?1,?2,?3)", params![name, s.site.trim(), s.note])?;
            if n == 0 {
                return Err(Error::Stock(tf!("le fournisseur « {name} » existe déjà")));
            }
            Ok(self.conn.last_insert_rowid())
        } else {
            self.conn.execute("UPDATE perso.supplier SET name=?2, site=?3, note=?4 WHERE id=?1", params![s.id, name, s.site.trim(), s.note])?;
            Ok(s.id)
        }
    }

    /// Ajoute le nom à la liste s'il n'y est pas (saisie libre d'une fiche ou d'un accessoire).
    pub(crate) fn ensure_supplier(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if !name.is_empty() {
            self.conn.execute("INSERT OR IGNORE INTO perso.supplier(name) VALUES(?1)", [name])?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::magasin::tests::{db, reception};

    use super::*;

    #[test]
    fn suppliers_are_listed_once() {
        let db = db();
        db.receive(&reception(1, "A"), "2026-12-06").unwrap();
        assert_eq!(db.suppliers().unwrap().len(), 1, "Sorotec repris de la réception");
        let id = db.save_supplier(&Supplier { name: "  Amazon ".into(), site: "https://www.amazon.fr".into(), ..Supplier::default() }).unwrap();
        assert!(db.save_supplier(&Supplier { name: "sorotec".into(), ..Supplier::default() }).is_err(), "même nom");
        assert!(db.save_supplier(&Supplier::default()).is_err(), "nom vide");
        let all = db.suppliers().unwrap();
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Amazon", "Sorotec"]);
        assert_eq!(all[0].id, id);
    }
}
