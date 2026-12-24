//! Texte différent sur chaque copie (t151) : un modèle comme « !!nom!! », une liste collée ou lue
//! dans un fichier, et une ligne de la liste par copie de la plaque. Le dessin ne porte que le
//! premier texte ; les autres sont calculés avec les parcours.
//!
//! L'idée du modèle rempli ligne par ligne vient des outils de production de plaquettes ; le code
//! est écrit pour MakerCraft.

use makercraft_langue::tf;
use makercraft_c2d::Contour;
use makercraft_dao::Sketch;
use makercraft_dao::text::{self, Align, Font, Support, TextSpec};
use makercraft_geom::{Bounds2, Vec2};
use makercraft_mkc::{SerieTexte, SupportTexte};

use super::toolpaths::Drawing;

/// Lignes au plus dans une liste.
pub(super) const MAX_LIGNES: usize = 500;

/// Champs `!!...!!` d'un modèle, dans l'ordre et sans doublon.
pub(super) fn champs_du(modele: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // les morceaux de rang impair sont entre deux marques ; le dernier n'est pas refermé
    let v: Vec<&str> = modele.split("!!").collect();
    for c in v.iter().take(v.len().saturating_sub(1)).skip(1).step_by(2) {
        let c = c.trim().to_lowercase();
        if !c.is_empty() && !c.contains('\n') && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Modèle rempli avec une ligne de la liste.
pub(super) fn remplir(modele: &str, champs: &[String], ligne: &[String]) -> String {
    let v: Vec<&str> = modele.split("!!").collect();
    let mut out = String::new();
    for (i, m) in v.iter().enumerate() {
        let cle = m.trim().to_lowercase();
        if i % 2 == 1 && i + 1 < v.len() && !cle.is_empty() && !m.contains('\n') {
            let k = champs.iter().position(|c| *c == cle);
            out.push_str(k.and_then(|k| ligne.get(k)).map_or("", String::as_str));
        } else {
            // marque seule : elle reste écrite
            if i % 2 == 1 {
                out.push_str("!!");
            }
            out.push_str(m);
            if i % 2 == 1 && i + 1 < v.len() {
                out.push_str("!!");
            }
        }
    }
    out
}

/// Cellules d'une ligne, guillemets doubles compris.
fn cellules(ligne: &str, sep: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut entre = false;
    let mut it = ligne.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if entre && it.peek() == Some(&'"') => {
                it.next();
                if let Some(d) = out.last_mut() {
                    d.push('"');
                }
            }
            '"' => entre = !entre,
            c if c == sep && !entre => out.push(String::new()),
            c => {
                if let Some(d) = out.last_mut() {
                    d.push(c);
                }
            }
        }
    }
    out.iter().map(|c| c.trim().to_owned()).collect()
}

/// Liste collée ou lue (une ligne par pièce, colonnes séparées par « ; », tabulation ou « , »).
/// Une première ligne qui nomme un champ du modèle est un titre ; sinon les colonnes suivent
/// l'ordre des champs dans le modèle.
pub(super) fn lire_liste(liste: &str, modele: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let demandes = champs_du(modele);
    let lignes: Vec<&str> = liste.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).collect();
    let premiere = lignes.first().copied().unwrap_or_default();
    // une virgule dans une liste à un seul champ fait partie du texte
    let sep = [';', '\t', ','].into_iter().find(|s| premiere.contains(*s) && (*s != ',' || demandes.len() > 1)).unwrap_or(';');
    let mut table: Vec<Vec<String>> = lignes.iter().take(MAX_LIGNES + 1).map(|l| cellules(l, sep)).collect();
    let titres: Vec<String> = table.first().map(|l| l.iter().map(|c| c.to_lowercase()).collect()).unwrap_or_default();
    let champs = if titres.iter().any(|t| demandes.contains(t)) {
        table.remove(0);
        titres
    } else {
        demandes
    };
    table.truncate(MAX_LIGNES);
    (champs, table)
}

/// Texte d'un fichier : UTF-8, sinon Windows-1252 (CSV d'Excel en français).
pub(super) fn texte_de(b: &[u8]) -> String {
    std::str::from_utf8(b).map_or_else(
        |_| {
            b.iter()
                .map(|c| match c {
                    0x80 => '€',
                    0x8c => 'Œ',
                    0x92 => '’',
                    0x9c => 'œ',
                    c => char::from(*c),
                })
                .collect()
        },
        ToOwned::to_owned,
    )
}

fn nom_police(f: &Font) -> String {
    match f {
        Font::Stroke(i) => format!("trait:{}", text::stroke_fonts().nth(*i).unwrap_or_default()),
        Font::Stencil(i) => format!("pochoir:{}", text::stencil_fonts().nth(*i).unwrap_or_default()),
        Font::System(n) => format!("poste:{n}"),
    }
}

