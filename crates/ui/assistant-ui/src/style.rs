//! Couleurs des assistants, reprises du thème de MakerCraft (sombre par défaut, clair au choix).
//! L'application passe le style qui correspond à son thème ; le bac à sable bascule entre les
//! deux.

use eframe::egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub sombre: bool,
    /// Fond de la fenêtre de l'assistant.
    pub fond: Color32,
    /// Colonne des étapes, zones en retrait.
    pub panneau: Color32,
    /// Cartes et illustration.
    pub carte: Color32,
    pub filet: Color32,
    pub survol: Color32,
    pub champ: Color32,
    pub texte: Color32,
    pub faible: Color32,
    pub discret: Color32,
    /// Orange MakerCraft : étape en cours, barres des groupes, bouton Suivant.
    pub accent: Color32,
    pub accent_doux: Color32,
    pub sur_accent: Color32,
    pub bleu: Color32,
    pub ok: Color32,
    pub alerte: Color32,
    pub mauvais: Color32,
}

impl Style {
    pub const SOMBRE: Self = Self {
        sombre: true,
        fond: Color32::from_rgb(0x13, 0x16, 0x1B),
        panneau: Color32::from_rgb(0x17, 0x1A, 0x20),
        carte: Color32::from_rgb(0x0F, 0x11, 0x15),
        filet: Color32::from_rgb(0x2C, 0x31, 0x3A),
        survol: Color32::from_rgb(0x1C, 0x20, 0x28),
        champ: Color32::from_rgb(0x0D, 0x0F, 0x13),
        texte: Color32::from_rgb(0xE7, 0xE9, 0xEC),
        faible: Color32::from_rgb(0x8B, 0x91, 0x9B),
        discret: Color32::from_rgb(0x5D, 0x63, 0x6D),
        accent: Color32::from_rgb(0xFF, 0x9F, 0x43),
        accent_doux: Color32::from_rgb(0x2C, 0x20, 0x13),
        sur_accent: Color32::from_rgb(0x1A, 0x10, 0x00),
        bleu: Color32::from_rgb(0x5B, 0x9B, 0xFF),
        ok: Color32::from_rgb(0x5B, 0xD6, 0x9A),
        alerte: Color32::from_rgb(0xF5, 0xC4, 0x51),
        mauvais: Color32::from_rgb(0xFF, 0x7A, 0x6E),
    };

    pub const CLAIR: Self = Self {
        sombre: false,
        fond: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        panneau: Color32::from_rgb(0xF4, 0xF5, 0xF7),
        carte: Color32::from_rgb(0xFA, 0xFB, 0xFC),
        filet: Color32::from_rgb(0xD5, 0xD8, 0xDE),
        survol: Color32::from_rgb(0xEE, 0xF0, 0xF3),
        champ: Color32::from_rgb(0xF4, 0xF5, 0xF7),
        texte: Color32::from_rgb(0x16, 0x18, 0x1D),
        faible: Color32::from_rgb(0x6B, 0x71, 0x7C),
        discret: Color32::from_rgb(0x9A, 0xA0, 0xAA),
        accent: Color32::from_rgb(0xE8, 0x7A, 0x14),
        accent_doux: Color32::from_rgb(0xFC, 0xEF, 0xE1),
        sur_accent: Color32::WHITE,
        bleu: Color32::from_rgb(0x2F, 0x6F, 0xDB),
        ok: Color32::from_rgb(0x14, 0x99, 0x5A),
        alerte: Color32::from_rgb(0xB7, 0x86, 0x0B),
        mauvais: Color32::from_rgb(0xD8, 0x44, 0x3A),
    };

    /// Couleur avec transparence (0..1).
    pub fn alpha(c: Color32, a: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
    }

    /// Mélange de deux couleurs (0 = `a`, 1 = `b`).
    pub fn melange(a: Color32, b: Color32, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
    }
}
