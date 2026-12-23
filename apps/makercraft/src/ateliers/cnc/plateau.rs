//! Table de chaque machine : ses dimensions, ses rainures et le martyr prévu pour elle. Une fiche par
//! machine, avec les cotes relevées sur son modèle ; une machine sans fiche a un plateau uni.
//!
//! Pour ajouter une machine : une constante [`Plateau`], et sa ligne dans [`de`].

use makercraft_mkc::{MachineSetup, Martyr};

/// Rainures en T le long de X.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rainures {
    /// Axe de la première depuis le bord avant, puis entraxe (mm).
    pub premiere: f64,
    pub entraxe: f64,
    /// Du dessus vers le dessous : largeur, et profondeur du bas de chaque palier.
    pub paliers: [(f64, f64); 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plateau {
    /// X, Y, épaisseur (mm).
    pub taille: [f64; 3],
    pub rainures: Option<Rainures>,
    /// Martyr de cette machine, et ses vis à ces distances des bords en X et en Y.
    pub martyr: Option<([f64; 3], [f64; 2])>,
}

/// CNC 3018 : « 3018 - Table.sc » et « spoilboard MDF 300x180x8 M6.sc ».
const CNC_3018: Plateau = Plateau {
    taille: [300.0, 180.0, 15.0],
    rainures: Some(Rainures { premiere: 22.5, entraxe: 45.0, paliers: [(8.9, 4.1), (21.5, 12.5)] }),
    martyr: Some(([300.0, 180.0, 8.0], [15.0, 22.5])),
};

/// Table de la machine : sa fiche si elle est connue, sinon un plateau uni de la taille des courses.
pub fn de(m: &MachineSetup) -> Plateau {
    if m.tooldb_id.contains("3018") || (m.tooldb_id.is_empty() && m.name.contains("3018")) {
        return CNC_3018;
    }
    Plateau { taille: [m.travel[0], m.travel[1], 15.0], rainures: None, martyr: None }
}

impl Plateau {
    /// Axes des rainures, depuis le bord avant.
    pub fn axes(&self) -> Vec<f64> {
        let Some(r) = self.rainures else { return Vec::new() };
        (0..60).map(|k| r.premiere + f64::from(k) * r.entraxe).take_while(|y| *y < self.taille[1]).collect()
    }

    /// Martyr proposé : celui de la machine, sinon une plaque de la taille des courses.
    pub fn martyr(&self, courses: [f64; 3]) -> Martyr {
        self.martyr.map_or_else(|| Martyr::full(courses), |(size, _)| Martyr { size, ..Martyr::default() })
    }

    /// Distances des vis aux bords du martyr, en X et en Y.
    pub fn vis(&self) -> [f64; 2] {
        self.martyr.map_or([15.0; 2], |(_, v)| v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_machine_has_its_own_table() {
        let m = de(&MachineSetup::default());
        assert_eq!(m.axes(), [22.5, 67.5, 112.5, 157.5]);
        assert_eq!(m.martyr([1.0; 3]).size, [300.0, 180.0, 8.0]);
        let autre = de(&MachineSetup { tooldb_id: "isel".into(), name: "Isel CPM 2018".into(), travel: [200.0, 180.0, 80.0], ..Default::default() });
        assert!(autre.axes().is_empty() && autre.martyr.is_none());
        assert_eq!(autre.taille[..2], [200.0, 180.0]);
    }
}
