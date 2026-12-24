//! Bibliothèques d'outils d'autres logiciels (t124) : Fusion (`.tools`, archive zip, ou `.json`)
//! et Vectric (`.vtdb`, base SQLite). On lit les outils et leurs valeurs de coupe en gardant les
//! groupes ; rien n'est jamais écrit dans le fichier d'origine.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use makercraft_langue::{t, tf, unites};
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::Value;

use crate::{Error, Result, Tool, ToolDb, UserCut};

const POUCE: f64 = 25.4;

/// Valeurs de coupe d'une bibliothèque, avec le nom de matière donné par son auteur.
#[derive(Debug, Clone, PartialEq)]
pub struct Coupe {
    pub matiere: String,
    pub valeurs: UserCut,
}

/// Outil lu dans une bibliothèque.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// Chemin du groupe (« Fraises > Bois »), vide à la racine.
    pub groupe: String,
    pub outil: Tool,
    /// Fabricant et référence, si le fichier les donne.
    pub reference: String,
    pub coupes: Vec<Coupe>,
}

/// Contenu d'un fichier de bibliothèque.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bibliotheque {
    pub outils: Vec<Import>,
    /// Outils laissés de côté (tournage, palpeurs, formes inconnues).
    pub ignores: usize,
}

fn illisible(e: impl std::fmt::Display) -> Error {
    Error::Bibliotheque(e.to_string())
}

/// Lit une bibliothèque, le format étant reconnu à son contenu.
pub fn lire(chemin: &Path) -> Result<Bibliotheque> {
    let octets = std::fs::read(chemin).map_err(illisible)?;
    let nom = chemin.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if octets.starts_with(b"SQLite format 3\0") {
        vectric(&octets)
    } else if octets.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&octets)).map_err(illisible)?;
        let mut b = Bibliotheque::default();
        for i in 0..z.len() {
            let f = z.by_index(i).map_err(illisible)?;
            if f.name().map_err(illisible)?.to_ascii_lowercase().ends_with(".json") {
                let mut texte = Vec::new();
                f.take(64 << 20).read_to_end(&mut texte).map_err(illisible)?;
                let un = fusion(&texte, &nom)?;
                b.outils.extend(un.outils);
                b.ignores += un.ignores;
            }
        }
        Ok(b)
    } else {
        fusion(&octets, &nom)
    }
}

fn identifiant(source: &str, cle: &str) -> String {
    // FNV-1a : stable d'une version à l'autre, un second import remplace donc le premier.
    let h = cle.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{source}-{h:016x}")
}

fn positif(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x > 0.0)
}

/// Bibliothèque Fusion : un tableau `data` d'outils, cotes dans l'unité de chaque outil.
pub fn fusion(octets: &[u8], groupe: &str) -> Result<Bibliotheque> {
    let octets = octets.strip_prefix(b"\xef\xbb\xbf").unwrap_or(octets);
    let racine: Value = serde_json::from_slice(octets).map_err(illisible)?;
    let Some(liste) = racine.get("data").and_then(Value::as_array) else {
        return Err(illisible(t!("ce fichier JSON n'est pas une bibliothèque d'outils Fusion")));
    };
    let mut b = Bibliotheque::default();
    for t in liste {
        match outil_fusion(t, groupe) {
            Some(o) => b.outils.push(o),
            None => b.ignores += 1,
        }
    }
    Ok(b)
}