fn police(nom: &str) -> Option<Font> {
    let (genre, n) = nom.split_once(':')?;
    match genre {
        "trait" => text::stroke_fonts().position(|f| f == n).map(Font::Stroke),
        "pochoir" => text::stencil_fonts().position(|f| f == n).map(Font::Stencil),
        "poste" => Some(Font::System(n.to_owned())),
        _ => None,
    }
}

/// Série à garder dans le projet.
pub(super) fn garder(spec: &TextSpec, calque: &str, champs: Vec<String>, lignes: Vec<Vec<String>>, debut: usize) -> SerieTexte {
    SerieTexte {
        layer: calque.to_owned(),
        text: spec.text.clone(),
        font: nom_police(&spec.font),
        height: spec.height,
        spacing: spec.spacing,
        align: match spec.align {
            Align::Left => -1,
            Align::Center => 0,
            Align::Right => 1,
        },
        support: match &spec.support {
            Support::Line(angle) => SupportTexte::Droit { angle: *angle },
            Support::Circle { radius, bottom } => SupportTexte::Cercle { rayon: *radius, bas: *bottom },
            Support::Path { points, closed, flip } => {
                SupportTexte::Trace { points: points.iter().map(|p| [p.x, p.y]).collect(), ferme: *closed, retourne: *flip }
            }
        },
        center: [spec.center.x, spec.center.y],
        lift: spec.lift,
        fields: champs,
        rows: lignes,
        first: debut,
    }
}

/// Réglages du texte d'une série ; aucun si sa police a disparu.
pub(super) fn reglages(s: &SerieTexte) -> Option<TextSpec> {
    Some(TextSpec {
        text: s.text.clone(),
        font: police(&s.font)?,
        height: s.height,
        spacing: s.spacing,
        align: match s.align {
            i32::MIN..=-1 => Align::Left,
            0 => Align::Center,
            1.. => Align::Right,
        },
        support: match &s.support {
            SupportTexte::Droit { angle } => Support::Line(*angle),
            SupportTexte::Cercle { rayon, bas } => Support::Circle { radius: *rayon, bottom: *bas },
            SupportTexte::Trace { points, ferme, retourne } => {
                Support::Path { points: points.iter().map(|p| Vec2::new(p[0], p[1])).collect(), closed: *ferme, flip: *retourne }
            }
        },
        center: Vec2::new(s.center[0], s.center[1]),
        lift: s.lift,
    })
}

fn bornes(v: &[Contour]) -> Bounds2 {
    let mut b = Bounds2::default();
    for p in v.iter().flat_map(|c| &c.points) {
        b.include(*p);
    }
    b
}

/// Déplacement du texte d'une série dans le dessin depuis sa pose (nul s'il a été modifié).
pub(super) fn ecart(s: &SerieTexte, dessin: &Sketch) -> Vec2 {
    let Some((spec, l)) = reglages(s).zip(s.rows.get(s.first)) else { return Vec2::ZERO };
    // sur un tracé, c'est lui qui place le texte
    if matches!(spec.support, Support::Path { .. }) {
        return Vec2::ZERO;
    }
    let Ok((v, _)) = text::trace(&TextSpec { text: remplir(&s.text, &s.fields, l), ..spec }) else { return Vec2::ZERO };
    let (mut a, mut b) = (Bounds2::default(), Bounds2::default());
    v.iter().flat_map(|q| &q.points).for_each(|p| a.include(*p));
    dessin.contours(&s.layer, super::toolpaths::TOLERANCE).iter().flat_map(|q| &q.points).for_each(|p| b.include(*p));
    if a.is_empty() || b.is_empty() || ((a.max - a.min) - (b.max - b.min)).length() > 0.1 { Vec2::ZERO } else { b.min - a.min }
}

/// Contours propres à chaque copie, par calque. Le rang 0 est le dessin.
#[derive(Debug, Default)]
pub(super) struct Variantes(Vec<(String, Vec<Vec<Contour>>)>);

