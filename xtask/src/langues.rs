//! Fichiers de langue : `cargo xtask langues` relève les textes du code, remet `langues/en.tsv` et
//! `langues/modele.tsv` à jour et dit ce qui manque. `--verifier` n'écrit rien et échoue s'il
//! manque un texte anglais ou si une ligne est refusée. `--essai [dossier]` écrit une fausse langue,
//! aux textes allongés de 40 %, pour repérer ce qui déborde ou n'est pas traduisible.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use makercraft_langue::fichier::{Fichier, decoder, textes_banque, textes_typst};
use makercraft_langue_modele::releve;

type Cle = (String, String);

/// En-tête du modèle, à remplir par la personne qui traduit.
const MODELE: &str = "\u{feff}# langue : nom de la langue, dans cette langue\n# auteur : ton nom ou ton pseudo\n# pluriel : un\n# decimale : ,\ncontexte\tfrançais\tanglais\ttraduction\n";
const ANGLAIS: &str = "\u{feff}# langue : English\n# pluriel : un\n# decimale : .\ncontexte\tfrançais\tanglais\n";

/// Relève les textes d'un fichier qui n'est pas du Rust.
type Lecteur = fn(&str) -> Vec<String>;

fn io(p: &Path) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |e| format!("{} : {e}", p.display())
}

fn sources(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut v = std::fs::read_dir(dir).map_err(io(dir))?.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>().map_err(io(dir))?;
    v.sort();
    for p in v {
        if p.is_dir() {
            sources(&p, ext, out)?;
        } else if p.extension().is_some_and(|e| e == ext) {
            out.push(p);
        }
    }
    Ok(())
}

/// Textes du code, dans l'ordre des fichiers, sans doublon.
fn textes(root: &Path) -> Result<Vec<Cle>, String> {
    let mut v = Vec::new();
    for d in ["apps/makercraft/src", "crates/ui", "crates/ext"] {
        sources(&root.join(d), "rs", &mut v)?;
    }
    let mut vus = HashSet::new();
    let mut out = Vec::new();
    for p in v {
        let source = std::fs::read_to_string(&p).map_err(io(&p))?;
        for t in releve(&source).map_err(|e| format!("{} : {e}", p.display()))? {
            let cle = (t.contexte, t.cle);
            // rien à traduire dans « Ø {1} » ou « - »
            if cle.1.chars().any(char::is_alphabetic) && vus.insert(cle.clone()) {
                out.push(cle);
            }
        }
    }
    // hors du code : modèles de fiches imprimées et noms de la banque livrée
    let hors: [(&str, &str, &str, Lecteur); 4] = [
        ("crates/ext/fiches/modeles", "typ", "", textes_typst),
        ("banque/tools", "toml", "banque", textes_banque),
        ("banque/profils", "toml", "banque", textes_banque),
        ("banque", "toml", "banque", textes_banque),
    ];
    for (dossier, ext, contexte, relever) in hors {
        let mut v = Vec::new();
        sources(&root.join(dossier), ext, &mut v)?;
        // les références de fabricants ne s'affichent pas
        for p in v.iter().filter(|p| !p.components().any(|c| c.as_os_str() == "references")) {
            for t in relever(&std::fs::read_to_string(p).map_err(io(p))?) {
                let cle = (contexte.to_owned(), t);
                if vus.insert(cle.clone()) {
                    out.push(cle);
                }
            }
        }
    }
    Ok(out)
}

fn lire(p: &Path) -> Result<Fichier, String> {
    let code = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let texte = decoder(&std::fs::read(p).map_err(io(p))?).ok_or_else(|| format!("{} : ni UTF-8, ni UTF-16", p.display()))?;
    Ok(Fichier::lire(&texte, code))
}

/// Une case, sans tabulation ni retour à la ligne.
fn case(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
}