fn outil_fusion(t: &Value, groupe: &str) -> Option<Import> {
    let texte = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").trim();
    let genre = match texte("type") {
        "flat end mill" | "face mill" => "flat",
        "ball end mill" => "ballnose",
        "bull nose end mill" => "bullnose",
        "chamfer mill" | "counter sink" | "spot drill" => "vbit",
        "tapered mill" => "tapered_ballnose",
        "drill" => "drill",
        _ => return None,
    };
    let k = if texte("unit") == "inches" { POUCE } else { 1.0 };
    let geo = |c: &str| t.get("geometry").and_then(|g| g.get(c)).and_then(Value::as_f64);
    let cote = |c: &str| positif(geo(c)).map(|v| v * k);
    let diametre = cote("DC")?;
    // TA : demi-angle au sommet ; SIG : angle complet de la pointe d'un foret.
    let angle = match genre {
        "vbit" => positif(geo("SIG")).or_else(|| positif(geo("TA")).map(|a| a * 2.0)),
        "tapered_ballnose" => positif(geo("TA")).map(|a| a * 2.0),
        "drill" => positif(geo("SIG")),
        _ => None,
    };
    let nom = [texte("description"), texte("product-id")]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or_else(|| tf!("Outil Ø {diametre:.2}"), str::to_owned);
    let coupes = t
        .get("start-values")
        .and_then(|s| s.get("presets"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let v = |c: &str| positif(p.get(c).and_then(Value::as_f64));
            // La passe n'est retenue que si l'auteur l'a activée.
            let passe = |c: &str, actif: &str| v(c).filter(|_| p.get(actif).and_then(Value::as_bool) != Some(false)).map(|x| x * k);
            let valeurs = UserCut {
                rpm: v("n"),
                feed_mm_min: v("v_f").map(|x| x * k),
                plunge_mm_min: v("v_f_plunge").map(|x| x * k),
                stepdown_mm: passe("stepdown", "use-stepdown"),
                stepover_mm: passe("stepover", "use-stepover"),
                note: None,
            };
            let matiere = p.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            (valeurs != UserCut::default()).then_some(Coupe { matiere, valeurs })
        })
        .collect();
    let cle = if texte("guid").is_empty() { format!("{groupe}/{nom}/{diametre}") } else { texte("guid").to_owned() };
    Some(Import {
        groupe: groupe.to_owned(),
        reference: [texte("vendor"), texte("product-id")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "),
        outil: Tool {
            id: identifiant("fusion", &cle),
            name: nom,
            kind: genre.to_owned(),
            diameter_mm: diametre,
            flutes: geo("NOF").map_or(2, |n| n.clamp(1.0, 20.0) as u32),
            angle_deg: angle,
            tip_diameter_mm: cote("tip-diameter"),
            flute_length_mm: cote("LCF"),
            shank_mm: cote("SFDM"),
            rpm_max: None,
        },
        coupes,
    })
}

/// Millimètres par minute pour une unité d'avance Vectric (mm/s, mm/min, m/min, po/s, po/min, pi/min).
fn avance_vectric(unite: i64) -> Option<f64> {
    [60.0, 1.0, 1000.0, POUCE * 60.0, POUCE, POUCE * 12.0].get(usize::try_from(unite).ok()?).copied()
}

fn colonne(r: &Row<'_>, nom: &str) -> Option<f64> {
    r.get::<_, Option<f64>>(nom).ok().flatten().or_else(|| r.get::<_, Option<i64>>(nom).ok().flatten().map(|v| v as f64))
}

fn mot(r: &Row<'_>, nom: &str) -> String {
    r.get::<_, Option<String>>(nom).ok().flatten().unwrap_or_default().trim().to_owned()
}

/// Base Vectric, ouverte sur une copie en lecture seule.
fn vectric(octets: &[u8]) -> Result<Bibliotheque> {
    let mut copie = octets.to_vec();
    // Une base en journal WAL demande des fichiers voisins pour s'ouvrir : la copie revient au
    // journal classique (octets 18 et 19 de l'en-tête SQLite).
    if let Some(v) = copie.get_mut(18..20) {
        v.fill(1);
    }
    let chemin = std::env::temp_dir().join(format!("makercraft-{}-{}.vtdb", std::process::id(), identifiant("v", &octets.len().to_string())));
    std::fs::write(&chemin, &copie).map_err(illisible)?;
    let lu = Connection::open_with_flags(&chemin, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(Error::from).and_then(|c| lire_vectric(&c));
    let _ = std::fs::remove_file(&chemin);
    lu
}

/// Groupe et libellé de chaque géométrie d'outil, d'après l'arbre de la bibliothèque.
fn arbre_vectric(c: &Connection) -> HashMap<String, (String, String)> {
    let mut noeuds: HashMap<String, (String, String, String)> = HashMap::new();
    let Ok(mut st) = c.prepare("SELECT id, parent_group_id, tool_geometry_id, name FROM tool_tree_entry") else {
        return HashMap::new();
    };
    if let Ok(lignes) = st.query_map([], |r| Ok((mot(r, "id"), mot(r, "parent_group_id"), mot(r, "tool_geometry_id"), mot(r, "name")))) {
        for (id, parent, geo, nom) in lignes.flatten() {
            noeuds.insert(id, (parent, geo, nom));
        }
    }
    let mut sortie = HashMap::new();
    for (parent, geo, nom) in noeuds.values().filter(|n| !n.1.is_empty()) {
        let (mut chemin, mut vus, mut p) = (Vec::new(), HashSet::new(), parent.clone());
        while let Some((suivant, _, n)) = noeuds.get(&p) {
            if !vus.insert(p.clone()) {
                break;
            }
            if !n.is_empty() {
                chemin.push(n.clone());
            }
            p = suivant.clone();
        }
        chemin.reverse();
        sortie.insert(geo.clone(), (chemin.join(" > "), nom.clone()));
    }
    sortie
}

fn lire_vectric(c: &Connection) -> Result<Bibliotheque> {
    let arbre = arbre_vectric(c);
    let mut b = Bibliotheque::default();
    let mut rang: HashMap<String, usize> = HashMap::new();
    let mut st = c.prepare("SELECT * FROM tool_geometry")?;
    let mut lignes = st.query([])?;
    while let Some(r) = lignes.next()? {
        let id = mot(r, "id");
        let (groupe, libelle) = arbre.get(&id).cloned().unwrap_or_default();
        match outil_vectric(r, &id, &libelle) {
            Some(outil) => {
                rang.insert(id, b.outils.len());
                b.outils.push(Import { groupe, outil, reference: String::new(), coupes: Vec::new() });
            }
            None => b.ignores += 1,
        }
    }
    let matieres: HashMap<String, String> = c
        .prepare("SELECT id, name FROM material")
        .and_then(|mut st| st.query_map([], |r| Ok((mot(r, "id"), mot(r, "name")))).map(|l| l.flatten().collect()))
        .unwrap_or_default();
    let mut st = c.prepare(
        "SELECT e.tool_geometry_id AS geo, e.material_id AS mat, d.* FROM tool_entity e
         JOIN tool_cutting_data d ON d.id = e.tool_cutting_data_id",
    )?;
    let mut lignes = st.query([])?;
    while let Some(r) = lignes.next()? {
        let Some(o) = rang.get(&mot(r, "geo")).and_then(|i| b.outils.get_mut(*i)) else { continue };
        let k = if colonne(r, "length_units") == Some(1.0) { POUCE } else { 1.0 };
        let avance = colonne(r, "rate_units").and_then(|u| avance_vectric(u as i64));
        let v = |n: &str| positif(colonne(r, n));
        let valeurs = UserCut {
            rpm: v("spindle_speed"),
            feed_mm_min: v("feed_rate").zip(avance).map(|(x, a)| x * a),
            plunge_mm_min: v("plunge_rate").zip(avance).map(|(x, a)| x * a),
            stepdown_mm: v("stepdown").map(|x| x * k),
            stepover_mm: v("stepover").map(|x| x * k),
            note: None,
        };
        if valeurs != UserCut::default() {
            o.coupes.push(Coupe { matiere: matieres.get(&mot(r, "mat")).cloned().unwrap_or_default(), valeurs });
        }
    }
    b.outils.sort_by(|a, z| (&a.groupe, &a.outil.name).cmp(&(&z.groupe, &z.outil.name)));
    Ok(b)
}

fn outil_vectric(r: &Row<'_>, id: &str, libelle: &str) -> Option<Tool> {
    let k = if colonne(r, "units") == Some(1.0) { POUCE } else { 1.0 };
    let cote = |n: &str| positif(colonne(r, n)).map(|v| v * k);
    let angle = positif(colonne(r, "included_angle"));
    let diametre = cote("diameter")?;
    let (genre, defaut) = match colonne(r, "tool_type")? as i64 {
        0 => ("ballnose", t!("Fraise hémisphérique")),
        1 => ("flat", t!("Fraise plate")),
        2 => ("bullnose", t!("Fraise torique")),
        3 => ("vbit", t!("Fraise en V")),
        4 if angle.is_some() => ("engraver", t!("Pointe à graver")),
        5 => ("tapered_ballnose", t!("Fraise conique à bout rond")),
        6 => ("drill", t!("Foret")),
        _ => return None,
    };
    // Le libellé peut être un modèle à remplir (« {Diameter|F} ») : on écrit alors le nôtre.
    let nom = [libelle.to_owned(), mot(r, "name_format")].into_iter().find(|n| !n.is_empty() && !n.contains('{')).unwrap_or_else(|| {
        let a = angle.filter(|_| matches!(genre, "vbit" | "engraver")).map(|a| format!(" {a:.0}°")).unwrap_or_default();
        // un nom enregistré reste en mm
        unites::avec(false, || tf!("{defaut}{a} Ø {} mm", (diametre * 100.0).round() / 100.0))
    });
    Some(Tool {
        id: identifiant("vectric", id),
        name: nom,
        kind: genre.to_owned(),
        diameter_mm: diametre,
        flutes: colonne(r, "num_flutes").map_or(2, |n| n.clamp(1.0, 20.0) as u32),
        angle_deg: angle.filter(|_| matches!(genre, "vbit" | "engraver" | "tapered_ballnose")),
        tip_diameter_mm: if genre == "tapered_ballnose" { cote("tip_radius").map(|x| x * 2.0) } else { cote("flat_diameter") },
        flute_length_mm: cote("flute_length"),
        shank_mm: None,
        rpm_max: None,
    })
}

impl ToolDb {
    /// Ajoute des outils importés aux outils personnels, le groupe étant gardé en tête du nom.
    /// Avec `coupe` (matière, machine), leurs premières valeurs deviennent des valeurs éprouvées ;
    /// `matiere_source` choisit le réglage à prendre. Rend le nombre d'outils ajoutés.
    pub fn ajouter_bibliotheque(&self, outils: &[&Import], coupe: Option<(&str, &str)>, matiere_source: Option<&str>) -> Result<usize> {
        for i in outils {
            let mut t = i.outil.clone();
            if !i.groupe.is_empty() {
                t.name = format!("{} ({})", t.name, i.groupe);
            }
            self.save_user_tool(&t)?;
            let choisie = matiere_source.map_or_else(|| i.coupes.first(), |m| i.coupes.iter().find(|c| c.matiere == m));
            if let (Some((matiere, machine)), Some(c)) = (coupe, choisie) {
                let note = Some(if c.matiere.is_empty() { t!("Valeurs importées").to_owned() } else { tf!("Valeurs importées : {}", c.matiere) });
                self.save_user_cut(&t.id, matiere, machine, &UserCut { note, ..c.valeurs.clone() })?;
            }
        }
        Ok(outils.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T, E: std::fmt::Display>(r: std::result::Result<T, E>) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("{e}"),
        }
    }

    const FUSION: &str = r#"{"data":[
      {"type":"flat end mill","unit":"inches","guid":"a","description":"Plate 1/8","vendor":"Marque","product-id":"P1",
       "geometry":{"DC":0.125,"NOF":2,"LCF":0.5,"SFDM":0.125},
       "start-values":{"presets":[{"name":"Bois","n":12000,"v_f":40,"v_f_plunge":10,"stepdown":0.1,"use-stepdown":true,"stepover":0.05,"use-stepover":false}]}},
      {"type":"chamfer mill","unit":"millimeters","guid":"b","description":"V 90","geometry":{"DC":6,"NOF":2,"TA":45,"tip-diameter":0.2}},
      {"type":"probe","unit":"millimeters","geometry":{"DC":3}}]}"#;

    #[test]
    fn fusion_en_pouces() {
        let b = ok(fusion(FUSION.as_bytes(), "Atelier"));
        assert_eq!((b.outils.len(), b.ignores), (2, 1));
        let (p, v) = (&b.outils[0], &b.outils[1]);
        assert!((p.outil.diameter_mm - 3.175).abs() < 1e-9);
        assert_eq!(p.reference, "Marque P1");
        let c = &p.coupes[0].valeurs;
        assert!((c.feed_mm_min.unwrap_or(0.0) - 1016.0).abs() < 1e-6);
        assert!((c.stepdown_mm.unwrap_or(0.0) - 2.54).abs() < 1e-9);
        assert_eq!(c.stepover_mm, None);
        assert_eq!(v.outil.angle_deg, Some(90.0));
    }

    #[test]
    fn vectric_avec_groupes() {
        let d = std::env::temp_dir().join(format!("mc-vtdb-{}", std::process::id()));
        ok(std::fs::create_dir_all(&d));
        let f = d.join("outils.vtdb");
        let _ = std::fs::remove_file(&f);
        let c = ok(Connection::open(&f));
        ok(c.execute_batch(
            "CREATE TABLE tool_geometry(id TEXT, name_format TEXT, tool_type INTEGER, units INTEGER, diameter REAL, included_angle REAL,
               flat_diameter REAL, tip_radius REAL, num_flutes INTEGER, flute_length REAL);
             CREATE TABLE tool_cutting_data(id TEXT, rate_units INTEGER, feed_rate REAL, plunge_rate REAL, spindle_speed INTEGER,
               length_units INTEGER, stepdown REAL, stepover REAL);
             CREATE TABLE tool_entity(id TEXT, material_id TEXT, machine_id TEXT, tool_geometry_id TEXT, tool_cutting_data_id TEXT);
             CREATE TABLE tool_tree_entry(id TEXT, parent_group_id TEXT, tool_geometry_id TEXT, name TEXT);
             CREATE TABLE material(id TEXT, name TEXT);
             INSERT INTO tool_geometry VALUES('g1','{Tool Type} {Diameter|F}',1,1,0.25,NULL,NULL,NULL,2,1.0),('g2','V 60',3,0,6,60,0,NULL,2,NULL),('g3','x',9,0,6,0,0,0,1,1);
             INSERT INTO tool_cutting_data VALUES('d1',4,100,30,18000,1,0.125,0.1);
             INSERT INTO material VALUES('m1','MDF');
             INSERT INTO tool_entity VALUES('e1','m1',NULL,'g1','d1');
             INSERT INTO tool_tree_entry VALUES('t0',NULL,NULL,'Bois'),('t1','t0',NULL,'Plates'),('t2','t1','g1',NULL);",
        ));
        drop(c);
        let b = ok(lire(&f));
        assert_eq!((b.outils.len(), b.ignores), (2, 1));
        let Some(p) = b.outils.iter().find(|o| o.outil.kind == "flat") else { panic!("fraise plate absente") };
        assert_eq!((p.groupe.as_str(), p.outil.name.as_str()), ("Bois > Plates", "Fraise plate Ø 6.35 mm"));
        assert_eq!(p.coupes[0].matiere, "MDF");
        assert!((p.coupes[0].valeurs.feed_mm_min.unwrap_or(0.0) - 2540.0).abs() < 1e-6);

        let db = ok(ToolDb::open(&d.join("banque")));
        let n = ok(db.ajouter_bibliotheque(&[p], None, None));
        assert_eq!(n, 1);
        assert_eq!(ok(db.tool(&p.outil.id)).name, "Fraise plate Ø 6.35 mm (Bois > Plates)");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn autre_json_refuse() {
        assert!(fusion(b"{}", "").is_err());
    }
}
