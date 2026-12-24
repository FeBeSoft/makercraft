//! Préremplissage par l'IA de l'utilisateur (t175).
//!
//! Deux façons de faire, au choix dans les Options : copier-coller (MakerCraft fournit la
//! consigne, l'utilisateur la colle dans son IA et recolle la réponse ; aucune connexion), ou
//! requête directe à un service compatible avec l'API « chat completions » (Mistral, OpenAI,
//! Ollama en local...). La clé est rangée dans le coffre de Windows, jamais dans les
//! préférences. La réponse attendue est la liste « clé : valeur » de `makercraft_tooldb`.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use makercraft_langue::{t, tf};
use serde::{Deserialize, Serialize};

/// Mode de l'IA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModeIa {
    /// Copier la consigne, coller la réponse (aucune connexion).
    #[default]
    CopierColler,
    /// Requête directe au service réglé.
    Directe,
}

impl ModeIa {
    pub const TOUS: [Self; 2] = [Self::CopierColler, Self::Directe];

    pub fn libelle(self) -> &'static str {
        match self {
            Self::CopierColler => t!("Copier-coller"),
            Self::Directe => t!("Requête directe"),
        }
    }
}

/// Réglages de l'IA (Options > IA).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglagesIa {
    pub mode: ModeIa,
    /// Adresse de base de l'API (sans « /chat/completions »).
    pub adresse: String,
    pub modele: String,
    /// Page web de l'IA de l'utilisateur, ouverte par « Ouvrir mon IA » en copier-coller.
    pub lien_web: String,
    /// Consigne ajoutée à celle de MakerCraft (langue, précisions...).
    pub consigne: String,
    /// Lire la page du produit (texte) avant d'interroger l'IA directe.
    pub lire_page: bool,
    /// Demander une photo du produit à l'IA.
    pub photo: bool,
}

impl Default for ReglagesIa {
    fn default() -> Self {
        Self {
            mode: ModeIa::CopierColler,
            adresse: "https://api.mistral.ai/v1".to_owned(),
            modele: "mistral-small-latest".to_owned(),
            lien_web: "https://chat.mistral.ai/".to_owned(),
            consigne: String::new(),
            lire_page: true,
            photo: true,
        }
    }
}

impl ReglagesIa {
    /// La requête directe est-elle possible (mode, adresse et modèle renseignés) ?
    pub fn directe(&self) -> bool {
        self.mode == ModeIa::Directe && !self.adresse.trim().is_empty() && !self.modele.trim().is_empty()
    }
}

const COFFRE: &str = "MakerCraft";
const COMPTE: &str = "ia-cle";

/// Clé de l'IA lue dans le coffre de Windows.
pub fn cle() -> Option<String> {
    keyring::Entry::new(COFFRE, COMPTE).ok()?.get_password().ok().filter(|s| !s.trim().is_empty())
}

/// Range la clé dans le coffre (vide : l'efface).
pub fn ranger_cle(cle: &str) -> Result<(), String> {
    let e = keyring::Entry::new(COFFRE, COMPTE).map_err(|e| e.to_string())?;
    if cle.trim().is_empty() {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(x) => Err(x.to_string()),
        }
    } else {
        e.set_password(cle.trim()).map_err(|e| e.to_string())
    }
}

/// Consigne complète : celle de la banque d'outils, la photo, et la consigne de l'utilisateur.
pub fn consigne(r: &ReglagesIa, reference: &str, lien: &str, texte: &str) -> String {
    let mut produit = String::new();
    if !lien.trim().is_empty() {
        produit.push_str(&format!("Page du produit : {}\n", lien.trim()));
    }
    produit.push_str(texte.trim());
    let mut c = makercraft_tooldb::ai_prompt(reference, &produit);
    if r.photo {
        c.push_str("\nphoto : (adresse directe d'une image du produit, en .jpg ou .png)");
    }
    if !r.consigne.trim().is_empty() {
        c.push_str(&format!("\n\n{}", r.consigne.trim()));
    }
    c
}

/// Adresse de photo trouvée dans la réponse (ligne « photo : ... »).
pub fn photo_proposee(reponse: &str) -> Option<String> {
    reponse.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        let k = k.trim().trim_start_matches(['-', '*', ' ']).to_lowercase();
        let v = v.trim();
        (k == "photo" && (v.starts_with("http://") || v.starts_with("https://"))).then(|| v.split_whitespace().next().unwrap_or(v).to_owned())
    })
}

/// Lien trouvé dans un fichier déposé : raccourci Internet (.url) ou texte.
pub fn lien_de_fichier(nom: &str, contenu: &str) -> Option<String> {
    if nom.to_lowercase().ends_with(".url") {
        return contenu.lines().find_map(|l| l.trim().strip_prefix("URL=").map(str::to_owned));
    }
    contenu.split_whitespace().find(|w| w.starts_with("http://") || w.starts_with("https://")).map(str::to_owned)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(90))).build().into()
}

