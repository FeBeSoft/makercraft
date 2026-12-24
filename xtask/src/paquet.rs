//! Paquet d'une version : `makercraft.exe`, l'aide compilée (mdBook), le projet d'exemple, la
//! licence et le LISEZMOI, dans un dossier puis un zip dont les chemins commencent par ce
//! dossier. Le résultat se teste avant toute publication ; cette commande ne publie rien.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

/// Valeur entre guillemets de la première ligne qui commence par `debut`.
fn valeur<'a>(texte: &'a str, debut: &str) -> Option<&'a str> {
    texte.lines().find_map(|l| l.trim().strip_prefix(debut)).and_then(|l| l.split('"').nth(1))
}

/// Nom du dossier et du zip : « 0.1.2 » et « bêta 20261206 » donnent
/// `MakerCraft-v0.1.2-beta.20261206-windows-x64`.
fn nom_paquet(version: &str, etape: &str) -> String {
    let e = etape.trim().replace('ê', "e").replace(' ', ".");
    let suite = if e.is_empty() { String::new() } else { format!("-{e}") };
    format!("MakerCraft-v{version}{suite}-windows-x64")
}

/// Empreinte SHA-1 du certificat de signature de code (magasin Windows de l'utilisateur, où
/// SimplySign Desktop expose le certificat Certum), lue dans la variable `FEBE_SIGNATURE`.
/// Vide ou absente : pas de signature, le paquet se fait comme avant.
const VAR_EMPREINTE: &str = "FEBE_SIGNATURE";
/// Chemin de signtool.exe (Windows SDK) si signtool n'est pas dans le PATH.
const VAR_SIGNTOOL: &str = "FEBE_SIGNTOOL";
/// Serveur d'horodatage Certum : la signature reste valable après l'expiration du certificat.
const HORODATAGE: &str = "http://time.certum.pl";

/// Arguments de signtool pour signer `exe` avec le certificat d'empreinte `empreinte`.
fn args_signature(empreinte: &str, exe: &Path) -> Vec<String> {
    let mut a: Vec<String> =
        ["sign", "/sha1", empreinte, "/fd", "sha256", "/tr", HORODATAGE, "/td", "sha256"].iter().map(|s| s.to_string()).collect();
    a.extend(["/d".into(), "MakerCraft".into(), "/du".into(), "https://makercraft.fe-be.fr".into()]);
    a.push(exe.display().to_string());
    a
}

/// Signe puis vérifie `exe` si un certificat est configuré ; sinon le dit et continue.
fn signer(exe: &Path, sans_signature: bool) -> Result<(), String> {
    let empreinte = std::env::var(VAR_EMPREINTE).unwrap_or_default().replace(' ', "");
    if sans_signature || empreinte.is_empty() {
        println!(
            "Signature : non faite ({}), makercraft.exe n'est pas signé.",
            if sans_signature { "--sans-signature" } else { "FEBE_SIGNATURE vide" }
        );
        return Ok(());
    }
    let outil = std::env::var(VAR_SIGNTOOL).unwrap_or_else(|_| "signtool".into());
    let lancer = |args: &[String]| -> Result<(), String> {
        let st = Command::new(&outil).args(args).status().map_err(|e| format!("{outil} : {e} (Windows SDK, ou chemin dans {VAR_SIGNTOOL})"))?;
        if st.success() { Ok(()) } else { Err(format!("{outil} {} : échec", args[0])) }
    };
    lancer(&args_signature(&empreinte, exe))?;
    lancer(&["verify".into(), "/pa".into(), exe.display().to_string()])?;
    println!("Signature : makercraft.exe signé et vérifié.");
    Ok(())
}

fn io(p: &Path) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |e| format!("{} : {e}", p.display())
}

fn lire(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(io(p))
}

/// Fichiers d'un dossier, sous-dossiers compris, dans un ordre stable.
fn fichiers(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut pile = vec![dir.to_path_buf()];
    while let Some(d) = pile.pop() {
        for e in std::fs::read_dir(&d).map_err(io(&d))? {
            let p = e.map_err(io(&d))?.path();
            if p.is_dir() { pile.push(p) } else { out.push(p) }
        }
    }
    out.sort();
    Ok(out)
}

fn copier(de: &Path, vers: &Path) -> Result<(), String> {
    if let Some(d) = vers.parent() {
        std::fs::create_dir_all(d).map_err(io(d))?;
    }
    std::fs::copy(de, vers).map(|_| ()).map_err(io(de))
}

fn copier_dossier(de: &Path, vers: &Path) -> Result<usize, String> {
    let l = fichiers(de)?;
    for f in &l {
        let rel = f.strip_prefix(de).map_err(|e| e.to_string())?;
        copier(f, &vers.join(rel))?;
    }
    Ok(l.len())
}

/// Zippe `dossier` sous son propre nom, avec des chemins à barres obliques.
fn zipper(dossier: &Path, nom: &str, zip: &Path) -> Result<(), String> {
    let mut z = zip::ZipWriter::new(File::create(zip).map_err(io(zip))?);
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for f in fichiers(dossier)? {
        let rel = f.strip_prefix(dossier).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        z.start_file(format!("{nom}/{rel}"), opt).map_err(|e| e.to_string())?;
        z.write_all(&std::fs::read(&f).map_err(io(&f))?).map_err(io(zip))?;
    }
    z.finish().map(|_| ()).map_err(|e| e.to_string())
}

