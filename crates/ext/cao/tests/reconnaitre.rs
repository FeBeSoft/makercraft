//! Pièce fabriquée avec le noyau 3D, puis relue comme une suite d'usinages (t302).

use makercraft_cam::maillage::{Maillage, Point};
use makercraft_cam::reconnaitre::{Genre, Usinage, lire};
use solidcore_record::Vec3;
use solidcore_tess::MeshTolerance;
use solidcraft_kernel::{Body, BoolOp, boolean, box_solid, chamfer, cylinder};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn enlever(a: &Body, b: &Body) -> Body {
    match boolean(a, b, BoolOp::Cut) {
        Ok(Some(c)) => c,
        e => panic!("{:?}", e.map(|b| b.is_some())),
    }
}

fn percer(a: &Body, x: f64, y: f64, d: f64, bas: f64) -> Body {
    enlever(a, &cylinder(v(x, y, bas), v(0.0, 0.0, 1.0), d / 2.0, 30.0).unwrap_or_else(|e| panic!("{e}")))
}

fn maillage(b: &Body) -> Maillage {
    let m = b.mesh(&MeshTolerance::display_of(100.0)).unwrap_or_else(|e| panic!("{e}"));
    let p = |i: u32| m.positions.get(i as usize).map_or_else(Default::default, |p| Point::new(p.x, p.y, p.z));
    Maillage { triangles: m.triangles.iter().map(|t| t.map(p)).collect() }.poser(1.0, 0)
}

fn pave(a: Vec3, b: Vec3) -> Body {
    box_solid(a, b).unwrap_or_else(|e| panic!("{e}"))
}

fn un(u: &[Usinage], g: Genre) -> &Usinage {
    let t: Vec<&Usinage> = u.iter().filter(|u| u.genre == g).collect();
    assert_eq!(t.len(), 1, "{g:?} : {t:?}");
    t[0]
}

/// Plaque de 80 x 50 x 10 : poche de 4, deux trous de 5 dont un lamé de 9 sur 3, feuillure de
/// 2 sur un bord, chanfrein de 1 autour du dessus.
#[test]
fn a_plate_becomes_a_list_of_cuts() {
    let mut p = pave(v(0.0, 0.0, 0.0), v(80.0, 50.0, 10.0));
    p = enlever(&p, &pave(v(10.0, 10.0, 6.0), v(40.0, 30.0, 20.0)));
    p = percer(&p, 55.0, 15.0, 5.0, -5.0);
    p = percer(&p, 55.0, 35.0, 5.0, -5.0);
    p = percer(&p, 55.0, 35.0, 9.0, 7.0);
    p = enlever(&p, &pave(v(70.0, -5.0, 8.0), v(90.0, 60.0, 20.0)));
    let l = lire(&maillage(&p));
    assert!(l.refus.is_empty(), "{:?}", l.refus);
    let vus: Vec<_> =
        l.usinages.iter().map(|u| (u.genre, (u.de * 10.0).round() / 10.0, (u.a * 10.0).round() / 10.0, u.diametre, u.contours.len())).collect();
    for attendu in [
        (Genre::Poche, 0.0, 4.0, 0.0, 1),
        (Genre::Poche, 0.0, 2.0, 0.0, 1),
        (Genre::Trou, 0.0, 3.0, 9.0, 1),
        (Genre::Trou, 3.0, 10.0, 5.0, 1),
        (Genre::Trou, 0.0, 10.0, 5.0, 1),
        (Genre::Tour, 0.0, 10.0, 0.0, 1),
    ] {
        assert!(vus.contains(&attendu), "{attendu:?} absent de {vus:?}");
    }
    assert_eq!(vus.len(), 6);
    assert_eq!(l.usinages.last().map(|u| u.genre), Some(Genre::Tour));
    // la feuillure déborde du bord, la poche fermée non
    let feuillure = l.usinages.iter().find(|u| u.ouvert).unwrap_or_else(|| panic!("feuillure"));
    let large = |v: &[makercraft_c2d::Contour]| v.iter().flat_map(|c| &c.points).map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((large(&feuillure.contours) - 40.0).abs() < 0.01 && (large(&l.contours(feuillure, 1.5)) - 41.8).abs() < 0.05);
}

