//! Table de chaque machine : ses dimensions, ses rainures et le martyr prévu pour elle. Une fiche par
//! machine, avec les cotes relevées sur son modèle ; une machine sans fiche a un plateau uni.
//!
//! Pour ajouter une machine : une constante [`Plateau`], et sa ligne dans [`de`].

use makercraft_langue::{n, t, tf};
use makercraft_mkc::{Clamp, GrilleTrous, MachineSetup, Martyr, ScrewHead};

/// Rainures en T le long de X.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rainures {
    /// Axe de la première depuis le bord avant, puis entraxe (mm).
    pub premiere: f64,
    pub entraxe: f64,
    /// Moitié gauche d'une rainure : écart à l'axe et profondeur, de l'entrée jusqu'au fond.
    pub demi: &'static [[f64; 2]],
    /// Rainure des deux chants : distance au chant et profondeur sous le dessus.
    pub chant: &'static [[f64; 2]],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plateau {
    /// X, Y, épaisseur (mm).
    pub taille: [f64; 3],
    pub rainures: Option<Rainures>,
    /// Martyrs prévus pour cette machine, le premier posé d'office.
    pub martyrs: &'static [ModeleMartyr],
}

/// Un martyr connu : ses cotes, les vis M6 qui le tiennent à la table et ses trous de fixation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeleMartyr {
    /// Clé de traduction (`n!`).
    pub nom: &'static str,
    pub matiere: &'static str,
    pub taille: [f64; 3],
    pub vis: &'static [[f64; 2]],
    /// Diamètre pris par la tête au ras du martyr, dans un lamage ou dans une fraisure.
    pub tete: f64,
    pub lamee: bool,
    pub grille: Option<GrilleTrous>,
}

impl ModeleMartyr {
    pub fn martyr(&self) -> Martyr {
        Martyr { size: self.taille, material: t!(self.matiere).into(), grille: self.grille, ..Martyr::default() }
    }

    /// Les vis en zones fixes de la table, têtes noyées : hauteur nulle.
    pub fn zones(&self, m: &Martyr) -> Vec<Clamp> {
        let vis = |(i, [x, y]): (usize, &[f64; 2])| Clamp {
            head: if self.lamee { ScrewHead::Lamee } else { ScrewHead::Fraisee },
            ..Clamp::screw(&tf!("Vis M6 du martyr {}", i + 1), m.at[0] + x, m.at[1] + y, self.tete, 0.0)
        };
        self.vis.iter().enumerate().map(vis).collect()
    }

    pub fn est(&self, m: &Martyr) -> bool {
        self.taille == m.size && self.grille == m.grille
    }
}

/// Rainure en T du profilé d'aluminium de la 3018, cotes relevées sur « 3018 - Table.sc ».
const DEMI_T: [[f64; 2]; 10] =
    [[4.46, 0.0], [4.46, 4.1], [6.23, 4.1], [6.23, 2.5], [10.73, 2.5], [10.73, 5.27], [6.73, 8.77], [6.73, 11.27], [3.96, 11.27], [1.7, 12.5]];
const CHANT: [[f64; 2]; 12] = [
    [0.0, 4.5],
    [2.5, 4.5],
    [2.5, 2.6],
    [8.0, 2.6],
    [8.0, 7.1],
    [11.5, 8.6],
    [11.5, 10.6],
    [8.0, 10.6],
    [8.0, 12.5],
    [2.5, 12.5],
    [2.5, 10.6],
    [0.0, 10.6],
];

/// « 3018 martyr.sc » et « spoilboard MDF 300x180x8 M6.sc ».
const MARTYRS_3018: [ModeleMartyr; 2] = [
    ModeleMartyr {
        nom: n!("Chêne 12 mm, 6 vis et 24 trous de fixation"),
        matiere: n!("Chêne"),
        taille: [300.0, 180.0, 12.0],
        vis: &[[40.0, 22.5], [150.0, 22.5], [260.0, 22.5], [260.0, 157.5], [150.0, 157.5], [40.0, 157.5]],
        tete: 12.0,
        lamee: true,
        grille: Some(GrilleTrous { premier: [25.0, 15.0], pas: 50.0, nombre: [6, 4], lamage: [12.0, 2.0], percage: 9.0 }),
    },
    ModeleMartyr {
        nom: n!("MDF 8 mm, 4 vis"),
        matiere: n!("MDF"),
        taille: [300.0, 180.0, 8.0],
        vis: &[[15.0, 22.5], [285.0, 22.5], [285.0, 157.5], [15.0, 157.5]],
        tete: 13.5,
        lamee: false,
        grille: None,
    },
];