/// Texte allongé et accentué, valeurs insérées et formes du pluriel gardées.
fn allonger(s: &str) -> String {
    s.split('|')
        .map(|forme| {
            let mut out = String::from("[");
            let (mut dans, mut lettres) = (false, 0);
            for c in forme.chars() {
                match c {
                    '{' => dans = true,
                    '}' => dans = false,
                    _ => {}
                }
                out.push(if dans { c } else { match c { 'a' => 'á', 'e' => 'ë', 'o' => 'ö', 'u' => 'ü', c => c } });
                lettres += usize::from(!dans && c.is_alphabetic());
            }
            // des mots courts, pour que la coupure des lignes se fasse comme dans une vraie langue
            (0..(lettres * 2).div_ceil(5)).for_each(|i| out.push(if i % 6 == 0 && i > 0 { ' ' } else { '~' }));
            out.push(']');
            out
        })
        .collect::<Vec<_>>()
        .join("|")
}

pub fn essai(root: &Path, dossier: PathBuf) -> Result<(), String> {
    let en = lire(&root.join("langues/en.tsv"))?;
    let mut out = String::from("\u{feff}# langue : Essai long\n# auteur : xtask\n# pluriel : un\n# decimale : ,\ncontexte\tfrançais\tanglais\ttraduction\n");
    for l in &en.lignes {
        out.push_str(&format!("{}\t{}\t{}\t{}\n", l.contexte, case(&l.francais), case(&l.traduction), case(&allonger(&l.traduction))));
    }
    std::fs::create_dir_all(&dossier).map_err(io(&dossier))?;
    let p = dossier.join("xx.tsv");
    std::fs::write(&p, out).map_err(io(&p))?;
    println!("{} écrit.", p.display());
    Ok(())
}

pub fn langues(root: &Path, verifier: bool) -> Result<(), String> {
    let dir = root.join("langues");
    let textes = textes(root)?;
    let connus: HashSet<&Cle> = textes.iter().collect();
    let mut noms: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(io(&dir))?.flatten().map(|e| e.path()).collect();
    noms.sort();
    noms.retain(|p| p.extension().is_some_and(|e| e == "tsv") && p.file_stem().is_some_and(|s| s != "modele"));
    let mut souci = false;
    let mut anglais = HashMap::new();
    for p in &noms {
        let f = lire(p)?;
        let nom = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let faits: HashMap<Cle, String> = f.lignes.into_iter().map(|l| ((l.contexte, l.francais), l.traduction)).collect();
        let manque: Vec<&Cle> = textes.iter().filter(|c| !faits.contains_key(*c)).collect();
        let vieux = faits.keys().filter(|c| !connus.contains(c)).count();
        println!("{nom} : {} textes sur {}, {} à traduire, {vieux} disparus du code", textes.len() - manque.len(), textes.len(), manque.len());
        manque.iter().take(8).for_each(|(_, t)| println!("   manque : {}", case(t)));
        f.refus.iter().for_each(|(l, r)| println!("   ligne {l} refusée : {r}"));
        souci |= !f.refus.is_empty() || (nom == "en.tsv" && !manque.is_empty());
        if nom == "en.tsv" {
            // réécrire effacerait les lignes refusées
            if !verifier && !f.refus.is_empty() {
                return Err("en.tsv : corriger d'abord les lignes refusées".into());
            }
            anglais = faits;
        }
    }
    if verifier {
        return if souci { Err("langues : textes manquants ou lignes refusées".into()) } else { Ok(()) };
    }
    let (mut en, mut modele) = (ANGLAIS.to_owned(), MODELE.to_owned());
    for c in &textes {
        let ligne = format!("{}\t{}\t{}", c.0, case(&c.1), anglais.get(c).map(|a| case(a)).unwrap_or_default());
        en.push_str(&format!("{ligne}\n"));
        modele.push_str(&format!("{ligne}\t\n"));
    }
    for (nom, texte) in [("en.tsv", en), ("modele.tsv", modele)] {
        let p = dir.join(nom);
        std::fs::write(&p, texte).map_err(io(&p))?;
    }
    println!("en.tsv et modele.tsv écrits.");
    Ok(())
}