pub fn paquet(root: &Path, args: &[String]) -> Result<(), String> {
    let mut sortie = root.join("_essais").join("release");
    let mut remplacer = false;
    let mut sans_signature = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--remplacer" => remplacer = true,
            "--sans-signature" => sans_signature = true,
            "--dossier" => sortie = PathBuf::from(it.next().ok_or("--dossier attend un chemin")?),
            x => return Err(format!("option inconnue : {x}")),
        }
    }
    let cargo = lire(&root.join("Cargo.toml"))?;
    let version = valeur(&cargo, "version = ").ok_or("version absente de Cargo.toml")?;
    let about = lire(&root.join("apps/makercraft/src/about.rs"))?;
    let etape = valeur(&about, "pub const STAGE").ok_or("STAGE absent de about.rs")?;
    let nom = nom_paquet(version, etape);

    let exe = root.join("target/release/makercraft.exe");
    if !exe.is_file() {
        return Err(format!("absent : {} (cargo build --release -p makercraft)", exe.display()));
    }
    let dst = sortie.join(&nom);
    let zip = sortie.join(format!("{nom}.zip"));
    if (dst.exists() || zip.exists()) && !remplacer {
        return Err(format!("{nom} existe déjà dans {} : changer de version (Cargo.toml, STAGE) ou ajouter --remplacer", sortie.display()));
    }

    let livres = ["aide", "aide-en"];
    for l in livres {
        let ok =
            Command::new("mdbook").arg("build").arg(root.join("docs").join(l)).status().map_err(|e| format!("mdbook : {e} (cargo install mdbook)"))?;
        if !ok.success() {
            return Err(format!("mdbook : le livre docs/{l} ne se compile pas"));
        }
    }
    if dst.exists() {
        std::fs::remove_dir_all(&dst).map_err(io(&dst))?;
    }
    copier(&exe, &dst.join("makercraft.exe"))?;
    signer(&dst.join("makercraft.exe"), sans_signature)?;
    copier(&root.join("LICENSE"), &dst.join("LICENSE"))?;
    copier(&root.join("docs/paquet/exemple-porte-cles.mkc"), &dst.join("exemple-porte-cles.mkc"))?;
    let lisezmoi = lire(&root.join("docs/paquet/LISEZMOI.txt"))?.replace("{VERSION}", &format!("v{version} {etape}"));
    let p = dst.join("LISEZMOI.txt");
    std::fs::write(&p, lisezmoi).map_err(io(&p))?;
    let mut n = 0;
    for l in livres {
        n += copier_dossier(&root.join("docs").join(l).join("book"), &dst.join(l))?;
        if !dst.join(l).join("index.html").is_file() {
            return Err(format!("{l}/index.html absent du livre compilé"));
        }
    }
    copier_dossier(&root.join("langues"), &dst.join("langues"))?;
    zipper(&dst, &nom, &zip)?;
    let taille = std::fs::metadata(&zip).map_err(io(&zip))?.len() as f64 / 1e6;
    println!("{}\n{taille:.1} Mo, aide comprise ({n} fichiers). À tester avant de publier.", zip.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_valeurs() {
        assert_eq!(nom_paquet("0.1.2", "bêta 20261206"), "MakerCraft-v0.1.2-beta.20261206-windows-x64");
        assert_eq!(nom_paquet("0.2.0", ""), "MakerCraft-v0.2.0-windows-x64");
        assert_eq!(valeur("[a]\nversion = \"0.1.2\"\n", "version = "), Some("0.1.2"));
        assert_eq!(valeur("pub const STAGE: &str = \"bêta 1\";", "pub const STAGE"), Some("bêta 1"));
        assert_eq!(valeur("rien", "version = "), None);
    }

    #[test]
    fn arguments_de_signtool() {
        let a = args_signature("AB12", Path::new("m.exe"));
        assert_eq!(a[..3], ["sign", "/sha1", "AB12"]);
        assert!(a.windows(2).any(|w| w == ["/tr", HORODATAGE]));
        assert_eq!(a.last().map(String::as_str), Some("m.exe"));
    }

    #[test]
    fn zip_avec_sous_dossiers() {
        let d = std::env::temp_dir().join(format!("mc-paquet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let src = d.join("src");
        let r = (|| -> Result<Vec<String>, String> {
            std::fs::create_dir_all(src.join("aide/css")).map_err(io(&src))?;
            std::fs::write(src.join("a.txt"), "a").map_err(io(&src))?;
            std::fs::write(src.join("aide/css/b.css"), "b").map_err(io(&src))?;
            let z = d.join("p.zip");
            zipper(&src, "P", &z)?;
            let a = zip::ZipArchive::new(File::open(&z).map_err(io(&z))?).map_err(|e| e.to_string())?;
            a.file_names().map(|n| n.map(|n| n.into_owned()).map_err(|e| e.to_string())).collect()
        })();
        let _ = std::fs::remove_dir_all(&d);
        let mut noms = r.unwrap_or_else(|e| panic!("{e}"));
        noms.sort();
        assert_eq!(noms, ["P/a.txt", "P/aide/css/b.css"]);
    }
}