#[test]
fn chamfers_and_what_cannot_be_cut_are_told_apart() {
    let mut p = pave(v(0.0, 0.0, 0.0), v(60.0, 40.0, 8.0));
    p = percer(&p, 30.0, 20.0, 6.0, -5.0);
    let bords = [v(30.0, 0.0, 8.0), v(30.0, 40.0, 8.0), v(0.0, 20.0, 8.0), v(60.0, 20.0, 8.0)];
    let c = chamfer(&p, &bords, 1.0).unwrap_or_else(|e| panic!("{e}"));
    let c = chamfer(&c, &[v(33.0, 20.0, 8.0)], 2.0).unwrap_or_else(|e| panic!("{e}"));
    let l = lire(&maillage(&c));
    assert!(l.refus.is_empty(), "{:?}", l.refus);
    let ch: Vec<&Usinage> = l.usinages.iter().filter(|u| u.genre == Genre::Chanfrein).collect();
    assert_eq!(ch.len(), 2, "{ch:?}");
    for (interieur, largeur) in [(false, 1.0), (true, 2.0)] {
        let u = ch.iter().find(|u| u.interieur == interieur).unwrap_or_else(|| panic!("{ch:?}"));
        assert!((u.largeur - largeur).abs() < 0.02 && (u.angle - 90.0).abs() < 1.0 && u.de.abs() < 0.01, "{u:?}");
    }
    assert!((un(&l.usinages, Genre::Trou).diametre - 6.0).abs() < 0.02);
    assert_eq!(un(&l.usinages, Genre::Trou).de, 0.0);

    // un seul bord abattu ne fait pas un chanfrein fermé ; retournée, la pièce cache ses creux
    let seul = chamfer(&p, &bords[..1], 1.0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lire(&maillage(&seul)).refus.len(), 1);
    let poche = enlever(&p, &pave(v(5.0, 5.0, 5.0), v(20.0, 20.0, 20.0)));
    let l = lire(&maillage(&poche).poser(1.0, 3));
    assert!(l.refus.len() == 1 && l.refus[0].contains("autre face"), "{:?}", l.refus);
    assert!(l.usinages.iter().all(|u| u.genre != Genre::Poche));
}

/// Trou borgne au fond conique, comme le laisse un foret : la partie ronde donne la profondeur.
#[test]
fn a_drill_point_is_not_a_slope() {
    let p = percer(&pave(v(0.0, 0.0, 0.0), v(30.0, 30.0, 12.0)), 15.0, 15.0, 4.0, 5.0);
    let mut m = maillage(&p);
    let au_fond = |t: &[Point; 3]| t.iter().all(|q| (q.z + 7.0).abs() < 1e-6);
    let fond: Vec<[Point; 3]> = m.triangles.iter().copied().filter(au_fond).collect();
    m.triangles.retain(|t| !au_fond(t));
    let aretes: Vec<(Point, Point)> = fond.iter().flat_map(|t| (0..3).map(|i| (t[i], t[(i + 1) % 3]))).collect();
    let meme = |a: Point, b: Point| (a - b).length() < 1e-9;
    let bout = Point::new(0.0, 0.0, -8.2);
    m.triangles.extend(aretes.iter().filter(|(a, b)| !aretes.iter().any(|(c, d)| meme(*a, *d) && meme(*b, *c))).map(|(a, b)| [*a, *b, bout]));
    let l = lire(&m);
    assert!(l.refus.is_empty(), "{:?}", l.refus);
    let t = un(&l.usinages, Genre::Trou);
    assert!((t.a - 7.0).abs() < 0.03 && !t.traverse && t.diametre == 4.0, "{t:?}");
}