/// CNC 3018 : « 3018 - Table.sc ».
const CNC_3018: Plateau = Plateau {
    taille: [300.0, 180.0, 15.0],
    rainures: Some(Rainures { premiere: 22.5, entraxe: 45.0, demi: &DEMI_T, chant: &CHANT }),
    martyrs: &MARTYRS_3018,
};

/// Table de la machine : sa fiche si elle est connue, sinon un plateau uni de la taille des courses.
pub fn de(m: &MachineSetup) -> Plateau {
    if m.tooldb_id.contains("3018") || (m.tooldb_id.is_empty() && m.name.contains("3018")) {
        return CNC_3018;
    }
    Plateau { taille: [m.travel[0], m.travel[1], 15.0], rainures: None, martyrs: &[] }
}

/// Est-ce un des martyrs posés d'office par MakerCraft ?
pub fn connu(m: &Martyr) -> bool {
    MARTYRS_3018.iter().any(|k| k.est(m))
}

impl Plateau {
    /// Axes des rainures, depuis le bord avant.
    pub fn axes(&self) -> Vec<f64> {
        let Some(r) = self.rainures else { return Vec::new() };
        (0..60).map(|k| r.premiere + f64::from(k) * r.entraxe).take_while(|y| *y < self.taille[1]).collect()
    }

    /// Contour de la table vue en bout, en (Y, Z), dessus à Z = 0 : rainures dessus, entre elles
    /// dessous, et une sur chaque chant.
    pub fn coupe(&self) -> Vec<[f64; 2]> {
        let [_, h, e] = self.taille;
        let mut c = vec![[0.0, 0.0]];
        if let Some(r) = self.rainures {
            // une rainure entière, de gauche à droite
            let rainure = |y: f64| r.demi.iter().map(move |[d, z]| [y - d, *z]).chain(r.demi.iter().rev().map(move |[d, z]| [y + d, *z]));
            let axes = self.axes();
            c.extend(axes.iter().flat_map(|y| rainure(*y)).map(|[y, z]| [y, -z]));
            c.push([h, 0.0]);
            c.extend(r.chant.iter().map(|[d, z]| [h - d, -z]));
            c.push([h, -e]);
            c.extend(axes.windows(2).rev().flat_map(|a| rainure((a[0] + a[1]) / 2.0).collect::<Vec<_>>().into_iter().rev()).map(|[y, z]| [y, z - e]));
            c.push([0.0, -e]);
            c.extend(r.chant.iter().rev().map(|[d, z]| [*d, -z]));
        } else {
            c.extend([[h, 0.0], [h, -e], [0.0, -e]]);
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_machine_has_its_own_table() {
        let m = de(&MachineSetup::default());
        assert_eq!(m.axes(), [22.5, 67.5, 112.5, 157.5]);
        for k in m.martyrs {
            // chaque vis tombe dans une rainure, et ne touche pas un trou de fixation
            assert!(k.vis.iter().all(|v| m.axes().contains(&v[1])), "{}", k.nom);
            let loin = |a: &[f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > 12.0;
            assert!(k.vis.iter().all(|v| k.grille.iter().flat_map(GrilleTrous::centres).all(|c| loin(v, c))));
            assert!(connu(&k.martyr()) && k.zones(&k.martyr()).len() == k.vis.len());
        }
        assert_eq!(m.martyrs[0].grille.iter().flat_map(GrilleTrous::centres).last(), Some([275.0, 165.0]));
        let autre = de(&MachineSetup { tooldb_id: "isel".into(), name: "Isel CPM 2018".into(), travel: [200.0, 180.0, 80.0], ..Default::default() });
        assert!(autre.axes().is_empty() && autre.martyrs.is_empty());
        assert_eq!(autre.taille[..2], [200.0, 180.0]);
        assert_eq!(autre.coupe().len(), 4);
    }

    /// Le profilé dessiné est celui du modèle : 168 coins, même section d'aluminium.
    #[test]
    fn the_3018_table_is_the_real_profile() {
        let c = CNC_3018.coupe();
        assert_eq!(c.len(), 168);
        let aire: f64 = (0..c.len()).map(|i| (c[i], c[(i + 1) % c.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0;
        assert!((aire - 1296.3).abs() < 2.0, "{aire}");
        assert!(c.iter().all(|p| (0.0..=180.0).contains(&p[0]) && (-15.0..=0.0).contains(&p[1])));
    }
}
