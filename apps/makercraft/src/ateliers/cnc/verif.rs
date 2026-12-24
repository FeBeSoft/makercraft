//! Vérification des tracés (t278) : ce qui empêcherait un parcours de se calculer ou le
//! rendrait faux. Segments de longueur nulle, contours en double, contour qui se recoupe,
//! contour ouvert là où un parcours demande une forme fermée, trait commun à deux formes (la fraise
//! y passerait deux fois). Ce qui peut l'être se répare d'un clic.

use makercraft_langue::{t, tf};
use makercraft_c2d::Contour;
use makercraft_geom::Vec2;
use makercraft_mkc::{PathKind, Toolpath};

/// Au-delà, on ne cherche pas les recoupements (calcul en n², tracés importés très fins).
const MAX_POINTS_RECOUPE: usize = 4000;
const EPS: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Genre {
    SegmentNul,
    Doublon,
    Recoupe,
    Ouvert,
    Commun,
}

impl Genre {
    pub fn reparable(self) -> bool {
        matches!(self, Self::SegmentNul | Self::Doublon | Self::Ouvert)
    }

    pub fn texte(self) -> &'static str {
        match self {
            Self::SegmentNul => t!("segment de longueur nulle"),
            Self::Doublon => t!("tracé en double, superposé à un autre"),
            Self::Recoupe => t!("le contour se recoupe"),
            Self::Ouvert => t!("contour ouvert, alors que le parcours demande une forme fermée"),
            Self::Commun => t!("trait commun à deux formes, il serait coupé deux fois"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Defaut {
    pub calque: String,
    pub genre: Genre,
    pub ou: Vec2,
    /// Fin du trait en cause (trait commun).
    pub fin: Option<Vec2>,
}

/// Segments du contour (le dernier referme une forme fermée).
fn segments(c: &Contour) -> Vec<(Vec2, Vec2)> {
    let p = &c.points;
    let mut s: Vec<(Vec2, Vec2)> = p.windows(2).map(|w| (w[0], w[1])).collect();
    if c.closed && p.len() > 2 && let (Some(a), Some(b)) = (p.last(), p.first()) && (*a - *b).length() > EPS {
        s.push((*a, *b));
    }
    s
}

fn croise(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> Option<Vec2> {
    let r = a.1 - a.0;
    let s = b.1 - b.0;
    let d = r.x * s.y - r.y * s.x;
    if d.abs() < 1e-12 {
        return None;
    }
    let q = b.0 - a.0;
    let t = (q.x * s.y - q.y * s.x) / d;
    let u = (q.x * r.y - q.y * r.x) / d;
    let m = 1e-9;
    (t > m && t < 1.0 - m && u > m && u < 1.0 - m).then(|| a.0 + r * t)
}

/// Premier point où le contour se recoupe, s'il y en a un.
fn recoupe(c: &Contour) -> Option<Vec2> {
    let s = segments(c);
    if s.len() > MAX_POINTS_RECOUPE {
        return None;
    }
    let n = s.len();
    for i in 0..n {
        for j in i + 2..n {
            if c.closed && i == 0 && j == n - 1 {
                continue; // segments voisins par la fermeture
            }
            if let Some(p) = croise(s[i], s[j]) {
                return Some(p);
            }
        }
    }
    None
}

/// Empreinte d'un contour pour repérer les doublons : boîte, longueur et aire.
fn empreinte(c: &Contour) -> Option<[f64; 6]> {
    let first = c.points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in &c.points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let s = segments(c);
    let long: f64 = s.iter().map(|(a, b)| (*b - *a).length()).sum();
    let aire: f64 = s.iter().map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0;
    Some([x0, y0, x1, y1, long, aire])
}

fn proches(a: &[f64; 6], b: &[f64; 6]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

/// Portions de trait partagées par deux contours différents (au moins 1 mm de long).
fn communs(contours: &[(&str, &Contour)]) -> Vec<Defaut> {
    let segs: Vec<(usize, Vec2, Vec2)> =
        contours.iter().enumerate().flat_map(|(i, (_, c))| segments(c).into_iter().map(move |(a, b)| (i, a, b))).filter(|(_, a, b)| (*b - *a).length() > 1.0).collect();
    if segs.len() > MAX_POINTS_RECOUPE {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (k, (i, a, b)) in segs.iter().enumerate() {
        let l = (*b - *a).length();
        let u = (*b - *a) * (1.0 / l);
        for (j, c, d) in &segs[k + 1..] {
            if i == j || u.cross(*c - *a).abs() > 0.01 || u.cross(*d - *a).abs() > 0.01 {
                continue;
            }
            let (s, t) = (u.dot(*c - *a), u.dot(*d - *a));
            let (deb, fin) = (s.min(t).max(0.0), s.max(t).min(l));
            if fin - deb > 1.0 {
                out.push(Defaut { calque: contours[*i].0.to_owned(), genre: Genre::Commun, ou: *a + u * deb, fin: Some(*a + u * fin) });
            }
        }
    }
    out
}

/// Calques qu'un parcours veut fermés.
fn veut_ferme(k: PathKind) -> bool {
    matches!(k, PathKind::ContourExterieur | PathKind::ContourInterieur | PathKind::Poche)
}

/// Défauts des tracés, calque par calque.
pub(super) fn verifier(calques: &[(String, Vec<Contour>)], parcours: &[Toolpath]) -> Vec<Defaut> {
    let mut out = Vec::new();
    let mut vus: Vec<[f64; 6]> = Vec::new();
    let mut uniques: Vec<(&str, &Contour)> = Vec::new();
    for (calque, cs) in calques {
        let ferme = parcours.iter().any(|t| t.enabled && veut_ferme(t.kind) && t.layers.iter().any(|l| l == calque));
        for c in cs {
            let d = |genre, ou| Defaut { calque: calque.clone(), genre, ou, fin: None };
            if let Some((a, _)) = segments(c).into_iter().find(|(a, b)| (*b - *a).length() < EPS) {
                out.push(d(Genre::SegmentNul, a));
            }
            if let Some(e) = empreinte(c) {
                if vus.iter().any(|f| proches(f, &e)) {
                    out.push(d(Genre::Doublon, c.points.first().copied().unwrap_or(Vec2::ZERO)));
                } else if !makercraft_dao::sketch::is_reference_layer(calque) {
                    uniques.push((calque, c));
                }
                vus.push(e);
            }
            if let Some(p) = recoupe(c) {
                out.push(d(Genre::Recoupe, p));
            }
            if ferme && !c.closed && let Some(p) = c.points.first() {
                out.push(d(Genre::Ouvert, *p));
            }
        }
    }
    out.extend(communs(&uniques));
    out
}

/// Répare ce qui peut l'être : segments nuls et doublons retirés, contours presque fermés (0,2 mm)
/// refermés. Renvoie ce qui a été fait, en clair.
pub(super) fn reparer(s: &mut makercraft_dao::Sketch, defauts: &[Defaut]) -> Result<String, String> {
    const TROU: f64 = 0.2;
    let (mut nuls, mut doubles) = (0, 0);
    for d in defauts.iter().filter(|d| d.genre == Genre::Doublon) {
        let Some(h) = s.objet_pres(&d.calque, d.ou, 0.05) else { continue };
        // un contour fait d'un seul objet s'enlève ; sinon CadCraft retire les traits superposés
        if s.path_of(h, 0.1).is_some_and(|p| p.closed) {
            s.retirer(t!("Doublon"), &[h])?;
        } else {
            let hs: Vec<String> = s.objects_on(&d.calque).iter().map(|h| h.hex()).collect();
            s.session.execute("overkill", &serde_json::json!({ "handles": hs })).map_err(|e| e.to_string())?;
        }
        doubles += 1;
    }
    let mut calques: Vec<&str> = defauts.iter().filter(|d| d.genre.reparable()).map(|d| d.calque.as_str()).collect();
    calques.sort_unstable();
    calques.dedup();
    let mut fermes = 0;
    for c in calques {
        nuls += s.nettoyer(&s.objects_on(c))?;
        fermes += s.repair(&s.objects_on(c), TROU)?;
    }
    Ok(tf!("Réparé : {doubles} doublon(s) retiré(s), {nuls} point(s) en trop, {fermes} contour(s) refermé(s)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carre(x: f64) -> Contour {
        Contour { points: vec![Vec2::new(x, 0.0), Vec2::new(x + 10.0, 0.0), Vec2::new(x + 10.0, 10.0), Vec2::new(x, 10.0)], closed: true }
    }

    #[test]
    fn defauts_trouves() {
        let huit = Contour { points: vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)], closed: true };
        let nul = Contour { points: vec![Vec2::new(0.0, 0.0), Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0)], closed: false };
        let calques = vec![("A".to_owned(), vec![carre(0.0), carre(0.0)]), ("B".to_owned(), vec![huit]), ("C".to_owned(), vec![nul])];
        let tp = Toolpath { kind: PathKind::Poche, layers: vec!["C".into()], enabled: true, ..Toolpath::default() };
        let d = verifier(&calques, &[tp]);
        let genres: Vec<(String, Genre)> = d.iter().map(|x| (x.calque.clone(), x.genre)).collect();
        assert!(genres.contains(&("A".into(), Genre::Doublon)));
        assert!(genres.contains(&("B".into(), Genre::Recoupe)));
        assert!(genres.contains(&("C".into(), Genre::SegmentNul)));
        assert!(genres.contains(&("C".into(), Genre::Ouvert)));
        assert_eq!(genres.iter().filter(|g| g.1 != Genre::Commun).count(), 4);
    }

    #[test]
    fn trait_commun_et_reparation() {
        let deux = vec![("A".to_owned(), vec![carre(0.0)]), ("B".to_owned(), vec![carre(10.0)])];
        let d = verifier(&deux, &[]);
        assert_eq!(d.iter().map(|d| (d.genre, d.ou.x, d.fin.map(|f| f.x))).collect::<Vec<_>>(), [(Genre::Commun, 10.0, Some(10.0))]);
        // double, point répété, contour presque fermé : tout se répare
        let mut s = makercraft_dao::Sketch::new();
        let t = |points: Vec<Vec2>, closed| makercraft_dao::text::Stroke { points, closed };
        let mut trouee = carre(30.0).points;
        trouee.insert(1, trouee[0]);
        trouee.push(Vec2::new(30.0, 0.1));
        for x in [t(carre(0.0).points, true), t(carre(0.0).points, true), t(trouee, false)] {
            s.add_strokes("essai", "P", &[x]).unwrap_or_else(|e| panic!("{e}"));
        }
        let tp = Toolpath { kind: PathKind::Poche, layers: vec!["P".into()], enabled: true, ..Toolpath::default() };
        let lire = |s: &makercraft_dao::Sketch| verifier(super::super::toolpaths::Drawing::read(s).calques(), std::slice::from_ref(&tp));
        let avant = lire(&s);
        assert!(avant.len() >= 2, "{avant:?}");
        let m = reparer(&mut s, &avant).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(lire(&s), Vec::new(), "{m}");
        assert_eq!(s.objects(), 2);
    }

    #[test]
    fn carres_sains() {
        let calques = vec![("A".to_owned(), vec![carre(0.0), carre(20.0)])];
        assert!(verifier(&calques, &[]).is_empty());
    }
}