/// Texte lisible d'une page web (balises retirées, 6 000 caractères au plus).
fn lire_page(lien: &str) -> Result<String, String> {
    let mut r = agent().get(lien).header("User-Agent", "MakerCraft").call().map_err(|e| e.to_string())?;
    let html = r.body_mut().with_config().limit(3_000_000).read_to_string().map_err(|e| e.to_string())?;
    Ok(texte_de_html(&html).chars().take(6000).collect())
}

/// Retire scripts, styles et balises ; garde le texte.
pub fn texte_de_html(html: &str) -> String {
    let mut out = String::new();
    let mut reste = html;
    loop {
        let bas = reste.to_lowercase();
        let (debut, fin) = match (bas.find("<script"), bas.find("<style")) {
            (Some(a), Some(b)) => (a.min(b), if a < b { "</script>" } else { "</style>" }),
            (Some(a), None) => (a, "</script>"),
            (None, Some(b)) => (b, "</style>"),
            (None, None) => break,
        };
        out.push_str(&reste[..debut]);
        match bas[debut..].find(fin) {
            Some(f) => reste = &reste[debut + f + fin.len()..],
            None => {
                reste = "";
                break;
            }
        }
    }
    out.push_str(reste);
    let mut t = String::new();
    let mut dedans = false;
    for ch in out.chars() {
        match ch {
            '<' => dedans = true,
            '>' => {
                dedans = false;
                t.push(' ');
            }
            _ if !dedans => t.push(ch),
            _ => {}
        }
    }
    let t = t.replace("&nbsp;", " ").replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lance la requête directe dans un fil à part ; le résultat arrive sur le canal.
pub fn lancer(r: &ReglagesIa, reference: &str, lien: &str, texte: &str) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    let (r, reference, lien, texte) = (r.clone(), reference.to_owned(), lien.to_owned(), texte.to_owned());
    std::thread::spawn(move || {
        let res = (|| -> Result<String, String> {
            let mut texte = texte;
            if r.lire_page && !lien.trim().is_empty() && texte.trim().is_empty() {
                texte = lire_page(lien.trim()).unwrap_or_default();
            }
            let invite = consigne(&r, &reference, &lien, &texte);
            let url = format!("{}/chat/completions", r.adresse.trim().trim_end_matches('/'));
            let corps = serde_json::json!({ "model": r.modele.trim(), "messages": [{ "role": "user", "content": invite }], "temperature": 0.1 });
            let mut req = agent().post(&url);
            if let Some(k) = cle() {
                req = req.header("Authorization", &format!("Bearer {k}"));
            }
            let mut rep = req.send_json(&corps).map_err(|e| tf!("requête refusée : {e}"))?;
            let v: serde_json::Value = rep.body_mut().read_json().map_err(|e| tf!("réponse illisible : {e}"))?;
            v["choices"][0]["message"]["content"].as_str().map(str::to_owned).ok_or_else(|| t!("réponse sans texte").to_owned())
        })();
        let _ = tx.send(res);
    });
    rx
}

/// Télécharge une image (photo proposée) ; renvoie ses octets et son extension.
pub fn telecharger_image(lien: &str) -> Result<(Vec<u8>, String), String> {
    let mut r = agent().get(lien).header("User-Agent", "MakerCraft").call().map_err(|e| e.to_string())?;
    let octets = r.body_mut().with_config().limit(15_000_000).read_to_vec().map_err(|e| e.to_string())?;
    let ext = match image::guess_format(&octets) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        _ => return Err(t!("ce n'est pas une image PNG ou JPEG").to_owned()),
    };
    Ok((octets, ext.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liens_et_photos() {
        assert_eq!(lien_de_fichier("Fraise.url", "[InternetShortcut]\r\nURL=https://www.sorotec.de/x\r\n").as_deref(), Some("https://www.sorotec.de/x"));
        assert_eq!(lien_de_fichier("notes.txt", "voir https://a.b/c pour").as_deref(), Some("https://a.b/c"));
        assert_eq!(photo_proposee("nom : X\n- photo : https://img.fr/a.jpg (vue)").as_deref(), Some("https://img.fr/a.jpg"));
        assert_eq!(photo_proposee("photo : inconnu"), None);
        let c = consigne(&ReglagesIa { consigne: "Réponds en français.".into(), ..ReglagesIa::default() }, "REF-1", "https://x.y", "fraise");
        assert!(c.contains("REF-1") && c.contains("https://x.y") && c.contains("photo :") && c.ends_with("Réponds en français."));
    }

    #[test]
    fn html_en_texte() {
        let t = texte_de_html("<html><head><style>p{}</style><script>var a=1;</script></head><body><p>Fraise&nbsp;plate</p><b>3,175</b></body></html>");
        assert_eq!(t, "Fraise plate 3,175");
    }
}