impl Variantes {
    /// Textes des `n` copies, dessin compris, et remarques.
    pub(super) fn calculer(series: &[SerieTexte], dessin: &Drawing, n: usize) -> (Self, Vec<String>) {
        let mut out = Vec::new();
        let mut remarques = Vec::new();
        if n < 2 {
            return (Self(out), remarques);
        }
        for s in series {
            let poses = dessin.contours(std::slice::from_ref(&s.layer));
            // texte effacé du dessin : la série n'a plus d'objet
            if poses.is_empty() {
                continue;
            }
            let Some(spec) = reglages(s) else {
                remarques.push(tf!("Texte par copie « {} » : police introuvable, toutes les copies portent le même texte", s.layer));
                continue;
            };
            let trace = |k: usize| -> Result<Vec<Contour>, String> {
                let Some(l) = s.rows.get(s.first + k) else { return Ok(Vec::new()) };
                let t = remplir(&s.text, &s.fields, l);
                if t.trim().is_empty() {
                    return Ok(Vec::new());
                }
                let v = text::trace(&TextSpec { text: t, ..spec.clone() })?.0;
                Ok(v.into_iter().map(|q| Contour { points: q.points, closed: q.closed }).collect())
            };
            // le texte a pu être déplacé avec le dessin : les autres suivent du même écart
            let (a, b) = match trace(0) {
                Ok(v) => (bornes(&v), bornes(&poses)),
                Err(e) => {
                    remarques.push(tf!("Texte par copie « {} » : {e}", s.layer));
                    continue;
                }
            };
            let taille = |b: &Bounds2| b.max - b.min;
            if a.is_empty() || (taille(&a) - taille(&b)).length() > 0.1 {
                remarques.push(tf!("Texte par copie « {} » : le texte a été modifié dans le dessin, toutes les copies portent le même. Rouvrez-le avec le bouton Texte", s.layer));
                continue;
            }
            let d = b.min - a.min;
            let mut v = vec![poses];
            for k in 1..n {
                v.push(match trace(k) {
                    Ok(c) => c.into_iter().map(|c| Contour { points: c.points.iter().map(|p| *p + d).collect(), closed: c.closed }).collect(),
                    Err(e) => {
                        remarques.push(tf!("Texte de la copie {} : {e}", k + 1));
                        Vec::new()
                    }
                });
            }
            let reste = s.rows.len().saturating_sub(s.first);
            if reste < n {
                remarques.push(tf!("Texte par copie « {} » : {} copie(s) sans texte, la liste est trop courte", s.layer, n - reste));
            } else if reste > n {
                remarques.push(tf!("Texte par copie « {} » : {} ligne(s) de la liste ne tiennent pas sur cette plaque", s.layer, reste - n));
            }
            out.push((s.layer.clone(), v));
        }
        (Self(out), remarques)
    }

    /// Un des calques change d'une copie à l'autre.
    pub(super) fn touche(&self, calques: &[String]) -> bool {
        calques.iter().any(|c| self.0.iter().any(|(n, _)| n == c))
    }

    /// Tous les calques changent d'une copie à l'autre.
    pub(super) fn seulement(&self, calques: &[String]) -> bool {
        calques.iter().all(|c| self.0.iter().any(|(n, _)| n == c))
    }

    /// Contours de la copie `k`.
    pub(super) fn contours(&self, dessin: &Drawing, calques: &[String], k: usize) -> Vec<Contour> {
        calques
            .iter()
            .flat_map(|c| match self.0.iter().find(|(n, _)| n == c).and_then(|(_, v)| v.get(k)) {
                Some(v) => v.clone(),
                None => dessin.contours(std::slice::from_ref(c)),
            })
            .collect()
    }

    /// Copies dont le texte sort de l'enveloppe `piece` (sens trigonométrique).
    pub(super) fn debordent(&self, piece: &[Vec2]) -> Vec<usize> {
        if piece.len() < 3 {
            return Vec::new();
        }
        let dehors = |p: &Vec2| (0..piece.len()).any(|i| (piece[(i + 1) % piece.len()] - piece[i]).cross(*p - piece[i]) < -1e-6);
        let n = self.0.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
        (0..n).filter(|k| self.0.iter().filter_map(|(_, v)| v.get(*k)).flatten().flat_map(|c| &c.points).any(dehors)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_fills_the_model() {
        assert_eq!(champs_du("!!Nom!! - !!classe!! !!nom!! !!"), ["nom", "classe"]);
        // un seul champ : une ligne par pièce, virgule comprise
        let (c, l) = lire_liste("Zoé\n\nLéo, 5e B\n", "!!prénom!!");
        assert_eq!((c.len(), l.len()), (1, 2));
        assert_eq!(remplir("Salut !!Prénom!!", &c, &l[1]), "Salut Léo, 5e B");
        // tableau avec titres, dans un autre ordre
        let (c, l) = lire_liste("\u{feff}classe;Nom\r\n5e B;\"Du;pont\"\r\n", "!!nom!!\n!!classe!!");
        assert_eq!(remplir("!!nom!!\n!!classe!!", &c, &l[0]), "Du;pont\n5e B");
        // sans titre : colonnes dans l'ordre du modèle
        let (c, l) = lire_liste("Zoé,5e B\nLéo,5e C", "!!nom!! !!classe!!");
        assert_eq!(remplir("!!nom!! !!classe!!", &c, &l[1]), "Léo 5e C");
        // point d'exclamation ordinaire
        assert_eq!(remplir("Bravo !!", &c, &l[0]), "Bravo !!");
    }

    #[test]
    fn a_series_keeps_the_settings() {
        for font in [Font::Stroke(8), Font::Stencil(3), Font::System("arial.ttf".into())] {
            let spec = TextSpec { text: "!!nom!!".into(), font, height: 8.0, spacing: 0.2, align: Align::Right, support: Support::Circle { radius: 30.0, bottom: true }, center: Vec2::new(1.0, 2.0), lift: 1.0 };
            assert_eq!(reglages(&garder(&spec, "T", vec!["nom".into()], Vec::new(), 0)), Some(spec));
        }
    }
}
